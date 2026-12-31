//! Area-weighted colour suggestions from the current artwork, without paper.
//! No image-sized workspace is retained, even for very long pages.
use crate::{
    BYTES, Kind, Rgb, Role, SIDE, Selection, Snapshot, View, color::decode_channel,
    spectrum::linear_to_oklab,
};
use glam::Vec3;
use std::sync::atomic::{AtomicBool, Ordering};

const TILE_BUDGET: usize = 512;
const POINTS: usize = 16;
const BINS: usize = 32 * 32 * 32;
// Suppress nearly coincident wheel markers without discarding their mass.
const SEPARATION: f32 = 0.045;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColourCluster {
    /// An observed colour of the composite, converted to display sRGB.
    pub rgb: Rgb,
    /// Fraction of sampled alpha coverage inside the selection, in 0..=1.
    pub weight: f32,
}

/// Most prominent colours first. For large paintings this is an estimate.
/// A blank selection or an unavailable display conversion gives no suggestions.
pub fn distribution(doc: &Snapshot, selection: Option<&Selection>) -> Vec<ColourCluster> {
    distribution_cancellable(doc, selection, &AtomicBool::new(false)).unwrap_or_default()
}

/// A worker may abandon a stale snapshot. None means cancelled or unavailable;
/// an empty vector means that no visible ink was sampled.
pub fn distribution_cancellable(
    doc: &Snapshot,
    selection: Option<&Selection>,
    stop: &AtomicBool,
) -> Option<Vec<ColourCluster>> {
    if stop.load(Ordering::Relaxed) {
        return None;
    }
    let [x0, y0, x1, y1] = selection.map_or([0, 0, doc.w, doc.h], Selection::bounds);
    let (x1, y1) = (x1.min(doc.w), y1.min(doc.h));
    if x0 >= x1 || y0 >= y1 {
        return Some(Vec::new());
    }
    let mask = selection.filter(|s| !s.is_rectangle());
    let cols = doc.cols();
    let region = |key: usize| {
        let x = (key % cols) * SIDE;
        let y = (key / cols) * SIDE;
        (
            x,
            y,
            x.max(x0)..x1.min(x + SIDE),
            y.max(y0)..y1.min(y + SIDE),
        )
    };

    // Enumerate occupied tiles rather than sampling an empty page at fixed
    // intervals. A small drawing (or a thin selection) can be far off-centre.
    let mut occupied = vec![false; doc.span()];
    for (i, layer) in doc.layers.iter().enumerate() {
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        if matches!(
            layer.kind,
            Kind::Scene | Kind::Group | Kind::Cleanup | Kind::Adjustment
        ) || layer.clip
        {
            continue;
        }
        let chain = doc.chain(i)?;
        if !chain.iter().all(|&j| {
            let l = &doc.layers[j];
            l.role == Role::Artwork && !l.hidden && l.opacity != 0
        }) {
            continue;
        }
        // A layer or its parent can be mostly masked away. Do not let
        // thousands of guaranteed-empty tiles crowd out its visible island.
        let masks: Vec<_> = chain
            .iter()
            .map(|&j| &doc.layers[j])
            .filter(|l| l.info.mask && l.mask_enabled && l.mask_default == 0)
            .collect();
        for &k in doc.visible_ink(i).keys() {
            if masks.iter().all(|l| l.mask.contains_key(&k)) {
                occupied[k as usize] = true;
            }
        }
    }
    let mut keys = Vec::new();
    for (key, has_ink) in occupied.into_iter().enumerate() {
        if !has_ink {
            continue;
        }
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        let (_, _, xs, mut ys) = region(key);
        if !xs.is_empty()
            && !ys.is_empty()
            && mask.is_none_or(|s| ys.any(|y| xs.clone().any(|x| s.sample(x, y) != 0)))
        {
            keys.push(key);
        }
    }
    if keys.is_empty() {
        return Some(Vec::new());
    }
    let display = doc.display_transform(false).ok()?;
    let mut bins = vec![Bucket::default(); BINS];
    let mut tile = [0; BYTES];
    let n = keys.len().min(TILE_BUDGET);
    for i in 0..n {
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        // One deterministic jittered sample per stratum. Weight by stratum
        // size so a final short stratum is not overrepresented.
        let first = i * keys.len() / n;
        let count = (i + 1) * keys.len() / n - first;
        let offset = ((i as u32).wrapping_mul(0x9e37_79b9) >> 12) as usize % count;
        let key = keys[first + offset];
        doc.compose(key as u32, &mut tile, None, View::EXPORT);
        if let Some(transform) = &display {
            transform.paint(&mut tile).ok()?;
        }
        let (tx, ty, xs, ys) = region(key);
        for y in ys {
            for x in xs.clone() {
                let j = 4 * ((y - ty) * SIDE + x - tx);
                let alpha = u32::from(tile[j + 3]);
                if alpha == 0 {
                    continue;
                }
                let area = alpha * u32::from(mask.map_or(255, |s| s.sample(x, y)));
                if area == 0 {
                    continue;
                }
                let rgb = [tile[j], tile[j + 1], tile[j + 2]];
                let [r, g, b] = rgb.map(|v| usize::from(v >> 3));
                let bin = &mut bins[(r << 10) | (g << 5) | b];
                bin.mass += u64::from(area) * count as u64;
                if area > bin.coverage {
                    bin.coverage = area;
                    bin.rgb = rgb;
                }
            }
        }
    }
    reduce(&bins, stop)
}

#[derive(Clone, Copy, Default)]
struct Bucket {
    mass: u64,
    coverage: u32,
    rgb: Rgb,
}

struct Sample {
    rgb: Rgb,
    lab: Vec3,
    mass: u64,
    distance: f32,
    owner: usize,
}

fn reduce(bins: &[Bucket], stop: &AtomicBool) -> Option<Vec<ColourCluster>> {
    // Convert occupied buckets only. Distance in Cartesian Oklab is continuous
    // through red's hue wrap and near the neutral axis.
    let mut samples: Vec<_> = bins
        .iter()
        .filter(|b| b.mass > 0)
        .map(|b| Sample {
            rgb: b.rgb,
            lab: linear_to_oklab(Vec3::from_array(b.rgb.map(decode_channel))),
            mass: b.mass,
            distance: f32::INFINITY,
            owner: 0,
        })
        .collect();
    if samples.is_empty() {
        return Some(Vec::new());
    }
    let total: u64 = samples.iter().map(|s| s.mass).sum();
    let mut next = samples.iter().max_by_key(|s| s.mass)?.lab;
    let mut count = 0;
    // Weight the farthest-point search sublinearly so a small, distinct
    // accent survives even when most of the painting is a soft gradient.
    for k in 0..POINTS {
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        let centre = next;
        count += 1;
        let mut best = 0.;
        for s in &mut samples {
            let d = s.lab.distance_squared(centre);
            if d < s.distance {
                s.distance = d;
                s.owner = k;
            }
            let score = s.distance * (s.mass as f32).sqrt();
            if s.distance >= SEPARATION * SEPARATION && score > best {
                best = score;
                next = s.lab;
            }
        }
        if best == 0. {
            break;
        }
    }
    // Move to the coverage-weighted centre of each group, but always choose
    // a real painted colour for the swatch, not an invented average.
    let mut sums = [(Vec3::ZERO, 0u64); POINTS];
    for s in &samples {
        let (sum, mass) = &mut sums[s.owner];
        *sum += s.lab * s.mass as f32;
        *mass += s.mass;
    }
    let mut closest = [f32::INFINITY; POINTS];
    let mut result = vec![
        ColourCluster {
            rgb: [0; 3],
            weight: 0.
        };
        count
    ];
    for s in samples {
        let (sum, mass) = sums[s.owner];
        let d = s.lab.distance_squared(sum / mass as f32);
        if d < closest[s.owner] {
            closest[s.owner] = d;
            result[s.owner] = ColourCluster {
                rgb: s.rgb,
                weight: (mass as f64 / total as f64) as f32,
            };
        }
    }
    result.sort_by(|a, b| b.weight.total_cmp(&a.weight).then(a.rgb.cmp(&b.rgb)));
    (!stop.load(Ordering::Relaxed)).then_some(result)
}
