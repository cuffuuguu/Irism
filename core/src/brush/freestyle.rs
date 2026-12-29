//! Optional hold-to-shape and post-stroke refinement. The live stroke
//! continues to receive every tablet packet. A replay starts from its
//! copy-on-write pre-stroke snapshot and never erases the original raster.
use super::*;
mod geometry;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FitKind {
    Line,
    Ellipse,
    Circle,
    Triangle,
    Equilateral,
    Quad,
    Rectangle,
    Square,
}
impl FitKind {
    pub fn title(self, l: Lang) -> &'static str {
        match self {
            Self::Line => l.text("直線", "直線", "Line"),
            Self::Ellipse => l.text("橢圓", "楕円", "Ellipse"),
            Self::Circle => l.text("正圓", "正円", "Circle"),
            Self::Triangle => l.text("三角形", "三角形", "Triangle"),
            Self::Equilateral => l.text("正三角形", "正三角形", "Equilateral triangle"),
            Self::Quad => l.text("四邊形", "四角形", "Quadrilateral"),
            Self::Rectangle => l.text("矩形", "長方形", "Rectangle"),
            Self::Square => l.text("正方形", "正方形", "Square"),
        }
    }
}
type Location = (u128, u64, usize, u32);
fn location(e: &Engine) -> Location {
    let d = e.doc();
    (d.id(), d.version(), d.page_index(), d.current().id)
}
fn eligible(e: &Engine) -> bool {
    let d = e.doc();
    !e.quick_mask()
        && !e.limit_hit
        && e.target() == Target::Pixels
        && d.current().kind == Kind::Paint
        && d.editable(d.active())
}
fn drawable(brush: Brush, d: Dynamics) -> bool {
    brush.tip != Tip::Eraser
        && brush.diameter <= 384.
        && !matches!(
            d.nib,
            Nib::Smudge | Nib::Blur | Nib::Water | Nib::Glaze | Nib::Spray
        )
}

/// Only the immediately preceding hand-drawn stroke is eligible. Imported
/// tips are retained here for exact replay, not looked up again by name.
pub(crate) struct RecentInk {
    marker: Arc<Trace>,
    ruler: Symmetry,
    location: Location,
    trace: Arc<Trace>,
    tip: Option<Arc<ImportedBrush>>,
}
impl RecentInk {
    pub(crate) fn capture(e: &Engine, tip: Option<&Arc<ImportedBrush>>) -> Option<Self> {
        if e.quick_mask() || e.target() != Target::Pixels || e.doc().current().kind != Kind::Paint {
            return None;
        }
        let trace = e.doc().traces(e.doc().active())?.last()?;
        drawable(trace.brush, trace.dynamics).then(|| Self {
            marker: trace.clone(),
            ruler: Symmetry::default(),
            location: location(e),
            trace: trace.clone(),
            tip: tip.cloned(),
        })
    }
}

struct Input {
    ruler: Symmetry,
    location: Location,
    live_samples: Option<usize>,
    initial: Snapshot,
    selection: Option<Selection>,
    trace: Arc<Trace>,
    tip: Option<Arc<ImportedBrush>>,
}

impl Input {
    fn capture(work: &Studio) -> Option<Self> {
        let e = &work.e;
        if !eligible(e) {
            return None;
        }
        if let Some(s) = &e.pending {
            if !work.gesture().is_some_and(|(t, ..)| t.paints()) || !drawable(s.brush, s.dynamics) {
                return None;
            }
            let mut path = s.path.clone();
            if s.dynamics.stabilizer != 0. && s.raw.pressure > 0. && s.last != s.raw {
                path.push(s.raw);
            }
            Some(Self {
                ruler: s.ruler,
                location: location(e),
                live_samples: Some(s.path.len()),
                initial: s.initial.clone(),
                selection: e.selection.clone(),
                trace: Arc::new(Trace {
                    brush: s.brush,
                    dynamics: s.dynamics,
                    path,
                    imported_brush: None,
                }),
                tip: s.imported.clone(),
            })
        } else {
            let ink = work.last_ink.as_ref()?;
            if work.busy()
                || ink.location != location(e)
                || !Arc::ptr_eq(&ink.marker, e.doc().traces(e.doc().active())?.last()?)
            {
                return None;
            }
            Some(Self {
                ruler: ink.ruler,
                location: ink.location,
                live_samples: None,
                initial: e.before_freehand()?.clone(),
                selection: e.selection.clone(),
                trace: ink.trace.clone(),
                tip: ink.tip.clone(),
            })
        }
    }

    fn matches(&self, work: &Studio) -> bool {
        let e = &work.e;
        if location(e) != self.location || !eligible(e) || self.selection != e.selection {
            return false;
        }
        match self.live_samples {
            Some(n) => e.pending.as_ref().is_some_and(|s| {
                s.ruler == self.ruler
                    && s.brush == self.trace.brush
                    && s.dynamics == self.trace.dynamics
                    && s.path.starts_with(&self.trace.path[..n])
            }),
            None => {
                !work.busy()
                    && work
                        .last_ink
                        .as_ref()
                        .is_some_and(|ink| Arc::ptr_eq(&ink.trace, &self.trace))
            }
        }
    }

    fn replay(&self, fit: &geometry::Fit, regular: bool) -> Option<(FitKind, Snapshot)> {
        let trace = &self.trace;
        let (kind, path) = fit.replay(&trace.path, regular);
        if path.len() > MAX_POINTS || path.iter().any(|s| !s.valid()) {
            return None;
        }
        // Bound synchronous work for unusually large, densely spaced tips.
        let width = trace.brush.diameter;
        let length: f32 = path
            .windows(2)
            .map(|s| (s[1].x - s[0].x).hypot(s[1].y - s[0].y))
            .sum();
        let dabs = path.len() as f32 + length / (width * trace.dynamics.spacing).max(0.42);
        if dabs * width * width * self.ruler.count() as f32 > 64_000_000. {
            return None;
        }
        let mut engine = Engine::from_snapshot(self.initial.clone());
        engine.selection = self.selection.clone();
        if !engine.begin_symmetric(
            trace.brush,
            trace.dynamics,
            path[0],
            self.tip.clone(),
            self.ruler,
        ) {
            return None;
        }
        // These points already include the recorded pen stabilization and the
        // user's pressure curve. Segment bypasses a second smoothing pass.
        let mut stroke = engine.pending.take()?;
        for &p in &path[1..] {
            engine.segment(&mut stroke, p);
            if engine.limit_hit {
                return None;
            }
        }
        stroke.raw = stroke.last;
        engine.pending = Some(stroke);
        engine.end().then_some((kind, engine.state))
    }
}

/// A disposable proposal. The document, active stroke, save version and undo
/// stack are unchanged until apply. Dropping a proposal needs no rollback.
pub struct FittedStroke {
    input: Input,
    fit: geometry::Fit,
    regular: bool,
    kind: FitKind,
    frame: Snapshot,
}
impl Studio {
    pub(crate) fn finish_ink(&mut self) -> bool {
        // Preserve the original arm even when it lies wholly outside the
        // selection. The last stored trace may be any transformed arm.
        let source = self
            .e
            .pending
            .as_ref()
            .filter(|s| !s.copies.is_empty() && drawable(s.brush, s.dynamics))
            .map(|s| {
                let mut path = s.path.clone();
                if s.dynamics.stabilizer != 0. && s.raw.pressure > 0. && s.last != s.raw {
                    path.push(s.raw);
                }
                (
                    s.ruler,
                    Arc::new(Trace {
                        brush: s.brush,
                        dynamics: s.dynamics,
                        path,
                        imported_brush: s.imported.as_ref().map(|v| v.preset.name.clone()),
                    }),
                )
            });
        let changed = self.e.end();
        if changed {
            self.last_ink = RecentInk::capture(&self.e, self.imported.as_ref());
            if let (Some(ink), Some((ruler, source))) = (&mut self.last_ink, source) {
                ink.ruler = ruler;
                ink.trace = source;
            }
        }
        changed
    }
    pub fn fit_stroke(&mut self, regular: bool) -> Option<FittedStroke> {
        let input = Input::capture(self)?;
        let fit = geometry::Fit::recognize(&input.trace.path)?;
        let (kind, frame) = input.replay(&fit, regular)?;
        let result = FittedStroke {
            input,
            fit,
            regular,
            kind,
            frame,
        };
        result.invalidate(self);
        Some(result)
    }
}
impl FittedStroke {
    pub fn kind(&self) -> FitKind {
        self.kind
    }
    pub fn live(&self) -> bool {
        self.input.live_samples.is_some()
    }
    pub fn regular(&self) -> bool {
        self.regular
    }
    pub fn valid(&self, work: &Studio) -> bool {
        self.input.matches(work)
    }
    pub fn invalidate(&self, work: &mut Studio) {
        if self.input.location != location(&work.e) {
            work.e.invalidate();
            return;
        }
        let i = self.frame.active;
        self.frame.layers[i]
            .tiles
            .diff(&work.e.state.layers[i].tiles, &mut work.e.dirty);
    }
    pub fn constrain(&mut self, work: &mut Studio, regular: bool) -> bool {
        if !self.valid(work) {
            return false;
        }
        if regular == self.regular {
            return true;
        }
        let Some((kind, next)) = self.input.replay(&self.fit, regular) else {
            return false;
        };
        self.invalidate(work);
        self.frame = next;
        self.kind = kind;
        self.regular = regular;
        self.invalidate(work);
        true
    }
    pub fn render(
        &mut self,
        work: &mut Studio,
        pixels: &mut [u8],
        bgra: bool,
    ) -> std::io::Result<usize> {
        if !self.valid(work) {
            work.e.invalidate();
            return work.render(pixels, bgra);
        }
        // Rendering is synchronous and cannot re-enter the host. Use the
        // established display pipeline including colour proofing and masks.
        std::mem::swap(&mut work.e.state, &mut self.frame);
        let result = work.render(pixels, bgra);
        std::mem::swap(&mut work.e.state, &mut self.frame);
        result
    }
    pub fn apply(self, work: &mut Studio) -> bool {
        self.invalidate(work);
        if !self.valid(work) {
            return false;
        }
        // Preserve the original hand-drawn pixels as the very next undo
        // destination. This is also the fallback if a replay fails validation.
        if self.live() && !work.finish() {
            return false;
        }
        let i = self.frame.active;
        let mut keys = BTreeSet::new();
        let result = &self.frame.layers[i];
        let original = &work.e.state.layers[i];
        result.tiles.diff(&original.tiles, &mut keys);
        if keys
            .iter()
            .all(|k| result.tiles.get(k) == original.tiles.get(k))
        {
            return false;
        }
        work.e.edit(|d| {
            d.layers[i] = result.clone();
            true
        })
    }
}

#[cfg(test)]
mod symmetry_fit_tests {
    use super::*;

    #[test]
    fn fit_preserves_pen_down_symmetry_even_after_the_ruler_is_disabled() {
        for live in [false, true] {
            let mut s = Studio::new(Engine::new(320, 320, 1).unwrap());
            s.view.symmetry = Symmetry {
                enabled: true,
                mode: SymmetryMode::Radial,
                sectors: 4,
                ..Default::default()
            };
            s.brush.diameter = 5.;
            let point = |i: usize| {
                let t = i as f32 / 80.;
                Sample::new(
                    180. + 110. * t,
                    145. + 17. * t + 1.7 * (std::f32::consts::TAU * 2. * t).sin(),
                    0.4 + 0.5 * t,
                )
            };
            assert!(s.begin(point(0), false, None));
            for i in 1..=80 {
                s.update(point(i));
            }
            if !live {
                assert!(s.finish());
            }
            s.view.symmetry.enabled = false;
            let fit = s.fit_stroke(false).unwrap();
            assert_eq!(fit.live(), live);
            assert!(fit.apply(&mut s));
            assert_eq!(s.doc().traces(0).unwrap().len(), 4);
            for [x, y] in [[290, 162], [158, 290], [30, 158], [162, 30]] {
                assert!(s.doc().pixel(0, x, y)[3] > 0);
            }
            assert!(s.e.undo());
            assert_eq!(s.doc().traces(0).unwrap().len(), 4);
            assert!(s.e.undo());
            assert_eq!(s.doc().tile_count(), 0);
        }
    }
}
