//! Native Windows workspace. The logical layout is shared by painting and hit testing.
use super::icons::icon;
use super::*;
mod aids;
mod lasso;
pub(crate) mod dark;
mod effects;
mod flats;
pub(crate) mod pan;
pub(crate) mod view_cache;
const PAPER: u32 = 0xfafafd;
const BAR: u32 = 0xf2f3f8;
const SPACE: u32 = 0xdde0e7;
const RULE: u32 = 0xdde0ea;
const TEXT: u32 = 0x22283a;
const MUTED: u32 = 0x646d82;
const ACC: u32 = 0x554fd0;
const LITE: u32 = 0xe9e8fc;
const WHITE: u32 = 0xffffff;
pub(super) fn cr(c: u32) -> u32 {
    (c & 0xff00) | ((c & 255) << 16) | (c >> 16)
}
pub(super) fn hex([r, g, b]: Rgb) -> u32 {
    (r as u32) << 16 | (g as u32) << 8 | b as u32
}
pub(super) unsafe fn fill(dc: HDC, r: RECT, c: u32) {
    let brush = CreateSolidBrush(cr(c));
    FillRect(dc, &r, brush);
    DeleteObject(brush);
}
pub(super) unsafe fn boxy(dc: HDC, r: RECT, c: u32, round: i32) {
    let brush = CreateSolidBrush(cr(c));
    let old = SelectObject(dc, brush);
    let pen = SelectObject(dc, GetStockObject(NULL_PEN));
    RoundRect(dc, r.left, r.top, r.right, r.bottom, round, round);
    SelectObject(dc, pen);
    SelectObject(dc, old);
    DeleteObject(brush);
}
pub(super) unsafe fn label_font(face: &str, size: i32, bold: bool) -> HFONT {
    CreateFontW(
        -size,
        0,
        0,
        0,
        if bold { 650 } else { 400 },
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        0,
        0,
        CLEARTYPE_QUALITY as u32,
        0,
        wide(face).as_ptr(),
    )
}
pub(super) unsafe fn label(
    dc: HDC,
    area: RECT,
    s: &str,
    c: u32,
    size: i32,
    bold: bool,
    center: bool,
) {
    let face = if s.is_ascii() { "Segoe UI" } else { crate::menu_skin::ui_font() };
    draw_label(dc, area, s, c, label_font(face, size, bold), center);
}
pub(super) unsafe fn draw_label(dc: HDC, area: RECT, s: &str, c: u32, font: HFONT, center: bool) {
    let old = SelectObject(dc, font);
    SetTextColor(dc, cr(c));
    let mut r = area;
    DrawTextW(
        dc,
        wide(s).as_ptr(),
        -1,
        &mut r,
        DT_VCENTER
            | DT_SINGLELINE
            | DT_END_ELLIPSIS
            | DT_NOPREFIX
            | if center { DT_CENTER } else { 0 },
    );
    SelectObject(dc, old);
    DeleteObject(font);
}
unsafe fn rule(dc: HDC, x: i32, y: i32, w: i32) {
    fill(dc, rect(x, y, w, 1), RULE)
}
unsafe fn disabled_mask(dc: HDC, x: i32, y: i32) {
    line(dc, x - 7, y - 7, x + 8, y + 8, 0xe56060, 2);
    line(dc, x + 7, y - 7, x - 8, y + 8, 0xe56060, 2);
}

pub(super) unsafe fn line(dc: HDC, x: i32, y: i32, u: i32, v: i32, color: u32, stroke: i32) {
    let pen = CreatePen(PS_SOLID, stroke, cr(color));
    let old = SelectObject(dc, pen);
    MoveToEx(dc, x, y, null_mut());
    LineTo(dc, u, v);
    SelectObject(dc, old);
    DeleteObject(pen);
}
pub(super) unsafe fn ring(dc: HDC, r: RECT, color: u32, stroke: i32) {
    let pen = CreatePen(PS_SOLID, stroke, cr(color));
    let old = SelectObject(dc, pen);
    let brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
    Ellipse(dc, r.left, r.top, r.right, r.bottom);
    SelectObject(dc, old);
    SelectObject(dc, brush);
    DeleteObject(pen);
}
pub(super) unsafe fn dib(
    dc: HDC,
    area: RECT,
    w: i32,
    h: i32,
    ptr: *const std::ffi::c_void,
    smooth: bool,
) {
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as _;
    info.bmiHeader.biWidth = w;
    info.bmiHeader.biHeight = -h;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    info.bmiHeader.biCompression = BI_RGB;
    SetStretchBltMode(dc, if smooth { HALFTONE } else { COLORONCOLOR });
    SetBrushOrgEx(dc, 0, 0, null_mut());
    StretchDIBits(
        dc,
        area.left,
        area.top,
        area.right - area.left,
        area.bottom - area.top,
        0,
        0,
        w,
        h,
        ptr,
        &info,
        DIB_RGB_COLORS,
        SRCCOPY,
    );
}
unsafe fn logo(dc: HDC) {
    let shades = [
        0x4d59cb, 0x6e58d8, 0xae65ce, 0xeb788f, 0xe8a059, 0x6aba9b, 0x2c98ae, 0x417fcf,
    ];
    let n = 32usize;
    let mut pixels = vec![0u32; n * n];
    for y in 0..n {
        for x in 0..n {
            let (mut rr, mut gg, mut bb) = (0, 0, 0);
            for sy in 0..4 {
                for sx in 0..4 {
                    let dx = x as f32 + sx as f32 * 0.25 - 15.9;
                    let dy = y as f32 + sy as f32 * 0.25 - 15.9;
                    let r = dx.hypot(dy);
                    let theta = dy.atan2(dx) + std::f32::consts::PI;
                    let a = (theta * 4. / std::f32::consts::PI + r * 0.063) % 8.;
                    let color = if r > 14.5 || r < 5.6 || a.fract() < 0.043 {
                        PAPER
                    } else {
                        shades[a.floor() as usize]
                    };
                    rr += (color >> 16) & 255;
                    gg += (color >> 8) & 255;
                    bb += color & 255
                }
            }
            pixels[y * n + x] = ((rr / 16) << 16) | ((gg / 16) << 8) | (bb / 16)
        }
    }
    dib(
        dc,
        rect(12, 6, 32, 32),
        32,
        32,
        pixels.as_ptr().cast(),
        false,
    );
    label(dc, rect(49, 0, 101, 43), "Irism", TEXT, 17, true, false);
}
unsafe fn slider(a: &App, dc: HDC, r: RECT, kind: Slider) {
    let l = a.work.lang();
    let b = a.work.brush;
    let w = r.right - r.left;
    let (name, text, f) = match kind {
        Slider::Diameter if a.work.cleanup_brush_strength().is_some() => (
            migration::tr(l, ["筆徑", "笔径", "サイズ", "Size", "크기"]),
            format!("{} px", b.diameter),
            ((b.diameter - 1.) / 255.).clamp(0., 1.).sqrt(),
        ),
        Slider::Opacity if a.work.cleanup_brush_strength().is_some() => (
            a.local_strength_title(),
            format!("{}%", a.smart_strength()),
            a.smart_strength() as f32 / 100.,
        ),
        Slider::Diameter => (
            l.text("尺寸", "サイズ", "Size"),
            format!("{} px", b.diameter),
            ((b.diameter - 1.) / 511.).clamp(0., 1.).sqrt(),
        ),
        Slider::Opacity => (
            l.text("不透明度", "不透明度", "Opacity"),
            format!("{:.0}%", b.opacity as f32 / 2.55),
            b.opacity as f32 / 255.,
        ),
        Slider::Steady => (
            l.text("防手震", "手ブレ補正", "Stabilize"),
            format!("{:.0}%", a.work.dynamics.stabilizer * 100.),
            a.work.dynamics.stabilizer,
        ),
        Slider::Layer => (
            l.text("不透明度", "不透明度", "Opacity"),
            format!("{:.0}%", a.layer_preview() as f32 / 2.55),
            a.layer_preview() as f32 / 255.,
        ),
        _ => return,
    };
    label(
        dc,
        rect(r.left, r.top, w - 40, 19),
        name,
        MUTED,
        12,
        false,
        false,
    );
    label(
        dc,
        rect(r.right - 54, r.top, 54, 19),
        &text,
        TEXT,
        12,
        true,
        true,
    );
    let y = r.bottom - 8;
    let width = ((w - 2) as f32 * f).round() as i32;
    boxy(dc, rect(r.left, y, w, 4), 0xd3d6e2, 4);
    boxy(dc, rect(r.left, y, width.max(1), 4), ACC, 4);
    boxy(dc, rect(r.left + width - 4, y - 3, 10, 10), ACC, 11);
    boxy(dc, rect(r.left + width - 1, y, 4, 4), WHITE, 5)
}
unsafe fn field(a: &App, dc: HDC, r: RECT, hue: bool) {
    dark::device::field(a, dc, r, hue)
}
unsafe fn tone_icon(dc: HDC, x: i32, y: i32, fg: u32, bg: u32) {
    let mut pixels = [0u32; 32 * 32];
    for (i, c) in pixels.iter_mut().enumerate() {
        let dx = (i % 32) as f32 - 15.5;
        let dy = (i / 32) as f32 - 15.5;
        let distance = dx.hypot(dy);
        let coverage = ((13.5 - distance).clamp(0., 1.)
            - if dx + dy > 0. {
                (11.5 - distance).clamp(0., 1.)
            } else {
                0.
            })
        .clamp(0., 1.);
        for shift in [0, 8, 16] {
            let a = ((bg >> shift) & 255) as f32;
            let b = ((fg >> shift) & 255) as f32;
            *c |= ((a + (b - a) * coverage).round() as u32) << shift;
        }
    }
    dib(
        dc,
        rect(x, y, 32, 32),
        32,
        32,
        pixels.as_ptr().cast(),
        false,
    )
}
unsafe fn outside_badge(dc: HDC, x: i32, y: i32) {
    let area = rect(x, y, 16, 16);
    boxy(dc, area, 0x253344, 4);
    icon(dc, area, "layer.outside", 0xc5e2ff, 0x253344, 15);
}
unsafe fn row(a: &App, dc: HDC, r: RECT, i: usize, hover: bool) {
    let d = a.work.doc();
    let info = d.info(i).unwrap();
    let selected = a.work.e.layer_selected(i);
    let bg = if selected {
        LITE
    } else if hover {
        BAR
    } else {
        PAPER
    };
    let fg = if !d.visible(i) {
        0x8e96a7
    } else if selected {
        ACC
    } else {
        TEXT
    };
    let x = r.left;
    let y = r.top;
    let w = r.right - x;
    boxy(dc, r, bg, 8);
    if i == d.active() {
        boxy(dc, rect(x, y + 5, 3, 32), ACC, 3)
    }
    icon(
        dc,
        rect(x + 3, y, 29, 42),
        if info.hidden { "hidden" } else { "eye" },
        if selected { ACC } else { MUTED },
        bg,
        19,
    );
    let left = x + 36 + (d.depth(i) as i32 * 10).min(60);
    if info.clip {
        fill(dc, rect(left - 5, y + 7, 2, 28), 0xa475bb)
    }
    if info.kind == Kind::Group {
        icon(dc, rect(left, y, 33, 42), "layer.group", fg, bg, 23)
    } else if info.kind == Kind::Adjustment {
        tone_icon(dc, left, y + 5, fg, bg)
    } else {
        let n = 32;
        let mut pixels = [0u32; 32 * 32];
        let scale = d.width().max(d.height()) as f32 / 32.;
        for sy in 0..n {
            for sx in 0..n {
                let dx = (sx as f32 - 15.5) * scale + d.width() as f32 * 0.5;
                let dy = (sy as f32 - 15.5) * scale + d.height() as f32 * 0.5;
                let paper = if ((sy / 4 + sx / 4) & 1) == 0 {
                    255u8
                } else {
                    225
                };
                let rgb = if dx < 0. || dy < 0. || dx >= d.width() as f32 || dy >= d.height() as f32
                {
                    0xd9dce6
                } else {
                    let c = d.pixel(i, dx as usize, dy as usize);
                    let a = c[3] as u32;
                    hex(std::array::from_fn(|k| {
                        ((paper as u32 * (255 - a) + c[k] as u32 * a + 127) / 255) as u8
                    }))
                };
                pixels[sy * 32 + sx] = rgb
            }
        }
        fill(
            dc,
            rect(left - 1, y + 4, 34, 34),
            if selected { ACC } else { RULE },
        );
        dib(
            dc,
            rect(left, y + 5, 32, 32),
            32,
            32,
            pixels.as_ptr().cast(),
            false,
        )
    }
    if d.layer_has_off_canvas(i) {
        outside_badge(dc, left + 19, y + 24);
    }
    let tw = w - (left - x) - 44 - i32::from(info.mask) * 31 - i32::from(info.locked) * 20;
    let flag = if sampling::marked(a, i) { 17 } else { 0 };
    if flag > 0 {
        icon(dc, rect(left + 42, y + 1, flag, 22), "layer.sampling", 0x916018, bg, 16);
    }
    label(
        dc,
        rect(left + 42 + flag, y + 1, tw - flag, 22),
        &a.work.glaze_label(i),
        fg,
        13,
        selected,
        false,
    );
    let mut meta = format!(
        "{}   {:.0}%",
        d.blend_title(i, a.work.lang()),
        info.opacity as f32 / 2.55
    );
    if info.role != Role::Artwork {
        meta.push_str(a.work.lang().text("  ·  不輸出", "  ·  参照", "  ·  Ref"))
    }
    label(
        dc,
        rect(left + 42, y + 20, tw, 19),
        &meta,
        MUTED,
        11,
        false,
        false,
    );
    if info.locked {
        icon(
            dc,
            rect(r.right - 25 - 32 * i32::from(info.mask), y, 21, 42),
            "layer.lock",
            MUTED,
            bg,
            16,
        )
    }
    if info.mask {
        icon(
            dc,
            rect(r.right - 32, y, 28, 42),
            "mask.edit",
            if i == d.active() && a.work.e.target() == Target::Mask {
                ACC
            } else if info.mask_enabled {
                TEXT
            } else {
                0x9a9faa
            },
            bg,
            21,
        );
        if !info.mask_enabled {
            disabled_mask(dc, r.right - 18, y + 21);
        }
    }
}
unsafe fn controls(a: &App, dc: HDC) {
    let l = a.work.lang();
    let doc = a.work.doc();
    let panel = a.right();
    let layer = doc.current();
    let w = a.w;
    fill(dc, rect(0, 0, w, 44), PAPER);
    rule(dc, 0, 43, w);
    logo(dc);
    fill(dc, rect(0, 44, w, 43), BAR);
    rule(dc, 0, 87, w);
    fill(dc, rect(0, HEADER, RAIL, a.h - HEADER), PAPER);
    fill(dc, rect(panel, HEADER, PANEL, a.h - HEADER), PAPER);
    fill(dc, rect(panel, HEADER, 1, a.h - HEADER), RULE);
    rule(dc, panel + 12, 296, PANEL - 24);
    rule(dc, panel + 12, 405, PANEL - 24);
    sampling::paint_source(dc, a, selection_tools::controls::compact(a).1);
    for (r, what) in a.layout() {
        if sampling::is_control(what) {
            continue;
        }
        if matches!(what, Click::Cmd("desk.guide.toggle")) && r.top == 6 {
            let on = a.guide_enabled();
            let over = a.hover.is_some_and(|(x, y)| hit(r, x, y));
            boxy(dc, r, if on {ACC} else if over {0xe7e9f0} else {BAR}, 7);
            label(dc, r, a.composition_title(r.right - r.left), if on {WHITE} else {TEXT}, 12, on, true);
            continue;
        }
        if matches!(what, Click::Menu("guide")) || matches!(what, Click::Cmd(k) if k.starts_with("desk.guide.")) {
            continue;
        }
        let x = r.left;
        let y = r.top;
        let width = r.right - r.left;
        let height = r.bottom - r.top;
        let hover = a.hover.is_some_and(|(x, y)| hit(r, x, y));
        let active = match what {
            Click::Tool(t) => t == a.brush_group(),
            Click::Cmd(key) => match key {
                key if key.starts_with("bucket.") => subtools::bucket::selected(a, key),
                key if key.starts_with("sel.lasso.") => a.work.lasso_mode().command() == key,
                "layer.alpha" => layer.alpha_lock,
                "layer.clip" => layer.clip,
                "layer.lock" => layer.locked,
                "mask.edit" => a.work.e.target() == Target::Mask,
                "view.flip" => a.work.mirror_x,
                _ => false,
            },
            _ => false,
        };
        let mut bg = if active {
            0xe5e3ff
        } else if hover {
            0xe7e9f0
        } else if (44..HEADER).contains(&r.top) {
            BAR
        } else {
            PAPER
        };
        let fg = if active { ACC } else { TEXT };
        match what {
            Click::Menu(id) => {
                if TOP.contains(&id) {
                    let t = match id {
                        "file" => l.text("檔案", "ファイル", "File"),
                        "edit" => l.text("編輯", "編集", "Edit"),
                        "canvas" => l.text("畫布", "画像", "Canvas"),
                        "layer" => l.text("圖層", "レイヤー", "Layer"),
                        "select" => l.text("選取", "選択", "Select"),
                        "filter" => l.text("濾鏡", "フィルター", "Filter"),
                        "view" => l.text("檢視", "表示", "View"),
                        "pages" => l.text("頁面", "ページ", "Pages"),
                        "aids" => l.text("輔助", "支援", "Assist"),
                        _ => l.text("設定", "設定", "Settings"),
                    };
                    if hover {
                        boxy(dc, r, bg, 9)
                    }
                    label(
                        dc,
                        r,
                        t,
                        TEXT,
                        if r.top >= HEADER { 15 } else { 14 },
                        r.top >= HEADER,
                        true,
                    );
                    if id == "layer" && r.top >= HEADER {
                        label(
                            dc,
                            rect(x + width - 4, y, 35, height),
                            &doc.layer_count().to_string(),
                            MUTED,
                            12,
                            false,
                            true,
                        )
                    }
                } else if id == "color" {
                    label(
                        dc,
                        r,
                        l.text("顏色", "カラー", "Colour"),
                        TEXT,
                        15,
                        true,
                        true,
                    );
                    icon(dc, rect(x + 60, y, 17, height), "arrow", MUTED, bg, 14)
                } else if id == "pages" {
                } else {
                    let title = match id {
                        "brush" | "comic" => a.work.brush_title(),
                        "select" => a.work.tool.title(l),
                        "tools" => l.text("全部工具", "全ツール", "All tools"),
                        "favorites" => l.text("常用筆刷", "お気に入り", "Favourites"),
                        "blend" => doc.blend_title(doc.active(), l),
                        _ => "",
                    };
                    let sample = id == "brush" && a.work.tool.paints();
                    let left = if id == "blend" {
                        10
                    } else if sample {
                        61
                    } else {
                        34
                    };
                    if !hover {
                        bg = WHITE
                    }
                    boxy(dc, r, bg, 8);
                    if sample {
                        dark::current_stroke(a, dc, rect(x + 5, y + (height - 14) / 2, 52, 14))
                    } else if id != "blend" {
                        icon(
                            dc,
                            rect(x + 6, y, 24, height),
                            match id {
                                "tools" => "tools",
                                "favorites" => "star",
                                _ => a.work.tool.code(),
                            },
                            ACC,
                            bg,
                            18,
                        )
                    }
                    label(
                        dc,
                        rect(x + left, y, width - left - 17, height),
                        title,
                        TEXT,
                        13,
                        id == "brush",
                        false,
                    );
                    icon(
                        dc,
                        rect(r.right - 22, y, 20, height),
                        "arrow",
                        MUTED,
                        bg,
                        14,
                    )
                }
            }
            Click::Tool(tool) => {
                boxy(dc, r, bg, 9);
                icon(
                    dc,
                    r,
                    tool.code(),
                    if active { ACC } else { 0x41495d },
                    bg,
                    21,
                );
                if active {
                    fill(dc, rect(0, y + 6, 3, height - 12), ACC)
                }
            }
            Click::Cmd(key) => match key {
                key if key.starts_with("combine.") => selection_tools::controls::draw(a,dc,r,key,hover),
                key if key.starts_with("comic.") => {
                    boxy(dc, r, if hover { bg } else { WHITE }, 8);
                    label(dc, r, &a.comic_label(key), TEXT, 13, false, true);
                }
                "device" => (),
                "file.export" => {
                    boxy(dc, r, if hover { 0x433aa8 } else { ACC }, 10);
                    label(
                        dc,
                        r,
                        l.text("匯出  ▾", "書き出し", "Export"),
                        WHITE,
                        14,
                        true,
                        true,
                    )
                }
                "color.fg" => {
                    boxy(dc, r, BAR, 8);
                    label(dc, r, &hex_color(a.work.brush.rgb), TEXT, 13, true, true)
                }
                "color.bg" => {
                    boxy(dc, rect(x + 12, y + 7, 23, 23), RULE, 4);
                    boxy(dc, rect(x + 13, y + 8, 21, 21), hex(a.work.bg), 4);
                    boxy(dc, rect(x, y, 25, 24), PAPER, 5);
                    boxy(dc, rect(x + 1, y + 1, 23, 22), hex(a.work.brush.rgb), 4)
                }
                "view.actual" => {
                    boxy(dc, r, bg, 6);
                    label(dc, r, "1:1", TEXT, 13, true, true)
                }
                "layer.sampling" => {
                    let marked = sampling::marked(a, doc.active());
                    let bg = if marked { 0xf6e9c8 } else { bg };
                    boxy(dc, r, bg, 7);
                    icon(dc, r, key, if marked || hover { 0x916018 } else { fg }, bg, 19);
                }
                _ => {
                    let disabled = key == "undo" && !a.work.e.can_undo()
                        || key == "redo" && !a.work.e.can_redo();
                    boxy(dc, r, bg, 7);
                    icon(
                        dc,
                        r,
                        key,
                        if disabled { 0xb8bdc9 } else { fg },
                        bg,
                        if key.starts_with("layer.") { 18 } else { 19 },
                    );
                }
            },
            Click::Swatch(i) => {
                let c = a.work.prefs.swatches[i];
                let border = if a.work.brush.rgb == c {
                    ACC
                } else if c == [255; 3] {
                    RULE
                } else {
                    PAPER
                };
                boxy(dc, r, border, 6);
                boxy(dc, rect(x + 1, y + 1, width - 2, height - 2), hex(c), 5)
            }
            Click::Slider(s) => slider(a, dc, r, s),
            Click::Sv => field(a, dc, r, false),
            Click::Hue => field(a, dc, r, true),
            Click::Layer(i) => row(a, dc, r, i, hover),
            _ => (),
        }
    }
    a.draw_panel_bar(dc, Pane::Layers, &a.dock());
}

unsafe fn footer(a: &App, dc: HDC) {
    let l = a.work.lang();
    let d = a.work.doc();
    let y = a.h - STATUS;
    let input = a.input_mode.label_for(a.tablet.is_some(), l);
    let pressure = a.meter.label_for(matches!(a.drag, Drag::Draw | Drag::Liquify), l);
    let mut info = format!(
        "{} × {}   ·   {:.1}%",
        d.width(),
        d.height(),
        a.scale() * a.dpi as f32 / 0.96
    );
    if a.work.angle.abs() > 0.1 {
        info.push_str(&format!("   {:.0}°", a.work.angle))
    }
    let mut status = if a.work.e.quick_mask() {
        l.text(
            "快速蒙版　畫筆加選、橡皮擦減選，再按快速蒙版套用，Esc 取消",
            "クイックマスク　ペンで追加、消しゴムで削除。再選択で確定、Esc で中止",
            "Quick mask · Paint to add, erase to remove. Toggle to apply, Esc to cancel.",
        )
        .to_string()
    } else if let Some(activity) = a.assistance.label(l) {
        activity
    } else if let Some(hint) = a.work.repair_hint() {
        hint.to_owned()
    } else if a.work.preview != Preview::Normal {
        a.work.preview.title(l).to_string()
    } else {
        a.status.clone()
    };
    if let Some((x, y)) = a.hover
        && !a.in_view(x, y)
        && a.drag == Drag::Idle
    {
        for (r, what) in a.layout() {
            if hit(r, x, y) {
                let id = match what {
                    Click::Tool(t) | Click::SubTool(t) => {
                        status = t.title(l).into();
                        break;
                    }
                    Click::LibraryBrush(id) => {
                        if let Some(entry) = a.shelf.entry(id) {
                            status.clone_from(&entry.name);
                        }
                        break;
                    }
                    Click::Layer(i) if a.painter() && x >= r.left + 32 => {
                        // The status line can show names that a narrow dock elides.
                        if let Some(layer) = d.info(i) {
                            status = format!("{}   ·   {}   {:.0}%", a.work.glaze_label(i),
                                d.blend_title(i, l), layer.opacity as f32 / 2.55);
                        }
                        break;
                    }
                    Click::Cmd(s) => s,
                    Click::Slider(Slider::Diameter) => "brush.size",
                    Click::Slider(Slider::Steady) => "brush.stabilize",
                    Click::Slider(Slider::Opacity) => "brush.alpha",
                    Click::Slider(Slider::Flow) => "brush.flow",
                    Click::Slider(Slider::Pressure) => "brush.pressure",
                    Click::Slider(Slider::Hard) => "brush.hard",
                    Click::Slider(Slider::Spacing) => "brush.space",
                    Click::Slider(Slider::Layer) => "layer.opacity",
                    _ => break,
                };
                if let Some(item) = a
                    .work
                    .menus()
                    .into_iter()
                    .flat_map(|m| m.items)
                    .find(|i| i.key == id)
                {
                    status = format!("{}   {}", item.title, item.shortcut)
                }
                break;
            }
        }
    }
    if let Some((x, y)) = a.hover
        && a.drag == Drag::Idle
        && let Some(key) = a.launcher_hit(x, y)
        && let Some(item) = a
            .work
            .menus()
            .into_iter()
            .flat_map(|m| m.items)
            .find(|i| i.key == key)
    {
        status = format!("{}   {}", item.title, item.shortcut)
    }
    if let Some(rec) = &a.flow.recording {
        status = format!("● {}   ·   {} / 64", rec.name, rec.actions.len());
    }
    let detail = if let Some(job) = a.assistance.label(l) {
        job
    } else if a.work.gamut_warning_visible() {
        a.gamut_status()
    } else if let Some(flat) = a.work.flat_status() {
        flat.into()
    } else if a.w > 1120 && (!a.painter() || !a.flow.tabs) {
        format!("{}  ·  {}", a.title, status)
    } else {
        status
    };
    if a.painter() {
        return dark::status_bar(a, dc, input, &pressure, &info, &detail);
    }
    fill(dc, rect(0, y, a.w, STATUS), 0x2a3043);
    label(dc, rect(10, y, 125, STATUS), input, 0xe0dcff, 13, true, true);
    label(dc, rect(144, y, 182, STATUS), &pressure, 0xf0f1fa, 13, false, false);
    label(dc, rect(326, y, 213, STATUS), &info, 0xe6eafb, 12, false, false);
    label(
        dc,
        rect(539, y, a.w - 687, STATUS),
        &detail,
        0xd3dcf7,
        12,
        false,
        true,
    );
    label(
        dc,
        rect(a.w - 140, y, 133, STATUS),
        &format!(
            "{}   {} / {}   ▾",
            l.text("頁面", "ページ", "Page"),
            d.page_index() + 1,
            d.page_count()
        ),
        WHITE,
        13,
        true,
        true,
    )
}
unsafe fn overlay(a: &App, dc: HDC) {
    if a.transform_ui.is_some() {
        a.transform_overlay(dc);
        return;
    }
    let proj = a.projection();
    flats::guides(a, dc);
    let map = |pt: [f32; 2]| proj.project(pt);
    let seg = |a: [f32; 2], b: [f32; 2]| {
        let (x, y) = map(a);
        let (u, v) = map(b);
        line(dc, x, y, u, v, 0x272c3d, 2);
        line(dc, x, y, u, v, WHITE, 1)
    };
    let selection = a.work.e.selection().filter(|_| a.selection_border());
    if let Some(s) = selection.filter(|s| s.is_rectangle()) {
        let [l, t, r, b] = s.bounds().map(|v| v as f32);
        seg([l, t], [r, t]);
        seg([r, t], [r, b]);
        seg([r, b], [l, b]);
        seg([l, b], [l, t]);
    } else if let Some(s) = selection {
        // Trace the half-coverage contour rather than the pixel staircase.
        // Retain sub-pixel intersections until projecting into the viewport.
        let [l,t,r,b]=s.bounds();
        let a=proj.area;
        let corners=[(a.left,a.top),(a.right,a.top),(a.left,a.bottom),(a.right,a.bottom)]
            .map(|(x,y)|proj.unproject(x as f32,y as f32));
        let step=(0.8/proj.scale).floor().clamp(1.,1024.) as i32;
        let range=|i:usize,lo:usize,hi:usize|{
            let min=corners.iter().map(|v|v[i].floor()as i32).min().unwrap();
            let max=corners.iter().map(|v|v[i].ceil()as i32).max().unwrap();
            let start=(lo as i32).max(min-step);
            let end=(hi as i32).min(max+step);
            let mut axis=vec![start-step];
            if start<end{axis.extend((start..end).step_by(step as usize));axis.push(end);}
            axis
        };
        let xs=range(0,l,r);
        let ys=range(1,t,b);
        let mut above=vec![0;xs.len()];
        let mut row=above.clone();
        let mut points=Vec::<POINT>::with_capacity(8192);
        let flush=|points:&mut Vec<POINT>|{
            if points.is_empty(){return;}
            lasso::stroke(dc,points,true);
            points.clear();
        };
        for (j,&y) in ys.iter().enumerate(){
            for (c,&x) in row.iter_mut().zip(&xs){*c=s.sample(x as usize,y as usize);}
            if j>0{
                for i in 1..xs.len(){
                    let val=[above[i-1],above[i],row[i],row[i-1]];
                    let mask=val.map(|c|c>=128);
                    if mask==[mask[0];4]{continue;}
                    let px=[xs[i-1],xs[i],xs[i],xs[i-1]];
                    let py=[ys[j-1],ys[j-1],y,y];
                    for k in 0..4{
                        let q=(k+1)%4;
                        if mask[k]==mask[q]{continue;}
                        let t=(127.5-val[k]as f32)/(val[q]as f32-val[k]as f32);
                        let f=|v:[i32;4]|v[k]as f32+0.5+(v[q]-v[k])as f32*t;
                        let (x,y)=map([f(px),f(py)]);
                        points.push(POINT{x,y});
                        if points.len()==8192 {flush(&mut points);}
                    }
                }
            }
            std::mem::swap(&mut above,&mut row);
        }
        flush(&mut points);
    }
    if a.liquify.is_some() {
        a.liquify_overlay(dc);
        return;
    }
    if a.work.tool.comic()
        && a.comic_handles(&seg, |pt| {
            let (x, y) = map(pt);
            if a.in_view(x, y) {
                fill(dc, rect(x - 4, y - 4, 9, 9), 0x264767);
                fill(dc, rect(x - 3, y - 3, 7, 7), WHITE);
                fill(dc, rect(x - 2, y - 2, 5, 5), 0x468bbb);
            }
        })
    {
        return;
    }
    if let Some((tool, first, last, pts)) = a.work.gesture() {
        let (ax, ay) = map(first);
        let (bx, by) = map(last);
        if tool == Tool::Line && a.work.cleanup_brush_strength().is_some() {
            for pair in pts.windows(2) {
                seg(pair[0], pair[1]);
            }
            let d = (a.work.brush.diameter.min(256.) * a.scale()).round().clamp(3., 1024.) as i32;
            ring(dc, rect(bx - d / 2, by - d / 2, d, d), ACC, 1);
            return;
        }
        if tool == Tool::Line
            && let Some(repair) = a.work.line_repair()
        {
            let d = (a.work.brush.diameter * a.scale()).round().clamp(5., 1024.) as i32;
            match repair {
                LineRepair::Trim => ring(dc, rect(ax - 5, ay - 5, 11, 11), ACC, 1),
                LineRepair::Push => {
                    seg(first, last);
                    ring(dc, rect(bx - d / 2, by - d / 2, d, d), ACC, 1);
                }
                _ => {
                    for pair in pts.windows(2) {
                        seg(pair[0], pair[1]);
                    }
                    ring(dc, rect(bx - d / 2, by - d / 2, d, d), ACC, 1);
                }
            }
            return;
        }
        match tool {
            Tool::Lasso if !a.drawing_lasso() => lasso::path(a, dc),
            Tool::Lasso => (),
            Tool::Rect | Tool::Box | Tool::Move | Tool::Frame | Tool::Text => {
                let (p, q) = if tool == Tool::Move {
                    let [l, t, r, b] = a.work.e.selection().map_or(
                        [0, 0, a.work.doc().width(), a.work.doc().height()],
                        Selection::bounds,
                    );
                    let dx = last[0] - first[0];
                    let dy = last[1] - first[1];
                    (
                        [l as f32 + dx, t as f32 + dy],
                        [r as f32 + dx, b as f32 + dy],
                    )
                } else {
                    (first, last)
                };
                seg(p, [q[0], p[1]]);
                seg(p, [p[0], q[1]]);
                seg(q, [p[0], q[1]]);
                seg(q, [q[0], p[1]])
            }
            Tool::Balloon => {
                let path = a.balloon_preview(first, last);
                for (p, q) in path.iter().zip(path.iter().cycle().skip(1)) {
                    seg(*p, *q);
                }
            }
            Tool::Tail | Tool::Split | Tool::SpeedLines | Tool::FocusLines => {
                seg(first, last);
                if tool == Tool::FocusLines {
                    let r = ((bx - ax) as f32).hypot((by - ay) as f32).min(50000.) as i32;
                    ring(dc, rect(ax - r, ay - r, r * 2, r * 2), ACC, 1);
                }
            }
            Tool::Ellipse | Tool::Oval => {
                let at = |i: usize| {
                    let (s, c) = (std::f32::consts::TAU * i as f32 / 100.).sin_cos();
                    [
                        first[0] + (last[0] - first[0]) * (1. + c) * 0.5,
                        first[1] + (last[1] - first[1]) * (1. + s) * 0.5,
                    ]
                };
                for i in 0..100 {
                    seg(at(i), at(i + 1))
                }
            }
            Tool::Line if pts.len()>2 => {
                let width=(a.work.brush.diameter*a.scale()).round().clamp(1.,32.)as i32;
                for pair in pts.windows(2){let (x,y)=map(pair[0]);let (u,v)=map(pair[1]);line(dc,x,y,u,v,hex(a.work.brush.rgb),width);}
            }
            Tool::Line | Tool::Gradient | Tool::Radial => {
                line(
                    dc,
                    ax,
                    ay,
                    bx,
                    by,
                    hex(a.work.brush.rgb),
                    (a.work.brush.diameter * a.scale()).round().clamp(1., 32.) as i32,
                );
                ring(dc, rect(bx - 3, by - 3, 7, 7), ACC, 1)
            }
            _ => (),
        }
    }
}
unsafe fn draw_rotated(a: &App, dc: HDC) {
    let proj = a.projection();
    let density = a.dpi as f32 / 96.;
    let physical = |v: i32| (v as f32 * density).round() as i32;
    let left = physical(proj.area.left);
    let top = physical(proj.area.top);
    let w = physical(proj.area.right) - left;
    let h = physical(proj.area.bottom) - top;
    if w <= 0 || h <= 0 {
        return;
    }
    let mut pixels = vec![if a.painter() { dark::DESK } else { SPACE }; (w * h) as usize];
    let at =
        |x: i32, y: i32| proj.unproject((x as f32 + 0.5) / density, (y as f32 + 0.5) / density);
    let p = at(left, top);
    let q = at(left + w, top);
    let t = at(left, top + h);
    let (dx, dy) = ((q[0] - p[0]) / w as f32, (q[1] - p[1]) / w as f32);
    let (ex, ey) = ((t[0] - p[0]) / h as f32, (t[1] - p[1]) / h as f32);
    let (source,size,divisor)=a.display_level(dx.hypot(dy));
    DisplayView {
        pixels:source,
        preview: a.transform_pixels(),
        size,
        origin: [p[0]/divisor,p[1]/divisor],
        step_x: [dx/divisor, dy/divisor],
        step_y: [ex/divisor, ey/divisor],
        desk: if a.painter() { dark::DESK } else { SPACE },
    }
    .rasterize(&mut pixels, w as usize);
    let saved = SaveDC(dc);
    SetMapMode(dc, MM_TEXT);
    dib(
        dc,
        rect(left, top, w, h),
        w,
        h,
        pixels.as_ptr().cast(),
        false,
    );
    RestoreDC(dc, saved);
}
// BeginPaint consumes the update region. Retain its exact shape when drawing
// an active stroke into the clean backing bitmap so that moving the pen does
// not re-stretch the whole canvas or invalidate the contents under the rim.
struct Damage(HRGN);
impl Damage {
    unsafe fn save(hw: HWND) -> Option<Self> {
        let region = Self(CreateRectRgn(0, 0, 0, 0));
        if region.0.is_null() || GetUpdateRgn(hw, region.0, 0) <= 1 {
            return None;
        }
        Some(region)
    }
}
impl Drop for Damage {
    fn drop(&mut self) {
        unsafe {
            if !self.0.is_null() {
                DeleteObject(self.0);
            }
        }
    }
}
pub(super) unsafe fn draw(a: &mut App, hw: HWND) {
    crate::menu_skin::set_theme(a.painter(),a.work.lang());
    let damage = if a.drag == Drag::Liquify || a.drag == Drag::Draw && a.work.is_brushing() {
        Damage::save(hw)
    } else {
        None
    };
    let mut ps = PAINTSTRUCT::default();
    let screen = BeginPaint(hw, &mut ps);
    draw_frame(a, hw, screen, &ps, damage.as_ref());
    EndPaint(hw, &ps);
}

// One compositor and GDI path for the desktop and the opt-in offscreen
// benchmark. Only the destination DC and the source of damage differ.
unsafe fn draw_frame(
    a: &mut App, hw: HWND, screen: HDC, ps: &PAINTSTRUCT, damage: Option<&Damage>,
) -> (bool, bool) {
    // Hover updates in the information panel do not need to redraw the canvas.
    if a.painter()
        && !a.focus
        && !a.spaces.current.hidden.contains(&Pane::Info)
        && let Some(r) = a.info_pixels()
        && EqualRect(&r, &ps.rcPaint) != 0
    {
        let saved = SaveDC(screen);
        SetMapMode(screen, MM_ANISOTROPIC);
        SetWindowExtEx(screen, 96, 96, null_mut());
        SetViewportExtEx(screen, a.dpi, a.dpi, null_mut());
        SetBkMode(screen, TRANSPARENT as i32);
        dark::floating_panel(a, screen, Pane::Info);
        RestoreDC(screen, saved);
        return (false, false);
    }
    let mut r = RECT::default();
    GetClientRect(hw, &mut r);
    if r.right <= 0 || r.bottom <= 0 || a.w <= 0 || a.h <= 0 {
        return (false, false);
    }
    let resize = a
        .tip
        .frame
        .as_ref()
        .is_none_or(|f| f.w != r.right || f.h != r.bottom);
    if resize {
        a.tip.frame = pointer_preview::Frame::allocate(screen, r.right, r.bottom);
        a.tip.old = None;
    }
    let dc = a.tip.frame.as_ref().map_or(screen, |f| f.dc);
    let drag_lasso = a.drawing_lasso();
    let viewport = a.pan_rect();
    if drag_lasso && !resize && dc != screen && EqualRect(&viewport, &ps.rcPaint) != 0
        && a.work.e.dirty_bounds().is_none() && a.same_lasso_view()
        && lasso::preview(a, dc, screen, viewport, true)
    {
        return (false, false);
    }
    a.navigation.lasso = None;
    let original = SaveDC(dc);
    let moving=a.pan_preview.get_mut().begin(matches!(a.drag, Drag::Pan(..))) && a.drag==Drag::Idle && !a.home.active;
    let view=a.pan_rect();
    let partial=moving && !resize && dc!=screen && EqualRect(&view,&ps.rcPaint)!=0;
    let camera=a.moving_camera(resize) && !partial;
    if partial {
        IntersectClipRect(dc,view.left,view.top,view.right,view.bottom);
    }
    let live = !resize
        && a.work.angle == 0.
        && !a.work.mirror_x
        && !a.work.view.mirror_y
        && ps.rcPaint.top > 0
        && ps.rcPaint.right <= a.right() * a.dpi / 96
        && damage.is_some_and(|r| SelectClipRgn(dc, r.0) > 1);
    SetMapMode(dc, MM_ANISOTROPIC);
    SetWindowExtEx(dc, 96, 96, null_mut());
    SetViewportExtEx(dc, a.dpi, a.dpi, null_mut());
    SetBkMode(dc, TRANSPARENT as i32);
    if !live {
        fill(
            dc,
            if camera {rect(a.left(),a.top(),a.right()-a.left(),a.bottom()-a.top())}else{rect(0,0,a.w+2,a.h+2)},
            if a.painter() { dark::DESK } else { SPACE },
        )
    }
    let saved = SaveDC(dc);
    IntersectClipRect(dc, a.left(), a.top(), a.right(), a.bottom());
    let proj = a.projection();
    let area = proj.area;
    let canvas = SaveDC(dc);
    IntersectClipRect(dc, area.left, area.top, area.right, area.bottom);
    let (x, y, cw, ch) = a.frame();
    let dirty=(a.drag==Drag::Draw).then(||a.work.e.dirty_bounds()).flatten();
    let updated_count=match a.liquify_or_live_render() {
        Ok(n)=>n,
        Err(error)=>{
            a.status = error.to_string();
            a.work.e.invalidate();
            a.work.e.render(&mut a.screen, true);
            usize::MAX
        }
    };
    let updated=updated_count!=0;
    a.refresh_transform();
    a.secondary_changed(updated);
    let diameter=96./(proj.scale*a.dpi as f32);
    a.prepare_reduction(dirty,updated_count,diameter);
    if a.work.angle == 0. && !a.work.mirror_x && !a.work.view.mirror_y {
        if !live {
            fill(
                dc,
                rect(x - 2, y - 1, cw + 4, ch + 5),
                if a.painter() { 0x36373a } else { 0xd6d9e0 },
            );
            fill(
                dc,
                rect(x - 1, y - 1, cw + 2, ch + 3),
                if a.painter() { 0x28282a } else { 0xc9cdd6 },
            )
        }
        let physical = SaveDC(dc);
        SetMapMode(dc, MM_TEXT);
        let dst = proj.frame(a.dpi as f32 / 96.);
        let (area, pixels, width, height, divisor) = if let Some(preview) = a.transform_pixels() {
            let [l, t, r, b] = preview.area();
            let (left, top) = a.project([l as f32, t as f32]);
            let (right, bottom) = a.project([r as f32, b as f32]);
            let (pixels, w, h) = preview.surface();
            let device = |v: i32| (v as f64 * a.dpi as f64 / 96.).round() as i32;
            (
                rect(
                    device(left),
                    device(top),
                    device(right) - device(left),
                    device(bottom) - device(top),
                ),
                pixels,
                w,
                h,
                1.,
            )
        } else {
            let (p,[sw,sh],divisor)=a.display_level(diameter);
            (dst,p,sw,sh,divisor)
        };
        let smooth = (area.right - area.left) < width as i32
                || (area.bottom - area.top) < height as i32
                || ((area.right - area.left) < 5 * width as i32
                    && ((area.right - area.left) % width as i32 != 0
                        || (area.bottom - area.top) % height as i32 != 0));
        if !(moving || matches!(a.drag,Drag::Pan(..))) || a.transform_ui.is_some() || a.liquify.is_some() || a.shapes.reviewing()
            || a.inline_active() || !std::ptr::eq(a.reference_screen(),a.screen.as_slice())
            || !a.pan_preview.borrow_mut().draw(a,dc,area,smooth,updated) {
            a.display_bitmap(dc,area,pixels,[width,height],smooth,divisor);
        }
        RestoreDC(dc, physical);
    } else {
        draw_rotated(a, dc)
    }
    aids::marks(a, dc, &proj);
    overlay(a, dc);
    a.polygon_overlay(dc);
    a.vector_overlay(dc);
    a.direct_overlay(dc);
    if a.inline_active() {
        a.inline_bar(dc);
    } else if a.shapes.reviewing() {
        a.shape_overlay(dc);
    } else if a.liquify.is_none() {
        aids::launcher(a, dc);
    }
    RestoreDC(dc, canvas);
    if !live && !a.focus {
        aids::rails(a, dc, &proj);
    }
    RestoreDC(dc, saved);
    if !a.focus && !partial {
        if !live {
            if camera {
                dark::navigation(a,dc);
            } else if a.painter() {
                dark::controls(a, dc)
            } else {
                controls(a, dc)
            }
            if !camera{a.paint_guide(dc);}
            a.paint_documents(dc);
        }
        footer(a, dc)
    }
    RestoreDC(dc, original);
    if drag_lasso {
        lasso::save(a, dc, screen, viewport);
        lasso::preview(a, dc, screen, viewport, false);
    }
    if dc != screen {
        BitBlt(screen, 0, 0, r.right, r.bottom, dc, 0, 0, SRCCOPY);
        a.present_tip(screen);
    }
    if !live
        && std::env::args().any(|v| v == "--smoke-test")
        && let Some(snapshot) = pointer_preview::Frame::allocate(screen, r.right, r.bottom)
        && dc != screen
    {
        // The hidden UI test copies only its own off-screen scene. The real
        // backing store always stays free of transient cursor pixels.
        BitBlt(snapshot.dc, 0, 0, r.right, r.bottom, dc, 0, 0, SRCCOPY);
        if let Some(outline) = a.tip_outline() {
            outline.draw(snapshot.dc)
        }
        let (dc, image) = (snapshot.dc, snapshot.bitmap);
        SelectObject(dc, snapshot.previous);
        let mut rgb = vec![0u8; r.right as usize * r.bottom as usize * 4];
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;
        bmi.bmiHeader.biWidth = r.right;
        bmi.bmiHeader.biHeight = -r.bottom;
        if GetDIBits(
            dc,
            image,
            0,
            r.bottom as u32,
            rgb.as_mut_ptr().cast(),
            &mut bmi,
            DIB_RGB_COLORS,
        ) > 0
        {
            let mut bmp = vec![0u8; 54];
            bmp[0..2].copy_from_slice(b"BM");
            for (i, val) in [
                (2, rgb.len() as i32 + 54),
                (10, 54),
                (14, 40),
                (18, r.right),
                (22, -r.bottom),
                (26, 1 + 32 * 65536),
            ] {
                bmp[i..i + 4].copy_from_slice(&val.to_le_bytes())
            }
            bmp.extend_from_slice(&rgb);
            let _ = std::fs::write("target/smoke/frame.bmp", bmp);
        }
    }
    (live, partial)
}
