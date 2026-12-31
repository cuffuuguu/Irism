//! Some tablet drivers park the cursor while the pen moves. Match a
//! short hover path, then follow only the wheel burst at the same anchor.
use super::*;
use std::collections::VecDeque;

#[derive(Default)]
pub(super) struct Hover {
    path: VecDeque<(Instant, Source, f32, f32)>,
    anchor: Option<(Instant, Source, i32, i32)>,
}

impl Hover {
    pub(super) fn observe(&mut self, source: Source, x: f32, y: f32, eraser: bool) {
        if eraser || !x.is_finite() || !y.is_finite() {
            self.path.clear();
            self.anchor = None;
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
        self.path.retain(|p| p.1 != source);
        if self.anchor.is_some_and(|a| a.1 == source) {
            self.anchor = None;
        }
    }
    pub(super) fn origin(&mut self, x: i32, y: i32, ctrl: bool) -> Option<Source> {
        self.resolve(x, y, ctrl, pen::mouse_origin(), Instant::now())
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
            && now.duration_since(t).as_millis() <= 320
            && ax.abs_diff(x) <= 8
            && ay.abs_diff(y) <= 8
        {
            self.anchor = Some((now, source, ax, ay));
            return Some(source);
        }
        self.anchor = None;
        let history = self.path.iter().rev().find(|&&(t, _, px, py)| {
            let age = now.duration_since(t).as_millis();
            let dist = (px - x as f32).hypot(py - y as f32);
            (age <= 850 && dist <= 10.) || (ctrl && age <= 150 && dist <= 128.)
        });
        let source = history.map(|p| p.1).or(tag)?;
        self.anchor = Some((now, source, x, y));
        Some(source)
    }
}
