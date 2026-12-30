//! Vector edges are integrated over 4 × 4 subpixels. Type is painted separately
//! at the monitor's native resolution to preserve font hinting.
use super::*;

// Shared by the simple input prompt and dark publishing forms. Pass a
// rendering role to the subclass rather than assuming IDs across forms.
// Skip owner-drawn previews, checkboxes, radio controls and rich editors.
pub(crate) unsafe fn style_children(dialog: HWND) {
    let mut child = GetWindow(dialog, GW_CHILD);
    while !child.is_null() {
        let mut buffer = [0u16; 32];
        let len = GetClassNameW(child, buffer.as_mut_ptr(), buffer.len() as i32);
        let class = String::from_utf16_lossy(&buffer[..len as usize]);
        let style = GetWindowLongPtrW(child, GWL_STYLE) as u32;
        let role = if class.eq_ignore_ascii_case("button") && style & 15 <= 1 {
            Some(if GetDlgCtrlID(child)==IDOK {IDOK} else {IDCANCEL})
        } else if class.eq_ignore_ascii_case("edit") && style & WS_BORDER != 0 && style & ES_MULTILINE as u32 == 0 {
            Some(WIDTH)
        } else if class.eq_ignore_ascii_case("combobox") && style & 3 == CBS_DROPDOWNLIST as u32 &&
            style & (CBS_OWNERDRAWFIXED | CBS_OWNERDRAWVARIABLE) as u32 == 0 {
            Some(PRESET)
        } else {
            None
        };
        if let Some(role)=role {
            SetWindowSubclass(child,Some(control),role as usize,0);
        }
        child=GetWindow(child,GW_HWNDNEXT);
    }
}


pub(super) unsafe fn smooth(dc: HDC, r: RECT, draw: impl Fn(HDC, RECT)) {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    if w <= 0 || h <= 0 {
        return;
    }
    if w as i64 * h as i64 > 1_500_000 {
        draw(dc, r);
        return;
    }
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as _;
    info.bmiHeader.biWidth = w * 4;
    info.bmiHeader.biHeight = -h * 4;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let mem = CreateCompatibleDC(dc);
    if mem.is_null() {
        draw(dc, r);
        return;
    }
    let mut bits = null_mut();
    let dib = CreateDIBSection(mem, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if dib.is_null() {
        DeleteDC(mem);
        draw(dc, r);
        return;
    }
    let old = SelectObject(mem, dib);
    if !old.is_null() {
        draw(mem, rect(0, 0, w * 4, h * 4));
        GdiFlush();
        let src = std::slice::from_raw_parts(bits.cast::<u32>(), (w * h * 16) as usize);
        let mut out = Vec::with_capacity((w * h) as usize);
        let stride = w as usize * 4;
        for band in src.chunks_exact(stride * 4) {
            for x in (0..stride).step_by(4) {
                let (mut rb, mut g) = (0x080008u32, 0x800u32);
                for row in band.chunks_exact(stride) {
                    for &px in &row[x..x + 4] {
                        rb += px & 0xff00ff;
                        g += px & 0xff00;
                    }
                }
                out.push((rb >> 4 & 0xff00ff) | (g >> 4 & 0xff00));
            }
        }
        paint::dib(dc, r, w, h, out.as_ptr().cast(), false);
        SelectObject(mem, old);
    } else {
        draw(dc, r);
    }
    DeleteObject(dib);
    DeleteDC(mem);
}
unsafe fn render(h: HWND, dc: HDC, id: i32, hot: bool) {
    let mut r = RECT::default();
    GetClientRect(h, &mut r);
    let save = SaveDC(dc);
    let enabled=IsWindowEnabled(h)!=0; let hot=hot && enabled; let focus = enabled && GetFocus() == h;
    let combo = id == PRESET;
    let down = if combo {
        SendMessageW(h, CB_GETDROPPEDSTATE, 0, 0) != 0
    } else {
        SendMessageW(h, BM_GETSTATE, 0, 0) & 4 != 0
    };
    let bg = match (id, down, hot) { _ if !enabled=>0x2e3136,
        (IDOK, true, _) => 0x304d63,
        (IDOK, _, true) => 0x446c88,
        (IDOK, _, _) => 0x375874,
        (_, true, _) => 0x202a34,
        (_, _, true) => 0x404853,
        (PRESET, _, _) => 0x282a2e,
        _ => 0x32363d,
    };
    let border = if !enabled{0x44484f}else if focus {
        0xa6d5ff
    } else if id == IDOK || hot {
        0x7198b6
    } else {
        0x575d66
    };
    smooth(dc, r, |dc, r| {
        paint::fill(dc, r, 0x383838);
        let d = r.bottom;
        let size = if focus {
            (d / 28).max(5)
        } else {
            (d / 55).max(3)
        };
        let mut inside = r;
        InflateRect(&mut inside, -size, -size);
        paint::boxy(dc, r, border, d / 4);
        paint::boxy(dc, inside, bg, (d / 4 - 2 * size).max(1));
        if combo {
            let (x, y) = (r.right - d / 2, d / 2);
            let a = d / 6;
            paint::line(dc, x - a, y - a / 2, x, y + a / 2, 0xc3cfda, d / 19);
            paint::line(dc, x, y + a / 2, x + a, y - a / 2, 0xc3cfda, d / 19);
        }
    });
    let mut text = [0u16; 256];
    let len = GetWindowTextW(h, text.as_mut_ptr(), text.len() as i32);
    let font = SendMessageW(h, WM_GETFONT, 0, 0);
    if font != 0 {
        SelectObject(dc, font as _);
    }
    SetBkMode(dc, TRANSPARENT as _);
    SetTextColor(dc, paint::cr(if !enabled {0x858b95} else if id == IDOK { 0xe3f1ff } else { 0xd1d6df }));
    if combo {
        r.left += r.bottom / 4;
        r.right -= r.bottom;
    }
    DrawTextW(
        dc,
        text.as_ptr(),
        len,
        &mut r,
        DT_NOPREFIX
            | DT_SINGLELINE
            | DT_VCENTER
            | DT_END_ELLIPSIS
            | if combo { DT_LEFT } else { DT_CENTER },
    );
    if save != 0 {
        RestoreDC(dc, save);
    }
}
// Retain native button, combo and edit input, including default Enter, Tab,
// IME and accessibility. Only the control chrome is custom.
pub(super) unsafe extern "system" fn control(
    h: HWND,
    m: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    hot: usize,
) -> LRESULT {
    let key = id as i32;
    let field = (WIDTH..=PAGES).contains(&key);
    match m {
        WM_NCPAINT if field => {
            let dc = GetWindowDC(h);
            if !dc.is_null() {
                let mut r = RECT::default();
                GetWindowRect(h, &mut r);
                let b =
                    CreateSolidBrush(paint::cr(if GetFocus() == h { 0x87bfe5 } else { 0x5d626a }));
                FrameRect(dc, &rect(0, 0, r.right - r.left, r.bottom - r.top), b);
                DeleteObject(b);
                ReleaseDC(h, dc);
            }
            return 0;
        }
        WM_PAINT | WM_PRINTCLIENT if !field => {
            let mut ps = PAINTSTRUCT::default();
            let dc = if m == WM_PAINT {
                BeginPaint(h, &mut ps)
            } else {
                w as HDC
            };
            if !dc.is_null() {
                render(h, dc, key, hot != 0);
            }
            if m == WM_PAINT {
                EndPaint(h, &ps);
            }
            return 0;
        }
        WM_ERASEBKGND if !field => return 1,
        WM_MOUSEMOVE if hot == 0 && !field => {
            let mut t = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as _,
                dwFlags: TME_LEAVE,
                hwndTrack: h,
                dwHoverTime: 0,
            };
            if TrackMouseEvent(&mut t) != 0 {
                SetWindowSubclass(h, Some(control), id, 1);
                InvalidateRect(h, null_mut(), 0);
            }
        }
        WM_MOUSELEAVE if hot != 0 => {
            SetWindowSubclass(h, Some(control), id, 0);
            InvalidateRect(h, null_mut(), 0);
        }
        WM_NCDESTROY => {
            RemoveWindowSubclass(h, Some(control), id);
        }
        WM_ENABLE | WM_SETTEXT | WM_KILLFOCUS | WM_SETFOCUS | BM_SETSTATE | WM_LBUTTONDOWN | WM_LBUTTONUP | CB_SETCURSEL
        | WM_KEYUP => {
            let res = DefSubclassProc(h, m, w, l);
            if IsWindow(h) != 0 {
                if field {
                    RedrawWindow(h, null_mut(), null_mut(), RDW_FRAME | RDW_INVALIDATE);
                } else {
                    InvalidateRect(h, null_mut(), 0);
                }
            }
            return res;
        }
        _ => {}
    }
    DefSubclassProc(h, m, w, l)
}
