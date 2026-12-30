use super::{Deserialize, Serialize, luma};

/// A reusable value map in display-referred Rec. 709 luma, from dark to light.
/// Each active cut is the inclusive start of the next band. Inactive entries
/// are ignored. Custom palettes need not be monotonic.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValueBlocks {
    pub bands: u8,
    pub cuts: [u8; 4],
    pub colours: [[u8; 3]; 5],
}

impl ValueBlocks {
    /// Equal intervals. The three-value sketch leaves room at both ends for
    /// linework and specular accents. Unknown band counts use three values.
    pub fn new(bands: u8) -> Self {
        let bands = match bands {
            2 | 3 | 5 => bands,
            _ => 3,
        };
        let mut map = Self {
            bands,
            cuts: [0; 4],
            colours: [[0; 3]; 5],
        };
        let n = u16::from(bands);
        for i in 1..n {
            map.cuts[i as usize - 1] = (i * 256).div_ceil(n) as u8;
            map.colours[i as usize] = [((i * 255 + (n - 1) / 2) / (n - 1)) as u8; 3];
        }
        if bands == 3 {
            map.colours[..3].copy_from_slice(&[[51; 3], [128; 3], [204; 3]]);
        }
        map
    }

    pub fn valid(&self) -> bool {
        matches!(self.bands, 2 | 3 | 5)
            && self.cuts[0] > 0
            && self.cuts[..self.bands as usize - 1]
                .windows(2)
                .all(|p| p[0] < p[1])
    }

    /// Return the dark-to-light palette index. Malformed maps are inert.
    pub fn index(&self, [r, g, b]: [u8; 3]) -> usize {
        if !self.valid() {
            return 0;
        }
        let y = luma(&[r, g, b, 255]) as u8;
        self.cuts[..self.bands as usize - 1].partition_point(|&cut| cut <= y)
    }

    /// Fit once to the entire image. No image-sized buffers or pixel sampling.
    /// Geometry is derived from alpha-weighted luma alone. Colour mode uses
    /// the visible RGB centroid in each interval, not a second partition.
    pub fn auto(bands: u8, rgba: &[u8], colour: bool) -> Self {
        let mut map = Self::new(bands);
        let mut bins = [Bin::default(); 256];
        let mut total = 0u64;
        for pixel in rgba.as_chunks::<4>().0 {
            let weight = u64::from(pixel[3]);
            if weight == 0 {
                continue;
            }
            total += weight;
            let bin = &mut bins[luma(pixel) as usize];
            bin.mass += weight;
            if colour {
                for (sum, &v) in bin.rgb.iter_mut().zip(pixel) {
                    *sum += u64::from(v) * weight;
                }
            }
        }
        if total == 0 {
            return map;
        }
        fit(&bins, total, &mut map.cuts[..map.bands as usize - 1]);
        if colour {
            let mut start = 0;
            for i in 0..map.bands as usize {
                let end = if i + 1 == map.bands as usize {
                    256
                } else {
                    map.cuts[i] as usize
                };
                map.colours[i] = centroid(&bins, start, end);
                start = end;
            }
        }
        map
    }

    /// Fit a three-value composition to requested visible-area fractions.
    /// A single tone is indivisible. Minimize the joint squared error of all
    /// three masses, preferring cuts close to the default for tied solutions.
    pub fn proportions(rgba: &[u8], dark: f32, light: f32) -> Self {
        let mut map = Self::new(3);
        if !dark.is_finite() || !light.is_finite() {
            return map;
        }
        let mut prefix = [0u64; 257];
        for p in rgba.as_chunks::<4>().0 {
            if p[3] != 0 {
                prefix[luma(p) as usize + 1] += u64::from(p[3]);
            }
        }
        for i in 1..=256 {
            prefix[i] += prefix[i - 1];
        }
        if prefix[256] == 0 {
            return map;
        }
        let dark = f64::from(dark.clamp(0., 1.));
        let light = f64::from(light.clamp(0., 1.));
        let scale = prefix[256] as f64 / (dark + light).max(1.);
        let default = map.cuts;
        let mut best = (f64::INFINITY, u32::MAX);
        // Only 32,385 threshold pairs. No per-pixel search or sorting, and
        // ties are deterministic even on images with large flat regions.
        for lo in 1..255 {
            let a = prefix[lo] as f64 - dark * scale;
            for hi in lo + 1..=255 {
                let b = (prefix[256] - prefix[hi]) as f64 - light * scale;
                let score = a * a + b * b + (a + b) * (a + b);
                let distance = (lo as u32).abs_diff(u32::from(default[0])).pow(2)
                    + (hi as u32).abs_diff(u32::from(default[1])).pow(2);
                if (score, distance) < best {
                    best = (score, distance);
                    map.cuts = [lo as u8, hi as u8, 0, 0];
                }
            }
        }
        map
    }

    /// Apply independently to any pixel-aligned RGBA tile. Preserve the
    /// unassociated RGB of invisible pixels, alpha and any incomplete tail.
    pub fn apply(&self, rgba: &mut [u8]) {
        if !self.valid() {
            return;
        }
        let cuts = &self.cuts[..self.bands as usize - 1];
        let mut lut = [[0u8; 3]; 256];
        let mut start = 0;
        for (i, end) in cuts.iter().map(|&v| v as usize).chain([256]).enumerate() {
            lut[start..end].fill(self.colours[i]);
            start = end;
        }
        for pixel in rgba.as_chunks_mut::<4>().0 {
            if pixel[3] != 0 {
                let y = luma(pixel) as usize;
                pixel[..3].copy_from_slice(&lut[y]);
            }
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Bin {
    mass: u64,
    rgb: [u64; 3],
}

fn centroid(bins: &[Bin; 256], start: usize, end: usize) -> [u8; 3] {
    let mut sum = Bin::default();
    for bin in &bins[start..end] {
        sum.mass += bin.mass;
        for (a, b) in sum.rgb.iter_mut().zip(bin.rgb) {
            *a += b;
        }
    }
    if sum.mass == 0 {
        return [((start + end - 1) / 2) as u8; 3];
    }
    let mut rgb = sum.rgb.map(|v| ((v + sum.mass / 2) / sum.mass) as u8);
    // Independent channel rounding can move a centroid across a boundary.
    // Bring it back into its own band so reapplying the colour map is stable.
    for _ in 0..2 {
        let y = luma(&[rgb[0], rgb[1], rgb[2], 255]) as usize;
        if y < start {
            rgb = rgb.map(|v| v.saturating_add(1));
        } else if y >= end {
            rgb = rgb.map(|v| v.saturating_sub(1));
        } else {
            return rgb;
        }
    }
    // A saturated channel may not move when the other two do.
    let y = luma(&[rgb[0], rgb[1], rgb[2], 255]) as usize;
    if (start..end).contains(&y) {
        rgb
    } else {
        [y.clamp(start, end - 1) as u8; 3]
    }
}

/// Globally optimal contiguous 1-D least-squares partition on the occupied
/// bins. Trim at most 1/256 of visible mass on either tail for the fit only.
/// A smooth cap on each bin's influence stops a flat backdrop from consuming
/// most of the available contrast. All pixels still receive a palette colour.
fn fit(bins: &[Bin; 256], total: u64, cuts: &mut [u8]) {
    let mut levels = [0u8; 256];
    let mut mass = [0f64; 257];
    let mut moment = [0f64; 257];
    let mut n = 0;
    let mut seen = 0;
    let trim = total / 256;
    for (y, bin) in bins.iter().enumerate() {
        let before = seen;
        seen += bin.mass;
        let kept = seen.min(total - trim).saturating_sub(before.max(trim));
        if kept == 0 {
            continue;
        }
        let relative = kept as f64 / total as f64;
        let w = relative / (1. + 16. * relative);
        levels[n] = y as u8;
        mass[n + 1] = mass[n] + w;
        moment[n + 1] = moment[n] + w * y as f64;
        n += 1;
    }
    if n < 2 {
        return;
    }
    let groups = n.min(cuts.len() + 1);
    // At fixed input energy, minimizing within-class variance is equivalent
    // to maximizing the sum of squared first moments divided by class mass.
    let mut score = [f64::NEG_INFINITY; 257];
    let mut split = [[0u8; 257]; 5];
    score[0] = 0.;
    for (g, row) in split.iter_mut().enumerate().take(groups) {
        // Descending end points allow one score row to be reused in place.
        for end in (g + 1..=n).rev() {
            let mut best = f64::NEG_INFINITY;
            let last = if g == 0 { 0 } else { end - 1 };
            for i in g..=last {
                let s = moment[end] - moment[i];
                let candidate = score[i] + s * s / (mass[end] - mass[i]);
                if candidate > best {
                    row[end] = i as u8;
                    best = candidate;
                }
            }
            score[end] = best;
        }
    }
    let mut end = n;
    for g in (1..groups).rev() {
        let i = split[g][end] as usize;
        cuts[g - 1] = (u16::from(levels[i - 1]) + u16::from(levels[i])).div_ceil(2) as u8;
        end = i;
    }
    // Fewer distinct tones than requested: retain every observed separation,
    // then bisect the widest remaining interval. Never repeat a threshold.
    for used in groups - 1..cuts.len() {
        let mut previous = 0;
        let mut widest = 0;
        let mut midpoint = 0;
        for next in cuts[..used].iter().map(|&v| v as usize).chain([256]) {
            if next - previous > widest {
                widest = next - previous;
                midpoint = previous + widest / 2;
            }
            previous = next;
        }
        cuts[used] = midpoint as u8;
        cuts[..=used].sort_unstable();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp(samples: &[(u8, u8, usize)]) -> Vec<u8> {
        let mut rgba = Vec::new();
        for &(y, alpha, count) in samples {
            rgba.extend([y, y, y, alpha].repeat(count));
        }
        rgba
    }

    #[test]
    fn inclusive_cuts_and_custom_colours_are_tile_independent() {
        for (bands, cuts) in [
            (2, [128, 0, 0, 0]),
            (3, [86, 171, 0, 0]),
            (5, [52, 103, 154, 205]),
        ] {
            let mut map = ValueBlocks::new(bands);
            assert_eq!(map.cuts, cuts);
            assert!(map.valid());
            for (i, &cut) in cuts[..bands as usize - 1].iter().enumerate() {
                assert_eq!(map.index([cut - 1; 3]), i);
                assert_eq!(map.index([cut; 3]), i + 1);
            }
            map.colours = [
                [36, 40, 67],
                [237, 195, 117],
                [33, 63, 87],
                [131, 201, 207],
                [222, 249, 252],
            ];
            let mut tile = vec![
                42, 12, 85, 0, 255, 255, 255, 2, 16, 0, 0, 90, 120, 190, 46, 255, 4, 17,
            ];
            let mut whole = tile.clone();
            map.apply(&mut whole);
            for part in tile.chunks_mut(8) {
                map.apply(part);
            }
            assert_eq!(tile, whole);
            assert_eq!(&tile[..4], &[42, 12, 85, 0]);
            assert_eq!(&tile[4..7], &map.colours[bands as usize - 1]);
            assert_eq!(tile[7], 2);
            assert_eq!(tile[11], 90);
            assert_eq!(&tile[12..15], &map.colours[map.index([120, 190, 46])]);
            assert_eq!(&tile[16..], &[4, 17]);
        }
        assert_eq!(
            &ValueBlocks::new(3).colours[..3],
            &[[51; 3], [128; 3], [204; 3]]
        );
    }

    #[test]
    fn malformed_maps_are_safe_and_transparent_images_have_no_evidence() {
        let mut rgba = vec![0, 42, 80, 0, 255, 10, 29, 0, 255, 255];
        for bands in [2, 3, 5] {
            assert_eq!(
                ValueBlocks::auto(bands, &rgba, true),
                ValueBlocks::new(bands)
            );
            assert_eq!(
                ValueBlocks::auto(bands, &[], false),
                ValueBlocks::new(bands)
            );
        }
        for (bands, cuts) in [
            (0, [0; 4]),
            (4, [10, 20, 30, 40]),
            (255, [0; 4]),
            (2, [0; 4]),
            (3, [45, 45, 0, 0]),
            (5, [1, 40, 38, 255]),
        ] {
            let map = ValueBlocks {
                bands,
                cuts,
                ..ValueBlocks::new(3)
            };
            assert!(!map.valid());
            let before = rgba.clone();
            map.apply(&mut rgba);
            assert_eq!(before, rgba);
            assert_eq!(map.index([1; 3]), 0);
        }
        assert_eq!(
            ValueBlocks::proportions(&rgba, 0.2, 0.5),
            ValueBlocks::new(3)
        );
    }

    #[test]
    fn auto_separates_tight_shadow_and_highlight_clusters_despite_a_flat_background() {
        // Conventional three-way cuts put all three modelling tones in one
        // bucket. Tiny extremes and transparent pixels must not take a band.
        let rgba = ramp(&[
            (0, 255, 1),
            (109, 255, 4200),
            (124, 255, 480),
            (142, 255, 100),
            (255, 255, 1),
            (224, 0, 8200),
        ]);
        let map = ValueBlocks::auto(3, &rgba, false);
        assert!(map.valid());
        assert_eq!([109, 124, 142].map(|v| map.index([v; 3])), [0, 1, 2]);
        let mut reverse = rgba.as_chunks::<4>().0.to_vec();
        reverse.reverse();
        let colour = ValueBlocks::auto(3, reverse.as_flattened(), true);
        assert_eq!(map.cuts, colour.cuts);
        assert_eq!(map, ValueBlocks::auto(3, reverse.as_flattened(), false));
    }

    #[test]
    fn colour_centroids_are_alpha_weighted_and_reapply_stably() {
        let mut pixels = vec![
            16, 36, 58, 255, 56, 36, 18, 85, 120, 90, 68, 255, 202, 224, 250, 255,
        ];
        let map = ValueBlocks::auto(3, &pixels, true);
        assert_eq!(map.colours[0], [26, 36, 48]);
        assert_eq!(map.colours[1], [120, 90, 68]);
        assert_eq!(map.colours[2], [202, 224, 250]);
        map.apply(&mut pixels);
        let once = pixels.clone();
        map.apply(&mut pixels);
        assert_eq!(once, pixels);
        assert_eq!(pixels[7], 85);
    }

    #[test]
    fn sparse_and_dense_histograms_stay_ordered() {
        for samples in [
            vec![(0, 255, 12)],
            vec![(255, 55, 13)],
            vec![(101, 255, 5), (102, 255, 9)],
            (0..=255).map(|y| (y, 255, 1)).collect(),
        ] {
            for bands in [2, 3, 5] {
                let m = ValueBlocks::auto(bands, &ramp(&samples), true);
                assert!(m.valid());
                for i in 0..bands as usize {
                    assert_eq!(m.index(m.colours[i]), i);
                }
                if samples.len() == 2 {
                    assert_ne!(m.index([101; 3]), m.index([102; 3]));
                }
            }
        }
    }

    #[test]
    fn area_targets_obey_opacity_and_never_split_a_plateau() {
        // Visible weights of 1,2,1,2,2. The second tone has six pixels but
        // only the coverage of two. An invisible patch contributes nothing.
        let pixels = ramp(&[
            (20, 255, 1),
            (50, 85, 6),
            (61, 255, 1),
            (112, 255, 2),
            (201, 255, 2),
            (251, 0, 900),
        ]);
        let indices = |m: ValueBlocks| [20, 50, 61, 112, 201].map(|v| m.index([v; 3]));
        assert_eq!(
            indices(ValueBlocks::proportions(&pixels, 0.375, 0.25)),
            [0, 0, 1, 1, 2]
        );
        assert_eq!(
            indices(ValueBlocks::proportions(&pixels, 0.125, 0.5)),
            [0, 1, 1, 2, 2]
        );
        let flat = ramp(&[(144, 255, 500)]);
        let balanced = ValueBlocks::proportions(&flat, 0.15, 0.25);
        assert_eq!(balanced.index([144; 3]), 1);
        assert_eq!(ValueBlocks::proportions(&flat, 0.8, 0.1).index([144; 3]), 0);
        assert_eq!(ValueBlocks::proportions(&flat, 0.1, 0.8).index([144; 3]), 2);
        assert_eq!(
            ValueBlocks::proportions(&pixels, 1., 1.),
            ValueBlocks::proportions(&pixels, 0.5, 0.5)
        );
        assert_eq!(
            ValueBlocks::proportions(&pixels, f32::NAN, 0.5),
            ValueBlocks::new(3)
        );
    }
}
