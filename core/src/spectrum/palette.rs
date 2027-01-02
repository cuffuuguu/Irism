use super::{Rgb, light_palette};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lighting {
    pub key: Rgb,
    pub ambient: Rgb,
    pub levels: [u8; 3],
    pub show: bool,
}
impl Default for Lighting {
    fn default() -> Self {
        Self {
            key: [255, 214, 158],
            ambient: [113, 158, 222],
            levels: [42, 40, 28],
            show: true,
        }
    }
}
impl Lighting {
    pub fn palette(self, base: Rgb) -> [Rgb; 4] {
        light_palette(base, self.key, self.ambient, self.levels)
    }
}

pub const LIGHT_PRESETS: [Lighting; 4] = [
    Lighting {
        key: [255, 225, 179],
        ambient: [147, 177, 217],
        levels: [44, 32, 32],
        show: true,
    },
    Lighting {
        key: [251, 146, 82],
        ambient: [111, 101, 164],
        levels: [68, 52, 42],
        show: true,
    },
    Lighting {
        key: [207, 227, 255],
        ambient: [89, 163, 175],
        levels: [49, 46, 25],
        show: true,
    },
    Lighting {
        key: [165, 194, 251],
        ambient: [66, 70, 123],
        levels: [42, 35, 55],
        show: true,
    },
];

pub fn record_colour(history: &mut Vec<Rgb>, rgb: Rgb) {
    if history.first() != Some(&rgb) {
        history.retain(|&v| v != rgb);
        history.insert(0, rgb);
        history.truncate(128);
    }
}

/// Tune the four suggested colours without feeding them back into the base.
pub fn glaze_strip(base: Rgb, tuning: crate::GlazeTuning) -> [Rgb; 5] {
    let chips = super::glaze_candidates(base);
    if tuning == Default::default() || !tuning.valid() {
        return chips;
    }
    let mut result = chips.map(|c| tuning.apply(c));
    result[2] = chips[2];
    result
}
