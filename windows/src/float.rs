use super::*;
const CLASS: &str = "Irism.Workspace.Palette";

impl App {
    pub unsafe fn split_cursor(&self, x: i32, y: i32) -> Option<*const u16> {
        if self.focus || !self.painter() || self.in_view(x, y) {
            return None;
        }
        match self.layout().into_iter().find(|(r, _)| hit(*r, x, y))?.1 {
            Click::Width(_) => Some(IDC_SIZEWE),
            Click::Height(_, _) => Some(IDC_SIZENS),
            Click::Panel(_) => Some(IDC_SIZEALL),
            Click::Color(colors_panel::Control::View) => Some(self.subview_cursor()),
            _ => None,
        }
    }
    pub unsafe fn close_palettes(&mut self) {
        for w in &mut self.aux {
            if !w.is_null() {
                let h = std::mem::replace(w, null_mut());
                DestroyWindow(h);
            }
        }
    }
    pub unsafe fn paint_palettes(&self) {
        for &h in &self.aux {
            if !h.is_null() {
                InvalidateRect(h, null_mut(), 0);
            }
        }
    }
    pub unsafe fn sync_palettes(&mut self) {
        self.windows_dirty = false;
        if self.hwnd.is_null() {
            return;
        }
        let name = wide(CLASS);
        let module = GetModuleHandleW(null_mut());
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(palette_proc),
            hInstance: module,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: name.as_ptr(),
            ..Default::default()
        };
        RegisterClassW(&wc);
        for p in Pane::ALL {
            let existing = self.aux[p as usize];
            let state = self
                .spaces
                .current
                .floating
                .iter()
                .find(|f| f.pane == p)
                .copied();
            if state.is_none() || !self.painter() || self.focus || self.coach.is_some() {
                if !existing.is_null() {
                    self.aux[p as usize] = null_mut();
                    DestroyWindow(existing);
                }
                continue;
            }
            let title = wide(p.title(self.work.lang()));
            if !existing.is_null() {
                SetWindowTextW(existing, title.as_ptr());
                continue;
            }
            let f = state.unwrap();
            let dpi = self.dpi.max(96);
            let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_THICKFRAME | WS_CLIPCHILDREN;
            let mut r = rect(0, 0, f.width * dpi / 96, f.height * dpi / 96);
            AdjustWindowRectExForDpi(&mut r, style, 0, WS_EX_TOOLWINDOW, dpi as u32);
            let (width, height) = (r.right - r.left, r.bottom - r.top);
            let mut monitor = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let target = MonitorFromPoint(POINT { x: f.x, y: f.y }, MONITOR_DEFAULTTONEAREST);
            let mut x = f.x;
            let mut y = f.y;
            if GetMonitorInfoW(target, &mut monitor) != 0 {
                x = x.clamp(
                    monitor.rcWork.left,
                    (monitor.rcWork.right - width).max(monitor.rcWork.left),
                );
                y = y.clamp(
                    monitor.rcWork.top,
                    (monitor.rcWork.bottom - height).max(monitor.rcWork.top),
                )
            }
            let h = CreateWindowExW(
                WS_EX_TOOLWINDOW | if matches!(p, Pane::Layers | Pane::SubView | Pane::Brush) { WS_EX_ACCEPTFILES } else { 0 },
                name.as_ptr(),
                title.as_ptr(),
                style,
                x,
                y,
                width,
                height,
                self.hwnd,
                null_mut(),
                module,
                null_mut(),
            );
            if h.is_null() {
                self.spaces.current.dock(p, p.home(), None);
                continue;
            }
            self.aux[p as usize] = h;
            apply_frame_theme(h, true);
            if !std::env::args().any(|a| a == "--smoke-test" || a == "--tablet-check") {
                ShowWindow(h, SW_SHOWNOACTIVATE);
            }
            InvalidateRect(h, null_mut(), 0);
        }
    }
}
unsafe fn update_rect(a: &mut App, h: HWND, p: Pane) {
    let mut frame = RECT::default();
    let mut client = RECT::default();
    let dpi = GetDpiForWindow(h).max(96) as i32;
    if GetWindowRect(h, &mut frame) != 0
        && GetClientRect(h, &mut client) != 0
        && client.right > 0
        && client.bottom > 0
        && let Some(f) = a.spaces.current.floating.iter_mut().find(|s| s.pane == p)
    {
        f.x = frame.left;
        f.y = frame.top;
        f.width = (client.right * 96 / dpi).clamp(144, 2400);
        f.height = (client.bottom * 96 / dpi).clamp(60, 3600);
        a.save_due = true;
    }
}
unsafe fn render(a: &App, h: HWND, p: Pane) {
    let mut ps = PAINTSTRUCT::default();
    let screen = BeginPaint(h, &mut ps);
    let mut area = RECT::default();
    GetClientRect(h, &mut area);
    if area.right > 0 && area.bottom > 0 {
        let dc = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, area.right, area.bottom);
        let old = SelectObject(dc, bmp);
        let saved = SaveDC(dc);
        let dpi = GetDpiForWindow(h).max(96) as i32;
        let brush = CreateSolidBrush(0x403d3c);
        FillRect(dc, &area, brush);
        DeleteObject(brush);
        SetBkMode(dc, TRANSPARENT as i32);
        SetMapMode(dc, MM_ANISOTROPIC);
        SetWindowExtEx(dc, 96, 96, null_mut());
        SetViewportExtEx(dc, dpi, dpi, null_mut());
        SetWindowOrgEx(dc, p.virtual_left(), 0, null_mut());
        paint::dark::floating_panel(a, dc, p);
        RestoreDC(dc, saved);
        BitBlt(screen, 0, 0, area.right, area.bottom, dc, 0, 0, SRCCOPY);
        SelectObject(dc, old);
        DeleteObject(bmp);
        DeleteDC(dc);
    }
    EndPaint(h, &ps);
}
unsafe extern "system" fn palette_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if tooltips::message(h, m, w, l) {
        return 0;
    }
    if m == WM_ERASEBKGND {
        return 1;
    }
    if m == WM_GETMINMAXINFO {
        let mm = &mut *(l as *mut MINMAXINFO);
        let dpi = GetDpiForWindow(h).max(96) as i32;
        mm.ptMinTrackSize = POINT {
            x: 186 * dpi / 96,
            y: 236 * dpi / 96,
        };
        mm.ptMaxTrackSize = POINT {
            x: 1600 * dpi / 96,
            y: 2600 * dpi / 96,
        };
        return 0;
    }
    if m == WM_DPICHANGED {
        let r = &*(l as *const RECT);
        SetWindowPos(
            h,
            null_mut(),
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        return 0;
    }
    let outcome = STATE.with(|state| {
        let Ok(mut state) = state.try_borrow_mut() else {
            return None;
        };
        let a = state.as_mut()?;
        let p = Pane::ALL[a.aux.iter().position(|&hw| hw == h)?];
        let dpi = GetDpiForWindow(h).max(96) as i32;
        let mut x = p.virtual_left() + (l as i16 as i32) * 96 / dpi;
        let mut y = ((l >> 16) as i16 as i32) * 96 / dpi;
        if matches!(a.drag, Drag::Panel(_, _, _)) && matches!(m, WM_MOUSEMOVE | WM_LBUTTONUP) {
            let mut screen = POINT::default();
            GetCursorPos(&mut screen);
            if WindowFromPoint(screen) == a.hwnd {
                let pos = client(a.hwnd, a.dpi, screen);
                x = pos.0 as i32;
                y = pos.1 as i32
            }
        }
        match m {
            WM_SETCURSOR if p==Pane::SubView && l as u16 == HTCLIENT as u16 => {
                let mut pt=POINT::default();
                if GetCursorPos(&mut pt)==0 {return None;}
                let (u,v)=client(h,dpi,pt);
                if !hit(subview::view_area(a.dock().area(p)),p.virtual_left()+u as i32,v as i32){
                    return None;
                }
                SetCursor(LoadCursorW(null_mut(),a.subview_cursor()));
                return Some(1);
            }
            WM_DROPFILES => {
                let files=crate::file_drop::take(w);
                if p == Pane::SubView {
                    a.subview_import(files);
                } else {
                    a.drop_materials(a.hwnd, &files,p==Pane::Brush);
                }
            }
            WM_SIZE | WM_MOVE => {
                update_rect(a, h, p);
                if m == WM_SIZE {
                    InvalidateRect(h, null_mut(), 0);
                }
                return Some(0);
            }
            WM_PAINT => {
                render(a, h, p);
                return Some(0);
            }
            WM_CLOSE => {
                a.spaces.current.dock(p, p.home(), None);
                a.workspace_changed();
                ShowWindow(h, SW_HIDE);
            }
            WM_LBUTTONDOWN => {
                a.down(a.hwnd, x as f32, y as f32, 1., false, Source::Mouse);
                if a.drag != Drag::Idle {
                    SetCapture(h);
                }
            }
            WM_MOUSEMOVE => {
                if a.drag == Drag::Idle {
                    a.mouse_hover(h, x, y);
                    return Some(0);
                }
                if GetCapture() != h {
                    return Some(0);
                }
                a.motion(x as f32, y as f32, 1.)
            }
            windows_sys::Win32::UI::Controls::WM_MOUSELEAVE => {
                if a.hover.is_some_and(|(u, v)| hit(a.dock().area(p), u, v)) {
                    a.hover = None;
                }
                InvalidateRect(h, null_mut(), 0);
                return Some(0);
            }
            WM_LBUTTONUP => {
                if GetCapture() == h {
                    a.motion(x as f32, y as f32, 1.);
                    a.finish(false);
                    ReleaseCapture();
                }
            }
            WM_RBUTTONDOWN => if p!=Pane::Brush || !a.brush_row_menu(a.hwnd,x,y){a.pane_action(a.hwnd, p)},
            WM_MOUSEWHEEL => {
                if a.drag == Drag::Idle {
                    let pos = client(
                        h,
                        dpi,
                        POINT {
                            x: l as i16 as i32,
                            y: (l >> 16) as i16 as i32,
                        },
                    );
                    a.dock_scroll(
                        p.virtual_left() + pos.0 as i32,
                        pos.1 as i32,
                        (w >> 16) as i16 as i32,
                    )
                }
            }
            WM_CAPTURECHANGED | WM_CANCELMODE => {
                if a.drag != Drag::Idle {
                    a.finish(true)
                }
            }
            WM_KEYDOWN => a.key(a.hwnd, w as u16),
            _ => return None,
        }
        InvalidateRect(a.hwnd, null_mut(), 0);
        a.paint_palettes();
        Some(0)
    });
    outcome.unwrap_or_else(|| DefWindowProcW(h, m, w, l))
}
