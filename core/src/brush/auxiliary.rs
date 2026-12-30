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
    arms: Vec<(Matte, Matte)>,
    tiles: usize,
}

impl DualStroke {
    // Subtraction is not monotonic: a later auxiliary impression can
    // remove ink inside an earlier primary one. Reuse the completed
    // secondary plates per arm while replaying the primary path.
    pub(super) fn freeze_secondary(&mut self) {
        for (primary, _) in &mut self.arms {
            primary.clear();
        }
        self.tiles = 0;
        self.frozen = true;
        self.next = f32::INFINITY;
    }

    pub(super) fn tile(&mut self, arm: usize, key: u32) -> Option<(&mut [u8], &mut [u8])> {
        if self.arms.len() <= arm {
            self.arms.resize_with(arm + 1, Default::default);
        }
        let (a, b) = &mut self.arms[arm];
        if !a.contains_key(&key) {
            if self.tiles >= MAX_TILES {
                return None;
            }
            self.tiles += 1;
        }
        Some((a.edit(key, 0), b.edit(key, 0)))
    }
}
impl Engine {
    pub(super) fn secondary_stamp(&mut self, s: &mut Stroke, p: Sample) {
        if self.limit_hit || p.pressure <= 0. {
            return;
        }
        let q = p.pressure.powf(s.dynamics.gamma);
        let Some(brush) = s.imported.as_deref() else {
            return;
        };
        s.dual.number = s.dual.number.wrapping_add(1);
        let taper = brush.csp_envelope(s.distance, s.total_distance)[0];
        if taper <= 0. {
            return;
        }
        let Some(stamp) = brush.dual_mask(s.brush.diameter * taper, q, s.dual.number, s.heading)
        else {
            return;
        };
        let rad = stamp.radius();
        if !rad.is_finite() || rad <= 0. {
            return;
        }
        let g = DabGeometry {
            radius: rad,
            aspect: 1.,
            angle: 0.,
        };
        s.dual.secondary = true;
        self.deposit(s, p, q, &g);
        s.dual.secondary = false;
    }

    pub(super) fn first_stamp(&mut self, s: &mut Stroke, point: Sample) {
        if let Some(b) = &s.imported {
            s.dual.enabled = b.dual_step(s.brush.diameter, 1.).is_some();
        }
        if s.dual.enabled && !s.dual.frozen {
            self.secondary_stamp(s, point);
            if point.pressure > 0. {
                s.dual.next = s
                    .imported
                    .as_ref()
                    .unwrap()
                    .dual_step(s.brush.diameter, point.pressure.powf(s.dynamics.gamma))
                    .unwrap_or(0.42);
            }
        }
        if !s.imported.as_ref().is_some_and(|b| b.is_ribbon()) {
            self.stamp(s, point);
        }
        if let Some(brush) = &s.imported
            && point.pressure > 0.
        {
            s.to_next = imported_spacing(brush, s.brush, s.dynamics, point.pressure)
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
        self.first_stamp(s, first);
        for &p in &corrected[1..] {
            if self.limit_hit {
                break;
            }
            self.segment(s, p)
        }
    }
}
