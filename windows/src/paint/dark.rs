//! Painter workspace for tablet users. Side panels keep the same tool state
//! and editing engine as the compact layout.
use super::*;
mod colors;
pub(crate) mod device;
use std::{cell::RefCell, collections::HashMap};
pub(super) const DESK: u32 = 0x4a4b4d;
const BG: u32 = 0x3c3d40;
const CAP: u32 = 0x323335;
const TOOLBAR: u32 = 0x494a4d;
const STROKE: u32 = 0x26272a;
const HOVER: u32 = 0x56585c;
const SELECT: u32 = 0x525f79;
const ACTIVE: u32 = 0x72cfde;
const INK: u32 = 0xe3e4e6;
const DIM: u32 = 0xb4b6bc;
const SHADE: u32 = 0x92969f;
const TICK: u32 = 0x849ac9;
const HEADER_BG: u32 = 0x454649;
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
        dib(
            dc,
            r,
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
        "file" => l.text("檔案(F)", "ファイル", "File"),
        "edit" => l.text("編輯(E)", "編集", "Edit"),
        "canvas" => l.text("畫布(C)", "キャンバス", "Canvas"),
        "layer" => l.text("圖層(L)", "レイヤー", "Layer"),
        "select" => l.text("選擇範圍", "選択範囲", "Select"),
        "view" => l.text("檢視(V)", "表示", "View"),
        "filter" => l.text("濾鏡(I)", "フィルター", "Filter"),
        "pages" => l.text("頁面(P)", "ページ", "Pages"),
        "settings" => l.text("視窗(W)", "ウィンドウ", "Window"),
        "help" => l.text("說明(H)", "ヘルプ", "Help"),
        "aids" => l.text("輔助", "アシスト", "Assist"),
        _ => "",
    }
}
unsafe fn brush_slider(a: &App, dc: HDC, r: RECT, kind: Slider) {
    let l = a.work.lang();
    let dyns = a.work.dynamics;
    let (name, f) = match kind {
        Slider::Diameter => (
            l.text("筆刷尺寸", "ブラシサイズ", "Brush size"),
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
    let text = if kind == Slider::Diameter {
        format!("{:.1}", a.work.brush.diameter)
    } else {
        format!("{:.0}", f * 100.)
    };
    if !layer {
        label(
            dc,
            rect(r.left, r.top, w - 43, h - 7),
            name,
            DIM,
            12,
            false,
            false,
        )
    }
    let tx = r.right - 43;
    label(dc, rect(tx, r.top, 40, h), &text, INK, 12, false, true);
    let ww = if layer { (w - 40).max(9) } else { w - 48 };
    let y = if layer { r.top + 7 } else { r.bottom - 7 };
    let hh = if layer { 10 } else { 5 };
    fill(dc, rect(r.left, y, ww, hh), 0x222326);
    fill(
        dc,
        rect(
            r.left + 1,
            y + 1,
            (f.clamp(0., 1.) * (ww - 2) as f32).round() as i32,
            (hh - 2).max(1),
        ),
        TICK,
    );
    if !layer {
        fill(
            dc,
            rect(
                r.left + (f.clamp(0., 1.) * (ww - 3) as f32) as i32,
                y - 1,
                3,
                hh + 2,
            ),
            0xbdc6db,
        )
    }
}
unsafe fn wheel(a: &App, dc: HDC, r: RECT) {
    device::wheel(a, dc, r);
}
unsafe fn navigator(a: &App, dc: HDC, d: &Dock, r: RECT) {
    fill(dc, r, 0x48494c);
    let q = d.nav_paper(a);
    let w = q.right - q.left;
    let h = q.bottom - q.top;
    if w < 1 || h < 1 {
        return;
    }
    let doc = a.work.doc();
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let j = ((y as usize * doc.height() / h as usize) * doc.width()
                + x as usize * doc.width() / w as usize)
                * 4;
            pixels.extend_from_slice(&a.screen[j..j + 4])
        }
    }
    dib(dc, q, w, h, pixels.as_ptr().cast(), false);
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
    let bg = if selected {
        if i == doc.active() { SELECT } else { 0x44546c }
    } else if hover {
        HOVER
    } else {
        BG
    };
    let fg = if info.hidden { SHADE } else { INK };
    let x = r.left;
    let y = r.top;
    fill(dc, r, bg);
    if i == doc.active() {
        fill(dc, rect(x, y + 4, 2, 34), ACTIVE);
    }
    icon(
        dc,
        rect(x + 1, y, 27, 42),
        if info.hidden { "hidden" } else { "eye" },
        fg,
        bg,
        17,
    );
    fill(dc, rect(x + 27, y, 1, 42), STROKE);
    let dx = x + 34 + (doc.depth(i).min(4) as i32 * 7);
    if info.clip {
        fill(dc, rect(dx - 4, y + 7, 2, 29), 0xe797bc)
    }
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
                let gray = if ((sy / 4 + sx / 4) & 1) == 0 {
                    255
                } else {
                    206
                };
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
            if selected { 0xcedafa } else { STROKE },
        );
        dib(
            dc,
            rect(dx, y + 5, 32, 32),
            32,
            32,
            pixels.as_ptr().cast(),
            false,
        )
    }
    let tw = r.right - dx - 39 - if info.mask || info.locked { 22 } else { 0 };
    let meta = format!(
        "{:.0}%  {}{}",
        info.opacity as f32 / 2.55,
        info.blend.title(a.work.lang()),
        if info.role == Role::Artwork {
            ""
        } else {
            "  ◇"
        }
    );
    label(
        dc,
        rect(dx + 38, y + 1, tw, 19),
        &meta,
        DIM,
        11,
        false,
        false,
    );
    label(
        dc,
        rect(dx + 38, y + 18, tw, 21),
        &a.work.glaze_label(i),
        fg,
        13,
        false,
        false,
    );
    if info.mask {
        icon(
            dc,
            rect(r.right - 23, y, 23, 42),
            "mask.edit",
            if a.work.e.target() == Target::Mask && i == doc.active() {
                ACTIVE
            } else if !info.mask_enabled {
                SHADE
            } else {
                fg
            },
            bg,
            18,
        )
    } else if info.locked {
        icon(dc, rect(r.right - 23, y, 23, 42), "layer.lock", DIM, bg, 16)
    }
}
pub(super) unsafe fn controls(a: &App, dc: HDC) {
    let d = a.dock();

    let w = a.w;
    let b = d.bottom;

    fill(dc, rect(0, 0, w, 26), HEADER_BG);
    fill(dc, rect(0, 26, w, 46), CAP);
    fill(dc, rect(d.left, 27, d.right - d.left, 25), TOOLBAR);

    fill(dc, rect(0, 42, DK_RAIL, b - 42), BG);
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
unsafe fn background(a: &App, dc: HDC, _d: &Dock, z: Zone) {
    let r = z.rect;
    let (x, y, w, h) = (r.left, r.top, r.right - r.left, r.bottom - r.top);
    fill(dc, r, BG);
    fill(dc, rect(x, y, w, 22), CAP);
    stroke_rect(dc, r, STROKE);
    let saved = SaveDC(dc);
    IntersectClipRect(dc, x, y, x + w, y + h);
    match z.pane {
        Pane::Brush => {
            fill(dc, rect(x + 1, y + 23, w - 2, (h - 47).max(1)), 0x353638);
        }
        Pane::Properties if a.work.tool.comic() => (),
        Pane::Properties => {
            fill(dc, rect(x + 2, y + 23, w - 4, 35), 0x55575c);
            if a.work.tool.paints() {
                current_stroke(a, dc, rect(x + 3, y + 24, w - 6, 33))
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
unsafe fn items(a: &App, dc: HDC, d: &Dock, elements: Vec<Element>, floating: bool) {
    let l = a.work.lang();
    let info = a.work.doc().current();
    let doc = a.work.doc();
    let b = d.bottom;
    for (r, what) in elements {
        if r.left < 0 && !floating {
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
                let bg = if over {
                    HOVER
                } else if p == Pane::Layers && !a.history {
                    HEADER_BG
                } else {
                    CAP
                };
                fill(dc, r, bg);
                let id = match p {
                    Pane::Brush => "ink",
                    Pane::Properties => "brush.options",
                    Pane::Sizes => "tools",
                    Pane::Navigator => "view.fit",
                    Pane::SubView => "file.open",
                    Pane::Info => "help",
                    Pane::Layers => "layer.duplicate",
                    _ => "palette",
                };
                if ww >= 88 {
                    icon(dc, rect(x + 2, y, 20, hh), id, DIM, bg, 14)
                }
                let off = if ww >= 88 { 24 } else { 4 };
                label(
                    dc,
                    rect(x + off, y, ww - off - 4, hh),
                    p.title(l),
                    INK,
                    12,
                    false,
                    false,
                );
            }
            Click::PaneMenu(_) => {
                fill(dc, r, if over { HOVER } else { CAP });
                icon(dc, r, "menu.layer", DIM, if over { HOVER } else { CAP }, 13)
            }
            Click::Collapse(i) => {
                fill(dc, r, if over { HOVER } else { CAP });
                let left = (i < 2) != a.spaces.current.columns[i].collapsed;
                label(dc, r, if left { "«" } else { "»" }, DIM, 15, false, true)
            }
            Click::Width(_) | Click::Height(_, _) => {
                fill(dc, r, if over { ACTIVE } else { STROKE })
            }
            Click::Menu(key) => {
                if key == "quick" {
                    icon(dc, r, "star", if over { ACTIVE } else { INK }, TOOLBAR, 16)
                } else if key == "flow" {
                    if over {
                        fill(dc, r, HOVER)
                    }
                    label(
                        dc,
                        r,
                        l.text("Irism   工作流程 ▾", "Irism  設定  ▾", "Irism  Workflow ▾"),
                        INK,
                        12,
                        false,
                        true,
                    )
                } else if y == 0 && !floating {
                    if over {
                        fill(dc, r, HOVER)
                    }
                    label(
                        dc,
                        r,
                        title(l, key),
                        if key == "aids" && a.work.prefs.assists {
                            ACTIVE
                        } else {
                            INK
                        },
                        13,
                        key == "aids",
                        true,
                    )
                } else if y == b && !floating {
                    continue;
                } else if (0..DK_RAIL).contains(&x) {
                    icon(dc, r, "tools", DIM, bg, 17)
                } else if key == "brush.groups" {
                    let category = a.brush_group();
                    let bg = if over { HOVER } else { SELECT };
                    fill(dc, r, bg);
                    icon(dc, rect(x + 1, y, 22, hh), category.code(), INK, bg, 17);
                    let name = if ww >= 111 {
                        format!("{}   {}", category.title(l), a.shelf.count(category))
                    } else {
                        category.title(l).into()
                    };
                    label(
                        dc,
                        rect(x + 25, y, ww - 43, hh),
                        &name,
                        INK,
                        13,
                        true,
                        false,
                    );
                    icon(dc, rect(r.right - 18, y, 17, hh), "arrow", INK, bg, 12);
                } else if key == "brush" && ww <= 28 {
                    fill(dc, r, bg);
                    icon(dc, r, "brush.options", INK, bg, 16);
                } else if key == "brush" || key == "comic" {
                    fill(dc, r, SELECT);
                    icon(
                        dc,
                        rect(x + 1, y, 23, hh),
                        a.work.tool.code(),
                        INK,
                        SELECT,
                        19,
                    );
                    label(
                        dc,
                        rect(x + 28, y, ww - 45, hh),
                        a.work.brush_title(),
                        INK,
                        13,
                        false,
                        false,
                    );
                    icon(dc, rect(r.right - 20, y, 18, hh), "arrow", DIM, SELECT, 12)
                } else {
                    let name = match key {
                        "tools" => l.text("輔助工具", "サブツール", "Sub tool"),
                        "brush" => l.text("工具屬性", "ツールプロパティ", "Tool property"),
                        "favorites" => l.text("常用筆刷", "お気に入り", "Favourites"),
                        "view" => l.text("導航器", "ナビゲーター", "Navigator"),
                        "color" => l.text("色環", "カラーサークル", "Colour wheel"),
                        "blend" => info.blend.title(l),
                        _ => key,
                    };
                    let bg = if over {
                        HOVER
                    } else if key == "blend" {
                        0x4a4b4e
                    } else {
                        CAP
                    };
                    fill(dc, r, bg);
                    if key == "blend" {
                        stroke_rect(dc, r, STROKE)
                    }
                    if key != "blend" {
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
                    let indent = if key == "blend" { 6 } else { 28 };
                    label(
                        dc,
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
                let bg = if on { ACTIVE } else { bg };
                fill(dc, r, bg);
                icon(
                    dc,
                    r,
                    t.code(),
                    if on { 0x263337 } else { 0xd4d6da },
                    bg,
                    (hh - 3).clamp(14, 21),
                );
            }
            Click::LibraryBrush(id) => {
                let Some(entry) = a.shelf.entry(id) else {
                    continue;
                };
                let selected = a.work.imported_id() == Some(id);
                let bg = if selected { SELECT } else { bg };
                fill(dc, r, bg);
                let start = ww * 45 / 100;
                let height = ((start - 8) * 48 / 224).clamp(6, hh - 4);
                a.shelf.draw(
                    id,
                    dc,
                    rect(x + 3, y + (hh - height) / 2, start - 8, height),
                    bg,
                    0xf9f9fc,
                );
                label(
                    dc,
                    rect(x + start, y, ww - start - 4, hh),
                    &entry.name,
                    INK,
                    12,
                    selected,
                    false,
                );
                if selected {
                    fill(dc, rect(x, y + 3, 2, hh - 6), ACTIVE);
                }
            }
            Click::SubTool(t) => {
                let bg = if t == a.work.tool && a.work.imported_id().is_none() {
                    SELECT
                } else {
                    bg
                };
                fill(dc, r, bg);
                if t.paints() {
                    let width = ww * 45 / 100 - 9;
                    let height = (width / 5).clamp(6, hh - 4);
                    stroke(
                        dc,
                        rect(x + 4, y + (hh - height) / 2, width, height),
                        t,
                        bg,
                        0xf9f9fc,
                    )
                } else {
                    icon(dc, rect(x + 4, y, 23, hh), t.code(), INK, bg, 17)
                }
                let start = if t.paints() { ww * 45 / 100 } else { 33 };
                label(
                    dc,
                    rect(x + start, y, ww - start - 2, hh),
                    t.title(l),
                    INK,
                    12,
                    false,
                    !t.paints(),
                );
            }
            Click::Slider(kind) => brush_slider(a, dc, r, kind),
            Click::Navigator => navigator(a, dc, d, r),
            Click::Wheel => wheel(a, dc, r),
            Click::Sv | Click::Hue => (),
            Click::Size(size) => {
                let on = (a.work.brush.diameter - size).abs() < 0.01;
                fill(dc, r, if on { SELECT } else { bg });
                let center = x + ww / 2;
                let n = (size.sqrt() * 1.35)
                    .round()
                    .clamp(1., (hh - 15).max(1) as f32) as i32;
                device::dot(
                    dc,
                    rect(center - n / 2, y + (hh - 12 - n) / 2, n, n),
                    INK,
                    if on { SELECT } else { bg },
                );
                label(
                    dc,
                    rect(x, y + hh - 14, ww, 14),
                    &format!("{size}"),
                    DIM,
                    11,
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
                match id {
                    "brush.library" => {
                        let panel = if over { HOVER } else { 0x2f3033 };
                        boxy(dc, r, panel, 5);
                        ring(
                            dc,
                            rect(x + 7, y + 5, 10, 10),
                            if over { ACTIVE } else { DIM },
                            2,
                        );
                        line(
                            dc,
                            x + 15,
                            y + 13,
                            x + 20,
                            y + 18,
                            if over { ACTIVE } else { DIM },
                            2,
                        );
                        label(
                            dc,
                            rect(x + 26, y, ww - 28, hh),
                            subtools::search_title(l),
                            INK,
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
                        fill(dc, r, if over { HOVER } else { CAP });
                        label(dc, r, "«", DIM, 15, false, true)
                    }
                    "dock.stack" | "dock.history" => {
                        let on = a.history == (id == "dock.history");
                        fill(dc, r, if on { HEADER_BG } else { CAP });
                        let text = if id == "dock.stack" {
                            l.text("圖層", "レイヤー", "Layers")
                        } else {
                            l.text("歷史記錄", "ヒストリー", "History")
                        };
                        label(dc, r, text, if on { INK } else { DIM }, 12, on, true);
                    }
                    "view.angle" => {
                        let value = format!(
                            "{:.1}%     /     {:.1}°",
                            a.scale() * a.dpi as f32 / 0.96,
                            a.work.angle
                        );
                        fill(dc, r, bg);
                        label(dc, r, &value, DIM, 11, false, true)
                    }
                    "palette.switch" => {
                        fill(dc, r, 0x535559);
                        let group;
                        label(
                            dc,
                            r,
                            if a.own_palette
                                && let Some(set) = a.active_swatch_group()
                            {
                                group = format!("{}  ▾", set.name);
                                &group
                            } else if a.own_palette {
                                l.text("自訂色板  ▾", "カスタム  ▾", "My swatches  ▾")
                            } else {
                                l.text("標準色板  ▾", "標準セット  ▾", "Standard set  ▾")
                            },
                            INK,
                            12,
                            false,
                            true,
                        )
                    }
                    "color.save" => label(
                        dc,
                        r,
                        l.text("＋  登錄顏色", "＋  色を登録", "＋  Add colour"),
                        DIM,
                        11,
                        false,
                        true,
                    ),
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
                    "color.fg" | "color.bg" => {
                        let c = if id == "color.fg" {
                            a.work.brush.rgb
                        } else {
                            a.work.bg
                        };
                        device::chip(
                            dc,
                            r,
                            hex(c),
                            &[if id == "color.fg" && !a.transparent {
                                ACTIVE
                            } else {
                                DIM
                            }],
                        );
                    }
                    "transparent" => {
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
                    "view.actual" => label(dc, r, "1:1", INK, 10, false, true),
                    _ => {
                        let active = match id {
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
                        } else if over {
                            HOVER
                        } else if y == 27 {
                            TOOLBAR
                        } else {
                            BG
                        };
                        fill(dc, r, bg);
                        let icon_id = match id {
                            "layer.visible" => {
                                if info.hidden {
                                    "hidden"
                                } else {
                                    "eye"
                                }
                            }
                            "favorite.add" => "plus",
                            _ => id,
                        };
                        icon(
                            dc,
                            r,
                            icon_id,
                            if active {
                                ACTIVE
                            } else if disabled {
                                0x77797d
                            } else {
                                DIM
                            },
                            bg,
                            if hh < 22 { 15 } else { 18 },
                        );
                    }
                }
            }
        }
    }
}
