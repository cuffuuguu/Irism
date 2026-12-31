//! A read-only projection of the active Windows canvas. There is no second
//! Engine, opened path, checkpoint, command dispatcher, or independent save.
use super::*;
use migration::tr;
mod lens;
use lens::{Cache, Lens};

pub(super) const COMMAND: &str = "window.secondary";
const CLASS: &str = "Irism.Canvas.Secondary";
const TIMER: usize = 1;
const DESK: u32 = 0xff242528;
const TOP_BAR: i32 = 38;
const BOTTOM_BAR: i32 = 26;
const BUTTONS: [i32; 8] = [68, 31, 31, 51, 45, 45, 45, 68];

#[derive(Clone, Copy, Debug, PartialEq)]
struct Gesture {
    previous: [i32; 2],
    rotate: bool,
}

#[derive(Default)]
pub(super) struct Secondary {
    hwnd: HWND,
    document: Option<(u128, usize)>,
    session: PathBuf,
    name: String,
    pages: usize,
    lang: Lang,
    lens: Lens,
    cache: Cache,
    timer: bool,
    overlay: bool,
    hover: Option<usize>,
    gesture: Option<Gesture>,
    // A WinTab packet addressed to the owner can arrive behind the preview.
    // Once it starts here the entire contact is excluded up to the lift.
    blocked: bool,
}

fn name(l: Lang) -> &'static str {
    tr(
        l,
        [
            "第二檢視",
            "第二视图",
            "別ウィンドウで表示",
            "Second view",
            "두 번째 보기",
        ],
    )
}
fn action_label(l: Lang, index: usize) -> String {
    match index {
        0 => tr(l, ["全圖", "全图", "全体表示", "Fit", "전체"]).into(),
        1 => "−".into(),
        2 => "+".into(),
        3 => "100%".into(),
        4 => "−15°".into(),
        5 => "0°".into(),
        6 => "+15°".into(),
        _ => tr(l, ["左右翻轉", "左右翻转", "左右反転", "Flip", "좌우 반전"]).into(),
    }
}

#[derive(Clone, Copy)]
struct Layout {
    dpi: i32,
    w: i32,
    h: i32,
    top: i32,
    area: [i32; 2],
}
impl Layout {
    fn new(w: i32, h: i32, dpi: i32) -> Self {
        let px = |n: i32| (n * dpi + 48) / 96;
        let top = px(TOP_BAR);
        Self {
            dpi,
            w,
            h,
            top,
            area: [w.max(1), (h - top - px(BOTTOM_BAR)).max(1)],
        }
    }
    unsafe fn window(h: HWND) -> Self {
        let mut r = RECT::default();
        GetClientRect(h, &mut r);
        Self::new(r.right, r.bottom, GetDpiForWindow(h).max(96) as i32)
    }
    fn px(self, n: i32) -> i32 {
        (n * self.dpi + 48) / 96
    }
    fn center(self) -> [f32; 2] {
        self.area.map(|v| v as f32 / 2.)
    }
    fn button(self, n: usize) -> RECT {
        let x = 6 + BUTTONS[..n].iter().sum::<i32>() + n as i32 * 4;
        let left = self.px(x);
        rect(
            left,
            self.px(5),
            self.px(x + BUTTONS[n]) - left,
            self.px(28),
        )
    }
    fn hit(self, [x, y]: [i32; 2]) -> Option<usize> {
        (0..BUTTONS.len()).find(|&i| hit(self.button(i), x, y))
    }
    fn inside(self, [x, y]: [i32; 2]) -> bool {
        x >= 0 && x < self.w && y >= self.top && y < self.top + self.area[1]
    }
}

impl Secondary {
    pub(super) fn leave_tablet(&mut self) {
        self.blocked = false;
    }
    unsafe fn request(&mut self) {
        self.cache.refresh();
        if !self.timer && !self.hwnd.is_null() {
            self.timer = SetTimer(self.hwnd, TIMER, 16, None) != 0;
            if !self.timer {
                InvalidateRect(self.hwnd, null_mut(), 0);
            }
        }
    }
    fn matches(&self, a: &App) -> bool {
        let d = a.work.doc();
        !a.home.active
            && self.document == Some((d.id(), d.page_index()))
            && self.session == a.session
            && self.lens.size == [d.width(), d.height()]
    }
    unsafe fn click(&mut self, i: usize, l: Layout) {
        match i {
            0 => {
                self.lens.zoom = None;
                self.lens.center = self.lens.size.map(|v| v as f32 * 0.5);
            }
            1 => self.lens.at(l.area, l.center(), 0.8, 0.),
            2 => self.lens.at(l.area, l.center(), 1.25, 0.),
            3 => self.lens.zoom = Some(1.),
            4 => self.lens.at(l.area, l.center(), 1., -15.),
            5 => self.lens.at(l.area, l.center(), 1., -self.lens.angle),
            6 => self.lens.at(l.area, l.center(), 1., 15.),
            7 => self.lens.flipped = !self.lens.flipped,
            _ => return,
        }
        self.request()
    }
    unsafe fn wheel(&mut self, l: Layout, p: [i32; 2], delta: i32, rotate: bool, pen: &pen_keys::Bindings) {
        if delta == 0 {
            return;
        }
        let anchor = if l.inside(p) {
            [p[0] as f32, (p[1] - l.top) as f32]
        } else {
            l.center()
        };
        if rotate {
            self.lens.at(l.area, anchor, 1., delta as f32 / 120. * 5.)
        } else {
            self.lens.at(l.area, anchor, pen.wheel_zoom(delta), 0.)
        }
        self.request()
    }
    fn gate(&mut self, hit: bool, down: bool, already_drawing: bool) -> bool {
        let held = self.blocked;
        self.blocked = !already_drawing && down && (hit || held);
        !already_drawing && (held || hit)
    }
}

impl App {
    pub(super) fn secondary_menu(&self, m: &mut Menu) {
        m.mark(
            COMMAND,
            name(self.work.lang()),
            !self.secondary.hwnd.is_null(),
        )
        .enabled = !self.home.active;
    }
    pub(super) unsafe fn dismiss_secondary(&mut self) {
        if self.secondary.hwnd.is_null() {
            return;
        }
        let blocked = self.secondary.blocked;
        let prev = std::mem::replace(
            &mut self.secondary,
            Secondary {
                blocked,
                ..Default::default()
            },
        );
        if !prev.hwnd.is_null() && IsWindow(prev.hwnd) != 0 {
            DestroyWindow(prev.hwnd);
        }
    }
    pub(super) unsafe fn toggle_secondary(&mut self, h: HWND) -> Result<(), String> {
        if !self.secondary.hwnd.is_null() {
            self.dismiss_secondary();
            return Ok(());
        }
        if self.home.active || h.is_null() || self.drag != Drag::Idle || self.work.busy() {
            return Ok(());
        }
        let window = create(h, self.dpi);
        if window.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        self.secondary.hwnd = window;
        apply_frame_theme(window, true);
        self.secondary_changed(true);
        if !false && !std::env::args().any(|a| a == "--smoke-test" || a == "--tablet-check") {
            ShowWindow(window, SW_SHOWNOACTIVATE);
        }
        InvalidateRect(window, null_mut(), 0);
        Ok(())
    }
    // Called after the primary canvas rendered into App.screen. Scheduling is
    // coalesced: no redraw, scaling, or document clone on the main paint path.
    pub(super) unsafe fn secondary_changed(&mut self, updated: bool) {
        let h = self.secondary.hwnd;
        if h.is_null() {
            return;
        }
        if self.home.active {
            self.dismiss_secondary();
            return;
        }
        let d = self.work.doc();
        let changed = !self.secondary.matches(self);
        let overlay = self.transform_pixels().is_some()
            || self.reference_screen().as_ptr() != self.screen.as_ptr();
        let lang = self.work.lang();
        let view = &mut self.secondary;
        if changed {
            view.session.clone_from(&self.session);
            view.document = Some((d.id(), d.page_index()));
            view.lens = Lens::fitted([d.width(), d.height()]);
            view.cache = Cache::default();
            view.gesture = None;
            if GetCapture() == h {
                ReleaseCapture();
            }
            InvalidateRect(h, null_mut(), 0);
        }
        if changed || view.name != self.title || view.lang != lang || view.pages != d.page_count() {
            view.name.clone_from(&self.title);
            view.pages = d.page_count();
            view.lang = lang;
            let mode = tr(
                lang,
                ["僅檢視", "仅查看", "表示専用", "View only", "보기 전용"],
            );
            let mut title = format!("{}    ({mode})", self.title);
            if d.page_count() > 1 {
                title.push_str(&format!("    {}/{}", d.page_index() + 1, d.page_count()));
            }
            SetWindowTextW(h, wide(&title).as_ptr());
            InvalidateRect(h, null_mut(), 0);
        }
        if changed || updated || overlay || view.overlay {
            view.overlay = overlay;
            view.request();
        }
    }
    unsafe fn secondary_step(&mut self, l: Layout) {
        let h = self.secondary.hwnd;
        if h.is_null() {
            return;
        }
        let (repaint, again) = if self.secondary.matches(self) && l.w > 0 && l.h > 0 {
            let mut cache = std::mem::take(&mut self.secondary.cache);
            let result = cache.step(
                self.secondary.lens,
                l.area,
                self.reference_screen(),
                self.transform_pixels(),
                self.drag != Drag::Idle || self.secondary.gesture.is_some() || self.work.busy(),
            );
            self.secondary.cache = cache;
            result
        } else {
            (true, false)
        };
        if !again {
            KillTimer(h, TIMER);
            self.secondary.timer = false;
        }
        if repaint {
            InvalidateRect(h, null_mut(), 0);
        }
    }
    pub(super) unsafe fn secondary_packet(
        &mut self,
        pt: POINT,
        pressure: f32,
        out_of_range: bool,
    ) -> bool {
        let h = self.secondary.hwnd;
        if out_of_range {
            self.secondary.blocked = false;
            return false;
        }
        if h.is_null() && !self.secondary.blocked {
            return false;
        }
        let owns =
            self.tablet_down || self.pointer.is_some() || self.pen_keys.hover_source.is_some();
        let over = !owns && !h.is_null() && WindowFromPoint(pt) == h;
        self.secondary.gate(over, pressure > 0., owns)
    }
    // Some systems route wheels to the active owner instead of the hovered window.
    pub(super) unsafe fn secondary_wheel(&mut self, m: u32, w: WPARAM, l: LPARAM) -> bool {
        let h = self.secondary.hwnd;
        if h.is_null() {
            return false;
        }
        let mut pt = POINT {
            x: l as i16 as i32,
            y: (l >> 16) as i16 as i32,
        };
        if WindowFromPoint(pt) != h {
            return false;
        }
        ScreenToClient(h, &mut pt);
        if self.drag == Drag::Idle && !self.tablet_down && self.pointer.is_none() {
            self.secondary.wheel(
                Layout::window(h),
                [pt.x, pt.y],
                (w >> 16) as i16 as i32,
                matches!(m, WM_MOUSEHWHEEL | WM_POINTERHWHEEL) || pressed(VK_SHIFT),
                &self.spaces.pen,
            );
        }
        true
    }
}

unsafe fn create(owner: HWND, dpi: i32) -> HWND {
    let class = wide(CLASS);
    let module = GetModuleHandleW(null_mut());
    RegisterClassW(&WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
        lpfnWndProc: Some(window_proc),
        hInstance: module,
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        lpszClassName: class.as_ptr(),
        ..Default::default()
    });
    let dpi = dpi.max(96);
    let mut r = RECT::default();
    GetWindowRect(owner, &mut r);
    let mut area = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let ok = GetMonitorInfoW(
        MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST),
        &mut area,
    ) != 0;
    let bounds = if ok { area.rcWork } else { r };
    let width = (492 * dpi / 96).min((bounds.right - bounds.left).max(440));
    let height = (538 * dpi / 96).min((bounds.bottom - bounds.top).max(245));
    let x = (r.right - width - 24 * dpi / 96)
        .clamp(bounds.left, (bounds.right - width).max(bounds.left));
    let y = (r.top + 84 * dpi / 96).clamp(bounds.top, (bounds.bottom - height).max(bounds.top));
    CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        class.as_ptr(),
        wide("Irism").as_ptr(),
        WS_OVERLAPPED | WS_CAPTION | WS_THICKFRAME | WS_SYSMENU,
        x,
        y,
        width,
        height,
        owner,
        null_mut(),
        module,
        null_mut(),
    )
}

unsafe fn draw(a: &App, dc: HDC, l: Layout) {
    let view = &a.secondary;
    let current = view.matches(a);
    let buffer = &view.cache.front;
    let image = rect(0, l.top, l.w, l.area[1]);
    if !current || buffer.pixels.is_empty() {
        paint::fill(dc, image, DESK & 0xffffff);
    } else {
        paint::dib(
            dc,
            image,
            buffer.dims[0] as i32,
            buffer.dims[1] as i32,
            buffer.pixels.as_ptr().cast(),
            false,
        );
    }
    let saved = SaveDC(dc);
    SetBkMode(dc, TRANSPARENT as i32);
    paint::fill(dc, rect(0, 0, l.w, l.top), 0x34363a);
    for i in 0..BUTTONS.len() {
        let r = l.button(i);
        let active = i == 7 && view.lens.flipped
            || i == 0 && view.lens.zoom.is_none()
            || i == 3 && view.lens.zoom == Some(1.);
        let color = if active {
            0x455f76
        } else if view.hover == Some(i) {
            0x575b61
        } else {
            0x41444a
        };
        paint::boxy(dc, r, color, l.px(6));
        paint::label(
            dc,
            r,
            &action_label(view.lang, i),
            0xeeeeee,
            l.px(13),
            false,
            true,
        );
    }
    let top = l.top + l.area[1];
    paint::fill(dc, rect(0, top, l.w, l.h - top), 0x34363a);
    let msg = tr(
        view.lang,
        [
            "拖曳平移　滾輪縮放　右鍵拖曳旋轉",
            "拖动平移　滚轮缩放　右键拖动旋转",
            "ドラッグで移動　ホイールで拡大縮小　右ドラッグで回転",
            "Drag to pan   Wheel to zoom   Right-drag to rotate",
            "드래그로 이동　휠로 확대　오른쪽 드래그로 회전",
        ],
    );
    paint::label(
        dc,
        rect(l.px(10), top, l.w - l.px(126), l.h - top),
        msg,
        0xc4c6cb,
        l.px(12),
        false,
        false,
    );
    let scale = view.lens.scale(l.area) * 100.;
    let pct = if scale < 1. {
        format!("{scale:.2}%")
    } else {
        format!("{scale:.1}%")
    };
    paint::label(
        dc,
        rect(l.w - l.px(117), top, l.px(114), l.h - top),
        &format!("{}°   {pct}", view.lens.angle.round() as i32),
        0xe4e6ec,
        l.px(13),
        true,
        true,
    );
    RestoreDC(dc, saved);
}

unsafe fn handle_view(a: &mut App, h: HWND, m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    if a.secondary.hwnd != h {
        return None;
    }
    let layout = Layout::window(h);
    let p = [l as i16 as i32, (l >> 16) as i16 as i32];
    match m {
        WM_CLOSE => a.dismiss_secondary(),
        WM_SIZE => {
            a.secondary.request();
            InvalidateRect(h, null_mut(), 0);
        }
        WM_TIMER if w == TIMER => a.secondary_step(layout),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            if !dc.is_null() && layout.w > 0 && layout.h > 0 {
                if !a.secondary.timer && a.secondary.cache.dirty {
                    a.secondary_step(layout);
                }
                draw(a, dc, layout);
            }
            EndPaint(h, &ps);
        }
        WM_CANCELMODE | WM_CAPTURECHANGED => {
            a.secondary.gesture = None;
            if m == WM_CANCELMODE && GetCapture() == h {
                ReleaseCapture();
            }
        }
        WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => {
            a.secondary.gesture = None;
            if GetCapture() == h {
                ReleaseCapture();
            }
        }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL | WM_POINTERWHEEL | WM_POINTERHWHEEL => {
            a.secondary_wheel(m, w, l);
        }
        WM_LBUTTONDOWN | WM_MBUTTONDOWN | WM_RBUTTONDOWN | WM_LBUTTONDBLCLK => {
            if a.drag != Drag::Idle
                || a.pointer.is_some()
                || a.tablet_down
                || a.work.busy()
                || !GetCapture().is_null()
            {
                return Some(0);
            }
            if let Some(i) = layout.hit(p) {
                if m == WM_LBUTTONDOWN || m == WM_LBUTTONDBLCLK {
                    a.secondary.click(i, layout);
                }
            } else if layout.inside(p) {
                if m == WM_LBUTTONDBLCLK {
                    a.secondary.lens = Lens::fitted(a.secondary.lens.size);
                    a.secondary.request();
                } else {
                    SetCapture(h);
                    if GetCapture() == h {
                        a.secondary.gesture = Some(Gesture {
                            previous: p,
                            rotate: m == WM_RBUTTONDOWN,
                        });
                    }
                }
            }
        }
        WM_MOUSEMOVE => {
            if let Some(g) = a.secondary.gesture
                && GetCapture() == h
            {
                let (dx, dy) = (p[0] - g.previous[0], p[1] - g.previous[1]);
                if dx != 0 || dy != 0 {
                    let view = &mut a.secondary;
                    if g.rotate {
                        view.lens.at(
                            layout.area,
                            layout.center(),
                            1.,
                            dx as f32 * 48. / layout.dpi as f32,
                        );
                    } else {
                        view.lens.pan(layout.area, dx as f32, dy as f32);
                    }
                    view.gesture = Some(Gesture { previous: p, ..g });
                    view.request();
                }
            } else if layout.hit(p) != a.secondary.hover {
                a.secondary.hover = layout.hit(p);
                InvalidateRect(h, &rect(0, 0, layout.w, layout.top), 0);
                if a.secondary.hover.is_some() {
                    TrackMouseEvent(&mut TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: h,
                        dwHoverTime: 0,
                    });
                }
            }
        }
        windows_sys::Win32::UI::Controls::WM_MOUSELEAVE => {
            a.secondary.hover = None;
            InvalidateRect(h, &rect(0, 0, layout.w, layout.top), 0);
        }
        WM_SETCURSOR if l as u16 == HTCLIENT as u16 => {
            let mut pt = POINT::default();
            GetCursorPos(&mut pt);
            ScreenToClient(h, &mut pt);
            let cursor = if layout.inside([pt.x, pt.y]) {
                IDC_SIZEALL
            } else {
                IDC_ARROW
            };
            SetCursor(LoadCursorW(null_mut(), cursor));
            return Some(1);
        }
        _ => return None,
    }
    Some(0)
}

unsafe extern "system" fn window_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_ERASEBKGND => return 1,
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as _,
        WM_POINTERACTIVATE => return PA_NOACTIVATE as _,
        WM_GETMINMAXINFO => {
            let mm = &mut *(l as *mut MINMAXINFO);
            let dpi = GetDpiForWindow(h).max(96) as i32;
            mm.ptMinTrackSize = POINT {
                x: 450 * dpi / 96,
                y: 220 * dpi / 96,
            };
            return 0;
        }
        WM_DPICHANGED => {
            let r = *(l as *const RECT);
            SetWindowPos(
                h,
                null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
            return 0;
        }
        _ => {}
    }
    let result = STATE.with(|state| {
        let Ok(mut state) = state.try_borrow_mut() else {
            return (m == WM_CLOSE).then_some(0);
        };
        handle_view(state.as_mut()?, h, m, w, l)
    });
    result.unwrap_or_else(|| DefWindowProcW(h, m, w, l))
}
