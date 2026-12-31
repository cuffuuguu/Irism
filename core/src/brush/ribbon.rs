//! Stroke-space ribbon coordinates. Each slice owns a half-open arc-length
//! interval. Pen events, stamp spacing and processing tiles never restart U.
use super::*;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Ribbon {
    pub(super) slice: Option<Slice>,
    phase: f64,
    repeat: u32,
    heading: Option<f32>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Slice {
    pub(super) half_len: f32,
    pub(super) half_width: f32,
    pub(super) phase: f32,
    pub(super) inverse_period: f32,
    pub(super) along: f32,
    pub(super) across: f32,
    pub(super) turn: u8,
    pub(super) join: Option<(f32, f32)>,
}

impl Slice {
    /// u follows the tangent, v the signed normal. Width feathering is
    /// transverse only: fading every U boundary would separate the repeats.
    #[inline]
    pub(crate) fn coverage(
        self,
        u: f32,
        v: f32,
        hardness: f32,
        sample: impl FnOnce(f32, f32) -> f32,
    ) -> f32 {
        let mut x = u + self.half_len;
        // Bias both half-open boundaries the same way. F32 interpolation
        // can otherwise reject a pixel centre from *both* adjacent slices.
        let epsilon = 0.0001f32.min(self.half_len * 0.5);
        if x >= self.half_len * 2. - epsilon {
            return 0.;
        }
        let mut y = v;
        if x < -epsilon {
            // Fill only the uncovered outer sector between the previous
            // end plane and the next start plane. Do not add a round stamp.
            let Some((sin, cos)) = self.join else {
                return 0.;
            };
            if x * cos - y * sin < 0. {
                return 0.;
            }
            y = x.hypot(y).copysign(y);
            x = 0.;
        }
        let edge = self.half_width - y.abs();
        if edge <= -0.5 {
            return 0.;
        }
        let phase = (self.phase + x * self.inverse_period).clamp(0., 1.);
        let a = (2. * phase - 1.).clamp(-0.999999, 0.999999) * self.along;
        let b = (y / self.half_width).clamp(-0.999999, 0.999999) * self.across;
        let (tx, ty) = match self.turn {
            1 => (b, -a),
            2 => (-a, -b),
            3 => (-b, a),
            _ => (a, b),
        };
        // At minimum width an integer-centred path straddles two pixels.
        let mut ink = sample(tx, ty) * (edge + 0.5).min(1.);
        if hardness < 1. {
            let t = ((edge + 0.5) / (self.half_width * (1. - hardness)).max(0.5)).min(1.);
            ink *= t * t * (3. - 2. * t);
        }
        ink
    }
}

impl Engine {
    pub(super) fn ribbon_segment(&mut self, s: &mut Stroke, start: Sample, end: Sample) {
        let Some(brush) = s.imported.clone() else {
            return;
        };
        let dx = end.x - start.x;
        let dy = end.y - start.y;
        let length = dx.hypot(dy);
        if length <= 0. {
            return;
        }
        let heading = dy.atan2(dx);
        let previous = s.ribbon.heading.replace(heading);
        s.heading = heading;
        let initial = s.distance;
        let d = s.dynamics;
        let mut done = 0f64;
        let total = f64::from(length);
        // Keep one pattern per full UV period. Multiple masks advance only
        // when that period wraps, even across different input packet rates.
        for _ in 0..750_000 {
            if done >= total || self.limit_hit {
                break;
            }
            let serial = s.ribbon.repeat.wrapping_add(1);
            let (turn, along, across) = brush.ribbon_frame(serial, d.angle);
            let at = start.interp(end, (done / total) as f32);
            let q = at.pressure.clamp(0., 1.).powf(d.gamma);
            let diameter = (s.brush.diameter
                * (d.min_size + (1. - d.min_size) * brush.size_at(q))
                * brush.size_motion(at.motion_input(s.speed))
                * d.feel.size_factor(initial + done as f32, s.total_distance, s.speed))
            .clamp(1., 2048.);
            // Apply the thickness axis in tip space, before quarter-turns.
            // An along-axis scale changes the period, not the image UVs.
            let axes = brush.csp_axes(d.aspect, q, serial, at.motion_input(s.speed));
            let period =
                f64::from((diameter * axes[usize::from(turn % 2)] * along / across).max(1.));
            let available = (1. - s.ribbon.phase) * period;
            let len = (total - done)
                .min(available)
                .min(f64::from((diameter * 0.35).clamp(0.5, 256.)));
            let middle = done + len * 0.5;
            let point = start.interp(end, (middle / total) as f32);
            s.distance = initial + middle as f32;
            let pressure = point.pressure.clamp(0., 1.).powf(d.gamma);
            let mut geometry = dab_geometry_motion(
                s.brush,
                d,
                pressure,
                [point.tilt_x, point.tilt_y],
                Some(&brush),
                serial,
                heading,
                point.motion_input(s.speed),
            );
            let taper = brush.csp_envelope_scaled(s.distance, s.total_distance, s.taper_scales)[0];
            geometry.radius = (geometry.radius * taper * s.size_factor()).clamp(0.5, 1024.);
            // Keep the material aligned with the path under every symmetry
            // transform. Brush rotation is applied in material space above.
            geometry.angle = heading;
            if turn % 2 != 0 {
                std::mem::swap(&mut geometry.width_scale, &mut geometry.aspect);
            }
            let half_width = (geometry.radius * geometry.aspect).max(0.5);
            let half_len = (len * 0.5) as f32;
            // Keep UV samples within the tip bitmap for a tapered slice.
            geometry.radius = geometry.radius.max(half_len);
            if point.pressure > 0. && taper > 0. && len > 0. {
                s.serial = s.serial.wrapping_add(1);
                s.dab_serial = serial;
                s.ribbon.slice = Some(Slice {
                    half_len,
                    half_width,
                    phase: s.ribbon.phase as f32,
                    inverse_period: period.recip() as f32,
                    along: geometry.radius * along,
                    across: geometry.radius * across,
                    turn,
                    join: if done == 0. {
                        previous
                            .filter(|a| (heading - *a).abs() > 1e-5)
                            .map(|a| (heading - a).sin_cos())
                    } else {
                        None
                    },
                });
                self.deposit(s, point, pressure, &geometry);
                s.ribbon.slice = None;
            }
            done += len;
            if len >= available - 1e-9 {
                s.ribbon.phase = 0.;
                s.ribbon.repeat = s.ribbon.repeat.wrapping_add(1);
            } else {
                s.ribbon.phase += len / period;
            }
        }
        s.distance = initial + length;
    }
}
