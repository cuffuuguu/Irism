//! CLIP gradient-map adjustment. A document keeps just the bounded stop
//! data needed for offline rendering, never a source path or a CSP blob.
use super::*;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClipMap {
    // Position in 1/32768ths, RGBA16 and the custom interpolation flag.
    pub(crate) stops: Vec<(u16, [u16; 4], bool)>,
    // Preserve each original f64 exactly across a JSON round trip.
    // Empty tables retain the older encoding and its linear/ease toggles.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) curves: Vec<Vec<[u64; 2]>>,
}
impl ClipMap {
    pub(crate) const MAX_CURVE_POINTS: usize = 2048;
    pub(crate) fn valid(&self) -> bool {
        (1..=256).contains(&self.stops.len())
            && self.stops.last().is_some_and(|p| p.0 <= 32768)
            && self.stops.windows(2).all(|w| w[0].0 < w[1].0)
            && (self.curves.is_empty()
                || (self.curves.len() == self.stops.len()
                    && self.curves.iter().map(Vec::len).sum::<usize>() <= Self::MAX_CURVE_POINTS
                    && self.curves.iter().zip(&self.stops).all(|(p, s)| {
                        p.len() <= 64
                            && (s.2 || p.is_empty())
                            && p.iter()
                                .flatten()
                                .all(|v| (0. ..=1.).contains(&f64::from_bits(*v)))
                            && p.windows(2)
                                .all(|pair| f64::from_bits(pair[0][0]) < f64::from_bits(pair[1][0]))
                    })))
    }
    fn color(&self, position: f64) -> [f64; 4] {
        let right = self.stops.partition_point(|s| f64::from(s.0) < position);
        let rgba = |index: usize| self.stops[index].1.map(|c| f64::from(c) / 65535.);
        if right == 0 {
            return rgba(0);
        }
        if right == self.stops.len() {
            return rgba(right - 1);
        }
        let (start, _, custom) = self.stops[right - 1];
        let end = self.stops[right].0;
        let mut a = rgba(right - 1);
        let mut b = rgba(right);
        // A transparent endpoint contributes no hue.
        if a[3] == 0. {
            a[..3].copy_from_slice(&b[..3]);
        } else if b[3] == 0. {
            b[..3].copy_from_slice(&a[..3]);
        }
        let t = (position - f64::from(start)) / f64::from(end - start);
        let t = if custom {
            self.curves
                .get(right - 1)
                .map_or(t, |points| clip_spline(points, t, f64::from_bits))
        } else {
            const DEFAULT: [[u16; 2]; 4] = [[0, 0], [2500, 1000], [7500, 9000], [10000, 10000]];
            clip_curve(&DEFAULT, t * 10000.) / 10000.
        };
        std::array::from_fn(|c| a[c] + t * (b[c] - a[c]))
    }
    pub(crate) fn apply(&self, rgb: Rgb) -> Rgb {
        let [r, g, b] = rgb.map(f32::from);
        let y = (0.299 * r + 0.587 * g + 0.114 * b) / 255.;
        let map = self.color(f64::from(y) * 32768.);
        let alpha = map[3] as f32;
        std::array::from_fn(|c| {
            (map[c] as f32 * 255. * alpha + f32::from(rgb[c]) * (1. - alpha)).round() as u8
        })
    }
}
