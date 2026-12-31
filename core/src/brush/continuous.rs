//! The CSP switches specify which tips should repeat, but carry no measured
//! wall-clock rate. This local approximation is independent of tablet Hz.
use super::*;

const PERIOD_MS: u32 = 40;
// Avoid work proportional to a paused or stalled UI's entire elapsed time.
const MAX_CATCH_UP: u32 = 5;

impl Stroke {
    pub(super) fn continuous_plot(&self) -> bool {
        self.imported.as_deref().is_some_and(|brush| {
            let (main, aux) = brush.continuous_plot();
            main || (aux && self.dual.enabled && !self.dual.frozen)
        })
    }
}

impl Engine {
    /// The last filtered point and the actual, already snapped contact.
    /// Hosts may show their gap as a faint temporary lead on the display.
    /// Reading this must never advance the stroke's clocks or stamp counters.
    pub fn stabilizer_tail(&self) -> Option<([Sample; 2], Brush)> {
        let s = self.pending.as_ref()?;
        let d = s.dynamics;
        if d.stabilizer < 0.5 || self.limit_hit || self.target != Target::Pixels
            || s.fence.is_some() || self.state.current().alpha_lock
            || s.brush.tip == Tip::Eraser || matches!(d.nib, Nib::Blur | Nib::Smudge | Nib::Glaze)
            || s.raw.pressure <= 0. || s.last.pressure <= 0.
            || s.raw.x == s.last.x && s.raw.y == s.last.y
        {
            return None;
        }
        let p = s.raw;
        let q = p.pressure.powf(d.gamma);
        let material = s.imported.as_deref();
        let geo = dab_geometry_motion(
            s.brush, d, q, [p.tilt_x,p.tilt_y], material, s.serial.max(1),
            s.heading, p.motion_input(s.speed),
        );
        let opacity = material.map_or(q, |b| b.opacity_at(q));
        let brush = Brush {
            diameter: 2. * geo.radius * geo.width_scale.min(geo.aspect),
            opacity: (s.brush.opacity as f32 * d.flow * (1. - d.opacity_pressure * (1. - opacity))
                * self.state.current().opacity as f32 / 255.).round() as u8,
            ..s.brush
        };
        Some(([s.last, p], brush))
    }

    fn held_stroke(&self) -> Option<&Stroke> {
        let current = self.quick.as_deref().unwrap_or(self);
        current
            .pending
            .as_ref()
            .filter(|s| !current.limit_hit && s.raw.pressure > 0. && s.continuous_plot())
    }

    /// Arm a UI timer only for the duration of this live contact.
    pub fn hold_interval_ms(&self) -> Option<u32> {
        self.held_stroke().map(|_| PERIOD_MS)
    }

    /// Same relative time base as Sample.ms. A delayed message must not
    /// create work at the next pen position, nor after the pressure ends.
    pub fn hold_brush(&mut self, now: u32) -> bool {
        let Some(s) = self.held_stroke() else {
            return false;
        };
        let elapsed = now.wrapping_sub(s.hold_ms);
        if !(PERIOD_MS..=i32::MAX as u32).contains(&elapsed) {
            return false;
        }
        // Already calibrated, projected and snapped. Do not feed a synthetic
        // tablet packet back through Studio or the physical pressure meter.
        self.push(Sample { ms: now, ..s.raw });
        true
    }

    pub(super) fn hold_segment(&mut self, s: &mut Stroke, point: Sample) {
        let elapsed = point.ms.wrapping_sub(s.hold_ms);
        if elapsed > i32::MAX as u32 {
            return;
        }
        let ticks = elapsed / PERIOD_MS;
        if ticks == 0 {
            // Keep the latest force and tilt for the next time slice. Merely
            // receiving more pressure reports must not cause extra stamps.
            s.last = point;
            return;
        }
        let (main, aux) = s.imported.as_deref().unwrap().continuous_plot();
        let n = ticks.min(MAX_CATCH_UP);
        let last = point.ms.wrapping_sub(elapsed % PERIOD_MS);
        s.hold_ms = last;
        s.speed = Some(0.);
        let previous = s.last;
        let span = point.ms.wrapping_sub(previous.ms);
        let was_build_up = s.dynamics.build_up;
        s.dynamics.build_up = true;
        for back in (0..n).rev() {
            if self.limit_hit {
                break;
            }
            // Resample force and angle at the same instants, including when
            // a low-rate tablet delivers a pressure ramp in one batch.
            let ms = last.wrapping_sub(back * PERIOD_MS);
            let at = ms.wrapping_sub(previous.ms);
            let mut dab = if (1..=PERIOD_MS * MAX_CATCH_UP).contains(&span) && at < span {
                previous.interp(point, at as f32 / span as f32)
            } else {
                point
            };
            dab.ms = ms;
            if aux && s.dual.enabled && !s.dual.frozen {
                self.secondary_stamp(s, dab);
            }
            if main {
                self.stamp(s, dab);
            }
            // The finish pass and replay use the same timing and serials.
            Self::remember_sample(s, dab);
        }
        s.dynamics.build_up = was_build_up;
        s.last = point;
    }
}
