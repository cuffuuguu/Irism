//! The owner canvas is rendered from a bounded, independent viewport. Sampling
//! the immutable document and folding the stack below the adjustment happen
//! once on the worker. Slider events carry only the latest parameters.
use super::*;
use std::sync::atomic::{AtomicBool, Ordering};

pub struct ToneViewSource {
    doc: Snapshot,
    selection: Option<Selection>,
    op: ToneAdjustment,
    edit: bool,
    mode: Preview,
    helpers: bool,
    checkers: bool,
}

pub struct ToneView {
    scratch: Studio,
    glaze: Option<crate::glaze::Tone>,
    base: ToneAdjustment,
    cached: usize,
}

impl ToneViewSource {
    pub fn capture(studio: &Studio, op: ToneAdjustment, edit: bool) -> Option<Self> {
        let doc = studio.e.snapshot()?;
        if studio.e.quick_mask()
            || studio.preview == Preview::Mask
            || studio.mask_area_visible()
            || !op.valid()
        {
            return None;
        }
        Some(Self {
            doc,
            selection: if edit {
                None
            } else {
                studio.e.selection().cloned()
            },
            op,
            edit,
            mode: studio.preview,
            helpers: studio.helpers,
            checkers: studio.checkers,
        })
    }

    /// Bounds in document coordinates. Never upscale beyond document detail or
    /// allocate a full-size frame for a zoomed-out large page.
    pub fn prepare(
        mut self,
        bounds: [usize; 4],
        requested: [usize; 2],
        stop: &AtomicBool,
    ) -> Option<ToneView> {
        let [left, top, right, bottom] = bounds;
        let page = &mut self.doc.page;
        if right > page.w
            || bottom > page.h
            || left >= right
            || top >= bottom
            || requested.contains(&0)
        {
            return None;
        }
        let (rw, rh) = (right - left, bottom - top);
        let (w, h) = (rw.min(requested[0]), rh.min(requested[1]));
        let layers = page
            .layers
            .iter()
            .filter(|l| !l.tiles.is_empty() || l.info.mask)
            .count()
            .max(1);
        let budget = (12_000_000 / layers).clamp(65_536, 1_048_576);
        let scale = (budget as f64 / (w * h) as f64).sqrt().min(1.);
        let (w, h) = (
            ((w as f64 * scale) as usize).clamp(1, 4096),
            ((h as f64 * scale) as usize).clamp(1, 4096),
        );
        if self.edit {
            if page.current().adjustment != Some(self.op) {
                return None;
            }
        } else if !insert_tone(page, self.op, "") {
            return None;
        }
        let src_cols = page.cols();
        let coords = (0..w * h)
            .map(|i| {
                (
                    left + ((2 * (i % w) + 1) * rw) / (2 * w),
                    top + ((2 * (i / w) + 1) * rh) / (2 * h),
                )
            })
            .collect::<Vec<_>>();
        if !TonePreview::sample_coordinates(
            page,
            self.selection.as_ref(),
            [w, h],
            src_cols,
            &coords,
            None,
            Some(stop),
        ) {
            return None;
        }
        let active = page.active;
        let mut cached = 0;
        // The adjustment receives a single transparent composite in this
        // common case. An isolated folder or clip chain must retain its base.
        if active > 0 && page.current().parent.is_none() && !page.current().clip {
            let base_id = page.layers[0].id;
            let mut input = page.clone();
            input.layers.truncate(active);
            input.active = 0;
            let pixels = input.render_all(
                None,
                View {
                    top: usize::MAX,
                    helpers: self.helpers
                        && !matches!(self.mode, Preview::Proof | Preview::Contrast),
                },
            );
            if stop.load(Ordering::Relaxed) {
                return None;
            }
            let mut base = Layer::new(base_id, "");
            base.tiles = Ink::from_bytes(w, h, &pixels, 0);
            page.layers.splice(0..active, [base]);
            page.active = 1;
            cached = active;
        }
        let glaze = (page.current().parent.is_some()
            && page.layers.iter().any(|l| l.extra.has_pigment))
        .then(|| crate::glaze::Tone::new(&self.doc));
        let mut scratch = Studio::new(Engine::from_snapshot(self.doc));
        scratch.preview = self.mode;
        scratch.helpers = self.helpers;
        scratch.checkers = self.checkers;
        Some(ToneView {
            scratch,
            glaze,
            base: self.op,
            cached,
        })
    }
}

impl ToneView {
    pub fn dimensions(&self) -> [usize; 2] {
        [self.scratch.doc().width(), self.scratch.doc().height()]
    }
    pub fn cached_layers(&self) -> usize {
        self.cached
    }
    pub fn render(
        &mut self,
        op: ToneAdjustment,
        opacity: u8,
        rgb: Option<&RgbCurves>,
        nodes: Option<&[[u16; 2]]>,
        dst: &mut Vec<u8>,
    ) -> bool {
        if !op.valid() || std::mem::discriminant(&self.base) != std::mem::discriminant(&op) {
            return false;
        }
        let page = &mut self.scratch.e.state.page;
        let index = page.active;
        if op == ToneAdjustment::RgbCurves {
            let Some(curves) = rgb.filter(|c| c.valid()) else {
                return false;
            };
            Arc::make_mut(&mut page.layers[index].extra).rgb_curves =
                Some(Arc::new(curves.clone()));
        } else if matches!(op, ToneAdjustment::ClipCurves(..)) {
            let Some(points) = nodes else {
                return false;
            };
            let Some((effective, extra)) = ToneAdjustment::split_clip_nodes(points) else {
                return false;
            };
            if effective != op {
                return false;
            }
            Arc::make_mut(&mut page.layers[index].extra).clip_curve_points = extra;
        }
        page.layers[index].adjustment = Some(op);
        page.layers[index].opacity = opacity;
        page.layers[index].hidden = false;
        if let Some(tone) = &self.glaze {
            crate::glaze::refresh_page(page, None, tone, &mut BTreeSet::new());
        }
        dst.resize(page.w * page.h * 4, 0);
        self.scratch.e.invalidate();
        self.scratch.render(dst, true).is_ok()
    }
}
