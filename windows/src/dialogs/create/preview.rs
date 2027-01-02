use super::*;

impl Create {
    pub(super) unsafe fn draw(&self, h: HWND, id: i32, dc: HDC, r: RECT, state: u32) {
        let save = SaveDC(dc);
        let w = r.right - r.left;
        let height = r.bottom - r.top;
        let cx = (r.left + r.right) / 2;
        let cy = (r.top + r.bottom) / 2;
        let step = (GetDpiForWindow(h) as i32).max(96);
        let px = |n: i32| (n * step + 48) / 96;
        let font = SendMessageW(h, WM_GETFONT, 0, 0);
        if font != 0 {
            SelectObject(dc, font as _);
        }
        SetBkMode(dc, TRANSPARENT as _);
        let label = |text: &str, mut region: RECT, ink: u32| {
            SetTextColor(dc, paint::cr(ink));
            DrawTextW(
                dc,
                wide(text).as_ptr(),
                -1,
                &mut region,
                DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
            );
        };
        let paper = paint::hex(self.paper);
        let border = if state & ODS_FOCUS != 0 {
            0x9cd7ec
        } else {
            0x565b61
        };
        let pressed = state & ODS_SELECTED != 0;
        let edge = px(1);
        let mut inset = r;
        InflateRect(&mut inset, -edge, -edge);
        paint::fill(dc, r, 0x383838);
        if id == PREVIEW {
            paint::boxy(dc, r, 0x2a2d31, px(8));
            let heading = tr(
                self.l,
                ["預覽", "预览", "プレビュー", "Preview", "미리보기"],
            );
            label(heading, rect(r.left, r.top + px(6), w, px(20)), 0xb4bdc6);
            if let Ok([x, y, _, pages]) = self.parameters(h) {
                let max_w = w - px(42);
                let max_h = height - px(77);
                let k = (max_w as f64 / x as f64).min(max_h as f64 / y as f64);
                let dx = ((k * x as f64).round() as i32).max(edge);
                let dy = ((k * y as f64).round() as i32).max(edge);
                let sheets = pages.min(3) as i32 - 1;
                let left = cx - dx / 2 - sheets * px(2);
                let top = cy - dy / 2 - sheets * px(2);
                for i in (0..=sheets).rev() {
                    let off = i * px(4);
                    paint::fill(
                        dc,
                        rect(left + off + px(2), top + off + px(3), dx, dy),
                        0x1f2225,
                    );
                    paint::fill(
                        dc,
                        rect(
                            left + off - edge,
                            top + off - edge,
                            dx + 2 * edge,
                            dy + 2 * edge,
                        ),
                        0x555d63,
                    );
                    paint::fill(
                        dc,
                        rect(left + off, top + off, dx, dy),
                        if i == 0 { paper } else { 0x838990 },
                    );
                }
                let orientation = if x == y {
                    tr(self.l, ["正方形", "正方形", "正方形", "Square", "정사각형"])
                } else if x > y {
                    tr(self.l, ["橫向", "横向", "横長", "Landscape", "가로"])
                } else {
                    tr(self.l, ["直向", "纵向", "縦長", "Portrait", "세로"])
                };
                let mut a = x;
                let mut b = y;
                while b != 0 {
                    (a, b) = (b, a % b);
                }
                let ratio = if (x.max(y) / a) <= 99 {
                    format!("{} : {}", x / a, y / a)
                } else if x > y {
                    format!("{:.2} : 1", x as f64 / y as f64)
                } else {
                    format!("1 : {:.2}", y as f64 / x as f64)
                };
                label(
                    &format!("{orientation}   {ratio}"),
                    rect(r.left, r.bottom - px(29), w, px(20)),
                    0xb4dce3,
                );
            } else {
                label("—", r, 0xb4bdc6);
            }
        } else {
            paint::boxy(dc, r, border, px(7));
            paint::boxy(dc, inset, if pressed { 0x1d252e } else { 0x32363d }, px(6));
            if id == PAPER {
                let pad = px(5);
                let size = height - 2 * pad;
                paint::boxy(
                    dc,
                    rect(r.left + pad, r.top + pad, size, size),
                    paper,
                    px(4),
                );
                inset.left += size;
                label(&format!("#{paper:06X}"), inset, 0xe0e5ea);
            } else {
                let line = |x1, y1, x2, y2| {
                    paint::line(
                        dc,
                        cx + px(x1),
                        cy + px(y1),
                        cx + px(x2),
                        cy + px(y2),
                        0xc4dce2,
                        px(2),
                    )
                };
                if id == SWAP {
                    for side in [-1, 1] {
                        line(4 * side, -10 * side, 4 * side, 10 * side);
                        line(4 * side, 10 * side, 0, 6 * side);
                        line(4 * side, 10 * side, 8 * side, 6 * side);
                    }
                } else {
                    line(-5, -2, 0, 3);
                    line(0, 3, 5, -2);
                }
            }
        }
        if save != 0 {
            RestoreDC(dc, save);
        }
    }
}
pub(super) unsafe fn draw_edit_frame(dc: HDC, mut r: RECT, focus: bool) {
    let border = (r.bottom / 28).max(1);
    let radius = (r.bottom / 5).max(2);
    paint::fill(dc, r, 0x383838);
    paint::boxy(dc, r, if focus { 0x8bc9de } else { 0x595e64 }, radius);
    InflateRect(&mut r, -border, -border);
    paint::boxy(dc, r, 0x282828, radius - 1);
}
// Native single-line EDIT controls keep their caret, IME, selection and undo.
// Restrict the custom frame to these four fields.
pub(super) unsafe extern "system" fn number_frame(
    h: HWND,
    m: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    match m {
        WM_NCCALCSIZE if l != 0 => {
            let r = &mut *(l as *mut RECT);
            let dpi = GetDpiForWindow(h).max(96) as i32;
            let pad = (7 * dpi / 96).min((r.right - r.left) / 4);
            let mut tm = TEXTMETRICW::default();
            let dc = GetDC(h);
            let old = SelectObject(dc, SendMessageW(h, WM_GETFONT, 0, 0) as _);
            GetTextMetricsW(dc, &mut tm);
            SelectObject(dc, old);
            ReleaseDC(h, dc);
            let v = ((r.bottom - r.top - tm.tmHeight - 2) / 2).max(0);
            InflateRect(r, -pad, -v);
            return 0;
        }
        WM_NCPAINT => {
            let dc = GetWindowDC(h);
            if !dc.is_null() {
                let mut full = RECT::default();
                let mut inner = RECT::default();
                GetWindowRect(h, &mut full);
                GetClientRect(h, &mut inner);
                MapWindowPoints(h, null_mut(), (&raw mut inner).cast(), 2);
                let saved = SaveDC(dc);
                ExcludeClipRect(
                    dc,
                    inner.left - full.left,
                    inner.top - full.top,
                    inner.right - full.left,
                    inner.bottom - full.top,
                );
                draw_edit_frame(
                    dc,
                    rect(0, 0, full.right - full.left, full.bottom - full.top),
                    GetFocus() == h,
                );
                RestoreDC(dc, saved);
                ReleaseDC(h, dc);
            }
            return 0;
        }
        WM_NCDESTROY => {
            RemoveWindowSubclass(h, Some(number_frame), id);
        }
        _ => {}
    }
    DefSubclassProc(h, m, w, l)
}
