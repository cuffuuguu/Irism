//! Native gradient map. The compact, fixed-size value travels with the
//! adjustment in history, previews and IRSP. Imported CLIP ramps keep their
//! separate high-precision curves, colour stops and transparency.
use super::*;

type Stop = (u8, Rgb);
const EMPTY: Stop = (0, [0; 3]);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GradientMap {
    #[serde(deserialize_with = "read_stops")]
    stops: [Stop; 16],
    count: u8,
    smooth: bool,
}

// RC7 serialized exactly five slots. Accept only that layout or the new
// bounded one; invalid counts/positions are subsequently rejected by valid().
fn read_stops<'de, D: serde::Deserializer<'de>>(d: D) -> Result<[Stop; 16], D::Error> {
    let slots = Vec::<Stop>::deserialize(d)?;
    if !matches!(slots.len(), 5 | 16) {
        return Err(serde::de::Error::custom("invalid gradient slot count"));
    }
    let mut result = [EMPTY; 16];
    result[..slots.len()].copy_from_slice(&slots);
    Ok(result)
}
impl GradientMap {
    pub const LIMIT: usize = 16;
    pub const DEFAULT: Self = Self::three([28, 27, 66], 128, [211, 104, 97], [255, 239, 180]);

    const fn three(low: Rgb, midpoint: u8, mid: Rgb, high: Rgb) -> Self {
        let mut stops = [EMPTY; Self::LIMIT];
        stops[0] = (0, low);
        stops[1] = (midpoint, mid);
        stops[2] = (255, high);
        Self {
            stops,
            count: 3,
            smooth: false,
        }
    }

    pub fn new(stops: &[Stop], smooth: bool) -> Option<Self> {
        if !(2..=Self::LIMIT).contains(&stops.len()) {
            return None;
        }
        let mut map = Self {
            stops: [EMPTY; Self::LIMIT],
            count: stops.len() as u8,
            smooth,
        };
        map.stops[..stops.len()].copy_from_slice(stops);
        map.valid().then_some(map)
    }

    pub(super) fn valid(self) -> bool {
        let n = self.count as usize;
        (2..=Self::LIMIT).contains(&n)
            && self.stops[0].0 == 0
            && self.stops[n - 1].0 == 255
            && self.stops[..n].windows(2).all(|w| w[0].0 < w[1].0)
            && self.stops[n..].iter().all(|s| *s == EMPTY)
    }

    pub fn stops(&self) -> &[Stop] {
        &self.stops[..(self.count as usize).min(Self::LIMIT)]
    }

    pub fn smooth(self) -> bool {
        self.smooth
    }
    pub fn with_smoothing(mut self, smooth: bool) -> Self {
        self.smooth = smooth;
        self
    }

    /// Endpoints may change colour; interior positions cannot cross.
    pub fn replace(mut self, index: usize, position: u8, colour: Rgb) -> Option<Self> {
        self.stops().get(index)?;
        self.stops[index] = (position, colour);
        self.valid().then_some(self)
    }

    pub fn insert(mut self, position: u8, colour: Rgb) -> Option<Self> {
        let n = self.stops().len();
        if n == Self::LIMIT || !self.valid() {
            return None;
        }
        let index = self.stops().partition_point(|s| s.0 < position);
        self.stops.copy_within(index..n, index + 1);
        self.stops[index] = (position, colour);
        self.count += 1;
        self.valid().then_some(self)
    }

    pub fn remove(mut self, index: usize) -> Option<Self> {
        let n = self.stops().len();
        if !self.valid() || index == 0 || index >= n - 1 {
            return None;
        }
        self.stops.copy_within(index + 1..n, index);
        self.stops[n - 1] = EMPTY;
        self.count -= 1;
        Some(self)
    }

    pub fn reverse(mut self) -> Self {
        let n = self.stops().len();
        self.stops[..n].reverse();
        for s in &mut self.stops[..n] {
            s.0 = 255 - s.0;
        }
        self
    }

    /// Map 8-bit luma to colour once per ramp, instead of interpolating the
    /// control points inside the pixel loop. Integer weights keep exact
    /// endpoints and symmetry when the editor flips a ramp.
    pub fn ramp(self) -> [Rgb; 256] {
        if !self.valid() {
            return std::array::from_fn(|x| [x as u8; 3]);
        }
        let mut output = [[0u8; 3]; 256];
        for w in self.stops().windows(2) {
            let [(x, a), (y, b)] = [w[0], w[1]];
            let span = u32::from(y - x);
            for v in x..=y {
                let step = u32::from(v - x);
                let (right, den) = if self.smooth {
                    (step * step * (3 * span - 2 * step), span * span * span)
                } else {
                    (step, span)
                };
                output[v as usize] = std::array::from_fn(|i| {
                    let sum = u32::from(a[i]) * (den - right) + u32::from(b[i]) * right;
                    ((sum + den / 2) / den) as u8
                });
            }
        }
        output
    }

    pub(super) fn luma([r, g, b]: Rgb) -> usize {
        (299 * usize::from(r) + 587 * usize::from(g) + 114 * usize::from(b) + 500) / 1000
    }
}
