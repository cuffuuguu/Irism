//! A symmetry ruler is a per-canvas hand tool. A stroke snapshots its transforms
//! at pen-down. No guides or ruler state are part of the document or output.
use crate::{Dynamics, Sample};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SymmetryMode {
    Mirror,
    Radial,
    /// Adjacent sectors meet at a reflection axis. An even count is required.
    Kaleidoscope,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Symmetry {
    pub enabled: bool,
    pub show_axes: bool,
    pub mode: SymmetryMode,
    /// None follows the page centre across page switches and resizes.
    pub center: Option<[f32; 2]>,
    /// Canvas degrees, measured clockwise from the positive X axis.
    pub angle: f32,
    /// Number of sectors including the original stroke, in 2..=12.
    pub sectors: u8,
}

impl Default for Symmetry {
    fn default() -> Self {
        Self {
            enabled: false,
            show_axes: true,
            mode: SymmetryMode::Mirror,
            center: None,
            angle: 90.,
            sectors: 6,
        }
    }
}

impl Symmetry {
    pub fn valid(self) -> bool {
        self.angle.is_finite()
            && self
                .center
                .is_none_or(|p| p.into_iter().all(f32::is_finite))
            && (2..=12).contains(&self.sectors)
            && (self.mode != SymmetryMode::Kaleidoscope || self.sectors.is_multiple_of(2))
    }

    pub fn origin(self, size: [f32; 2]) -> [f32; 2] {
        let p = self.center.unwrap_or_else(|| size.map(|x| x * 0.5));
        [p[0].clamp(0., size[0]), p[1].clamp(0., size[1])]
    }

    pub fn count(self) -> u8 {
        if !self.enabled || !self.valid() {
            1
        } else if self.mode == SymmetryMode::Mirror {
            2
        } else {
            self.sectors
        }
    }

    /// Transformations other than the original path. Repeated rotations and
    /// alternating reflections are orthogonal, preserving pressure and spacing.
    pub fn copies(self, size: [f32; 2]) -> impl Iterator<Item = SymmetryTransform> {
        let n = self.count();
        let center = self.origin(size);
        let step = 360. / n as f32;
        (1..n).map(move |i| {
            let reflected = self.mode != SymmetryMode::Radial && i % 2 == 1;
            let angle = if reflected {
                2. * (self.angle % 360.) + (i - 1) as f32 * step
            } else {
                i as f32 * step
            };
            let (s, c) = (angle % 360.).to_radians().sin_cos();
            // Quarter-turn and horizontal/vertical mirrors preserve pixel centres exactly.
            let exact = |v: f32| if v.abs() < 1e-6 { 0. } else { v };
            SymmetryTransform {
                center,
                c: exact(c),
                s: exact(s),
                reflected,
            }
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SymmetryTransform {
    center: [f32; 2],
    c: f32,
    s: f32,
    pub reflected: bool,
}

impl SymmetryTransform {
    #[inline]
    pub fn vector(self, [x, y]: [f32; 2]) -> [f32; 2] {
        let y = if self.reflected { -y } else { y };
        [self.c * x - self.s * y, self.s * x + self.c * y]
    }
    #[inline]
    pub fn point(self, [x, y]: [f32; 2]) -> [f32; 2] {
        let [cx, cy] = self.center;
        let [dx, dy] = self.vector([x - cx, y - cy]);
        [cx + dx, cy + dy]
    }
    #[inline]
    pub(crate) fn position(self, p: Sample) -> Sample {
        let [x, y] = self.point([p.x, p.y]);
        Sample { x, y, ..p }
    }
    /// Inverse-map grain and noise to the original canvas, including the
    /// half-pixel offset. A reflected asymmetric tip must also reverse its V.
    #[inline]
    pub(crate) fn texture(self, x: usize, y: usize) -> (usize, usize) {
        let inverse = Self {
            s: if self.reflected { self.s } else { -self.s },
            ..self
        };
        let [u, v] = inverse.point([x as f32 + 0.5, y as f32 + 0.5]);
        // If the source stroke has left the page, continue the texture by
        // reflection at its edge instead of clamping a whole row to one texel.
        (u.abs() as usize, v.abs() as usize)
    }
    pub(crate) fn sample(self, p: Sample) -> Sample {
        let mut out = self.position(p);
        // A pointer can leave the document while captured. Respect the native
        // trace limits even at the far end of a transformed off-page segment.
        out.x = out.x.clamp(-1_000_000., 1_000_000.);
        out.y = out.y.clamp(-1_000_000., 1_000_000.);
        let [x, y] = self.vector([p.tilt_x, p.tilt_y]);
        let k = 90. / 90f32.max(x.abs()).max(y.abs());
        out.tilt_x = (x * k).clamp(-90., 90.);
        out.tilt_y = (y * k).clamp(-90., 90.);
        // dynamics() has already rotated the base angle of this copy.
        // Mirror the additional twist once, without adding the base twice.
        if self.reflected {
            out.twist = p.twist.map(|turn| (360. - turn) % 360.);
        }
        out
    }
    pub(crate) fn dynamics(self, d: Dynamics) -> Dynamics {
        let (s, c) = d.angle.to_radians().sin_cos();
        let [x, y] = self.vector([c, s]);
        Dynamics {
            angle: y.atan2(x).to_degrees(),
            ..d
        }
    }
}
