//! Painter workspace for tablet users. Side panels keep the same tool state
//! and editing engine as the compact layout.
use super::*;
mod colors;
pub(crate) mod device;

use crate::migration::tr;
use std::{cell::RefCell, collections::HashMap};
pub(super) const DESK: u32 = 0x4a4b4d;
// Match the matte baked into both circular picker rasters.
const WHEEL_BG: u32 = 0x3c3d40;
const WHEEL_LINE: u32 = 0x26272a;
const BG: u32 = 0x333538;
const FIELD: u32 = 0x25272a;
const CAP: u32 = 0x282a2d;
const TOOLBAR: u32 = 0x383a3e;
const STROKE: u32 = 0x1f2023;
const RULE_DARK: u32 = 0x515459;
const HOVER: u32 = 0x4a4e53;
pub(crate) const SELECT: u32 = 0x37545e;
pub(crate) const ACTIVE: u32 = 0x8edce5;
pub(crate) const INK: u32 = 0xe5e7e9;
pub(crate) const DIM: u32 = 0xc0c5cb;
const SHADE: u32 = 0xa4abb2;
const TICK: u32 = 0x82b5c2;
pub(crate) const HEADER_BG: u32 = 0x2d2f32;
fn face(s: &str) -> &'static str {
    if s.is_ascii() || s.chars().all(|c| c <= '\u{ff}' || matches!(c, '–' | '…' | '•')) {
        "Segoe UI"
    } else if s.chars().any(|c| ('가'..='힣').contains(&c)) {
        "Malgun Gothic"
    } else if s.chars().any(|c| ('ぁ'..='ヿ').contains(&c)) {
        "Yu Gothic UI"
    } else {
        "Microsoft JhengHei UI"
    }
}
unsafe fn label(dc: HDC, area: RECT, s: &str, c: u32, size: i32, bold: bool, center: bool) {
    draw_label(dc, area, s, c, label_font(face(s), size, bold), center);
}
fn local_face(l: Lang, s: &str) -> &'static str {
    // Kanji-only captions must use the same Japanese metrics and glyph
    // variants as captions containing kana, including at fractional DPI.
    if l == Lang::Ja && s.chars().any(|c| ('\u{3000}'..='\u{9fff}').contains(&c)) {
        "Yu Gothic UI"
    } else {
        face(s)
    }
}
unsafe fn local_label(
    l: Lang, dc: HDC, area: RECT, s: &str, c: u32, size: i32, bold: bool, center: bool,
) {
    draw_label(dc, area, s, c, label_font(local_face(l, s), size, bold), center);
}
type Strokes = HashMap<String, Vec<u32>>;
thread_local! {static SAMPLES:RefCell<Strokes>=RefCell::new(HashMap::new());}
thread_local! {
    static CURRENT:RefCell<(BrushSwatch,Vec<u8>)>=RefCell::new((BrushSwatch::default(), Vec::new()));
}
pub(crate) unsafe fn current_stroke(a: &App, dc: HDC, r: RECT) {
    if r.right <= r.left || r.bottom <= r.top {
        return;
    }
    CURRENT.with(|cell| {
        let mut cache = cell.borrow_mut();
        let (sample, bgra) = &mut *cache;
        let pixels = sample.pixels(&a.work, a.transparent);
        bgra.resize(pixels.len(), 0);
        for (src, dst) in pixels
            .as_chunks::<4>()
            .0
            .iter()
            .zip(bgra.as_chunks_mut::<4>().0)
        {
            dst.copy_from_slice(&[src[2], src[1], src[0], 255]);
        }
        // Keep the stroke readable when the adjacent overflow toggle is
        // showing a localised caption or the property dock is very narrow.
        let mut image = r;
        let height = ((r.right - r.left) / 4).max(12);
        if a.painter() && height < r.bottom - r.top && pixels.len() >= 3 {
            fill(dc, r, hex([pixels[0], pixels[1], pixels[2]]));
            image.top += (r.bottom - r.top - height) / 2;
            image.bottom = image.top + height;
        }
        dib(
            dc,
            image,
            BrushSwatch::WIDTH as i32,
            BrushSwatch::HEIGHT as i32,
            bgra.as_ptr().cast(),
            true,
        )
    })
}
fn swatch(tool: Tool) -> Vec<u32> {
    let mut s = Studio::new(Engine::new(160, 32, 1).unwrap());
    s.choose(tool);
    s.brush.rgb = [255; 3];
    let eraser = tool == Tool::Erase;
    if eraser {
        s.e.fill([255; 4]);
    }
    if matches!(tool, Tool::Smudge | Tool::Blur | Tool::Glaze) {
        s.e.shape(
            Shape::Line,
            [3., 17.],
            [151., 17.],
            Brush {
                diameter: 8.,
                rgb: [173, 176, 182],
                ..Brush::default()
            },
            Dynamics::default(),
        );
    }
    s.brush.diameter = match tool {
        Tool::Pencil => 4.,
        Tool::Airbrush | Tool::Water | Tool::Chalk | Tool::Spray => 20.,
        Tool::Erase => 14.,
        Tool::Marker => 18.,
        Tool::Flat => 22.,
        _ => 11.,
    };
    let at = |n: usize| {
        let t = n as f32 / 80.;
        let angle = t * std::f32::consts::TAU;
        Sample::new(
            7. + t * 145.,
            16. - 7.7 * angle.sin(),
            (angle * 0.5).sin().max(0.03).powf(0.8),
        )
    };
    s.begin(at(0), false, None);
    for i in 1..=80 {
        s.update(at(i))
    }
    s.finish();
    let pixels = s.doc().rgba(false);
    pixels
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| {
            if eraser {
                255 - p[3] as u32
            } else {
                p[3] as u32 * p[0] as u32 / 255
            }
        })
        .collect()
}
unsafe fn stroke(dc: HDC, r: RECT, t: Tool, bg: u32, color: u32) {
    let w = r.right - r.left;
    let h = r.bottom - r.top;
    if w <= 1 || h <= 1 {
        return;
    }
    SAMPLES.with(|samples| {
        let mut cache = samples.borrow_mut();
        let key = format!("{}-{bg}-{color}", t.code());
        if !cache.contains_key(&key) {
            let raw = cache.entry(t.code().into()).or_insert_with(|| swatch(t));
            let tinted = raw
                .iter()
                .map(|&a| {
                    let channel = |s: u32| {
                        let q = ((color >> s) & 255) * a + ((bg >> s) & 255) * (255 - a);
                        ((q + 127) / 255) << s
                    };
                    channel(0) | channel(8) | channel(16)
                })
                .collect();
            cache.insert(key.clone(), tinted);
        }
        dib(dc, r, 160, 32, cache[&key].as_ptr().cast(), true)
    })
}
unsafe fn stroke_rect(dc: HDC, r: RECT, c: u32) {
    let w = r.right - r.left;
    let h = r.bottom - r.top;
    fill(dc, rect(r.left, r.top, w, 1), c);
    fill(dc, rect(r.left, r.bottom - 1, w, 1), c);
    fill(dc, rect(r.left, r.top, 1, h), c);
    fill(dc, rect(r.right - 1, r.top, 1, h), c)
}
fn title(l: Lang, id: &str) -> &'static str {
    match id {
        "file" => l.text("檔案", "ファイル", "File"),
        "edit" => l.text("編輯", "編集", "Edit"),
        "canvas" => l.text("畫布", "キャンバス", "Canvas"),
        "layer" => l.text("圖層", "レイヤー", "Layer"),
        "select" => l.text("選擇範圍", "選択範囲", "Select"),
        "view" => l.text("檢視", "表示", "View"),
        "filter" => l.text("濾鏡", "フィルター", "Filter"),
        "pages" => l.text("頁面", "ページ", "Pages"),
        "settings" => l.text("視窗", "ウィンドウ", "Window"),
        "help" => tr(l, ["說明", "帮助", "ヘルプ", "Help", "도움말"]),
        "aids" => l.text("輔助", "アシスト", "Assist"),
        _ => "",
    }
}
fn access_key(id: &str) -> &'static str {
    match id {
        "file" => "F",
        "edit" => "E",
        "canvas" => "C",
        "layer" => "L",
        "select" => "S",
        "view" => "V",
        "filter" => "I",
        "pages" => "P",
        "settings" => "W",
        _ => "",
    }
}
unsafe fn brush_slider(a: &App, dc: HDC, r: RECT, kind: Slider) {
    let l = a.work.lang();
    let dyns = a.work.dynamics;
    let (name, f) = match kind {
        Slider::Diameter if a.work.cleanup_brush_strength().is_some() => (
            tr(l, ["筆徑", "笔径", "ブラシサイズ", "Size", "크기"]),
            ((a.work.brush.diameter - 1.).max(0.) / 255.).sqrt(),
        ),
        Slider::Opacity if a.work.cleanup_brush_strength().is_some() => (
            a.local_strength_title(), a.smart_strength() as f32 / 100.,
        ),
        Slider::Diameter => (
            l.text("筆刷尺寸", "ブラシサイズ", "Size"),
            ((a.work.brush.diameter - 1.).max(0.) / 511.).sqrt(),
        ),
        Slider::Opacity => (
            l.text("不透明度", "不透明度", "Opacity"),
            a.work.brush.opacity as f32 / 255.,
        ),
        Slider::Steady => (
            l.text("手震修正", "手ブレ補正", "Stabilizer"),
            dyns.stabilizer,
        ),
        Slider::Layer => ("", a.layer_preview() as f32 / 255.),
        Slider::Flow => (l.text("流量", "流量", "Flow"), dyns.flow),
        Slider::Pressure => (
            l.text("濃度筆壓", "筆圧濃度", "Opacity pressure"),
            dyns.opacity_pressure,
        ),
        Slider::Spacing => (l.text("筆尖間距", "間隔", "Spacing"), dyns.spacing),
        Slider::Hard => (l.text("硬度", "硬さ", "Hardness"), dyns.hardness),
    };
    let w = r.right - r.left;
    let h = r.bottom - r.top;
    let layer = kind == Slider::Layer;
    let over = a.hover.is_some_and(|(x, y)| hit(r, x, y));
    let editing = over && a.hover.is_some_and(|(x, _)| x >= r.right - 41);
    let dragging = a.drag == Drag::Slider(kind);
    let text = if kind == Slider::Diameter {
        let diameter = a.work.brush.diameter;
        if diameter.fract() == 0. {
            format!("{diameter:.0}")
        } else if diameter < 10. {
            format!("{diameter:.2}").trim_end_matches('0').trim_end_matches('.').to_owned()
        } else {
            format!("{diameter:.1}")
        }
    } else {
        format!("{:.0}%", f * 100.)
    };
    let ww = w - if layer { 40 } else { 48 };
    let compact = h < 23;
    if !layer {
        let name = match kind {
            Slider::Pressure if ww < 103 => tr(l, ["濃度筆壓", "浓度笔压", "筆圧濃度", "Pressure", "필압"]),
            Slider::Spacing if ww < 84 && l == Lang::Ko => "간격",
            Slider::Diameter if ww < 78 && l == Lang::Ja => "サイズ",
            _ => name,
        };
        local_label(
            l, dc,
            rect(r.left, r.top, w - 42, h - if compact { 3 } else { 7 }),
            name,
            if over || dragging { INK } else { DIM },
            if compact || ww < 87 { 12 } else { 13 },
            false,
            false,
        )
    }
    // The last 41 units open exact numeric input. The track itself follows
    // the same logical travel as App::motion and App::layer_preview.
    let height = (h - 1).min(21);
    let value = rect(r.right - 41 + i32::from(layer) * 5, r.top + (h - height) / 2,
        if layer { 36 } else { 41 }, height);
    boxy(dc, value, if editing { HOVER } else { FIELD }, 5);
    label(dc, value, &text, if dragging || editing { ACTIVE } else { INK }, 12, false, true);
    let y = if layer { r.top + h / 2 } else { r.bottom - if compact { 2 } else { 5 } };
    let thickness = if compact { 2 } else { 3 };
    let travel = (f.clamp(0., 1.) * ww as f32).round() as i32;
    fill(dc, rect(r.left, y - 1, ww, thickness), STROKE);
    fill(dc, rect(r.left, y - 1, travel, thickness),
        if over || dragging { ACTIVE } else { TICK });
    let thumb = if compact { 4 } else { 8 };
    boxy(dc, rect(r.left + travel - 2, y - thumb / 2, 4, thumb), INK, 3);
}
unsafe fn wheel(a: &App, dc: HDC, r: RECT) {
    device::wheel(a, dc, r);
}
unsafe fn navigator(a: &App, dc: HDC, d: &Dock, r: RECT) {
    fill(dc, r, DESK);
    let q = d.nav_paper(a);
    let w = q.right - q.left;
    let h = q.bottom - q.top;
    if w < 1 || h < 1 {
        return;
    }
    let doc = a.work.doc();
    // Downsample once at the actual monitor resolution. Bound the source
    // sent to GDI even for large comic pages and floating navigators.
    if a.screen.len() < doc.width() * doc.height() * 4 { return; }
    let Some(area) = device::bounds(dc, q) else { return };
    let sw = doc.width().min(((area.right - area.left) * 3).min(768) as usize);
    let sh = doc.height().min(((area.bottom - area.top) * 3).min(768) as usize);
    if sw == doc.width() && sh == doc.height() {
        dib(dc, q, sw as i32, sh as i32, a.screen.as_ptr().cast(), true);
    } else {
        let offsets: Vec<_> = (0..sw).map(|x| (2*x + 1) * doc.width() / (2*sw) * 4).collect();
        let mut pixels = Vec::with_capacity(sw * sh * 4);
        for y in 0..sh {
            let row = (2*y + 1) * doc.height() / (2*sh) * doc.width() * 4;
            for &x in &offsets {
                let j = row + x;
                pixels.extend_from_slice(&a.screen[j..j + 4])
            }
        }
        dib(dc, q, sw as i32, sh as i32, pixels.as_ptr().cast(), true);
    }
    let saved = SaveDC(dc);
    IntersectClipRect(dc, q.left, q.top, q.right, q.bottom);
    let area = a.view_area();
    let corners = [
        (area.left, area.top),
        (area.right, area.top),
        (area.right, area.bottom),
        (area.left, area.bottom),
    ]
    .map(|(x, y)| {
        let p = a.point(x as f32, y as f32, 1.);
        (
            q.left + (p.x * w as f32 / doc.width() as f32).round() as i32,
            q.top + (p.y * h as f32 / doc.height() as f32).round() as i32,
        )
    });
    for i in 0..4 {
        let (x, y) = corners[i];
        let (u, v) = corners[(i + 1) % 4];
        line(dc, x, y, u, v, 0xd15d63, 1)
    }
    RestoreDC(dc, saved);
}
unsafe fn layer(a: &App, dc: HDC, r: RECT, i: usize, hover: bool) {
    let doc = a.work.doc();
    let info = doc.info(i).unwrap();
    let selected = a.work.e.layer_selected(i);
    let active = i == doc.active();
    let bg = if selected {
        if active { SELECT } else { 0x394750 }
    } else if hover {
        HOVER
    } else {
        BG
    };
    let fg = if info.hidden { DIM } else { INK };
    let x = r.left;
    let y = r.top;
    fill(dc, r, bg);
    if active {
        fill(dc, rect(x, y + 3, 3, 36), ACTIVE);
    }
    // Visibility owns the first 32 units. Leave room for the name even
    // when a deeply nested layer is in a very narrow floating palette.
    fill(dc, rect(x + 31, y + 8, 1, 26), if selected { 0x52707a } else { RULE_DARK });
    let width = r.right - x;
    let badge = if info.mask && width >= 130 { 40 } else if info.mask || info.locked { 23 } else { 0 };
    let indent = ((width - badge - 124) / 5).clamp(1, 7);
    let dx = x + 38 + doc.depth(i).min(4) as i32 * indent;
    if info.clip {
        fill(dc, rect(dx - 4, y + 7, 2, 29), 0xe797bc)
    }
    let flag = if sampling::marked(a, i) { 17 } else { 0 };
    let thumb = r.right - dx - badge - flag >= 80;
    let outside = doc.layer_has_off_canvas(i);
    icon(
        dc,
        rect(x + 1, y, 31, if !thumb && outside { 24 } else { 42 }),
        if info.hidden { "hidden" } else { "eye" },
        if info.hidden { SHADE } else { fg },
        bg,
        18,
    );
    if thumb {
        layer_thumbnail(dc, doc, i, dx, y, selected, fg, bg);
    }
    if outside {
        outside_badge(dc, if thumb { dx + 19 } else { x + 8 }, y + 24);
    }
    if let Some(rgb) = info.palette_color {
        boxy(dc, rect(x + 26, y + 4, 5, 34), hex(rgb), 3);
    }
    let tx = dx + if thumb { 39 } else { 0 };
    let tw = r.right - tx - badge - 1;
    let mut meta = format!("{:.0}%", info.opacity as f32 / 2.55);
    if tw >= 68 {
        meta.push_str("  ");
        meta.push_str(doc.blend_title(i, a.work.lang()));
    }
    if info.role != Role::Artwork {
        meta.push_str("  ◇");
    }
    if flag > 0 {
        icon(dc, rect(tx, y + 2, flag, 20), "layer.sampling", 0xf2c678, bg, 16);
    }
    local_label(a.work.lang(), dc, rect(tx + flag, y + 2, tw - flag, 20),
        &a.work.glaze_label(i), fg, 13, active, false);
    let position = if info.position_locked { 15 } else { 0 };
    if position > 0 {
        let (cx, cy) = (tx + 6, y + 30);
        ring(dc, rect(cx - 4, cy - 4, 9, 9), 0xf2c678, 1);
        line(dc, cx - 6, cy, cx + 7, cy, 0xf2c678, 1);
        line(dc, cx, cy - 6, cx, cy + 7, 0xf2c678, 1);
    }
    local_label(a.work.lang(), dc, rect(tx + position, y + 21, tw - position, 18), &meta,
        if selected { 0xd2e2e5 } else { SHADE }, 12, false, false);
    if info.mask {
        if info.locked {
            icon(dc, rect(r.right - badge, y + 1, badge, 19), "layer.lock", DIM, bg, 15);
        }
        let offset = if info.locked { 18 } else { 0 };
        icon(
            dc,
            rect(r.right - badge, y + offset, badge, 42 - offset),
            "mask.edit",
            if a.work.e.target() == Target::Mask && active {
                ACTIVE
            } else if !info.mask_enabled {
                SHADE
            } else {
                fg
            },
            bg,
            20,
        );
        if !info.mask_enabled {
            disabled_mask(dc, r.right - badge / 2, y + (42 + offset) / 2);
        }
        if info.mask_unlinked {
            let mark = r.right - badge / 2;
            fill(dc, rect(mark - 7, y + 39, 5, 2), 0xf2c678);
            fill(dc, rect(mark + 2, y + 39, 5, 2), 0xf2c678);
        }
    } else if info.locked {
        icon(dc, rect(r.right - 23, y, 23, 42), "layer.lock", DIM, bg, 16)
    }
}
unsafe fn layer_thumbnail(
    dc: HDC, doc: &Snapshot, i: usize, dx: i32, y: i32, selected: bool, fg: u32, bg: u32,
) {
    let info = doc.info(i).unwrap();
    if info.kind == Kind::Group {
        icon(dc, rect(dx, y, 31, 42), "layer.group", fg, bg, 22)
    } else if info.kind == Kind::Adjustment {
        tone_icon(dc, dx, y + 5, fg, bg)
    } else {
        let n = 32;
        let mut pixels = [0u32; 32 * 32];
        let scale = doc.width().max(doc.height()) as f32 / 32.;
        for sy in 0..n {
            for sx in 0..n {
                let px = (sx as f32 - 15.5) * scale + doc.width() as f32 * 0.5;
                let py = (sy as f32 - 15.5) * scale + doc.height() as f32 * 0.5;
                // Only the transparent matte is muted. White paint stays white.
                let gray = if ((sy / 4 + sx / 4) & 1) == 0 { 224 } else { 178 };
                let val = if px >= 0.
                    && py >= 0.
                    && px < doc.width() as f32
                    && py < doc.height() as f32
                {
                    let c = doc.pixel(i, px as usize, py as usize);
                    hex(std::array::from_fn(|j| {
                        ((c[j] as u32 * c[3] as u32 + gray * (255 - c[3] as u32) + 127) / 255) as u8
                    }))
                } else {
                    0x73767b
                };
                pixels[sy * 32 + sx] = val
            }
        }
        fill(
            dc,
            rect(dx - 1, y + 4, 34, 34),
            if selected { ACTIVE } else { STROKE },
        );
        dib(
            dc,
            rect(dx, y + 5, 32, 32),
            32,
            32,
            pixels.as_ptr().cast(),
            false,
        );
        if info.kind == Kind::Vector {
            let mark = rect(dx + 16, y + 22, 16, 16);
            fill(dc,mark,FIELD);
            icon(dc,mark,"menu.vector",ACTIVE,FIELD,15);
        }
    }
}
pub(super) unsafe fn status_bar(
    a: &App, dc: HDC, input: &str, pressure: &str, info: &str, detail: &str,
) {
    let y = a.h - STATUS;
    let doc = a.work.doc();
    let compact = a.w < 1000;
    let meter_end = if compact { 290 } else { 316 };
    let info_end = meter_end + if compact { 171 } else { 208 };
    let pages = a.w - 140;
    let hot = |r| a.hover.is_some_and(|(x, y)| hit(r, x, y));
    fill(dc, rect(0, y, a.w, STATUS), CAP);
    let source = rect(0, y, 145, STATUS);
    let page = rect(pages, y, 140, STATUS);
    for r in [source, page] {
        if hot(r) {
            fill(dc, r, HOVER);
        }
    }
    for x in [145, meter_end, info_end, pages] {
        fill(dc, rect(x, y + 7, 1, STATUS - 14), RULE_DARK);
    }
    let area = |x, end| rect(x + 6, y, end - x - 12, STATUS);
    local_label(a.work.lang(), dc, area(0, 145), input, INK, 13, false, true);
    let drawing = matches!(a.drag, Drag::Draw | Drag::Liquify);
    local_label(a.work.lang(), dc, area(145, meter_end), pressure,
        if drawing { ACTIVE } else { DIM }, 12, false, true);
    label(dc, area(meter_end, info_end), info, INK, 12, false, true);
    local_label(a.work.lang(), dc, area(info_end + 8, pages), detail, DIM, 12, false, false);
    let page_num = format!("{}   {} / {}", a.work.lang().text("頁面", "ページ", "Page"),
        doc.page_index() + 1, doc.page_count());
    label(dc, area(pages, a.w - 21), &page_num, INK, 13, false, true);
    icon(dc, rect(a.w - 26, y, 17, STATUS), "arrow", DIM, if hot(page) { HOVER } else { CAP }, 15);
}

pub(super) unsafe fn navigation(a:&App,dc:HDC){
    let d=a.dock();
    if let Some(&z)=d.regions.panels.iter().find(|z|z.col.is_some() && z.pane==Pane::Navigator){
        let mut entries=Vec::new();
        d.panel(a,z,&mut entries);
        background(a,dc,&d,z);
        items(a,dc,&d,entries,false);
    }
}
pub(super) unsafe fn controls(a: &App, dc: HDC) {
    let d = a.dock();

    let w = a.w;
    let b = d.bottom;

    fill(dc, rect(0, 0, w, 26), HEADER_BG);
    fill(dc, rect(0, 26, w, 46), STROKE);
    fill(dc, rect(d.left, 53, d.right - d.left, 19), 0x323335);
    fill(dc, rect(d.left, 27, d.right - d.left, 25), TOOLBAR);

    fill(dc, rect(0, 42, DK_RAIL, b - 42), HEADER_BG);
    for col in d.regions.columns.iter().flatten() {
        fill(dc, *col, CAP)
    }
    for z in d.regions.panels.iter().filter(|z| z.col.is_some()) {
        background(a, dc, &d, *z)
    }
    items(a, dc, &d, d.elements(a), false);
    if let Drag::Panel(p, _, _) = a.drag
        && let Some((x, y)) = a.hover
    {
        if let Some(z) = d.regions.zone(x, y) {
            let r = z.rect;
            let y = if y < (r.top + r.bottom) / 2 {
                r.top + 1
            } else {
                r.bottom - 4
            };
            fill(dc, rect(r.left, y, r.right - r.left, 3), ACTIVE)
        } else {
            let r = rect(x - 74, y - 13, 148, 27);
            fill(dc, r, SELECT);
            stroke_rect(dc, r, ACTIVE);
            label(dc, r, p.title(a.work.lang()), INK, 13, false, true)
        }
    }
}
unsafe fn background(a: &App, dc: HDC, d: &Dock, z: Zone) {
    let r = z.rect;
    let (x, y, w, h) = (r.left, r.top, r.right - r.left, r.bottom - r.top);
    fill(dc, r, if z.pane == Pane::Wheel { WHEEL_BG } else { BG });
    fill(dc, rect(x, y, w, 22), CAP);
    stroke_rect(dc, r, if z.pane == Pane::Wheel { WHEEL_LINE } else { STROKE });
    let saved = SaveDC(dc);
    IntersectClipRect(dc, x, y, x + w, y + h);
    match z.pane {
        Pane::Layers if !a.history => {
            fill(dc, rect(x + 7, y + 112, w - 14, 1), RULE_DARK);
        }
        Pane::Properties if a.inline_active() => a.paint_inline_properties(dc,r),
        Pane::Properties if a.work.tool.comic() => (),
        Pane::Properties if a.work.tool.selection() => {
            use selection_tools::controls as bar;
            if a.work.tool == Tool::Wand {
                sampling::paint_source(dc, a, bar::sources(r));
                sampling::paint_details(dc, a, bar::sampler(r));
            } else if !bar::visible(a) {
                label(dc, bar::strip(r), LassoMode::Fill.title(a.work.lang()), INK, 13, false, true);
            }
        }
        Pane::Properties if a.work.cleanup_brush_strength().is_some() => {
            label(dc, rect(x + 7, y + 24, w - 14, 33), a.local_cleanup_title(), ACTIVE, 13, true, true);
        }
        Pane::Properties if sampling::paint_source(dc, a, d.brush_preview()) => sampling::paint_details(dc, a, r),
        Pane::Properties => {
            if a.work.tool.paints() {
                current_stroke(a, dc, d.brush_strip(a.work.lang())[0])
            } else {
                label(
                    dc,
                    rect(x + 7, y + 24, w - 14, 33),
                    a.work.tool.title(a.work.lang()),
                    INK,
                    13,
                    false,
                    true,
                )
            }
        }
        _ => (),
    }
    RestoreDC(dc, saved);
}
pub(crate) unsafe fn floating_panel(a: &App, dc: HDC, p: Pane) {
    let d = a.dock();
    let z = Zone {
        pane: p,
        rect: d.area(p),
        col: None,
    };
    let mut entries = vec![];
    d.panel(a, z, &mut entries);
    background(a, dc, &d, z);
    items(a, dc, &d, entries, true)
}
unsafe fn bucket_row(a: &App, dc: HDC, r: RECT, mode: BucketMode, over: bool) {
    let selected = subtools::bucket::selected(a, mode.command());
    let bg = if selected { SELECT } else if over { HOVER } else { BG };
    let fg = if selected { ACTIVE } else if over { INK } else { DIM };
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let show_text = w >= 103;
    let glyph = if show_text { rect(r.left + 3, r.top, 25, h) } else { r };
    fill(dc, r, bg);
    icon(dc, glyph, mode.command(), fg, bg, (h - 3).min(w - 3).clamp(8, 21));
    if selected {
        fill(dc, rect(r.left, r.top + 3, 3, h - 6), ACTIVE);
    }
    if show_text {
        let l = a.work.lang();
        let text_area = rect(r.left + 30, r.top, w - 34, h);
        let size = if w >= 140 { 13 } else { 12 };
        let full = mode.title(l);
        let text = wide(full);
        let font = label_font(local_face(l, full), size, selected);
        let old = SelectObject(dc, font);
        let mut extent = SIZE::default();
        let fits = GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32 - 1, &mut extent) != 0
            && extent.cx <= text_area.right - text_area.left - 2;
        SelectObject(dc, old);
        let name = if fits { full } else { subtools::bucket::compact(mode, l) };
        draw_label(dc, text_area, name, INK, font, false);
    }
}

unsafe fn brush_row_label(a: &App, dc: HDC, r: RECT, start: i32, name: &str, selected: bool) {
    let mut text = r;
    text.left += start;
    text.right -= 3;
    local_label(a.work.lang(), dc, text, name, INK, 13, selected, false);
    if selected {
        fill(dc, rect(r.left, r.top + 3, 3, r.bottom - r.top - 6), ACTIVE);
    }
    if let Some((_, line)) = a.insertion()
        && (line == r.top || line == r.bottom + 1)
    {
        let y = line.clamp(r.top, r.bottom - 3);
        fill(dc, rect(r.left, y, r.right - r.left, 3), ACTIVE);
    }
}

unsafe fn items(a: &App, dc: HDC, d: &Dock, elements: Vec<Element>, floating: bool) {
    let l = a.work.lang();
    let info = a.work.doc().current();
    let doc = a.work.doc();
    let b = d.bottom;
    let alt = !floating && a.menu_hints.visible();
    let mut prev_command: Option<i32> = None;
    let mut prev_tool: Option<i32> = None;
    for (r, what) in elements {
        if (r.left < 0 && !floating) || sampling::is_control(what) {
            continue;
        }
        let x = r.left;
        let y = r.top;
        let ww = r.right - x;
        let hh = r.bottom - y;
        let over = a.hover.is_some_and(|(u, v)| hit(r, u, v));
        let bg = if over { HOVER } else { BG };
        match what {
            Click::PanelScroll(p) => a.draw_panel_bar(dc, p, d),
            Click::Color(control) => colors::paint(a, dc, r, control, over),
            Click::Panel(p) => {
                let tab = p == Pane::Layers;
                let active = tab && !a.history;
                let bg = if over { HOVER } else if active { BG } else { CAP };
                fill(dc, r, bg);
                if active {
                    fill(dc, rect(x, r.bottom - 2, ww, 2), ACTIVE);
                }
                let id = match p {
                    Pane::Brush if a.work.tool == Tool::Bucket => "bucket",
                    Pane::Brush if a.work.tool.selection() => a.work.tool.code(),
                    Pane::Brush => "ink",
                    Pane::Properties => "brush.options",
                    Pane::Sizes => "sizes",
                    Pane::Navigator => "view.fit",
                    Pane::SubView => "file.open",
                    Pane::Info => "help",
                    Pane::Wheel => "wheel",
                    _ => "palette",
                };
                let glyph = !tab && ww >= 106;
                if glyph {
                    icon(dc, rect(x + 2, y, 20, hh), id, DIM, bg, 15)
                }
                let off = if glyph { 25 } else { 5 };
                let caption = match p {
                    Pane::Brush if a.work.tool == Tool::Bucket => Tool::Bucket.title(l),
                    Pane::Brush if a.work.tool.paints() => tr(l, ["筆刷", "画笔", "ブラシ", "Brushes", "브러시"]),
                    Pane::Properties if ww < 134 => tr(l, ["工具屬性", "工具属性", "ツール設定", "Properties", "도구 속성"]),
                    Pane::Layers if l == Lang::Ja && ww < 57 => "層",
                    _ => p.title(l),
                };
                local_label(
                    l, dc,
                    if tab { r } else { rect(x + off, y, ww - off - 4, hh) },
                    caption,
                    if tab && !active { DIM } else { INK },
                    if ww < 135 { 12 } else { 13 },
                    !tab || active,
                    tab,
                );
            }
            Click::PaneMenu(_) => {
                fill(dc, r, if over { HOVER } else { CAP });
                icon(dc, r, "menu.layer", if over { INK } else { SHADE }, if over { HOVER } else { CAP }, 15)
            }
            Click::Collapse(i) => {
                fill(dc, r, if over { HOVER } else { CAP });
                let left = (i < 2) != a.spaces.current.columns[i].collapsed;
                icon(dc, r, if left { "collapse.left" } else { "collapse.right" },
                    DIM, if over { HOVER } else { CAP }, 14);
            }
            Click::Width(_) | Click::Height(_, _) => {
                fill(dc, r, if over { ACTIVE } else { STROKE })
            }
            Click::Menu(key) => {
                if key == "quick" {
                    let bg = if over { HOVER } else { TOOLBAR };
                    fill(dc, r, bg);
                    icon(dc, r, "star", if over { ACTIVE } else { DIM }, bg, 18)
                } else if key == "flow" {
                    let bg = if over { HOVER } else { HEADER_BG };
                    let name = tr(l, ["工作區", "工作区", "ワークスペース", "Workspace", "작업 영역"]);
                    fill(dc, r, bg);
                    if ww < 88 {
                        icon(dc, r, "workflow", DIM, bg, 17);
                    } else {
                        label(dc, rect(x, y, ww - 19, hh), name, INK, 12, false, true);
                        icon(dc, rect(r.right - 19, y, 19, hh), "arrow", DIM, bg, 14);
                    }
                } else if y == 0 && !floating {
                    if over {
                        fill(dc, r, HOVER)
                    }
                    let mnemonic = if alt { access_key(key) } else { "" };
                    let reserve = if mnemonic.is_empty() { 0 } else { 11 };
                    local_label(
                        l, dc,
                        rect(x, y, ww - reserve, hh),
                        title(l, key),
                        if key == "aids" && a.work.prefs.assists {
                            ACTIVE
                        } else {
                            INK
                        },
                        13,
                        false,
                        true,
                    );
                    if reserve > 0 {
                        label(dc, rect(r.right - 13, y, 12, hh), mnemonic, ACTIVE, 11, true, true);
                    }
                } else if y == b && !floating {
                    continue;
                } else if (0..DK_RAIL).contains(&x) {
                    let on = !RAIL_TOOLS.contains(&a.brush_group());
                    let bg = if on { SELECT } else if over { HOVER } else { HEADER_BG };
                    fill(dc, r, bg);
                    icon(dc, r, "tools", if on { ACTIVE } else { DIM }, bg, 18)
                } else if key == "brush.groups" {
                    let category = a.brush_group();
                    let bg = if over { HOVER } else { TOOLBAR };
                    let count = a.shelf.count(category);
                    let show_count = count > 1 && ww >= 140;
                    let inset = if ww >= 113 { 25 } else { 6 };
                    fill(dc, r, bg);
                    if inset > 6 {
                        icon(dc, rect(x + 1, y, 22, hh), category.code(), DIM, bg, 18);
                    }
                    if show_count {
                        label(dc, rect(r.right - 49, y, 30, hh), &count.to_string(), DIM, 11, false, true);
                    }
                    local_label(
                        l, dc,
                        rect(x + inset, y, ww - inset - if show_count { 49 } else { 18 }, hh),
                        category.title(l),
                        INK,
                        13,
                        false,
                        false,
                    );
                    icon(dc, rect(r.right - 18, y, 17, hh), "arrow", INK, bg, 12);
                } else if key == "brush" && ww <= 28 {
                    fill(dc, r, bg);
                    icon(dc, r, "brush.options", INK, bg, 16);
                } else if matches!(key, "brush" | "comic" | "select") {
                    let bg = if over { HOVER } else { TOOLBAR };
                    fill(dc, r, bg);
                    icon(
                        dc,
                        rect(x + 1, y, 23, hh),
                        a.work.tool.code(),
                        INK,
                        bg,
                        19,
                    );
                    label(
                        dc,
                        rect(x + 28, y, ww - 45, hh),
                        if a.work.tool == Tool::Lasso { a.work.lasso_mode().title(l) } else { a.work.brush_title() },
                        INK,
                        13,
                        false,
                        false,
                    );
                    icon(dc, rect(r.right - 20, y, 18, hh), "arrow", DIM, bg, 14)
                } else {
                    let name = match key {
                        "tools" => l.text("輔助工具", "サブツール", "Sub tool"),
                        "brush" => l.text("工具屬性", "ツールプロパティ", "Tool property"),
                        "favorites" => l.text("常用筆刷", "お気に入り", "Favourites"),
                        "view" => l.text("導航器", "ナビゲーター", "Navigator"),
                        "color" => l.text("色環", "カラーサークル", "Colour wheel"),
                        "blend" => doc.blend_title(doc.active(), l),
                        _ => key,
                    };
                    let bg = if over {
                        HOVER
                    } else if key == "blend" {
                        FIELD
                    } else {
                        CAP
                    };
                    fill(dc, r, bg);
                    let glyph = key != "blend" && ww >= 115;
                    if glyph {
                        icon(
                            dc,
                            rect(x + 3, y, 21, hh),
                            match key {
                                "view" => "view.fit",
                                "favorites" => "star",
                                "brush" => "brush.options",
                                "color" => "palette",
                                _ => "ink",
                            },
                            DIM,
                            bg,
                            14,
                        )
                    }
                    let indent = if glyph { 28 } else { 6 };
                    local_label(
                        l, dc,
                        rect(x + indent, y, ww - indent - 16, hh),
                        name,
                        INK,
                        12,
                        false,
                        false,
                    );
                    icon(dc, rect(r.right - 18, y, 18, hh), "arrow", DIM, bg, 13)
                }
            }
            Click::Tool(t) => {
                let on = a.brush_group() == t;
                let bg = if on { SELECT } else if over { HOVER } else { HEADER_BG };
                if let Some(last) = prev_tool && y - last > 4 {
                    fill(dc, rect(x + 6, (last + y) / 2, ww - 12, 1), RULE_DARK);
                }
                prev_tool = Some(r.bottom);
                if on || over {
                    boxy(dc, r, bg, 6);
                }
                if on {
                    fill(dc, rect(x, y + 3, 3, hh - 6), ACTIVE);
                }
                icon(
                    dc,
                    r,
                    t.code(),
                    if on { ACTIVE } else if over { INK } else { DIM },
                    bg,
                    (hh - 1).clamp(14, 22),
                );
            }
            Click::LibraryBrush(id) => {
                let Some(entry) = a.shelf.entry(id) else {
                    continue;
                };
                let selected = a.work.imported_id() == Some(id);
                let bg = if selected { SELECT } else { bg };
                fill(dc, r, bg);
                let start = ww * 40 / 100;
                let height = ((start - 10) * 48 / 224).clamp(6, hh - 4);
                a.shelf.draw(
                    id,
                    dc,
                    rect(x + 6, y + (hh - height) / 2, start - 10, height),
                    bg,
                    INK,
                );
                brush_row_label(a, dc, r, start, &entry.name, selected);
            }
            Click::SubTool(t) => {
                let selected = t == a.work.tool && a.work.imported_id().is_none();
                let bg = if selected { SELECT } else { bg };
                fill(dc, r, bg);
                let start = if t.paints() { ww * 40 / 100 } else { 33 };
                if t.paints() {
                    let width = start - 10;
                    let height = (width / 5).clamp(6, hh - 4);
                    stroke(
                        dc,
                        rect(x + 6, y + (hh - height) / 2, width, height),
                        t,
                        bg,
                        INK,
                    )
                } else {
                    icon(dc, rect(x + 4, y, 23, hh), t.code(), INK, bg, 17)
                }
                brush_row_label(a, dc, r, start, t.title(l), selected);
            }
            Click::Slider(kind) => brush_slider(a, dc, r, kind),
            Click::Navigator => navigator(a, dc, d, r),
            Click::Wheel => wheel(a, dc, r),
            Click::Sv | Click::Hue => (),
            Click::Size(size) => {
                let size_now = if a.work.painting_leftovers() {a.work.prefs.bucket_diameter} else {a.work.brush.diameter};
                let on = (size_now - size).abs() < 0.01;
                let bg = if on { SELECT } else { bg };
                fill(dc, r, bg);
                let center = x + ww / 2;
                let n = (size.sqrt() * 1.35)
                    .round()
                    .clamp(1., (hh - 15).max(1) as f32) as i32;
                device::dot(
                    dc,
                    rect(center - n / 2, y + (hh - 12 - n) / 2, n, n),
                    if on { ACTIVE } else { INK },
                    bg,
                );
                label(
                    dc,
                    rect(x, y + hh - 14, ww, 14),
                    &format!("{size}"),
                    if on { ACTIVE } else { DIM },
                    if ww >= 26 { 12 } else { 11 },
                    false,
                    true,
                );
            }
            Click::Swatch(_) | Click::SampleColor(_) => {
                let rgb = match what {
                    Click::Swatch(i) => a.work.prefs.swatches[i],
                    Click::SampleColor(c) => c,
                    _ => unreachable!(),
                };
                if over || a.work.brush.rgb == rgb {
                    device::chip(dc, r, hex(rgb), &[WHITE, STROKE])
                } else {
                    fill(dc, r, hex(rgb))
                }
            }
            Click::History(i) => {
                let (now, _) = a.work.e.history_position();
                let bg = if now == i { SELECT } else { bg };
                fill(dc, r, bg);
                if now == i {
                    fill(dc, rect(x, y + 3, 3, hh - 6), ACTIVE);
                }
                let text = if i == 0 {
                    l.text("起點", "開始", "Start").into()
                } else {
                    format!("{}    {i:03}", l.text("步驟", "操作", "Step"))
                };
                label(
                    dc,
                    rect(x + 12, y, ww - 16, hh),
                    &text,
                    if i > now { SHADE } else { INK },
                    12,
                    false,
                    false,
                )
            }
            Click::Layer(i) => layer(a, dc, r, i, over),
            Click::Cmd("desk.guide.toggle") if y == 1 && !floating => {
                let on = a.guide_enabled();
                let bg = if on { SELECT } else if over { HOVER } else { FIELD };
                boxy(dc, r, bg, 4);
                local_label(l, dc, r, a.composition_title(ww), if on { ACTIVE } else { INK }, 12, on, true);
            }
            Click::Cmd(id) => {
                if y == b && !floating {
                    continue;
                }
                if y == 0 && !floating {
                    if over {
                        fill(dc, r, HOVER)
                    }
                    label(dc, r, title(l, id), INK, 13, false, true);
                    continue;
                }
                let command = y == 27 && !floating && id != "view.focus";
                if command {
                    if let Some(last) = prev_command && x - last > 3 {
                        fill(dc, rect((last + x) / 2, y + 5, 1, hh - 10), RULE_DARK);
                    }
                    prev_command = Some(r.right);
                }
                match id {
                    key if key.starts_with("combine.") => selection_tools::controls::draw(a,dc,r,key,over),
                    key if key.starts_with("sel.lasso.") => {
                        let on = a.work.lasso_mode().command() == key;
                        let bg = if on { SELECT } else if over { HOVER } else { FIELD };
                        boxy(dc, r, bg, 4);
                        icon(dc, r, key, if on { ACTIVE } else { INK }, bg, 18);
                    }
                    key if key.starts_with("bucket.") => {
                        if let Some(mode) = subtools::bucket::mode(key) {
                            bucket_row(a, dc, r, mode, over);
                        }
                    }
                    "brush.library" => {
                        let panel = if over { HOVER } else { FIELD };
                        boxy(dc, r, panel, 5);
                        icon(dc, rect(x + 1, y, 22, hh), "search", if over { ACTIVE } else { DIM }, panel, 17);
                        label(
                            dc,
                            rect(x + 26, y, ww - 28, hh),
                            subtools::search_title(l),
                            if over { INK } else { DIM },
                            12,
                            false,
                            false,
                        );
                    }
                    id if id.starts_with("comic.") => {
                        fill(dc, r, if over { HOVER } else { TOOLBAR });
                        label(
                            dc,
                            rect(x + 7, y, ww - 11, hh),
                            &a.comic_label(id),
                            INK,
                            12,
                            false,
                            false,
                        );
                    }
                    "view.focus" => {
                        let bg = if over { HOVER } else { CAP };
                        fill(dc, r, bg);
                        icon(dc, r, "view.focus", DIM, bg, 15)
                    }
                    "dock.stack" | "dock.history" => {
                        let on = a.history == (id == "dock.history");
                        fill(dc, r, if over { HOVER } else if on { BG } else { CAP });
                        if on {
                            fill(dc, rect(x, r.bottom - 2, ww, 2), ACTIVE);
                        }
                        let text = if id == "dock.stack" {
                            l.text("圖層", "レイヤー", "Layers")
                        } else if ww < 65 {
                            tr(l, ["歷史", "历史", "履歴", "History", "기록"])
                        } else {
                            l.text("歷史記錄", "ヒストリー", "History")
                        };
                        label(dc, r, text, if on { INK } else { DIM }, 12, on, true);
                    }
                    "view.angle" => {
                        let value = format!(
                            "{:.1}%    ·    {:.1}°",
                            a.scale() * a.dpi as f32 / 0.96,
                            a.work.angle
                        );
                        fill(dc, r, bg);
                        label(dc, r, &value, DIM, 12, false, true)
                    }
                    "palette.switch" => {
                        let bg = if over { HOVER } else { FIELD };
                        fill(dc, r, bg);
                        icon(dc, rect(r.right - 19, y, 18, hh), "arrow", DIM, bg, 14);
                        label(
                            dc,
                            rect(x + 7, y, ww - 28, hh),
                            if a.own_palette
                                && let Some(set) = a.active_swatch_group()
                            {
                                &set.name
                            } else if a.own_palette {
                                tr(l, ["自訂色板", "自定义色板", "カスタム", "My swatches", "내 색상표"])
                            } else {
                                tr(l, ["標準色板", "标准色板", "標準セット", "Standard set", "기본 색상표"])
                            },
                            INK,
                            12,
                            false,
                            false,
                        )
                    }
                    "color.save" => {
                        fill(dc, r, bg);
                        label(dc, r, tr(l, ["＋  加入色板", "＋  添加颜色", "＋  色を登録",
                            "＋  Add colour", "＋  색상 등록"]), if over { INK } else { DIM }, 12, false, true)
                    }
                    "wheel.foreground" => {
                        let back = spectrum_ui::paired_background(r);
                        let hot = !over && a.hover.is_some_and(|(x, y)| hit(back, x, y));
                        device::chip(dc, back, hex(a.work.bg), &[STROKE, if hot { WHITE } else { DIM }]);
                        let edge = if over { WHITE } else if a.transparent { DIM } else { ACTIVE };
                        device::chip(dc, r, hex(a.work.brush.rgb), &[STROKE, edge]);
                    }
                    "wheel.background" => (),
                    "color.fg" if !(0..DK_RAIL).contains(&x) => {
                        let [_, sat, v] = rgb_hsv(a.work.brush.rgb);
                        label(
                            dc,
                            r,
                            &format!("H {:.0}   S {:.0}   V {:.0}", a.hue, sat * 100., v * 100.),
                            INK,
                            12,
                            false,
                            true,
                        )
                    }
                    "color.fg" => {
                        // The foreground target wins overlapping clicks. Draw
                        // it last, so the visible colour matches that target.
                        let [front, back] = d.rail_colors();
                        let back_hot = !over && a.hover.is_some_and(|(x, y)| hit(back, x, y));
                        device::chip(dc, back, hex(a.work.bg), &[if back_hot { INK } else { DIM }]);
                        let edge = if over { WHITE } else if a.transparent { DIM } else { ACTIVE };
                        device::chip(dc, front, hex(a.work.brush.rgb), &[STROKE, edge]);
                    }
                    "color.bg" => (),
                    "transparent" | "wheel.transparent" => {
                        for x0 in 0..8 {
                            for y0 in 0..3 {
                                fill(
                                    dc,
                                    rect(x + x0 * 4 + 1, y + y0 * 4 + 1, 4, 4),
                                    if (x0 + y0) % 2 == 0 { WHITE } else { 0x8e9095 },
                                )
                            }
                        }
                        stroke_rect(dc, r, if a.transparent { ACTIVE } else { 0x64656a });
                    }
                    "view.actual" => {
                        fill(dc, r, bg);
                        label(dc, r, "1:1", if over { INK } else { DIM }, 11, true, true)
                    }
                    "brush.overflow" => {
                        let enabled = a.work.prefs.brush_overflow;
                        let bg = if enabled { 0x5c4931 } else if over { HOVER } else { FIELD };
                        let ink = if enabled { 0xffdc91 } else { DIM };
                        boxy(dc, r, bg, 5);
                        if ww > 30 {
                            label(dc, r, a.work.overflow_title(), ink, 12, enabled, true);
                        } else {
                            icon(dc, r, id, ink, bg, 21);
                        }
                        if enabled {
                            fill(dc, rect(x + 5, r.bottom - 3, ww - 10, 2), ink);
                        }
                    }
                    "layer.sampling" => {
                        let marked = sampling::marked(a, doc.active());
                        let bg = if marked { 0x5c4931 } else { bg };
                        fill(dc, r, bg);
                        icon(dc, r, id, if marked || over { 0xf2c678 } else { DIM }, bg, ww.min(20));
                    }
                    _ => {
                        let active = match id {
                            "menu.vector" => info.kind == Kind::Vector,
                            "layer.clip" => info.clip,
                            "layer.alpha" => info.alpha_lock,
                            "layer.lock" => info.locked,
                            "mask.edit" => a.work.e.target() == Target::Mask,
                            "view.flip" => a.work.mirror_x,
                            _ => false,
                        };
                        let disabled = id == "undo" && !a.work.e.can_undo()
                            || id == "redo" && !a.work.e.can_redo()
                            || id == "layer.remove" && doc.layer_count() == 1;
                        let bg = if active {
                            SELECT
                        } else if over && !disabled {
                            HOVER
                        } else if command {
                            TOOLBAR
                        } else {
                            BG
                        };
                        fill(dc, r, bg);
                        let icon_id = match id {
                            "favorite.add" | "brush.new" => "plus",
                            "brush.duplicate"=>"copy",
                            "brush.export"=>"file.export",
                            "brush.studio"=>"brush.options",
                            "brush.delete"=>"layer.remove",
                            _ => id,
                        };
                        icon(
                            dc,
                            r,
                            icon_id,
                            if active {
                                ACTIVE
                            } else if disabled {
                                0x787e85
                            } else if over {
                                INK
                            } else {
                                DIM
                            },
                            bg,
                            ww.min(if hh < 22 { 17 } else { 20 }),
                        );
                    }
                }
            }
        }
    }
}
