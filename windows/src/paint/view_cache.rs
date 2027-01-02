//! A short navigation gesture changes neither the layer list nor the
//! brush controls. Reuse their backing bitmap while updating the canvas,
//! navigator, scroll rails and document scale. Repaint everything at rest.
use super::*;

#[derive(Default)]
pub(crate) struct Navigation {
    last: Option<FrameKey>,
    pub(super) lasso: Option<pointer_preview::Frame>,
    settle: Option<Instant>,
}

#[derive(PartialEq)]
struct FrameKey {
    layout: [i32; 9],
    doc: (u128, usize, u64),
    transform: [u32; 4],
    display: (bool, bool, bool, bool, bool, bool),
}
impl App {
    // Use the identical area filter for the stationary frame, both pan
    // paths, and dirty ink. Keep the fallback for pixel inspection and
    // special previews. All bounds here are physical device pixels.
    pub(super) unsafe fn display_bitmap(
        &self,
        dc: HDC,
        area: RECT,
        pixels: &[u8],
        [sw, sh]: [usize; 2],
        smooth: bool,
        divisor: f32,
    ) {
        if smooth && divisor >= 2.0 {
            let mut clip = RECT::default();
            if GetClipBox(dc, &mut clip) > 0 {
                let left = area.left.max(clip.left);
                let top = area.top.max(clip.top);
                let right = area.right.min(clip.right);
                let bottom = area.bottom.min(clip.bottom);
                if right <= left || bottom <= top {
                    return;
                }
                let bounds = [
                    (left - area.left) as usize,
                    (top - area.top) as usize,
                    (right - area.left) as usize,
                    (bottom - area.top) as usize,
                ];
                let size = [
                    (area.right - area.left) as usize,
                    (area.bottom - area.top) as usize,
                ];
                let budget = (irism_core::memory::budget_bytes() / 48).min(32 * 1024 * 1024);
                if let Some(frame) =
                    DisplayPyramid::scale_area(pixels, [sw, sh], size, bounds, budget)
                {
                    let (w, h) = (right - left, bottom - top);
                    dib(
                        dc,
                        rect(left, top, w, h),
                        w,
                        h,
                        frame.as_ptr().cast(),
                        false,
                    );
                    return;
                }
            }
        }
        dib(
            dc,
            area,
            sw as i32,
            sh as i32,
            pixels.as_ptr().cast(),
            smooth,
        );
    }
    fn frame_key(&self) -> FrameKey {
        let view = self.pan_rect();
        FrameKey {
            layout: [
                self.w,
                self.h,
                self.dpi,
                view.left,
                view.top,
                view.right,
                view.bottom,
                self.work.doc().active() as i32,
                self.work.prefs.lang as i32,
            ],
            doc: (
                self.work.doc().id(),
                self.work.doc().page_index(),
                self.work.doc().version(),
            ),
            transform: [
                self.pan.0 as u32,
                self.pan.1 as u32,
                self.zoom.to_bits(),
                self.work.angle.to_bits(),
            ],
            display: (self.painter(), self.focus, self.history, self.work.mirror_x, self.work.view.mirror_y, self.selection_border()),
        }
    }
    pub(super) fn same_lasso_view(&self) -> bool {
        self.navigation.lasso.is_some() && self.navigation.last.as_ref() == Some(&self.frame_key())
    }
    pub(super) fn moving_camera(&mut self, resize: bool) -> bool {
        let key = self.frame_key();
        let refresh = !resize
            && self.painter()
            && !self.focus
            && !self.home.active
            && self.tip.frame.is_some()
            && self.liquify.is_none()
            && self.transform_ui.is_none()
            && !self.shapes.reviewing()
            && !self.work.e.is_drawing()
            && matches!(
                self.drag,
                Drag::Pan(..) | Drag::Zoom(..) | Drag::Rotate(..) | Drag::Idle
            )
            && self.navigation.last.as_ref().is_some_and(|old| {
                old.layout == key.layout
                    && old.doc == key.doc
                    && old.display == key.display
                    && old.transform != key.transform
            });
        self.navigation.last = Some(key);
        self.navigation.settle = refresh.then(Instant::now);
        refresh
    }
    pub(crate) unsafe fn settle_camera(&mut self, h: HWND) {
        if self
            .navigation
            .settle
            .is_some_and(|t| t.elapsed() >= std::time::Duration::from_millis(100))
            && self.drag == Drag::Idle
        {
            self.navigation.settle = None;
            InvalidateRect(h, null_mut(), 0);
        }
    }
    pub(super) fn prepare_reduction(
        &mut self,
        dirty: Option<[usize; 4]>,
        updates: usize,
        diameter: f32,
    ) {
        let d = self.work.doc();
        let size = [d.width(), d.height()];
        if size[0] * size[1] < 1024 * 1024
            || self.resources.as_ref().is_some_and(|r| r.low_memory())
            || self.liquify.is_some()
            || self.shapes.reviewing()
            || self.transform_ui.is_some()
            || !std::ptr::eq(self.reference_screen(), self.screen.as_slice())
        {
            self.reduction.clear();
            return;
        }
        if diameter < 2.0 && self.reduction.bytes() == 0 {
            return;
        }
        let key = (d.id(), d.page_index());
        let change = if updates == 0 {
            None
        } else if self.drag == Drag::Draw
            && self.work.preview == Preview::Normal
            && !self.work.e.quick_mask()
            && !self.work.gamut_warning_visible()
            && updates < d.width().div_ceil(SIDE) * d.height().div_ceil(SIDE)
        {
            // Adjustment, stroke border, and edge neighbours may be dirty beyond the raw dab.
            dirty
                .map(|[l, t, r, b]| {
                    [
                        l.saturating_sub(SIDE),
                        t.saturating_sub(SIDE),
                        r + SIDE,
                        b + SIDE,
                    ]
                })
                .or(Some([0, 0, size[0], size[1]]))
        } else {
            Some([0, 0, size[0], size[1]])
        };
        if diameter < 2.0 && updates != 0 && self.drag != Drag::Draw {
            self.reduction.clear();
            return;
        }
        let max = (irism_core::memory::budget_bytes() / 12).min(144 * 1024 * 1024);
        self.reduction.update(key, size, &self.screen, change, max);
    }
    pub(super) fn display_level(&self, diameter: f32) -> (&[u8], [usize; 2], f32) {
        if let Some(frame) = self.inline_bitmap() {
            return frame;
        }
        let d = self.work.doc();
        let size = [d.width(), d.height()];
        let pixels = self.reference_screen();
        if self.transform_ui.is_none()
            && std::ptr::eq(pixels, self.screen.as_slice())
            && let Some(reduced) = self.reduction.best(size, diameter)
        {
            return reduced;
        }
        (pixels, size, 1.)
    }
}
