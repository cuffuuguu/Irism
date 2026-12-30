//! Device-local painter palettes. Only colour settings and the bounded
//! selection history are saved. The mixing surface and reference stay in RAM.
use super::*;
use serde::{Deserialize, Serialize};
mod mixing;
mod reference;
mod swatches;
#[cfg(test)]
mod tests;
use self::reference::Reference;
use mixing::MixPad;
pub(super) use mixing::{BLANK, MixMode, PAD_SIDE};

const HISTORY_LIMIT: usize = 128;
pub const GRID: i32 = 9;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ColorSettings {
    pub hsv: bool,
    pub anchors: [Rgb; 4],
    pub axes: usize,
    pub span: usize,
    pub history: Vec<Rgb>,
    pub diameter: u8,
}
impl Default for ColorSettings {
    fn default() -> Self {
        Self {
            hsv: false,
            anchors: [
                [255, 249, 224],
                [250, 133, 95],
                [78, 131, 166],
                [56, 39, 88],
            ],
            axes: 0,
            span: 1,
            history: Vec::new(),
            diameter: 48,
        }
    }
}
impl ColorSettings {
    pub fn normalize(&mut self) {
        self.history.truncate(HISTORY_LIMIT);
        self.axes = self.axes.min(2);
        self.span = self.span.min(2);
        self.diameter = self.diameter.clamp(4, 128);
    }
    pub fn neighbors(&self) -> (usize, usize) {
        [(0, 2), (0, 1), (1, 2)][self.axes]
    }
    pub fn neighbor_span(&self) -> [f32; 3] {
        let factor = [0.5, 1., 2.][self.span];
        [30. * factor, 0.25 * factor, 0.25 * factor]
    }
    fn intermediate(&self, x: f32, y: f32) -> Rgb {
        let [tl, tr, bl, br] = self.anchors;
        std::array::from_fn(|i| {
            let upper = tl[i] as f32 * (1. - x) + tr[i] as f32 * x;
            let lower = bl[i] as f32 * (1. - x) + br[i] as f32 * x;
            (upper * (1. - y) + lower * y).round() as u8
        })
    }
}

#[derive(Default)]
pub struct PanelState {
    pub hsv: Option<[f32; 3]>,
    pub pad: MixPad,
    pub reference: Option<Reference>,
    pub sample_view: bool,
    pub(super) offset: usize,
    pub(super) swatch_row: usize,
    pub(super) swatch_group: Option<usize>,
    previous: (i32, i32),
    picked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Control {
    Model(bool),
    Track(usize),
    Number(usize),
    Hex,
    Anchor(usize),
    Grid(bool),
    Axes,
    Span,
    History,
    HistoryClear,
    Mode(MixMode),
    Diameter,
    MixUndo,
    MixClear,
    Pad,
    Load,
    Remove,
    View,
    Pan,
    Sample,
    Fit,
    Zoom(bool),
    Info,
    Float(Pane),
}

fn inner(r: RECT) -> RECT {
    rect(
        r.left + 5,
        r.top + 25,
        r.right - r.left - 10,
        r.bottom - r.top - 31,
    )
}
pub fn cell(r: RECT, col: i32, row: i32, nx: i32, ny: i32) -> RECT {
    let x = |n| r.left + n * (r.right - r.left) / nx;
    let y = |n| r.top + n * (r.bottom - r.top) / ny;
    rect(x(col), y(row), x(col + 1) - x(col), y(row + 1) - y(row))
}
fn index(r: RECT, x: i32, y: i32, nx: i32, ny: i32) -> (i32, i32) {
    // Match the integer boundaries used by cell(), even at fractional widths.
    let col = ((x - r.left + 1) * nx - 1) / (r.right - r.left).max(1);
    let row = ((y - r.top + 1) * ny - 1) / (r.bottom - r.top).max(1);
    (col.clamp(0, nx - 1), row.clamp(0, ny - 1))
}
fn square(r: RECT) -> RECT {
    let n = (r.right - r.left).min(r.bottom - r.top);
    rect(r.left + (r.right - r.left - n) / 2, r.top, n, n)
}
pub(super) fn history_area(r: RECT) -> RECT {
    let mut r = inner(r);
    r.bottom -= 23;
    r.right -= 7;
    r
}
pub fn view_area(r: RECT) -> RECT {
    let mut r = inner(r);
    r.top += 24;
    r.bottom -= 23;
    r
}
fn fraction(r: RECT, x: i32) -> f32 {
    ((x - r.left) as f32 / (r.right - r.left - 1).max(1) as f32).clamp(0., 1.)
}
pub fn channel_name(i: usize) -> &'static str {
    ["R", "G", "B", "H", "S", "V"][i]
}
pub fn channel_max(i: usize) -> f32 {
    [255., 255., 255., 359., 100., 100.][i]
}

impl App {
    pub fn color_elements(&self, pane: Pane, panel: RECT, v: &mut Vec<Element>) {
        use Control::*;
        let r = inner(panel);
        let (x, y, w, h) = (r.left, r.top, r.right - r.left, r.bottom - r.top);
        let mut push = |area, action| v.push((area, Click::Color(action)));
        let required = match pane {
            Pane::Sliders => 80,
            Pane::ColorHistory => 38,
            Pane::Intermediate | Pane::Mixing | Pane::SubView => 78,
            _ => 58,
        };
        if h < required {
            if h > 12 {
                push(rect(x, y, w, h.min(23)), Float(pane));
            }
            return;
        }
        let button = |col: i32, count: i32, top| {
            let mut b = cell(rect(x, top, w, 21), col, 0, count, 1);
            if col < count - 1 {
                b.right -= 2;
            }
            b
        };
        match pane {
            Pane::Sliders => {
                let hsv = self.spaces.colors.hsv;
                for k in 0..2 {
                    push(button(k, 2, y), Model(k == 1));
                }
                let show_hex = h >= 103;
                let step = ((h - if show_hex { 47 } else { 24 }) / 3).min(33);
                for k in 0..3 {
                    let i = k as usize + if hsv { 3 } else { 0 };
                    let top = y + 24 + step * k;
                    push(rect(x + 15, top, w - 47, step - 2), Track(i));
                    push(rect(r.right - 29, top, 29, step - 2), Number(i));
                }
                if show_hex {
                    push(rect(x, y + 25 + step * 3, w, 21), Hex);
                }
            }
            Pane::Intermediate => {
                let grid = square(rect(x, y + 23, w, h - 46));
                for k in 0..4 {
                    push(
                        button(k % 2, 2, if k < 2 { y } else { grid.bottom + 2 }),
                        Anchor(k as usize),
                    );
                }
                push(grid, Grid(false));
            }
            Pane::Approximate => {
                push(button(0, 2, y), Axes);
                push(button(1, 2, y), Span);
                push(square(rect(x, y + 24, w, h - 24)), Grid(true));
            }
            Pane::ColorHistory => {
                push(history_area(panel), History);
                push(rect(x, r.bottom - 21, w, 21), HistoryClear);
            }
            Pane::Mixing => {
                for (k, mode) in [MixMode::Paint, MixMode::Smear, MixMode::Pick]
                    .into_iter()
                    .enumerate()
                {
                    push(button(k as i32, 3, y), Mode(mode));
                }
                let pad = square(rect(x, y + 24, w, h - 47));
                push(pad, Pad);
                push(rect(x, pad.bottom + 2, w - 48, 21), Diameter);
                push(rect(r.right - 46, pad.bottom + 2, 22, 21), MixUndo);
                push(rect(r.right - 22, pad.bottom + 2, 22, 21), MixClear);
            }
            Pane::SubView => {
                push(rect(x, y, w - 24, 21), Load);
                push(rect(r.right - 22, y, 22, 21), Remove);
                push(view_area(panel), View);
                for (k, action) in [Pan, Sample, Zoom(false), Zoom(true), Fit]
                    .into_iter()
                    .enumerate()
                {
                    push(button(k as i32, 5, r.bottom - 21), action);
                }
            }
            Pane::Info => push(r, Info),
            _ => (),
        }
    }

    pub fn record_color(&mut self) {
        let history = &mut self.spaces.colors.history;
        let rgb = self.work.brush.rgb;
        self.colors.offset = 0;
        if history.first() == Some(&rgb) {
            return;
        }
        history.retain(|&v| v != rgb);
        history.insert(0, rgb);
        history.truncate(HISTORY_LIMIT);
        self.save_due = true;
    }
    fn pick_panel(&mut self, c: Rgb) {
        self.transparent = false;
        self.work.color(c);
        self.sync_color();
        self.colors.picked = true;
        self.save_due = true;
    }
    fn slider_hsv(&self) -> [f32; 3] {
        if let Some([h, s, v]) = self.colors.hsv
            && hsv_rgb(h, s, v) == self.work.brush.rgb
            && h == self.hue
        {
            return [h, s, v];
        }
        let [_, s, v] = rgb_hsv(self.work.brush.rgb);
        [self.hue, s, v]
    }
    pub fn channel_value(&self, i: usize) -> f32 {
        if i < 3 {
            return self.work.brush.rgb[i] as f32;
        }
        let v = self.slider_hsv()[i - 3];
        if i == 3 { v.min(359.) } else { v * 100. }
    }
    fn adjusted(&self, i: usize, val: f32) -> (Rgb, Option<[f32; 3]>) {
        if i < 3 {
            let mut rgb = self.work.brush.rgb;
            rgb[i] = val.round() as u8;
            return (rgb, None);
        }
        let mut hsv = self.slider_hsv();
        hsv[i - 3] = if i == 3 { val } else { val / 100. };
        (hsv_rgb(hsv[0], hsv[1], hsv[2]), Some(hsv))
    }
    pub fn channel_gradient(&self, i: usize, t: f32) -> Rgb {
        if i == 3 {
            return hsv_rgb(t * 359., 1., 1.);
        }
        self.adjusted(i, t * channel_max(i)).0
    }
    fn set_channel(&mut self, i: usize, val: f32) {
        let (rgb, hsv) = self.adjusted(i, val);
        self.pick_panel(rgb);
        if let Some(hsv) = hsv
            && self.work.brush.rgb == rgb
        {
            self.colors.hsv = Some(hsv);
            self.hue = hsv[0];
        }
    }
    pub fn grid_color(&self, nearby: bool, x: i32, y: i32) -> Rgb {
        let size = (GRID - 1) as f32;
        let (x, y) = (x as f32 / size, y as f32 / size);
        let s = &self.spaces.colors;
        if !nearby {
            return s.intermediate(x, y);
        }
        let mut hsv = self.slider_hsv();
        let (u, v) = s.neighbors();
        let span = s.neighbor_span();
        hsv[u] += (2. * x - 1.) * span[u];
        hsv[v] += (1. - 2. * y) * span[v];
        hsv_rgb(hsv[0], hsv[1], hsv[2])
    }
    pub fn history_layout(&self, r: RECT) -> (i32, i32, usize, usize) {
        let cols = ((r.right - r.left) / 18).max(1);
        let rows = ((r.bottom - r.top) / 18).max(1);
        let n = self.spaces.colors.history.len().div_ceil(cols as usize);
        let first = self.colors.offset.min(n.saturating_sub(rows as usize));
        (cols, rows, first, n)
    }
    pub fn scroll_colors(&mut self, pane: Pane, r: RECT, x: i32, y: i32, delta: i32) {
        if pane == Pane::ColorHistory {
            let (_, rows, first, n) = self.history_layout(history_area(r));
            self.colors.offset =
                (first as i32 - delta.signum()).clamp(0, (n as i32 - rows).max(0)) as usize;
        } else if let Some(image) = &mut self.colors.reference {
            let view = view_area(r);
            let (x, y) = if hit(view, x, y) {
                (x, y)
            } else {
                ((view.left + view.right) / 2, (view.top + view.bottom) / 2)
            };
            image.zoom(view, x, y, 1.2f32.powf(delta as f32 / 120.));
        }
    }

    pub unsafe fn color_down(
        &mut self,
        h: HWND,
        control: Control,
        r: RECT,
        x: i32,
        y: i32,
        pressure: f32,
    ) {
        use Control::*;
        let l = self.work.lang();
        self.colors.picked = false;
        match control {
            Model(hsv) => self.spaces.colors.hsv = hsv,
            Number(i) => {
                let limit = channel_max(i);
                let name = format!("{}   (0 – {limit})", channel_name(i));
                let Some(input) =
                    dialogs::prompt(h, l, &name, &format!("{:.0}", self.channel_value(i)))
                else {
                    return;
                };
                if let Ok(val) = input.trim().parse::<f32>()
                    && (0. ..=limit).contains(&val)
                {
                    self.set_channel(i, val);
                } else {
                    msg(h, &name, MB_ICONWARNING);
                }
            }
            Hex => self.invoke(h, "color.fg"),
            Anchor(i) => self.spaces.colors.anchors[i] = self.work.brush.rgb,
            Grid(nearby) => {
                let (col, row) = index(r, x, y, GRID, GRID);
                self.pick_panel(self.grid_color(nearby, col, row));
            }
            Axes => self.spaces.colors.axes = (self.spaces.colors.axes + 1) % 3,
            Span => self.spaces.colors.span = (self.spaces.colors.span + 1) % 3,
            History => {
                let (cols, rows, first, _) = self.history_layout(r);
                let (col, row) = index(r, x, y, cols, rows);
                let i = (row as usize + first) * cols as usize + col as usize;
                if let Some(&c) = self.spaces.colors.history.get(i) {
                    self.pick_panel(c);
                }
            }
            HistoryClear => {
                if !self.spaces.colors.history.is_empty()
                    && msg(
                        h,
                        l.text(
                            "清除所有顏色歷史記錄？",
                            "カラーヒストリーを消去しますか？",
                            "Clear the colour history?",
                        ),
                        MB_YESNO | MB_ICONQUESTION,
                    ) == IDYES
                {
                    self.spaces.colors.history.clear();
                    self.colors.offset = 0;
                }
            }
            Mode(mode) => self.colors.pad.mode = mode,
            MixUndo => self.colors.pad.undo(),
            MixClear => self.colors.pad.clear(),
            Load => self.load_reference(h),
            Remove => self.colors.reference = None,
            Pan => self.colors.sample_view = false,
            Sample => self.colors.sample_view = true,
            Fit => {
                if let Some(image) = &mut self.colors.reference {
                    image.fit();
                }
            }
            Zoom(zoom_in) => {
                let area = view_area(self.dock().area(Pane::SubView));
                if let Some(image) = &mut self.colors.reference {
                    image.zoom(
                        area,
                        (area.left + area.right) / 2,
                        (area.top + area.bottom) / 2,
                        if zoom_in { 1.25 } else { 0.8 },
                    );
                }
            }
            View if self.colors.reference.is_none() => self.load_reference(h),
            Pad | Track(_) | View | Diameter => {
                self.colors.previous = (x, y);
                if control == Pad && self.colors.pad.mode != MixMode::Pick {
                    self.colors.pad.begin();
                }
                let bounds = [r.left, r.top, r.right, r.bottom];
                self.drag = Drag::Color(control, bounds);
                self.color_motion(control, bounds, x, y, pressure);
                return;
            }
            Float(pane) => {
                let mut pt = POINT::default();
                GetCursorPos(&mut pt);
                self.spaces.current.float(pane, pt.x - 80, pt.y - 20);
                self.workspace_changed();
            }
            Info => return,
        }
        self.save_due = true;
    }

    pub fn color_motion(
        &mut self,
        control: Control,
        bounds: [i32; 4],
        x: i32,
        y: i32,
        pressure: f32,
    ) {
        let [left, top, right, bottom] = bounds;
        let r = RECT {
            left,
            top,
            right,
            bottom,
        };
        let old = std::mem::replace(&mut self.colors.previous, (x, y));
        match control {
            Control::Track(i) => self.set_channel(i, fraction(r, x) * channel_max(i)),
            Control::Diameter => {
                self.spaces.colors.diameter = 4 + (fraction(r, x) * 124.).round() as u8;
                self.save_due = true;
            }
            Control::Pad => {
                let coord = hit(r, x, y).then(|| index(r, x, y, PAD_SIDE, PAD_SIDE));
                let pad = &mut self.colors.pad;
                if pad.mode == MixMode::Pick {
                    if let Some((u, v)) = coord
                        && let Some(c) = pad.sample(u, v)
                    {
                        self.pick_panel(c);
                    }
                } else {
                    pad.stroke(
                        coord,
                        self.work.brush.rgb,
                        self.spaces.colors.diameter,
                        pressure,
                    );
                }
            }
            Control::View => {
                if let Some(image) = self.colors.reference.as_mut() {
                    if self.colors.sample_view {
                        if let Some(rgb) = image.sample(r, x, y) {
                            self.pick_panel(rgb);
                        }
                    } else {
                        image.pan(r, x - old.0, y - old.1);
                    }
                }
            }
            _ => (),
        }
    }
    pub fn finish_color(&mut self, control: Control, cancel: bool) {
        if control == Control::Pad && self.colors.pad.mode != MixMode::Pick {
            self.colors.pad.end(cancel);
        }
        if self.colors.picked && !cancel {
            self.record_color();
        }
        self.colors.picked = false;
    }

    unsafe fn load_reference(&mut self, h: HWND) {
        let Some(path) = dialogs::choose_file(
            h,
            true,
            "PNG / JPEG / TIFF / WebP\0*.png;*.jpg;*.jpeg;*.tif;*.tiff;*.webp\0\0",
            "png",
            "",
        ) else {
            return;
        };
        match Reference::load(&path) {
            Ok(image) => {
                self.colors.reference = Some(image);
                self.colors.sample_view = false;
            }
            Err(_) => {
                msg(h,self.work.lang().text(
                    "無法開啟參考圖。請選擇 128 MiB 以內的 PNG、JPEG、TIFF 或 WebP 圖檔。",
                    "参考画像を開けません。128 MiB 以内の PNG、JPEG、TIFF、WebP を選択してください。",
                    "Cannot open this reference. Choose a PNG, JPEG, TIFF or WebP file up to 128 MiB."
                ),MB_ICONWARNING);
            }
        }
    }

    // Read the already rendered display pixel, including the selected proof
    // or colour preview. Hovering must never trigger a new layer composite.
    pub fn cursor_rgb(&self) -> Option<(usize, usize, Rgb)> {
        let (x, y) = self.hover?;
        if !self.in_view(x, y) {
            return None;
        }
        let p = self.point(x as f32, y as f32, 1.);
        let doc = self.work.doc();
        if p.x < 0. || p.y < 0. || p.x >= doc.width() as f32 || p.y >= doc.height() as f32 {
            return None;
        }
        let (x, y) = (p.x as usize, p.y as usize);
        let i = (y * doc.width() + x) * 4;
        let pixel = self.screen.get(i..i + 4)?;
        Some((x, y, [pixel[2], pixel[1], pixel[0]]))
    }
    pub unsafe fn refresh_info(&self) {
        if self.hwnd.is_null() {
            return;
        }
        let extra = self.aux[Pane::Info as usize];
        if !extra.is_null() {
            InvalidateRect(extra, null_mut(), 0);
        } else if let Some(r) = self.info_pixels() {
            InvalidateRect(self.hwnd, &r, 0);
        }
    }
    pub fn info_pixels(&self) -> Option<RECT> {
        let r = self.regions().area(Pane::Info)?;
        if r.left < 0 {
            return None;
        }
        let scale = |n| n * self.dpi / 96;
        Some(RECT {
            left: scale(r.left),
            top: scale(r.top),
            right: scale(r.right),
            bottom: scale(r.bottom),
        })
    }
}
