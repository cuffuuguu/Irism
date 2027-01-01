//! Transient viewport cache for relative panning. The live surface and
//! document stay sharp. A full redraw restores the stationary view.
use super::*;
mod cadence;
use pointer_preview::Frame;
use std::time::Duration;

pub(crate) const TIMER: usize = 0x6b50;
const IDLE: Duration = Duration::from_millis(90);
const BORDER: i32 = 12;

#[derive(Default)]
pub(crate) struct Preview {
    cadence: cadence::Cadence,
    last: Option<Instant>,
    presented: Option<Instant>,
    dirty: bool,
    cache: Option<Frame>,
    previous: Option<(i32, i32)>,
    key: Option<(u128, usize, u64, bool)>,
}

impl App {
    pub(crate) fn pan_rect(&self) -> RECT {
        let physical = |v: i32| (v * self.dpi + 48) / 96;
        RECT {
            left: physical(self.left()),
            top: physical(self.top()),
            right: physical(self.right()),
            bottom: physical(self.bottom()),
        }
    }
    pub(crate) fn stop_scroll(&mut self) {
        self.pan_preview.get_mut().cadence.clear();
    }

    // Only the host window schedules relative motion. The input mapper
    // resolves zoom vs pan and preserves fractional pulses before this step.
    pub(crate) unsafe fn queue_scroll(&mut self, h: HWND, before: (i32, i32), now: Instant) {
        let preview = self.pan_preview.get_mut();
        if preview.last.is_none() && SetTimer(h, TIMER, 10, None) == 0 {
            InvalidateRect(h, null_mut(), 0);
            return;
        }
        preview.last = Some(now);
        preview.cadence.feed(now, before, self.pan);
        self.pan = before;
        // Timer messages are low priority. Advance here too during a flood
        // of posted horizontal scrolls, but never draw each individual pulse.
        self.advance_scroll(h, now);
    }

    unsafe fn advance_scroll(&mut self, h: HWND, now: Instant) {
        let preview = self.pan_preview.get_mut();
        if self.drag != Drag::Idle || self.home.active || self.work.busy() {
            preview.cadence.clear();
        } else if preview.cadence.advance(now, &mut self.pan) {
            self.pan_changed(h);
        }
    }

    pub(crate) unsafe fn pan_changed(&mut self, h: HWND) {
        let preview = self.pan_preview.get_mut();
        if preview.last.is_none() && SetTimer(h, TIMER, 10, None) == 0 {
            InvalidateRect(h, null_mut(), 0);
            return;
        }
        preview.last = Some(Instant::now());
        if !preview.dirty {
            preview.dirty = true;
            if self.tip.frame.is_some() {
                InvalidateRect(h, &self.pan_rect(), 0);
            } else {
                InvalidateRect(h, null_mut(), 0);
            }
        }
    }
    pub(crate) unsafe fn pan_idle(&mut self, h: HWND) {
        self.advance_scroll(h, Instant::now());
        if self
            .pan_preview
            .get_mut()
            .last
            .is_none_or(|t| t.elapsed() >= IDLE)
        {
            self.pan_preview = RefCell::default();
            KillTimer(h, TIMER);
            InvalidateRect(h, null_mut(), 0);
        }
    }
}
impl Preview {

    pub(crate) fn due(&self) -> bool {
        self.dirty
            && self
                .presented
                .is_none_or(|t| t.elapsed() >= Duration::from_millis(14))
    }
    pub(super) fn begin(&mut self, dragging: bool) -> bool {
        if !self.dirty {
            if !dragging {
                self.cache = None;
                self.previous = None;
            }
            return false;
        }
        self.dirty = false;
        self.presented = Some(Instant::now());
        self.last.is_some_and(|v| v.elapsed() < IDLE)
    }
    // Only cache the current projected size, with a 48 MiB ceiling.
    pub(super) unsafe fn draw(
        &mut self,
        a: &App,
        dc: HDC,
        area: RECT,
        smooth: bool,
        updated: bool,
    ) -> bool {
        let (w, h) = (area.right - area.left, area.bottom - area.top);
        let pad = BORDER;
        if w <= 0
            || h <= 0
            || w > 16384
            || h > 16384
            || (w + 2 * pad) * (h + 2 * pad) > 12 * 1024 * 1024
        {
            return false;
        }
        let doc = a.work.doc();
        let key = (doc.id(), doc.page_index(), doc.version(), a.painter());
        if updated
            || self.key != Some(key)
            || self
                .cache
                .as_ref()
                .is_none_or(|s| s.w != w + 2 * pad || s.h != h + 2 * pad)
        {
            self.cache = None;
            self.previous = None;
            let Some(cache) = Frame::allocate(dc, w + 2 * pad, h + 2 * pad) else {
                return false;
            };
            let desk = if a.painter() { dark::DESK } else { SPACE };
            fill(cache.dc, rect(0, 0, cache.w, cache.h), desk);
            let edge = if a.painter() { 0x28282a } else { 0xc9cdd6 };
            fill(cache.dc, rect(pad - 1, pad - 1, w + 2, h + 2), edge);
            let (image,size,divisor)=a.display_level(96./(a.projection().scale*a.dpi as f32));
            a.display_bitmap(cache.dc,rect(pad,pad,w,h),image,size,smooth,divisor);
            self.key = Some(key);
            self.cache = Some(cache);
        }
        let cache = self.cache.as_ref().unwrap();
        let (x, y) = (area.left, area.top);
        if BitBlt(dc, x, y, w, h, cache.dc, pad, pad, SRCCOPY) == 0 {
            return false;
        }
        if let Some((ox, oy)) = self.previous.replace((x, y))
            && a.spaces.colors.pan_blur
        {
            // Average shifted samples just across the moving paper boundary.
            // Constant work per edge, no second copy of the illustration.
            let rx = ((x.abs_diff(ox) / 3).min(6) as i32).min(w / 3);
            let ry = ((y.abs_diff(oy) / 3).min(6) as i32).min(h / 3);
            let blend = |l: i32, t: i32, bw: i32, bh: i32, dx: i32, dy: i32, alpha: u8| {
                GdiAlphaBlend(
                    dc,
                    x + l,
                    y + t,
                    bw,
                    bh,
                    cache.dc,
                    pad + l + dx,
                    pad + t + dy,
                    bw,
                    bh,
                    BLENDFUNCTION {
                        BlendOp: AC_SRC_OVER as u8,
                        BlendFlags: 0,
                        SourceConstantAlpha: alpha,
                        AlphaFormat: 0,
                    },
                );
            };
            for (factor, alpha) in [(1, 128), (2, 85), (-1, 64), (-2, 51)] {
                if rx > 0 {
                    for l in [-rx, w - rx] {
                        blend(l, 0, 2 * rx, h, (factor * rx) / 2, 0, alpha);
                    }
                }
                if ry > 0 {
                    for t in [-ry, h - ry] {
                        blend(0, t, w, 2 * ry, 0, (factor * ry) / 2, alpha);
                    }
                }
            }
        }
        true
    }
}
