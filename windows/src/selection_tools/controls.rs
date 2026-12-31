use super::*;
use crate::paint::{boxy, dark, fill, label};

const MODES: [(Combine, &str); 4] = [
    (Combine::Replace, "combine.0"),
    (Combine::Add, "combine.1"),
    (Combine::Subtract, "combine.2"),
    (Combine::Intersect, "combine.3"),
];

pub(crate) fn hint(l: Lang, id: &str) -> Option<(&'static str, &'static str)> {
    Some(match id {
        "combine.0" => (
            tr(l, ["重選", "重选", "新規", "Replace", "새 선택"]),
            tr(
                l,
                [
                    "建立新選區",
                    "创建新选区",
                    "新しく選択",
                    "Start a new selection",
                    "새 선택 영역 만들기",
                ],
            ),
        ),
        "combine.1" => (
            tr(l, ["加選", "加选", "追加", "Add", "추가"]),
            tr(
                l,
                [
                    "加入選區 · Shift",
                    "添加到选区 · Shift",
                    "選択範囲に追加 · Shift",
                    "Add to selection · Shift",
                    "선택 영역에 추가 · Shift",
                ],
            ),
        ),
        "combine.2" => (
            tr(l, ["減選", "减选", "削除", "Subtract", "빼기"]),
            tr(
                l,
                [
                    "從選區減去 · Alt",
                    "从选区减去 · Alt",
                    "選択範囲から一部削除 · Alt",
                    "Subtract from selection · Alt",
                    "선택 영역에서 빼기 · Alt",
                ],
            ),
        ),
        "combine.3" => (
            tr(l, ["交集", "交集", "共通", "Intersect", "교차"]),
            tr(
                l,
                [
                    "只留重疊處 · Shift+Alt",
                    "只留重叠部分 · Shift+Alt",
                    "選択範囲の共通部分を残す · Shift+Alt",
                    "Keep the overlap · Shift+Alt",
                    "겹치는 부분만 선택 · Shift+Alt",
                ],
            ),
        ),
        _ => return None,
    })
}

pub(crate) fn visible(a: &App) -> bool {
    a.work.tool.selection()
        && !(a.work.tool == Tool::Lasso && a.work.lasso_mode() == LassoMode::Fill)
}

pub(crate) fn buttons(a: &App, area: RECT, out: &mut Vec<Element>) {
    if !visible(a) {
        return;
    }
    let (w, h) = (area.right - area.left, area.bottom - area.top);
    if w < 80 || h < 18 {
        return;
    }
    let cols = if h >= 48 { 2 } else { 4 };
    let rows = 4 / cols;
    for (i, (_, key)) in MODES.into_iter().enumerate() {
        let (x, y) = (i as i32 % cols, i as i32 / cols);
        let r = RECT {
            left: area.left + w * x / cols,
            right: area.left + w * (x + 1) / cols - 2,
            top: area.top + h * y / rows,
            bottom: area.top + h * (y + 1) / rows - 2,
        };
        out.push((r, Click::Cmd(key)));
    }
}

pub(crate) fn strip(r: RECT) -> RECT {
    let space = r.bottom - r.top - 30;
    let height = if space >= 60 { 60 } else { space.min(30) };
    rect(r.left + 6, r.top + 26, r.right - r.left - 10, height)
}

// Wand sampling stays below the combination buttons, including in floating panels.
pub(crate) fn sampler(mut r: RECT) -> RECT {
    r.top = strip(r).bottom - 24;
    r
}
pub(crate) fn sources(r: RECT) -> RECT {
    let r = sampler(r);
    rect(
        r.left + 8,
        r.top + 26,
        r.right - r.left - 16,
        30.min(r.bottom - r.top - 30),
    )
}
pub(crate) fn compact(a: &App) -> (RECT, RECT) {
    let mut modes = sampling::light_area(a);
    let mut sources = modes;
    if a.work.tool == Tool::Wand {
        sources.right = sources.left + ((sources.right - sources.left) * 2 / 5).clamp(116, 196);
        modes.left = sources.right + 5;
    }
    (modes, sources)
}

pub(crate) unsafe fn draw(a: &App, dc: HDC, r: RECT, key: &str, hover: bool) {
    let Some((mode, _)) = MODES.into_iter().find(|(_, id)| *id == key) else {
        return;
    };
    let name = hint(a.work.lang(), key).unwrap().0;
    let active = a.work.combine == mode;
    let (bg, fg) = if a.painter() {
        if active {
            (dark::SELECT, dark::ACTIVE)
        } else {
            (if hover { 0x4a4e53 } else { 0x25272a }, dark::INK)
        }
    } else if active {
        (0x554fd0, 0xffffff)
    } else {
        (if hover { 0xe9e8fc } else { 0xffffff }, 0x22283a)
    };
    boxy(dc, r, bg, 4);
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let text_width = if name.is_ascii() {
        name.len() as i32 * 7
    } else {
        name.chars().count() as i32 * 13
    };
    let show_text = w >= text_width + 6;
    let glyph = !show_text || w >= text_width + 27;
    if glyph {
        let x = r.left
            + if show_text {
                (w - text_width - 20) / 2
            } else {
                (w - 15) / 2
            };
        let y = r.top + (h - 15) / 2;
        let square = |x, y| {
            fill(dc, rect(x, y, 10, 10), fg);
            fill(dc, rect(x + 1, y + 1, 8, 8), bg);
        };
        match mode {
            Combine::Replace => fill(dc, rect(x + 2, y + 2, 11, 11), fg),
            Combine::Add => {
                fill(dc, rect(x, y, 10, 10), fg);
                fill(dc, rect(x + 5, y + 5, 10, 10), fg);
            }
            Combine::Subtract => {
                fill(dc, rect(x, y, 10, 10), fg);
                fill(dc, rect(x + 4, y + 4, 11, 11), bg);
                square(x + 5, y + 5);
            }
            Combine::Intersect => {
                square(x, y);
                square(x + 5, y + 5);
                fill(dc, rect(x + 5, y + 5, 5, 5), fg);
            }
        }
    }
    if show_text {
        let inset = if glyph { 20 } else { 0 };
        label(
            dc,
            rect(r.left + inset, r.top, w - inset, h),
            name,
            fg,
            12,
            active,
            true,
        );
    }
    if active {
        fill(dc, rect(r.left + 3, r.bottom - 2, w - 6, 2), fg);
    }
}
