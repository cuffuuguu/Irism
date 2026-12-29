use super::*;

struct Card {
    tip: Tip,
    dpi: i32,
    dark: bool,
}
thread_local! {
    static CARD: RefCell<Option<Card>> = const {RefCell::new(None)};
}

impl Card {
    fn px(&self, value: i32) -> i32 {
        (value * self.dpi + 48) / 96
    }

    // Measure and draw with exactly the same font and wrap width.
    unsafe fn text(&self, dc: HDC, width: i32, draw: bool) -> (i32, i32) {
        let pad = self.px(10);
        let mut y = self.px(8);
        let mut right = 0;
        SetBkMode(dc, TRANSPARENT as i32);
        for (title, line) in [(true, self.tip.title.as_str()), (false, self.tip.body)] {
            if line.is_empty() {
                continue;
            }
            if !title {
                y += self.px(4);
            }
            let font = CreateFontW(
                -self.px(if title { 14 } else { 13 }),
                0,
                0,
                0,
                if title { 650 } else { 400 },
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                CLEARTYPE_QUALITY as u32,
                0,
                wide(if line.is_ascii() {
                    "Segoe UI"
                } else {
                    "Microsoft JhengHei UI"
                })
                .as_ptr(),
            );
            let old = SelectObject(dc, font);
            let colour = match (self.dark, title) {
                (true, true) => 0xf5f6fa,
                (true, false) => 0xd0d5e0,
                (false, true) => 0x202334,
                (false, false) => 0x484e63,
            };
            SetTextColor(dc, paint::cr(colour));
            let line = wide(line);
            let format = DT_NOPREFIX
                | if title {
                    DT_SINGLELINE | DT_END_ELLIPSIS
                } else {
                    DT_WORDBREAK
                };
            let mut r = rect(pad, y, width - 2 * pad, 0);
            DrawTextW(dc, line.as_ptr(), -1, &mut r, format | DT_CALCRECT);
            right = right.max(r.right);
            if draw {
                r.right = width - pad;
                DrawTextW(dc, line.as_ptr(), -1, &mut r, format);
            }
            y = r.bottom;
            SelectObject(dc, old);
            DeleteObject(font);
        }
        ((right + pad + 1).min(width), y + self.px(8))
    }
}

unsafe extern "system" fn procedure(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as _,
        WM_NCHITTEST => HTTRANSPARENT as _,
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            CARD.with(|cell| {
                if let Some(card) = cell.borrow().as_ref() {
                    let mut r = RECT::default();
                    GetClientRect(h, &mut r);
                    paint::fill(dc, r, if card.dark { 0x767b88 } else { 0xb8bfce });
                    paint::fill(
                        dc,
                        rect(1, 1, r.right - 2, r.bottom - 2),
                        if card.dark { 0x25272d } else { 0xffffff },
                    );
                    card.text(dc, r.right, true);
                }
            });
            EndPaint(h, &ps);
            0
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}

fn position(work: RECT, pt: POINT, width: i32, height: i32, gap: i32) -> (i32, i32) {
    let x = (pt.x + gap / 2).clamp(work.left, (work.right - width).max(work.left));
    let y = if pt.y + gap + height <= work.bottom {
        pt.y + gap
    } else {
        pt.y - gap / 2 - height
    };
    (x, y.clamp(work.top, (work.bottom - height).max(work.top)))
}

pub(super) unsafe fn show(owner: HWND, pt: POINT, dpi: i32, dark: bool, tip: Tip) -> HWND {
    let mut monitor = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if GetMonitorInfoW(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST), &mut monitor) == 0 {
        return null_mut();
    }
    let card = Card { tip, dpi, dark };
    let work = monitor.rcWork;
    let dc = GetDC(null_mut());
    if dc.is_null() {
        return null_mut();
    }
    let (width, height) = card.text(dc, card.px(360).min(work.right - work.left), false);
    ReleaseDC(null_mut(), dc);
    let (x, y) = position(work, pt, width, height, card.px(24));
    let module = GetModuleHandleW(null_mut());
    let name = wide("Irism.Workspace.Hover");
    RegisterClassW(&WNDCLASSW {
        lpfnWndProc: Some(procedure),
        hInstance: module,
        lpszClassName: name.as_ptr(),
        ..Default::default()
    });
    CARD.with(|c| *c.borrow_mut() = Some(card));
    let h = CreateWindowExW(
        WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT,
        name.as_ptr(),
        null_mut(),
        WS_POPUP,
        x,
        y,
        width,
        height,
        owner,
        null_mut(),
        module,
        null_mut(),
    );
    if !h.is_null() {
        ShowWindow(h, SW_SHOWNOACTIVATE);
        UpdateWindow(h);
    }
    h
}

#[test]
fn tooltip_stays_on_left_monitor_and_flips_above_bottom_edge() {
    let work = rect(-1920, -100, 1920, 1040);
    assert_eq!(
        position(work, POINT { x: -1, y: 937 }, 300, 80, 24),
        (-300, 845)
    );
    assert_eq!(
        position(work, POINT { x: -1920, y: -100 }, 300, 80, 24),
        (-1908, -76)
    );
}
