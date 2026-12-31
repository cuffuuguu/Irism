//! Independent OKLCH holds for foreground picking. Inputs and anchors are
//! unproofed display sRGB. Document profile conversion belongs to the caller.
use super::{from_lch, hue, to_lch};
use crate::Rgb;

#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct WheelLocks {
    pub chroma: Option<f32>,
    pub hue: Option<f32>,
}

impl WheelLocks {
    pub fn active(self) -> bool {
        self.chroma.is_some() || self.hue.is_some()
    }
    /// At a gamut edge we preserve L and h and temporarily lower C. The
    /// stored chroma anchor returns when the next colour is back in gamut.
    pub fn apply(self, rgb: Rgb, lightness: Option<Rgb>, fallback_hue: f32) -> Rgb {
        if !self.active() && lightness.is_none() {
            return rgb;
        }
        let [mut l, mut c, mut h] = to_lch(rgb);
        if let Some(anchor) = lightness {
            l = to_lch(anchor)[0];
        }
        if c <= f32::EPSILON {
            h = hue(fallback_hue);
        }
        if let Some(value) = self.chroma {
            c = value;
        }
        if let Some(value) = self.hue {
            h = value;
        }
        from_lch(l, c, h)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HueRelation {
    Neutral,
    Same,
    Neighbour,
    Complement,
    Split,
    Triad,
    Quarter,
    Other,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColourDifference {
    pub lightness: f32,
    pub chroma: f32,
    pub hue: Option<f32>,
    pub relation: HueRelation,
}
pub fn compare_colours(base: Rgb, candidate: Rgb) -> ColourDifference {
    let [l, c, h] = to_lch(base);
    let [l2, c2, h2] = to_lch(candidate);
    // Nearly neutral samples can swing by large angles after 8-bit rounding.
    let delta = if c.min(c2) < 0.005 {
        None
    } else {
        Some((h2 - h + 180.).rem_euclid(360.) - 180.)
    };
    let relation = match delta.map(f32::abs) {
        None => HueRelation::Neutral,
        Some(angle) if angle <= 7.5 => HueRelation::Same,
        Some(angle) if angle <= 45. => HueRelation::Neighbour,
        Some(angle) if angle >= 172.5 => HueRelation::Complement,
        Some(angle) if (angle - 150.).abs() <= 7.5 => HueRelation::Split,
        Some(angle) if (angle - 120.).abs() <= 7.5 => HueRelation::Triad,
        Some(angle) if (angle - 90.).abs() <= 7.5 => HueRelation::Quarter,
        Some(_) => HueRelation::Other,
    };
    ColourDifference {
        lightness: l2 - l,
        chroma: c2 - c,
        hue: delta,
        relation,
    }
}
