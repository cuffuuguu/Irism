//! A painted track alone doesn't advertise scrolling to Windows tablet
//! drivers. Keep a real scroll range in both directions, even at fit zoom.
use super::*;
use windows_sys::Win32::UI::Controls::{SetScrollInfo, ShowScrollBar};

pub(super) const BARS: u32 = WS_HSCROLL | WS_VSCROLL;

// Keep the native scroll target on the same HWND as the pen. Reclaim
// the frame's scrollbar strips so only the in-canvas rails are visible.
pub(super) unsafe fn size_frame(h: HWND, w: WPARAM, l: LPARAM) -> LRESULT {
    // RECT is also the first member of NCCALCSIZE_PARAMS when w != 0.
    let proposed = *(l as *const RECT);
    let result = DefWindowProcW(h, WM_NCCALCSIZE, w, l);
    let style = GetWindowLongW(h, GWL_STYLE) as u32;
    if style & BARS == 0 || IsIconic(h) != 0 {
        return result;
    }
    let client = &mut *(l as *mut RECT);
    // The resizable editor has the same border on the left, right and
    // bottom. Measure it on this monitor rather than assuming a fixed DPI.
    let edge = (client.left - proposed.left).max(0);
    if style & WS_VSCROLL != 0 {
        client.right = (proposed.right - edge).max(client.left);
    }
    if style & WS_HSCROLL != 0 {
        client.bottom = (proposed.bottom - edge).max(client.top);
    }
    if w == 0 { 0 } else { WVR_REDRAW as LRESULT }
}

fn query(h: HWND, bar: i32) -> SCROLLINFO {
    let mut info = SCROLLINFO {
        cbSize: size_of::<SCROLLINFO>() as u32,
        fMask: SIF_ALL,
        ..Default::default()
    };
    unsafe { GetScrollInfo(h, bar, &mut info) };
    info
}

impl App {
    pub(super) fn custom_canvas_bars(&self) -> bool {
        self.work.prefs.view.scrollbars && !self.focus
    }

    fn ranges(&self) -> [SCROLLINFO; 2] {
        let p = self.projection();
        let page = [p.area.right - p.area.left, p.area.bottom - p.area.top];
        std::array::from_fn(|i| {
            let len = page[i].max(1);
            let limit = (p.extent[i] * 0.5 + len as f32 * 0.25).ceil() as i32;
            let limit = limit.clamp(1, (i32::MAX - len) / 2);
            SCROLLINFO {
                cbSize: size_of::<SCROLLINFO>() as u32,
                fMask: SIF_PAGE | SIF_RANGE | SIF_POS,
                nMin: 0,
                nMax: 2 * limit + len - 1,
                nPage: len as u32,
                nPos: limit - [self.pan.0, self.pan.1][i].clamp(-limit, limit),
                nTrackPos: 0,
            }
        })
    }

    pub(super) unsafe fn canvas_scroll_message(
        &mut self,
        h: HWND,
        m: u32,
        w: usize,
    ) -> Option<LRESULT> {
        if self.home.active || self.coach.is_some() || GetForegroundWindow() != h {
            return None;
        }
        let mut pt = POINT::default();
        if GetCursorPos(&mut pt) == 0 {
            return None;
        }
        let (x, y) = client(h, self.dpi, pt);
        self.canvas_scroll_at(h, m, w, x as i32, y as i32)
    }

    unsafe fn canvas_scroll_at(
        &mut self,
        h: HWND,
        m: u32,
        w: usize,
        x: i32,
        y: i32,
    ) -> Option<LRESULT> {
        let code = w as u16 as i32;
        let before = (self.pan, self.zoom, self.work.angle);
        if m == WM_VSCROLL && matches!(code, SB_LINEUP | SB_LINEDOWN) && self.in_view(x,y)
            && self.transform_ui.is_none() && self.liquify.is_none() && !self.shapes.reviewing()
        {
            let delta = if code == SB_LINEUP { 1 } else { -1 };
            if !self.bound_wheel(delta, false, 0, x, y)
                && !self.defer_axis_zoom(h, 0, x, y, delta)
            {
                self.zoom_to(x, y, self.spaces.pen.wheel_zoom(delta));
            }
        } else if m == WM_HSCROLL && matches!(code, SB_LINELEFT | SB_LINERIGHT) && self.in_view(x, y) {
            // Posted line pulses over the canvas can arrive thousands of
            // times per second. Don't redraw panels or move a whole line.
            let delta = if code == SB_LINELEFT { -1 } else { 1 };
            if self.spaces.pen.uses_driver_buttons() || !self.bound_wheel(delta, true, 0, x, y) {
                return None;
            }
            if self.zoom == before.1 && self.spaces.pen.scroll(pen_keys::chord::Chord {
                key: pen_keys::chord::Key::Horizontal,
                mods: pen_keys::chord::Mods::Plain,
            }) == 0 {
                self.pan_companion(h, x, y);
            }
        } else {
            let horizontal = m == WM_HSCROLL;
            let bar = if horizontal { SB_HORZ } else { SB_VERT };
            let info = query(h, bar);
            let page = info.nPage as i32;
            let max = info.nMax - page + 1;
            if max <= 0 || page <= 0 {
                return None;
            }
            let native_hit = if horizontal { y >= self.h } else { x >= self.w };
            let desired = match code {
                SB_THUMBTRACK => info.nTrackPos,
                SB_THUMBPOSITION | SB_ENDSCROLL => return Some(0),
                SB_LEFT => 0,
                SB_RIGHT => max,
                SB_PAGELEFT => info.nPos.saturating_sub(page),
                SB_PAGERIGHT => info.nPos.saturating_add(page),
                SB_LINELEFT if native_hit => info.nPos - 24,
                SB_LINERIGHT if native_hit => info.nPos.saturating_add(24),
                _ => return None,
            };
            let pos = desired.clamp(0, max);
            let dest = max / 2 - pos;
            self.set_axis_pan(usize::from(!horizontal), dest);
        }
        if self.zoom != before.1 || self.work.angle != before.2 {
            InvalidateRect(h, null_mut(), 0);
        } else if self.pan != before.0 && !matches!(code, SB_LINELEFT | SB_LINERIGHT) {
            self.stop_scroll();
            self.pan_changed(h);
        }
        Some(0)
    }
}

// Showing or hiding a non-client bar sends WM_SIZE synchronously. Never
// hold the app borrow across that call. Refresh the thumb once per frame.
pub(super) unsafe fn sync(h: HWND) {
    let Some(show) = STATE.with(|s| {
        let data = s.try_borrow().ok()?;
        let a = data.as_ref().filter(|a| a.hwnd == h)?;
        Some(!a.home.active && !a.focus && a.work.prefs.view.scrollbars)
    }) else {
        return;
    };
    let style = GetWindowLongW(h, GWL_STYLE) as u32 & BARS;
    if style != if show { BARS } else { 0 } {
        ShowScrollBar(h, SB_BOTH, show as i32);
    }
    if !show {
        return;
    }
    let Some(ranges) = STATE.with(|s| s.try_borrow().ok()?.as_ref().map(App::ranges)) else {
        return;
    };
    for (bar, info) in [SB_HORZ, SB_VERT].into_iter().zip(ranges) {
        let old = query(h, bar);
        if (old.nMin, old.nMax, old.nPage, old.nPos)
            != (info.nMin, info.nMax, info.nPage, info.nPos)
        {
            // The canvas paints its own thumb in this frame.
            SetScrollInfo(h, bar, &info, 0);
        }
    }
}

// Exercise the driver line-pulse path without moving the user's pointer
// or taking foreground ownership of the desktop during a test.
