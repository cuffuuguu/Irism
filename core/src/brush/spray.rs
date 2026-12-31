//! Spray emission is indexed by the parent stamp, never the number of tablet
//! events. Generate a particle once, then deposit that same particle on all
//! mirror/rotational arms. No secondary path or extra undo record is created.
use super::*;
use std::f32::consts::{FRAC_PI_2, TAU};

const MAX_PARTICLES: u32 = 96;
const AREA_BUDGET: f32 = 131_072.;

// Independent streams keep angle and size changes from moving the particles.
// Take the upper 24 bits for a reproducible uniform variate in [0,1).
fn unit(group: u32, particle: u32, channel: u32) -> f32 {
    let mut x = group.wrapping_mul(0x9e37_79b9)
        ^ particle.wrapping_mul(0x85eb_ca6b)
        ^ channel.wrapping_mul(0x27d4_eb2d);
    x = (x ^ (x >> 16)).wrapping_mul(0x7feb_352d);
    x = (x ^ (x >> 15)).wrapping_mul(0x846c_a68b);
    ((x ^ (x >> 16)) >> 8) as f32 / 16_777_216.
}

fn count(density: f32, diameter: f32, group: u32) -> u32 {
    // Approximate CSP's density grades in two dimensions. Round fractional
    // coverage stochastically, and bound total raster work for oversized tips.
    // Always permit at least one authored large tip, just as for ordinary ink.
    let expected = density * density;
    let budget = (AREA_BUDGET / diameter.max(1.).powi(2)).clamp(1., MAX_PARTICLES as f32) as u32;
    let whole = expected.floor() as u32;
    (whole + u32::from(unit(group, 0, 1) < expected.fract())).min(budget)
}

fn radial_fraction(u: f32, bias: f32) -> f32 {
    // A square root gives uniform area. Positive bias concentrates the
    // particles in the centre, negative bias moves them towards the fringe.
    if bias == 0. {
        u.sqrt()
    } else {
        u.powf(0.5 * (2. * bias).exp2())
    }
}

impl Engine {
    pub(super) fn spray_stamp(
        &mut self,
        s: &mut Stroke,
        p: Sample,
        q: f32,
        geometry: &DabGeometry,
    ) {
        let input = p.motion_input(s.speed);
        let f = s.dynamics.feel;
        let emit = if f.particles > 0. {
            crate::brush_library::spray::SprayGroup {
                diameter: f.particle_size,
                density: f.particles,
                size_floor: 0.45,
                density_floor: 1.,
                bias: f.scatter_bias,
                angle: 0.,
                random_angle: f.scatter_turn,
                radial: false,
                tangential: false,
                follow: false,
                tilt: false,
            }
        } else if let Some(group) = s.imported.as_deref()
            .and_then(|b| b.spray_motion(s.brush.diameter, q, input)) {
            group
        } else {
            return;
        };
        if emit.diameter <= 0. || emit.density <= 0. {
            return;
        }
        let group = s.serial;
        let density =
            emit.density * (emit.density_floor + (1. - emit.density_floor) * unit(group, 0, 2));
        let total = count(density, emit.diameter, group);
        if total == 0 {
            return;
        }
        // Captured pen events may travel far outside the canvas. Skip an
        // entire group only when neither the original nor any copy can touch
        // the page, advancing the tip sequence exactly as if it was painted.
        let spread = (geometry.radius * geometry.aspect.max(geometry.width_scale))
            + (emit.diameter * 0.5).max(0.5) * geometry.width_scale.hypot(geometry.aspect)
            + 2.;
        let visible = |[x, y]: [f32; 2]| {
            x >= -spread
                && y >= -spread
                && x < self.state.page.w as f32 + spread
                && y < self.state.page.h as f32 + spread
        };
        if !visible([p.x, p.y]) && !s.copies.iter().any(|m| visible(m.point([p.x, p.y]))) {
            s.dab_serial = s.dab_serial.wrapping_add(total);
            return;
        }
        let (sn, cs) = geometry.angle.sin_cos();
        let mut angle = geometry.angle + emit.angle;
        if emit.follow {
            angle += s.heading;
        }
        if emit.tilt && !s.dynamics.tilt {
            angle += input.azimuth().unwrap_or(0.);
        }
        for i in 0..total {
            if self.limit_hit {
                break;
            }
            let polar = TAU * unit(group, i, 3);
            let (sin, cos) = polar.sin_cos();
            let r = geometry.radius * radial_fraction(unit(group, i, 4), emit.bias);
            let x = r * cos * geometry.width_scale;
            let y = r * sin * geometry.aspect;
            let hit = Sample {
                x: p.x + cs * x - sn * y,
                y: p.y + sn * x + cs * y,
                ..p
            };
            let size = emit.size_floor + (1. - emit.size_floor) * unit(group, i, 5);
            s.dab_serial = s.dab_serial.wrapping_add(1);
            if size == 0. {
                continue;
            }
            let turn = if emit.tangential {
                y.atan2(x) + FRAC_PI_2
            } else if emit.radial {
                y.atan2(x)
            } else {
                0.
            };
            let particle = DabGeometry {
                radius: (0.5 * emit.diameter * size).clamp(0.5, 1024.),
                width_scale: geometry.width_scale,
                aspect: geometry.aspect,
                angle: angle + turn + TAU * (unit(group, i, 6) - 0.5) * emit.random_angle,
            };
            self.deposit(s, hit, q, &particle);
        }
    }
}
