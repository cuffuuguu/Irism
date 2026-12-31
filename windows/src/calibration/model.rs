//! Device-local pressure response and per-display pen alignment.
//! The caller looks up the monitor in *desktop physical pixels* before
//! converting to logical coordinates. Do not multiply the offsets by DPI.
use super::{POINT, Source};
use serde::{Deserialize, Deserializer, Serialize};

const HISTORY: usize = 7;
const LINEAR: [f32; 3] = [0.10, 0.50, 0.95];
pub(super) const MAX_POINTS: usize = 16;
const GAP: f32 = 0.01;

// Endpoints (0,0) and (1,1) are implicit. Validate once on load/edit, never
// allocate or sort data while dispatching pen packets on the canvas.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Points {
    points: [[f32; 2]; MAX_POINTS],
    count: usize,
}

impl Serialize for Points {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.slice().serialize(s)
    }
}

impl Points {
    fn read(value: &serde_json::Value) -> Option<Self> {
        let values = value.as_array()?;
        if values.len() > MAX_POINTS {
            return None;
        }
        let mut out = Self::default();
        let (mut x0, mut y0) = (0., 0.);
        for value in values {
            let [x, y] = <[f32; 2]>::deserialize(value).ok()?;
            if !(x - x0 >= GAP - f32::EPSILON && x <= 1. - GAP && (y0..=1.).contains(&y)) {
                return None;
            }
            out.points[out.count] = [x, y];
            out.count += 1;
            (x0, y0) = (x, y);
        }
        Some(out)
    }

    fn slice(&self) -> &[[f32; 2]] {
        &self.points[..self.count]
    }

    fn bounds(&self, i: usize, end: usize) -> ([f32; 2], [f32; 2]) {
        let lo = if i == 0 { [0., 0.] } else { self.points[i - 1] };
        (lo, self.slice().get(end).copied().unwrap_or([1., 1.]))
    }

    fn response(&self, x: f32) -> f32 {
        let i = self.slice().partition_point(|point| point[0] < x);
        let ([x0, y0], [x1, y1]) = self.bounds(i, i);
        y0 + (y1 - y0) * ((x - x0) / (x1 - x0))
    }

    // Older releases ignore control_points. Give them the closest usable
    // input thresholds at their three fixed response levels.
    fn legacy(&self) -> Option<[f32; 3]> {
        if self.count == 0 {
            return None;
        }
        let [a, b, c] = LINEAR.map(|y| {
            let i = self.slice().partition_point(|point| point[1] < y);
            let ([x0, y0], [x1, y1]) = self.bounds(i, i);
            x0 + (x1 - x0) * ((y - y0) / (y1 - y0))
        });
        let b = b.clamp(0.045, 0.96);
        Some([a.clamp(0.02, b - 0.025), b, c.clamp(b + 0.025, 0.985)])
    }
}

#[derive(Clone, Copy, Default, Serialize, Debug, PartialEq)]
pub(crate) struct Profile {
    pub(super) curve: Option<[f32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    control_points: Option<Points>,
    // Preserve the original single correction for older versions.
    pub(super) correction: Option<Offset>,
    #[serde(skip_serializing_if = "empty_history")]
    history: [Option<Offset>; HISTORY],
}

fn empty_history(history: &[Option<Offset>; HISTORY]) -> bool {
    history.iter().all(Option::is_none)
}

#[derive(Clone, Copy, Default, Serialize, Deserialize, Debug, PartialEq)]
pub(super) struct Offset {
    screen: [i32; 4],
    wintab: bool,
    pub(super) x: i32,
    pub(super) y: i32,
}

impl Offset {
    fn valid(&self) -> bool {
        let [l, t, r, b] = self.screen;
        l < r && t < b && self.x.unsigned_abs() <= 64 && self.y.unsigned_abs() <= 64
    }

    fn matches(&self, screen: [i32; 4], wintab: bool) -> bool {
        self.screen == screen && self.wintab == wintab
    }
}

// Match the editor's drag limits, allowing for single-precision subtraction.
// Tiny or coincident intervals can otherwise turn a tap into full pressure.
fn valid_curve(&[lo, mid, hi]: &[f32; 3]) -> bool {
    lo >= 0.02
        && hi <= 0.985
        && mid - lo >= 0.025 - f32::EPSILON
        && hi - mid >= 0.025 - f32::EPSILON
}

impl<'de> Deserialize<'de> for Profile {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        // Calibration is optional within a workspace. A malformed knot or
        // historical entry must not reset other controls or the entire layout.
        let record = serde_json::Value::deserialize(d)?;
        let mut profile = Self {
            curve: record
                .get("curve")
                .and_then(|v| <[f32; 3]>::deserialize(v).ok())
                .filter(valid_curve),
            ..Self::default()
        };
        if let Some(points) = record.get("control_points").and_then(Points::read) {
            profile.commit(points);
        }
        let history = record.get("history").and_then(|v| v.as_array());
        for item in record
            .get("correction")
            .into_iter()
            .chain(history.into_iter().flatten().take(HISTORY))
        {
            let Ok(offset) = Offset::deserialize(item) else {
                continue;
            };
            if !offset.valid()
                || profile
                    .offsets()
                    .any(|c| c.matches(offset.screen, offset.wintab))
            {
                continue;
            }
            // Keep the newest valid correction for each (monitor, source).
            if profile.correction.is_none() {
                profile.correction = Some(offset);
            } else if let Some(slot) = profile.history.iter_mut().find(|v| v.is_none()) {
                *slot = Some(offset);
            }
        }
        Ok(profile)
    }
}

impl Profile {
    pub(super) fn set_curve(&mut self, curve: Option<[f32; 3]>) {
        self.curve = curve.filter(valid_curve);
        self.control_points = None;
    }

    fn editable(&self) -> Points {
        self.control_points.unwrap_or_else(|| {
            let mut points = Points::default();
            for (x, y) in self.knots().into_iter().zip(LINEAR) {
                points.points[points.count] = [x, y];
                points.count += 1;
            }
            points
        })
    }

    pub(super) fn points(&self) -> impl ExactSizeIterator<Item = [f32; 2]> {
        let points = self.editable();
        points.points.into_iter().take(points.count)
    }

    fn commit(&mut self, points: Points) {
        self.curve = points.legacy();
        self.control_points = Some(points);
    }

    pub(super) fn insert(&mut self, x: f32, y: f32) -> Option<usize> {
        let mut points = self.editable();
        if points.count == MAX_POINTS || !x.is_finite() || !y.is_finite() {
            return None;
        }
        let i = points.slice().partition_point(|p| p[0] < x);
        let ([x0, y0], [x1, y1]) = points.bounds(i, i);
        if x < x0 + GAP || x > x1 - GAP {
            return None;
        }
        points.points.copy_within(i..points.count, i + 1);
        points.points[i] = [x, y.clamp(y0, y1)];
        points.count += 1;
        self.commit(points);
        Some(i)
    }

    pub(super) fn drag(&mut self, i: usize, x: f32, y: f32) {
        let mut points = self.editable();
        if i >= points.count || !x.is_finite() || !y.is_finite() {
            return;
        }
        let ([x0, y0], [x1, y1]) = points.bounds(i, i + 1);
        // Rounding may leave no horizontal room between two neighbours.
        let x = if x0 + GAP <= x1 - GAP {
            x.clamp(x0 + GAP, x1 - GAP)
        } else {
            points.points[i][0]
        };
        points.points[i] = [x, y.clamp(y0, y1)];
        self.commit(points);
    }

    pub(super) fn remove(&mut self, i: usize) {
        let mut points = self.editable();
        if i < points.count {
            points.points.copy_within(i + 1..points.count, i);
            points.count -= 1;
            points.points[points.count] = [0., 0.];
            self.commit(points);
        }
    }

    pub(super) fn knots(&self) -> [f32; 3] {
        self.curve.filter(valid_curve).unwrap_or(LINEAR)
    }

    pub(crate) fn pressure(&self, p: f32) -> f32 {
        if !p.is_finite() {
            return 0.;
        }
        let x = p.clamp(0., 1.);
        if let Some(ref points) = self.control_points {
            return points.response(x);
        }
        let Some([lo, mid, hi]) = self.curve.filter(valid_curve) else {
            return x;
        };
        let mut prev = (0., 0.);
        for (a, b) in [(lo, LINEAR[0]), (mid, LINEAR[1]), (hi, LINEAR[2]), (1., 1.)] {
            if x <= a {
                let t = (x - prev.0) / (a - prev.0);
                return prev.1 + (b - prev.1) * t;
            }
            prev = (a, b);
        }
        x
    }

    pub(super) fn estimate(samples: &[f32]) -> Option<[f32; 3]> {
        let mut s: Vec<_> = samples
            .iter()
            .copied()
            .filter(|p| p.is_finite() && *p > 0. && *p <= 1.)
            .collect();
        if s.len() < 24 {
            return None;
        }
        s.sort_by(f32::total_cmp);
        let q = |pct: usize| s[(s.len() - 1) * pct / 100];
        let (low, high) = (q(5), q(95));
        if high - low < 0.16 || q(75) - q(25) < 0.035 {
            return None;
        }
        let lo = low.clamp(0.02, 0.36);
        let hi = high.clamp(0.52, 0.985);
        Some([lo, q(50).clamp(lo + 0.07, hi - 0.07), hi])
    }

    fn offsets(&self) -> impl Iterator<Item = &Offset> {
        self.correction.iter().chain(self.history.iter().flatten())
    }

    /// Four *uncorrected* taps. Re-aligning the same pen/display replaces
    /// its previous translation. Failed attempts cannot evict a valid one.
    pub(super) fn align(
        &mut self,
        screen: [i32; 4],
        source: Source,
        samples: &[(i32, i32)],
    ) -> Option<(i32, i32)> {
        let (x, y) = fit(samples)?;
        let wintab = source == Source::WinTab;
        let next = Offset {
            screen,
            wintab,
            x,
            y,
        };
        if !next.valid() || !matches!(source, Source::Ink | Source::WinTab) {
            return None;
        }
        let mut history = [None; HISTORY];
        let older = self.offsets().filter(|c| !c.matches(screen, wintab));
        for (slot, &prior) in history.iter_mut().zip(older) {
            *slot = Some(prior);
        }
        self.history = history;
        self.correction = Some(next);
        Some((x, y))
    }

    pub(super) fn corrected(&self, p: POINT, source: Source, monitor: [i32; 4]) -> POINT {
        if matches!(source, Source::Ink | Source::WinTab)
            && let Some(c) = self
                .offsets()
                .find(|c| c.matches(monitor, source == Source::WinTab) && c.valid())
        {
            POINT {
                x: p.x.saturating_add(c.x),
                y: p.y.saturating_add(c.y),
            }
        } else {
            p
        }
    }
}

fn fit(samples: &[(i32, i32)]) -> Option<(i32, i32)> {
    let samples: &[(i32, i32); 4] = samples.try_into().ok()?;
    if samples
        .iter()
        .any(|(x, y)| x.unsigned_abs() > 64 || y.unsigned_abs() > 64)
    {
        return None;
    }
    let axis = |mut v: [i32; 4]| {
        // Retain the legacy rejection test. Use the middle pair so one
        // slightly off-centre tap cannot shift all future strokes.
        let mean = v.iter().sum::<i32>() / 4;
        v.sort_unstable();
        let median = ((v[1] + v[2]) as f32 * 0.5).round() as i32;
        v.iter()
            .all(|&p| (mean - p).abs() <= 10 && (median - p).abs() <= 10)
            .then_some(median)
    };
    Some((axis(samples.map(|v| v.0))?, axis(samples.map(|v| v.1))?))
}
