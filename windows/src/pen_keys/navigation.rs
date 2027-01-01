//! Some tablet drivers park the cursor while the pen moves. Match a
//! short hover path, then follow only the wheel burst at the same anchor.
use super::*;
use std::collections::VecDeque;


// Match only a recent hover or a continuing gesture at the parked cursor.
// Explicit leave events clear the association immediately.
pub(super) use routes::HOVER_GRACE;

#[derive(Default)]
pub(super) struct Hover {
    path: VecDeque<(Instant, Source, f32, f32)>,
    anchor: Option<(Instant, Source, i32, i32)>,
    horizontal: Option<(Instant, i32, i32)>,
}

impl Hover {
    pub(super) fn observe(&mut self, source: Source, x: f32, y: f32, eraser: bool) {
        if eraser || !x.is_finite() || !y.is_finite() {
            self.path.clear();
            self.anchor = None;
            self.horizontal = None;
            return;
        }
        let now = Instant::now();
        if let Some(last) = self.path.back_mut()
            && last.1 == source
            && (last.2 - x).hypot(last.3 - y) < 2.
        {
            last.0 = now;
            return;
        }
        if self.path.len() == 96 {
            self.path.pop_front();
        }
        self.path.push_back((now, source, x, y));
    }
    pub(super) fn left(&mut self, source: Source) {
        self.horizontal = None;
        self.path.retain(|p| p.1 != source);
        if self.anchor.is_some_and(|a| a.1 == source) {
            self.anchor = None;
        }
    }
    pub(super) fn origin(&mut self, x: i32, y: i32, ctrl: bool) -> Option<Source> {
        self.resolve(x, y, ctrl, pen::mouse_origin(), Instant::now())
    }
    pub(super) fn horizontal(&mut self, x: i32, y: i32) {
        self.horizontal_at(x, y, Instant::now());
    }
    fn horizontal_at(&mut self, x: i32, y: i32, now: Instant) {
        // Horizontal line pulses can be the only signal while the driver
        // parks the cursor. Keep a matching pan alive when it changes axis.
        self.horizontal = Some((now, x, y));
        self.resolve(x, y, false, None, now);
    }
    // An actual horizontal scroll, not proximity, marks a two-axis gesture.
    // A stationary pen, a held button or a Ctrl modifier cannot by itself
    // turn an otherwise vertical wheel stream into a pan.
    pub(super) fn wheel_origin(&mut self, x: i32, y: i32) -> Option<Source> {
        let now = Instant::now();
        let (time, ax, ay) = self.horizontal?;
        if !routes::companion_active(now.duration_since(time), [ax, ay], [x, y]) {
            self.horizontal = None;
            return None;
        }
        self.resolve(x, y, false, pen::mouse_origin(), now).or(Some(Source::Mouse))
    }
    fn resolve(
        &mut self,
        x: i32,
        y: i32,
        ctrl: bool,
        tag: Option<Source>,
        now: Instant,
    ) -> Option<Source> {
        if tag == Some(Source::None) {
            self.anchor = None;
            return None;
        }
        if let Some((t, source, ax, ay)) = self.anchor
            && now.duration_since(t) < HOVER_GRACE
            && routes::same_anchor([ax, ay], [x, y])
        {
            self.anchor = Some((now, source, ax, ay));
            return Some(source);
        }
        self.anchor = None;
        let history = self.path.iter().rev().find(|&&(t, _, px, py)| {
            routes::hover_matches(now.duration_since(t), [px, py], [x, y], ctrl)
        });
        let source = history.map(|p| p.1).or(tag)?;
        self.anchor = Some((now, source, x, y));
        Some(source)
    }
}
