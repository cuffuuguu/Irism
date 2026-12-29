//! Dark workspace controls shared by the docked and native floating views.
use super::*;
use crate::colors_panel::{
    BLANK, Control, GRID, MixMode, PAD_SIDE, cell, channel_max, channel_name,
};

unsafe fn outline(dc: HDC, r: RECT) {
    stroke_rect(dc, r, STROKE);
    if r.right - r.left > 3 && r.bottom - r.top > 3 {
        stroke_rect(
            dc,
            rect(
                r.left + 1,
                r.top + 1,
                r.right - r.left - 2,
                r.bottom - r.top - 2,
            ),
            WHITE,
        );
    }
}

unsafe fn info(a: &App, dc: HDC, r: RECT) {
    let l = a.work.lang();
    let doc = a.work.doc();
    let w = r.right - r.left;
    let h = r.bottom - r.top;
    let sample = a.cursor_rgb();
    let c = sample.map_or(a.work.brush.rgb, |(_, _, c)| c);
    let [hh, s, v] = rgb_hsv(c);
    let step = (h / 6).clamp(14, 22);
    let row = |i, text: &str, color| {
        let y = r.top + i * step;
        if y + step <= r.bottom {
            let dx = if i == 1 { step + 2 } else { 2 };
            label(
                dc,
                rect(r.left + dx, y, w - dx, step),
                text,
                color,
                if w < 135 { 11 } else { 12 },
                false,
                false,
            );
        }
    };
    let coordinates = sample.map_or_else(
        || l.text("目前顏色", "描画色", "Drawing colour").to_string(),
        |(x, y, _)| format!("X {x}   Y {y}"),
    );
    row(0, &coordinates, DIM);
    fill(
        dc,
        rect(r.left + 2, r.top + step + 1, step - 2, step - 2),
        hex(c),
    );
    row(1, &hex_color(c), INK);
    row(2, &format!("R {}   G {}   B {}", c[0], c[1], c[2]), INK);
    row(
        3,
        &format!("H {:.0}   S {:.0}   V {:.0}", hh, s * 100., v * 100.),
        INK,
    );
    row(4, &format!("{} × {} px", doc.width(), doc.height()), DIM);
    row(
        5,
        &format!(
            "{} dpi   ·   {:.1}%",
            doc.settings().dpi,
            a.scale() * a.dpi as f32 / 96. * 100.
        ),
        DIM,
    );
    row(6, &doc.settings().profile_name, DIM);
}

pub(super) unsafe fn paint(a: &App, dc: HDC, r: RECT, control: Control, over: bool) {
    use Control::*;
    let (x, y, w, h) = (r.left, r.top, r.right - r.left, r.bottom - r.top);
    let l = a.work.lang();
    let settings = &a.spaces.colors;
    let state = &a.colors;
    let active = match control {
        Model(hsv) => settings.hsv == hsv,
        Mode(mode) => state.pad.mode == mode,
        Pan => !state.sample_view,
        Sample => state.sample_view,
        _ => false,
    };
    let bg = if active {
        SELECT
    } else if over {
        HOVER
    } else {
        TOOLBAR
    };
    let text = |s: &str| {
        fill(dc, r, bg);
        label(dc, r, s, if active { WHITE } else { INK }, 12, active, true);
    };
    let glyph = |id: &str, enabled: bool| {
        fill(dc, r, bg);
        icon(dc, r, id, if enabled { INK } else { SHADE }, bg, 16);
    };
    match control {
        Model(hsv) => text(if hsv { "HSV" } else { "RGB" }),
        Track(i) => {
            label(
                dc,
                rect(x - 15, y, 14, h),
                channel_name(i),
                INK,
                12,
                false,
                true,
            );
            let track = rect(x, y + (h - 12) / 2, w, 12);
            let pixels: Vec<u32> = (0..w)
                .map(|n| hex(a.channel_gradient(i, n as f32 / (w - 1).max(1) as f32)))
                .collect();
            dib(dc, track, w, 1, pixels.as_ptr().cast(), false);
            stroke_rect(dc, track, STROKE);
            let cursor = (a.channel_value(i) / channel_max(i) * (w - 1) as f32).round() as i32;
            outline(dc, rect(x + cursor - 2, track.top - 2, 5, 16));
        }
        Number(i) => text(&format!("{:.0}", a.channel_value(i))),
        Hex => {
            text(&hex_color(a.work.brush.rgb));
            let chip = rect(x + 3, y + 3, 19, h - 6);
            fill(dc, chip, hex(a.work.brush.rgb));
            stroke_rect(dc, chip, STROKE);
        }
        Anchor(i) => {
            fill(dc, r, bg);
            let left = i % 2 == 0;
            let swatch = rect(if left { x + 2 } else { r.right - 22 }, y + 2, 20, h - 4);
            fill(dc, swatch, hex(settings.anchors[i]));
            stroke_rect(dc, swatch, STROKE);
            label(
                dc,
                rect(if left { x + 23 } else { x }, y, w - 23, h),
                l.text("設色", "設定", "Set"),
                DIM,
                11,
                false,
                true,
            );
        }
        Grid(nearby) => {
            for row in 0..GRID {
                for col in 0..GRID {
                    let area = cell(r, col, row, GRID, GRID);
                    let c = a.grid_color(nearby, col, row);
                    fill(dc, area, hex(c));
                    if (nearby && row == GRID / 2 && col == GRID / 2)
                        || (!nearby && a.work.brush.rgb == c)
                        || a.hover.is_some_and(|(x, y)| hit(area, x, y))
                    {
                        outline(dc, area);
                    }
                }
            }
        }
        Axes => {
            let (u, v) = settings.neighbors();
            text(&format!(
                "{} / {} ▾",
                channel_name(u + 3),
                channel_name(v + 3)
            ));
        }
        Span => text(
            [
                l.text("小", "小", "Fine"),
                l.text("中", "中", "Mid"),
                l.text("大", "大", "Wide"),
            ][settings.span],
        ),
        History => {
            let (cols, rows, first, _) = a.history_layout(r);
            if settings.history.is_empty() {
                label(
                    dc,
                    r,
                    l.text("尚未選色", "履歴なし", "No colours yet"),
                    DIM,
                    12,
                    false,
                    true,
                );
            }
            for (i, &c) in settings
                .history
                .iter()
                .skip(first * cols as usize)
                .take((rows * cols) as usize)
                .enumerate()
            {
                let tile = cell(r, i as i32 % cols, i as i32 / cols, cols, rows);
                fill(dc, tile, hex(c));
                if c == a.work.brush.rgb || a.hover.is_some_and(|(u, v)| hit(tile, u, v)) {
                    outline(dc, tile);
                }
            }
        }
        HistoryClear => text(&format!(
            "{}   ·   {}",
            l.text("清除記錄", "履歴を消去", "Clear history"),
            settings.history.len()
        )),
        Mode(mode) => {
            let (id, name) = match mode {
                MixMode::Paint => ("water", l.text("上色", "描画", "Paint")),
                MixMode::Smear => ("smudge", l.text("混色", "混色", "Blend")),
                MixMode::Pick => ("pick", l.text("取色", "取得", "Pick")),
            };
            if w < 39 {
                glyph(id, true);
            } else {
                text(name);
            }
        }
        Pad => {
            if state.pad.pixels.is_empty() {
                fill(dc, r, BLANK);
            } else {
                dib(
                    dc,
                    r,
                    PAD_SIDE,
                    PAD_SIDE,
                    state.pad.pixels.as_ptr().cast(),
                    false,
                );
            }
            if state.pad.mode != MixMode::Pick
                && let Some((u, v)) = a.hover
                && hit(r, u, v)
            {
                let size = (settings.diameter as i32 * w / PAD_SIDE).max(3);
                let saved = SaveDC(dc);
                IntersectClipRect(dc, x, y, r.right, r.bottom);
                ring(dc, rect(u - size / 2, v - size / 2, size, size), STROKE, 1);
                RestoreDC(dc, saved);
            }
        }
        Diameter => {
            fill(dc, r, CAP);
            let n = (settings.diameter as i32 - 4) * w / 124;
            fill(dc, rect(x, y, n, h), SELECT);
            label(
                dc,
                r,
                &format!("{}   {}", l.text("尺寸", "太さ", "Size"), settings.diameter),
                INK,
                11,
                false,
                true,
            );
        }
        MixUndo => glyph("undo", state.pad.can_undo()),
        MixClear => glyph("layer.remove", !state.pad.pixels.is_empty()),
        Load => {
            let load = l.text("載入參考圖…", "画像を開く…", "Open image…");
            if let Some(image) = &state.reference {
                let view = crate::colors_panel::view_area(a.dock().area(Pane::SubView));
                let frame = image.frame(view);
                let scale = (frame.right - frame.left) as f32 / image.width as f32;
                let title = if w < 150 {
                    l.text("載入…", "開く…", "Open…")
                } else {
                    load
                };
                text(&format!("{title}  {:.1}%", scale * 100.));
            } else {
                text(load);
            }
        }
        Remove => glyph("layer.remove", state.reference.is_some()),
        View => {
            fill(dc, r, CAP);
            if let Some(image) = &state.reference {
                let frame = image.frame(r);
                let saved = SaveDC(dc);
                IntersectClipRect(dc, x, y, r.right, r.bottom);
                dib(
                    dc,
                    frame,
                    image.width,
                    image.height,
                    image.bgra.as_ptr().cast(),
                    frame.right - frame.left < image.width,
                );
                RestoreDC(dc, saved);
            } else {
                icon(dc, r, "file.open", if over { INK } else { SHADE }, CAP, 27);
            }
        }
        Pan => glyph("pan", true),
        Sample => glyph("pick", true),
        Zoom(zoom_in) => glyph(
            if zoom_in { "view.in" } else { "view.out" },
            state.reference.is_some(),
        ),
        Fit => glyph("view.fit", state.reference.is_some()),
        Info => info(a, dc, r),
        Float(_) => text(l.text("浮動顯示", "フロート表示", "Float panel")),
    }
}
