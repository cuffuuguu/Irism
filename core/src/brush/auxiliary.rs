//! Independent station spacing for CSP's second tip. Masks are in canvas
//! space so a second impression can meet several primary impressions.
use super::*;

#[derive(Default)]
pub(super) struct DualStroke {
    pub(super) enabled: bool,
    pub(super) secondary: bool,
    pub(super) next: f32,
    pub(super) number: u32,
    pub(super) frozen: bool,
    pub(super) strip: Option<ribbon::Slice>,
    phase: f64,
    repeat: u32,
    heading: Option<f32>,
    arms: Vec<(Matte, Matte, Ink, Ink)>,
    tiles: usize,
}

impl DualStroke {
    // Subtraction is not monotonic: a later auxiliary impression can
    // remove ink inside an earlier primary one. Reuse the completed
    // secondary plates per arm while replaying the primary path.
    pub(super) fn freeze_secondary(&mut self) {
        for (primary, _, colour, _) in &mut self.arms {
            primary.clear();
            colour.clear();
        }
        self.tiles = 0;
        self.frozen = true;
        self.next = f32::INFINITY;
    }

    pub(super) fn tile(
        &mut self,
        arm: usize,
        key: u32,
        coloured: bool,
    ) -> Option<(&mut [u8], &mut [u8], Option<(&mut [u8], &mut [u8])>)> {
        if self.arms.len() <= arm {
            self.arms.resize_with(arm + 1, Default::default);
        }
        let (a, b, rgb_a, rgb_b) = &mut self.arms[arm];
        if !a.contains_key(&key) {
            if self.tiles >= if coloured { MAX_TILES / 4 } else { MAX_TILES } {
                return None;
            }
            self.tiles += 1;
        }
        let inks = coloured.then(|| (rgb_a.edit(key, 0), rgb_b.edit(key, 0)));
        Some((a.edit(key, 0), b.edit(key, 0), inks))
    }
}
impl Engine {
    // Independent arc length is essential: both tips may be ribbons with
    // different aspect ratios, frame orders and pressure responses.
    pub(super) fn secondary_ribbon(&mut self, s: &mut Stroke, a: Sample, p: Sample) {
        let Some(brush) = s.imported.clone() else {
            return;
        };
        let total = f64::from((p.x - a.x).hypot(p.y - a.y));
        let previous = s.dual.heading.replace(s.heading);
        let start = s.distance;
        let mut done = 0f64;
        for _ in 0..750_000 {
            if done >= total || self.limit_hit {
                break;
            }
            let serial = s.dual.repeat.wrapping_add(1);
            let at = a.interp(p, (done / total) as f32);
            let pressure = at.pressure.clamp(0., 1.).powf(s.dynamics.gamma);
            let taper =
                brush.csp_envelope_scaled(start + done as f32, s.total_distance, s.taper_scales)[0];
            let frame = brush
                .dual_mask_motion(
                    s.brush.diameter * taper * s.size_factor(),
                    pressure,
                    serial,
                    s.heading,
                    at.motion_input(s.speed),
                    s.seed,
                )
                .and_then(|stamp| stamp.strip_frame());
            let Some((turn, period, half_width)) = frame else {
                // Rise from a zero-width taper or a pressure-only hover
                // without inventing UV repeats in the blank part of a path.
                if at.pressure <= 0. && p.pressure <= 0. {
                    break;
                }
                done += 0.5;
                continue;
            };
            let period = f64::from(period);
            let remaining = (1. - s.dual.phase) * period;
            let length = (total - done)
                .min(remaining)
                .min(f64::from((half_width * 0.7).clamp(0.5, 256.)));
            let mid = done + length * 0.5;
            let point = a.interp(p, (mid / total) as f32);
            s.distance = start + mid as f32;
            let q = point.pressure.clamp(0., 1.).powf(s.dynamics.gamma);
            // A true corner needs the outer sector of the previous slice,
            // not a full stamp. Straight joins use half-open UV intervals.
            if point.pressure > 0.
                && length > 0.
                && brush.csp_envelope_scaled(s.distance, s.total_distance, s.taper_scales)[0] > 0.
            {
                let half_len = (length * 0.5) as f32;
                let geometry = DabGeometry {
                    radius: if done == 0. && previous.is_some() {
                        half_width + half_len
                    } else {
                        half_width.hypot(half_len)
                    },
                    aspect: 1.,
                    width_scale: 1.,
                    angle: s.heading,
                };
                s.dual.number = serial;
                s.dual.strip = Some(ribbon::Slice {
                    half_len,
                    half_width,
                    phase: s.dual.phase as f32,
                    inverse_period: period.recip() as f32,
                    along: 1.,
                    across: 1.,
                    turn,
                    join: if done == 0. {
                        previous
                            .filter(|a| (s.heading - *a).abs() > 1e-5)
                            .map(|a| (s.heading - a).sin_cos())
                    } else {
                        None
                    },
                });
                s.dual.secondary = true;
                self.deposit(s, point, q, &geometry);
                s.dual.secondary = false;
                s.dual.strip = None;
            }
            done += length;
            if length >= remaining - 1e-9 {
                s.dual.phase = 0.;
                s.dual.repeat = s.dual.repeat.wrapping_add(1);
            } else {
                s.dual.phase += length / period;
            }
        }
    }

    pub(super) fn secondary_stamp(&mut self, s: &mut Stroke, p: Sample) {
        if self.limit_hit || p.pressure <= 0. {
            return;
        }
        let q = p.pressure.powf(s.dynamics.gamma);
        let Some(brush) = s.imported.as_deref() else {
            return;
        };
        s.dual.number = s.dual.number.wrapping_add(1);
        let taper = brush.csp_envelope_scaled(s.distance, s.total_distance, s.taper_scales)[0];
        if taper <= 0. {
            return;
        }
        let Some(stamp) = brush.dual_mask_motion(
            s.brush.diameter * taper * s.size_factor(),
            q,
            s.dual.number,
            s.heading,
            p.motion_input(s.speed),
            s.seed,
        ) else {
            return;
        };
        let rad = stamp.radius();
        if !rad.is_finite() || rad <= 0. {
            return;
        }
        let g = DabGeometry {
            radius: rad,
            aspect: 1.,
            width_scale: 1.,
            angle: 0.,
        };
        s.dual.secondary = true;
        self.deposit(s, p, q, &g);
        s.dual.secondary = false;
    }

    pub(super) fn first_stamp(&mut self, s: &mut Stroke, point: Sample) {
        s.speed = None;
        s.hold_ms = point.ms;
        if let Some(b) = &s.imported {
            s.dual.enabled = b
                .dual_step_motion(s.brush.diameter, 1., point.motion_input(s.speed))
                .is_some();
        }
        if s.dual.enabled && s.imported.as_ref().is_some_and(|b| b.dual_ribbon()) {
            // Defer to the first nonzero segment. A single tap is handled
            // on release once we know there was no path to sample.
            s.dual.next = f32::INFINITY;
        } else if s.dual.enabled && !s.dual.frozen {
            self.secondary_stamp(s, point);
            if point.pressure > 0. {
                s.dual.next = s
                    .imported
                    .as_ref()
                    .unwrap()
                    .dual_step_motion(
                        s.brush.diameter,
                        point.pressure.powf(s.dynamics.gamma),
                        point.motion_input(s.speed),
                    )
                    .unwrap_or(0.42);
            }
        }
        if !s.is_ribbon() {
            self.stamp(s, point);
        }
        if s.imported.is_none() && s.dynamics.feel.resample() {
            s.to_next = s.native_spacing(point);
        }
        if let Some(brush) = &s.imported
            && point.pressure > 0.
        {
            s.to_next = imported_spacing(brush, s, point)
        }
    }
    pub(super) fn replay_finish(&mut self, s: &mut Stroke, corrected: Vec<Sample>) {
        // Discard the provisional stroke before repainting with the known
        // total arc length. No history entry, no second application of smoothing.
        let Some(&first) = corrected.first() else {
            return;
        };
        self.dirty.append(&mut s.keys);
        self.state = s.initial.clone();
        self.active_tiles = self.state.total_tiles();
        s.last = first;
        s.path.clear();
        s.path.push(first);
        if !s.dual.frozen {
            s.dual = Default::default();
        }
        s.ribbon = Default::default();
        s.wet.clear();
        s.paper.clear();
        s.lookup.clear();
        s.coverage = Matte::default();
        s.edge_coverage = Matte::default();
        s.touched = 0;
        s.to_next = 0.;
        s.serial = 0;
        s.dab_serial = 0;
        s.heading = 0.;
        s.distance = 0.;
        s.total_distance = corrected
            .windows(2)
            .map(|v| (v[1].x - v[0].x).hypot(v[1].y - v[0].y))
            .sum();
        s.taper_scales = s
            .imported
            .as_ref()
            .map_or([1.; 2], |b| b.csp_taper_scales(&corrected));
        self.first_stamp(s, first);
        for &p in &corrected[1..] {
            if self.limit_hit {
                break;
            }
            self.segment(s, p)
        }
    }
}
