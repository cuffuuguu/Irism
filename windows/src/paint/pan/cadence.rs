//! Relative wheel packets can arrive as hundreds of line pulses followed by
//! a long gap. Spread each batch over three display intervals, without
//! extrapolating past the distance actually reported by the device.
use std::collections::VecDeque;
use std::time::{Duration, Instant};

const SPAN: Duration = Duration::from_millis(48);
const GROUP: Duration = Duration::from_millis(4);
const FRAME: Duration = Duration::from_millis(12);

struct Batch {
    at: Instant,
    delta: [i64; 2],
}

#[derive(Default)]
pub(super) struct Cadence {
    batches: VecDeque<Batch>,
    target: (i32, i32),
    shown: (i32, i32),
    last_frame: Option<Instant>,
}

impl Cadence {
    pub(super) fn active(&self) -> bool {
        !self.batches.is_empty()
    }

    pub(super) fn clear(&mut self) {
        self.batches.clear();
        self.last_frame = None;
    }

    pub(super) fn feed(&mut self, now: Instant, from: (i32, i32), to: (i32, i32)) {
        if self.shown != from || !self.active() {
            self.clear();
            self.target = from;
            self.shown = from;
            self.last_frame = Some(now);
        }
        let before = self.target;
        self.target.0 = self.target.0.saturating_add(to.0.saturating_sub(from.0));
        self.target.1 = self.target.1.saturating_add(to.1.saturating_sub(from.1));
        let dx = i64::from(self.target.0) - i64::from(before.0);
        let dy = i64::from(self.target.1) - i64::from(before.1);
        if let Some(b) = self.batches.back_mut()
            && now.saturating_duration_since(b.at) < GROUP
        {
            b.delta[0] += dx;
            b.delta[1] += dy;
        } else {
            self.batches.push_back(Batch { at: now, delta: [dx, dy] });
        }
    }

    pub(super) fn advance(&mut self, now: Instant, pan: &mut (i32, i32)) -> bool {
        if !self.active() { return false; }
        if *pan != self.shown {
            self.clear();
            return false;
        }
        if self.last_frame.is_some_and(|at| now.saturating_duration_since(at) < FRAME)
            && self.batches.back().is_some_and(|b| now.saturating_duration_since(b.at) < SPAN)
        {
            return false;
        }
        self.last_frame = Some(now);
        while self.batches.front().is_some_and(|b| now.saturating_duration_since(b.at) >= SPAN) {
            self.batches.pop_front();
        }
        // Evaluate against the original timestamps. Rounding each incremental
        // frame instead would permanently lose slow strokes and small circles.
        let mut remaining = [0.; 2];
        for b in &self.batches {
            let fraction = 1. - now.saturating_duration_since(b.at).as_secs_f64() / SPAN.as_secs_f64();
            remaining[0] += b.delta[0] as f64 * fraction;
            remaining[1] += b.delta[1] as f64 * fraction;
        }
        self.shown = (
            (self.target.0 as f64 - remaining[0]).round() as i32,
            (self.target.1 as f64 - remaining[1]).round() as i32,
        );
        let changed = self.shown != *pan;
        *pan = self.shown;
        changed
    }
}
