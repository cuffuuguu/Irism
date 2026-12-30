//! All stamp geometry and stochastic controls are evaluated once per dab.
//! The brush engine owns the independent stamp clock and stroke buffers.
use super::*;
use crate::brush::noise;
use std::f32::consts::TAU;

#[derive(Clone, Copy, Default)]
struct Particle {
    center: [f32; 2],
    matrix: [f32; 4],
    radius: f32,
    edge: f32,
}

pub(crate) struct DualDab<'a> {
    stamp: Option<&'a Mask>,
    particles: [Particle; 32],
    count: usize,
    radius: f32,
    flow: f32,
    hardness: f32,
    aa: bool,
}

#[inline]
fn sample(mask: &Mask, x: f32, y: f32) -> f32 {
    if x.abs() >= 1. || y.abs() >= 1. {
        return 0.;
    }
    let [w, h] = mask.size();
    let x = ((x + 1.) * 0.5 * w as f32 - 0.5).clamp(0., (w - 1) as f32);
    let y = ((y + 1.) * 0.5 * h as f32 - 0.5).clamp(0., (h - 1) as f32);
    let (i, j) = (x as usize, y as usize);
    let (fx, fy) = (x - i as f32, y - j as f32);
    let pixels = mask.bytes();
    let row = |j: usize| {
        let offset = j * w;
        let a = pixels[offset + i] as f32;
        a + (pixels[offset + (i + 1).min(w - 1)] as f32 - a) * fx
    };
    let a = row(j);
    (a + (row((j + 1).min(h - 1)) - a) * fy) / 255.
}

impl DualDab<'_> {
    #[inline]
    pub(crate) fn radius(&self) -> f32 {
        self.radius
    }

    #[inline]
    pub(crate) fn coverage(&self, dx: f32, dy: f32) -> f32 {
        let mut sum = 0.;
        for p in &self.particles[..self.count] {
            let (x, y) = (dx - p.center[0], dy - p.center[1]);
            if x.abs() > p.radius || y.abs() > p.radius {
                continue;
            }
            let [a, b, c, d] = p.matrix;
            let (u, v) = (x * a + y * b, x * c + y * d);
            let alpha = if let Some(mask) = self.stamp {
                let value = sample(mask, u, v);
                if self.aa {
                    value
                } else {
                    (value >= 0.5) as u8 as f32
                }
            } else {
                let r = (u * u + v * v).sqrt();
                let aa = if self.aa { p.edge } else { 0. };
                if self.hardness >= 1. && !self.aa {
                    (r <= 1.) as u8 as f32
                } else {
                    ((1. + aa * 0.5 - r) / (1. - self.hardness).max(aa).max(0.0001)).clamp(0., 1.)
                }
            };
            sum += (1. - sum) * alpha * self.flow;
            if sum >= 1. {
                return 1.;
            }
        }
        sum.clamp(0., 1.)
    }
}

impl ImportedBrush {
    pub(crate) fn dual_step(&self, diameter: f32, q: f32) -> Option<f32> {
        let d = self.mapping.dual.as_ref()?;
        let controls = self.controls();
        if controls.dual_depth <= 0. || d.flow <= 0. || !diameter.is_finite() || diameter <= 0. {
            return None;
        }
        let diameter = d.diameter(diameter, controls.dual_scale, q);
        Some((diameter * d.interval * d.interval_curve.at(q)).max(0.42))
    }

    pub(crate) fn dual_mask(
        &self,
        diameter: f32,
        q: f32,
        serial: u32,
        heading: f32,
    ) -> Option<super::DualDab<'_>> {
        let step = self.dual_step(diameter, q)?;
        let d = self.mapping.dual.as_ref()?;
        let control = self.controls();
        let mask = if d.pattern {
            Some(self.secondary.as_ref()?)
        } else {
            None
        };
        let [w, h] = mask.map_or([1, 1], Mask::size);
        let longest = w.max(h) as f32;
        let nominal = d.diameter(diameter, control.dual_scale, q);
        let size = nominal * d.size_curve.variation(serial, 101);
        let mut flow = d.flow * d.flow_curve.at(q) * d.flow_curve.variation(serial, 102);
        if d.adjust_flow && flow > 0. && flow < 1. {
            flow = 1. - (1. - flow).powf((step / nominal.max(0.1) * 10.).clamp(0.01, 10.));
        }
        let mut dab = DualDab {
            stamp: mask,
            particles: [Particle::default(); 32],
            count: 0,
            radius: 0.,
            flow: flow.clamp(0., 1.),
            hardness: d.hardness,
            aa: d.aa != 0,
        };
        if size <= 0. || flow <= 0. {
            return Some(dab);
        }
        let count = d.spray.as_ref().map_or(1, |s| {
            (s.density as f32 * s.density_curve.at(q) * s.density_curve.variation(serial, 104))
                .round()
                .clamp(1., 32.) as usize
        });
        let base_angle = control.dual_angle.to_radians()
            + if d.follow && heading.is_finite() {
                heading
            } else {
                0.
            };
        for i in 0..count {
            let seed = serial.wrapping_add(0x7f4a7c15u32.wrapping_mul(i as u32));
            let (center, width) = if let Some(s) = &d.spray {
                let factor = if s.linked {
                    size / (d.base * self.mapping.controls.dual_scale).max(0.01)
                } else {
                    1.
                };
                let width =
                    (s.size * factor * s.size_curve.at(q) * s.size_curve.variation(seed, 105))
                        .min(2048.);
                // Uniform disc by default. Positive bias concentrates particles
                // near the stroke axis; negative bias favours the perimeter.
                let r = noise(77, 106, seed).powf(0.5 * 4f32.powf(s.bias)) * size * 0.5;
                let (sin, cos) = (TAU * noise(77, 107, seed)).sin_cos();
                ([r * cos, r * sin], width)
            } else {
                ([0., 0.], size)
            };
            if width <= 0. {
                continue;
            }
            let thick = (d.thickness * d.aspect_curve.at(q) * d.aspect_curve.variation(seed, 108))
                .clamp(0.01, 4.);
            let axis = |n: usize| if n == d.vertical as usize { thick } else { 1. };
            let rx = (width * 0.5 * w as f32 / longest * axis(0)).clamp(0.05, 1024.);
            let ry = (width * 0.5 * h as f32 / longest * axis(1)).clamp(0.05, 1024.);
            let flip = |n: usize| {
                if d.flip[n] == 1 || d.flip[n] == 2 && noise(n, 109, seed) >= 0.5 {
                    -1.
                } else {
                    1.
                }
            };
            let (s, c) = (base_angle + TAU * (noise(77, 110, seed) - 0.5) * d.spin).sin_cos();
            let (kx, ky) = (flip(0) / rx, flip(1) / ry);
            let aa = [0., 0.5, 1., 1.5][d.aa as usize];
            let radius = if mask.is_some() {
                rx.hypot(ry)
            } else {
                rx.max(ry) + aa
            };
            dab.particles[dab.count] = Particle {
                center,
                matrix: [c * kx, s * kx, -s * ky, c * ky],
                radius,
                edge: (aa / rx.min(ry)).min(2.),
            };
            dab.count += 1;
            dab.radius = dab
                .radius
                .max(center[0].abs().max(center[1].abs()) + radius);
        }
        Some(dab)
    }

    #[inline]
    pub(crate) fn dual_subtracts(&self) -> bool {
        self.mapping
            .dual
            .as_ref()
            .is_some_and(|d| matches!(d.mode, 3 | 12))
    }

    #[inline]
    pub(crate) fn dual_outside(&self) -> bool {
        self.mapping.dual.as_ref().is_some_and(|d| {
            d.flow > 0. && self.controls().dual_depth > 0. && matches!(d.mode, 0 | 2 | 5 | 6)
        })
    }

    #[inline]
    pub(crate) fn dual_combine(&self, primary: f32, secondary: f32) -> f32 {
        let Some(d) = &self.mapping.dual else {
            return primary;
        };
        if d.flow == 0. {
            return primary;
        }
        let p = primary.clamp(0., 1.);
        let s = secondary.clamp(0., 1.);
        // Coverage-space approximations in CSP's documented mode order.
        // No secondary RGB is stored. Height uses a softer subtractive mask.
        let mixed = match d.mode {
            0 | 6 => p + s - p * s, // source-over and screen have identical alpha
            1 => p * s,
            2 => (p + s).min(1.),
            3 => (p - s).max(0.),
            4 => p.min(s),
            5 => p.max(s),
            7 => {
                if p <= 0.5 {
                    2. * p * s
                } else {
                    1. - 2. * (1. - p) * (1. - s)
                }
            }
            8 => (p / (1. - s).max(f32::EPSILON)).min(1.),
            9 => (1. - (1. - p) / s.max(f32::EPSILON)).max(0.),
            10 => (p + s - 1.).max(0.),
            11 => (p + s > 1.) as u8 as f32,
            12 => p * (1. - s),
            _ => p,
        };
        (p + (mixed - p) * self.controls().dual_depth).clamp(0., 1.)
    }
}
