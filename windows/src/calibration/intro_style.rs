//! Shared dialog units and owner-drawn native controls for first launch.
use super::*;
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_DISABLED, ODS_FOCUS, ODS_SELECTED};

pub(crate) const BG: u32 = 0x383838;
pub(crate) const CARD: u32 = 0x282828;
pub(crate) const ACCENT: u32 = 0x77d6dc;
pub(crate) const TEXT: u32 = 0xf4f5f6;
pub(crate) const MUTED: u32 = 0xbec5c8;

pub(crate) unsafe fn area(h: HWND, [x, y, w, b]: [u16; 4]) -> RECT {
    let mut r = rect(x.into(), y.into(), w.into(), b.into());
    MapDialogRect(h, &mut r);
    r
}

pub(crate) unsafe fn px(h: HWND, units: i32) -> i32 {
    let mut r = rect(0, 0, 0, units);
    MapDialogRect(h, &mut r);
    r.bottom
}

pub(crate) unsafe fn heading(h: HWND, dc: HDC, title: &str, step: u8) {
    let saved = SaveDC(dc);
    SetBkMode(dc, TRANSPARENT as i32);
    let tag = area(h, [16, 13, 36, 17]);
    paint::boxy(dc, tag, 0x263e41, px(h, 6));
    label(
        dc,
        tag,
        &format!("{step} / 2"),
        ACCENT,
        px(h, 8),
        true,
        true,
    );
    label(
        dc,
        area(h, [60, 10, 278, 24]),
        title,
        TEXT,
        px(h, 13),
        true,
        false,
    );
    RestoreDC(dc, saved);
}

pub(crate) fn button(f: &mut Form, id: i32, bounds: [u16; 4], text: &str) {
    f.control(0x80, id, BS_OWNERDRAW as u32 | WS_TABSTOP, bounds, text);
}

pub(crate) unsafe fn draw_button(h: HWND, l: LPARAM, primary: bool, selected: bool) {
    draw_choice(h, l, primary, selected, None);
}

pub(super) unsafe fn draw_choice(
    h: HWND,
    l: LPARAM,
    primary: bool,
    selected: bool,
    swatch: Option<&Profile>,
) {
    let item = &*(l as *const DRAWITEMSTRUCT);
    let dc = item.hDC;
    let saved = SaveDC(dc);
    let mut bounds = item.rcItem;
    let disabled = item.itemState & ODS_DISABLED != 0;
    let focused = item.itemState & ODS_FOCUS != 0;
    let pressed = item.itemState & ODS_SELECTED != 0;
    let (bg, fg) = if disabled {
        (0x323232, 0x909598)
    } else if primary {
        (if pressed { 0x60b7bd } else { ACCENT }, 0x10282b)
    } else if selected {
        (if pressed { 0x213c40 } else { 0x254649 }, ACCENT)
    } else {
        (if pressed { CARD } else { 0x484848 }, TEXT)
    };
    fill(dc, bounds, BG);
    let radius = px(h, 5);
    if (focused || selected) && !disabled {
        paint::boxy(dc, bounds, if focused { TEXT } else { ACCENT }, radius);
        let inset = if focused { px(h, 1) } else { 1 };
        InflateRect(&mut bounds, -inset, -inset);
    }
    paint::boxy(dc, bounds, bg, radius);
    if let Some(profile) = swatch {
        let w = bounds.right - bounds.left;
        let b = bounds.bottom - bounds.top;
        let middle = bounds.top + b / 2;
        let mut edge = Vec::with_capacity(98);
        for i in 0..=96 {
            let t = (48 - (48i32 - i).abs()) as f32 / 48.;
            let force = (t * std::f32::consts::PI).sin().max(0.) * 0.72;
            let half = 0.5 + profile.pressure(force) * b as f32 * 0.16;
            let wave = (t * 5.8).sin() * b as f32 * 0.11;
            edge.push(POINT {
                x: bounds.left + (w as f32 * (0.08 + 0.39 * t)).round() as i32,
                y: middle + (wave + if i > 48 { half } else { -half }).round() as i32,
            });
        }
        let brush = CreateSolidBrush(paint::cr(fg));
        let old = SelectObject(dc, brush);
        let pen = SelectObject(dc, GetStockObject(NULL_PEN));
        Polygon(dc, edge.as_ptr(), edge.len() as i32);
        SelectObject(dc, pen);
        SelectObject(dc, old);
        DeleteObject(brush);
        bounds.left += w / 2;
    }
    SetBkMode(dc, TRANSPARENT as i32);
    let text = publishing::value(h, item.CtlID as i32);
    label(dc, bounds, &text, fg, px(h, 8), primary || selected, true);
    RestoreDC(dc, saved);
}
