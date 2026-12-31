//! Per-stroke nib geometry. The pressure-derived diameters are never baked
//! into a replacement path, so reverting to a round nib is lossless.
use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum VectorTip {
    #[default]
    Round,
    Chisel,
    Pencil,
    Airbrush,
}

impl VectorTip {
    /// The calligraphy nib sweeps an ellipse whose major axis is 30 degrees
    /// above horizontal. Measure distances in its normalized coordinates.
    #[inline]
    pub(super) fn metric(self, d: Vec2) -> Vec2 {
        if self == Self::Chisel {
            Vec2::new(
                0.866_025_4 * d.x - 0.5 * d.y,
                (0.5 * d.x + 0.866_025_4 * d.y) * 3.,
            )
        } else {
            d
        }
    }

    #[inline]
    pub(super) fn deposit(self, delta: Vec2, radius: f32, x: i32, y: i32) -> f32 {
        let distance = delta.length();
        // Convert the elliptical distance to pixel units along the edge
        // normal. Otherwise a thin chisel stroke can vanish at some angles.
        let slope = if self == Self::Chisel && distance > 1e-6 {
            Vec2::new(delta.x, delta.y * 3.).length() / distance
        } else {
            1.
        };
        let edge = ((radius - distance) / slope + 0.5).clamp(0., 1.);
        if edge == 0. {
            return 0.;
        }
        match self {
            Self::Round | Self::Chisel => edge,
            Self::Airbrush => {
                let t = (distance / (radius + 0.5)).min(1.);
                edge * (1. - t * t).powi(2)
            }
            Self::Pencil => {
                // Stable paper grain across overlapping segments, tiles,
                // off-canvas rendering, undo and reopening an IRSP.
                let mut h =
                    (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77);
                h ^= h >> 16;
                h = h.wrapping_mul(0x7feb_352d);
                let grain = (h >> 24) as f32 / 255.;
                let t = distance / (radius + 0.5);
                edge * (0.32 + 0.68 * grain) * (1. - 0.48 * t * t)
            }
        }
    }
}

impl VectorDrawing {
    pub fn tip(&self, path: usize) -> VectorTip {
        self.tips.get(&path).copied().unwrap_or_default()
    }

    pub fn has_custom_tips(&self) -> bool {
        !self.tips.is_empty()
    }

    /// A chord between imported curve handles does not describe its ink.
    pub fn supports_line_correction(&self, path: usize) -> bool {
        path < self.paths.len() && !self.curved_paths.contains(&path)
    }

    pub(super) fn set_tip(&mut self, path: usize, tip: VectorTip) {
        if tip == VectorTip::Round {
            self.tips.remove(&path);
        } else {
            self.tips.insert(path, tip);
        }
    }
}
