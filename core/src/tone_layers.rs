//! Live colour correction. Parameters, optional mask and opacity belong to
//! the layer. Source pixels and the original selection are never rewritten.
use crate::*;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, sync::Arc};
mod screen;
pub use screen::ScreenTone;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToneAdjustment {
    Brightness(i16, i16),
    Hsv(i16, i16, i16),
    /// Input black, white, gamma in hundredths, output black and white.
    Levels(u8, u8, u16, u8, u8),
    /// Output values at input levels 0, 64, 128, 192 and 255.
    Curves([u8; 5]),
    Balance([i16; 3]),
    Greyscale,
    Invert,
    Posterize(u8),
    Threshold(u8),
    Screen(ScreenTone),
}

#[derive(Clone, Copy)]
pub struct ToneControl {
    pub title: &'static str,
    pub value: i32,
    pub min: i32,
    pub max: i32,
}

impl ToneAdjustment {
    pub const PRESETS: [(&'static str, Self); 10] = [
        ("tone.brightness", Self::Brightness(0, 0)),
        ("tone.hsv", Self::Hsv(0, 0, 0)),
        ("tone.levels", Self::Levels(0, 255, 100, 0, 255)),
        ("tone.curves", Self::Curves([0, 64, 128, 192, 255])),
        ("tone.balance", Self::Balance([0; 3])),
        ("tone.grey", Self::Greyscale),
        ("tone.invert", Self::Invert),
        ("tone.posterize", Self::Posterize(6)),
        ("tone.threshold", Self::Threshold(128)),
        ("tone.screen", Self::Screen(ScreenTone::DEFAULT)),
    ];
    pub fn preset(key: &str) -> Option<Self> {
        Self::PRESETS
            .iter()
            .find(|(id, _)| *id == key)
            .map(|(_, v)| *v)
    }
    pub fn title(self, l: Lang) -> &'static str {
        match self {
            Self::Brightness(..) => l.text(
                "亮度／對比度",
                "明るさ・コントラスト",
                "Brightness / contrast",
            ),
            Self::Hsv(..) => l.text(
                "色相／彩度／明度",
                "色相・彩度・明度",
                "Hue / saturation / brightness",
            ),
            Self::Levels(..) => l.text("色階補償", "レベル補正", "Levels"),
            Self::Curves(_) => l.text("色調曲線", "トーンカーブ", "Tone curve"),
            Self::Balance(_) => l.text("色彩平衡", "カラーバランス", "Colour balance"),
            Self::Greyscale => l.text("灰階", "グレースケール", "Greyscale"),
            Self::Invert => l.text("色調反轉", "階調の反転", "Invert"),
            Self::Posterize(_) => l.text("色階分離", "階調化", "Posterize"),
            Self::Threshold(_) => l.text("二值化", "二値化", "Threshold"),
            Self::Screen(_) => match l {
                Lang::ZhHans => "网点图层",
                Lang::Ko => "망점 레이어",
                _ => l.text("網點圖層", "トーンレイヤー", "Screentone layer"),
            },
        }
    }
    pub fn controls(self, l: Lang) -> Vec<ToneControl> {
        let mut out = Vec::new();
        let mut add = |title, value, min, max| {
            out.push(ToneControl {
                title,
                value,
                min,
                max,
            })
        };
        match self {
            Self::Brightness(b, c) => {
                add(l.text("亮度", "明るさ", "Brightness"), b.into(), -100, 100);
                add(
                    l.text("對比度", "コントラスト", "Contrast"),
                    c.into(),
                    -100,
                    100,
                );
            }
            Self::Hsv(h, s, v) => {
                add(l.text("色相 °", "色相 °", "Hue °"), h.into(), -180, 180);
                add(
                    l.text("彩度 %", "彩度 %", "Saturation %"),
                    s.into(),
                    -100,
                    100,
                );
                add(
                    l.text("明度 %", "明度 %", "Brightness %"),
                    v.into(),
                    -100,
                    100,
                );
            }
            Self::Levels(b, w, g, lo, hi) => {
                add(
                    l.text("輸入黑點", "入力の黒点", "Input black"),
                    b.into(),
                    0,
                    254,
                );
                add(
                    l.text("輸入白點", "入力の白点", "Input white"),
                    w.into(),
                    1,
                    255,
                );
                add(
                    l.text("中間調 γ ×100", "ガンマ ×100", "Gamma ×100"),
                    g.into(),
                    5,
                    1200,
                );
                add(
                    l.text("輸出黑點", "出力の黒点", "Output black"),
                    lo.into(),
                    0,
                    255,
                );
                add(
                    l.text("輸出白點", "出力の白点", "Output white"),
                    hi.into(),
                    0,
                    255,
                );
            }
            Self::Curves(points) => {
                for (label, v) in ["0 →", "64 →", "128 →", "192 →", "255 →"]
                    .into_iter()
                    .zip(points)
                {
                    add(label, v.into(), 0, 255);
                }
            }
            Self::Balance([r, g, b]) => {
                add(
                    l.text("青 ↔ 紅", "シアン ↔ 赤", "Cyan ↔ red"),
                    r.into(),
                    -255,
                    255,
                );
                add(
                    l.text("洋紅 ↔ 綠", "マゼンタ ↔ 緑", "Magenta ↔ green"),
                    g.into(),
                    -255,
                    255,
                );
                add(
                    l.text("黃 ↔ 藍", "黄 ↔ 青", "Yellow ↔ blue"),
                    b.into(),
                    -255,
                    255,
                );
            }
            Self::Posterize(v) => add(l.text("色階數", "階調数", "Levels"), v.into(), 2, 255),
            Self::Threshold(v) => add(l.text("臨界值", "しきい値", "Threshold"), v.into(), 0, 255),
            Self::Screen(t) => return t.controls(l),
            Self::Greyscale | Self::Invert => {}
        }
        out
    }
    pub fn with_values(self, v: &[i32]) -> Option<Self> {
        let controls = self.controls(Lang::En);
        if controls.len() != v.len()
            || controls
                .iter()
                .zip(v)
                .any(|(c, x)| !(c.min..=c.max).contains(x))
        {
            return None;
        }
        let op = match self {
            Self::Brightness(..) => Self::Brightness(v[0] as _, v[1] as _),
            Self::Hsv(..) => Self::Hsv(v[0] as _, v[1] as _, v[2] as _),
            Self::Levels(..) => Self::Levels(v[0] as _, v[1] as _, v[2] as _, v[3] as _, v[4] as _),
            Self::Curves(_) => Self::Curves(std::array::from_fn(|j| v[j] as _)),
            Self::Balance(_) => Self::Balance(std::array::from_fn(|j| v[j] as _)),
            Self::Posterize(_) => Self::Posterize(v[0] as _),
            Self::Threshold(_) => Self::Threshold(v[0] as _),
            Self::Screen(t) => {
                Self::Screen(ScreenTone::new(v[0] as _, v[1] as _, v[2] as _, v[3], v[4]))
                    .at_dpi(t.dpi())
            }
            _ => self,
        };
        op.valid().then_some(op)
    }
    pub fn valid(self) -> bool {
        let within = |n: i16| (-100..=100).contains(&n);
        match self {
            Self::Brightness(b, c) => within(b) && within(c),
            Self::Hsv(h, s, v) => (-180..=180).contains(&h) && within(s) && within(v),
            Self::Levels(b, w, g, ..) => b < w && (5..=1200).contains(&g),
            Self::Balance(o) => o.iter().all(|x| (-255..=255).contains(x)),
            Self::Posterize(n) => n >= 2,
            Self::Screen(t) => t.valid(),
            _ => true,
        }
    }
    // A monotone cubic Hermite segment, including local extrema, prevents
    // ringing in flat portions. Identity nodes give an exact linear ramp.
    fn curve(nodes: [u8; 5], x: u8) -> u8 {
        let x = x as usize;
        let i = x / 64;
        let span = |k| if k == 3 { 63. } else { 64. };
        let slope = |k: usize| (nodes[k + 1] as f32 - nodes[k] as f32) / span(k);
        let tangent = |k| match k {
            0 => slope(0),
            4 => slope(3),
            _ => {
                let (a, b) = (slope(k - 1), slope(k));
                if a * b <= 0. {
                    0.
                } else {
                    2. * a * b / (a + b)
                }
            }
        };
        let t = (x % 64) as f32 / span(i);
        let u = 1. - t;
        (u * u * ((1. + 2. * t) * nodes[i] as f32 + t * tangent(i) * span(i))
            + t * t * ((1. + 2. * u) * nodes[i + 1] as f32 - u * tangent(i + 1) * span(i)))
        .round() as u8
    }
    fn channel(self, x: u8) -> u8 {
        match self {
            Self::Brightness(b, c) => {
                let factor = (100. + c as f32) / (100. - c as f32).max(1.);
                ((x as f32 - 127.5) * factor + 127.5 + b as f32 * 2.55).round() as u8
            }
            Self::Levels(b, w, g, lo, hi) => {
                let t = x.saturating_sub(b) as f32 / (w - b) as f32;
                (lo as f32 + t.min(1.).powf(100. / g as f32) * (hi as f32 - lo as f32)).round()
                    as u8
            }
            Self::Curves(nodes) => Self::curve(nodes, x),
            Self::Invert => 255 - x,
            Self::Posterize(n) => {
                let m = (n - 1) as u32;
                (((x as u32 * m + 127) / 255 * 255 + m / 2) / m) as u8
            }
            _ => x,
        }
    }
    pub fn ramp(self) -> [u8; 256] {
        let valid = self.valid();
        std::array::from_fn(|x| {
            if valid {
                self.channel(x as u8)
            } else {
                x as u8
            }
        })
    }
    pub(crate) fn apply(self, pixels: &mut [u8], layer: &Layer, k: u32, page: &Page) {
        if let Self::Screen(t) = self {
            return t.apply(pixels, layer, k, page);
        }
        let mask = layer.info.mask && layer.mask_enabled;
        let tile = mask.then(|| layer.mask.get(&k)).flatten();
        let fallback = if mask { layer.mask_default } else { 255 };
        if tile.is_none() && fallback == 0 {
            return;
        }
        let lut = self.ramp();
        for (i, p) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            if p[3] == 0 {
                continue;
            }
            let opacity = mul(layer.opacity, tile.map_or(fallback, |v| v[i]));
            if opacity == 0 {
                continue;
            }
            let c = [p[0], p[1], p[2]];
            let corrected = match self {
                Self::Greyscale => [grey(c); 3],
                Self::Threshold(t) => [if grey(c) >= t { 255 } else { 0 }; 3],
                Self::Hsv(h, s, v) => {
                    let [a, b, d] = rgb_hsv(c);
                    let s = s as f32 / 100.;
                    let sat = if s <= 0. {
                        b * (1. + s)
                    } else if b > 0. {
                        b + (1. - b) * s
                    } else {
                        0.
                    };
                    hsv_rgb(a + h as f32, sat, d + v as f32 / 100.)
                }
                Self::Balance(offset) => {
                    std::array::from_fn(|n| (c[n] as i16 + offset[n]).clamp(0, 255) as u8)
                }
                _ => c.map(|x| lut[x as usize]),
            };
            composite_pixel(p, &corrected, opacity, layer.blend, true)
        }
    }
}

fn insert_tone(p: &mut Page, op: ToneAdjustment, name: &str) -> bool {
    if !op.valid() || p.layer_count() >= MAX_LAYERS || !p.parent_unlocked(p.active) {
        return false;
    }
    let mut layer = p.fresh(name);
    layer.kind = Kind::Adjustment;
    layer.adjustment = Some(op);
    layer.parent = p.current().parent;
    layer.clip = p.current().clip;
    // Don't turn existing clipped siblings into an orphaned clipping run.
    if !layer.clip {
        for i in p.active + 1..p.layer_count() {
            if p.layers[i].parent == layer.parent {
                if !p.layers[i].clip {
                    break;
                }
                p.active = i;
            }
        }
    }
    p.active += 1;
    p.layers.insert(p.active, layer);
    true
}
impl Engine {
    pub fn add_tone_layer(&mut self, op: ToneAdjustment, lang: Lang) -> bool {
        self.apply_tone_settings(op, lang, 255, false)
    }
    pub fn apply_tone_settings(
        &mut self,
        op: ToneAdjustment,
        lang: Lang,
        opacity: u8,
        edit: bool,
    ) -> bool {
        let selection = self.selection.clone();
        self.edit(|d| {
            let op = op.at_dpi(d.settings.dpi);
            let p = &mut d.page;
            if edit {
                if !op.valid()
                    || !p.unlocked(p.active)
                    || p.current().adjustment.is_none()
                    || p.current().adjustment == Some(op) && p.current().opacity == opacity
                {
                    return false;
                }
                p.layers[p.active].adjustment = Some(op);
                p.layers[p.active].opacity = opacity;
                return true;
            }
            if !insert_tone(p, op, op.title(lang)) {
                return false;
            }
            p.layers[p.active].opacity = opacity;
            if let Some(sel) = selection {
                let cols = p.cols();
                let layer = &mut p.layers[p.active];
                layer.info.mask = true;
                layer.mask_default = 0;
                for (x, y, v) in sel.pixels(p.w, p.h) {
                    layer.mask.set(cols, x, y, [v], 0);
                }
            }
            true
        })
    }
    pub fn edit_tone_layer(&mut self, op: ToneAdjustment) -> bool {
        self.apply_tone_settings(op, Lang::En, self.state.current().opacity, true)
    }
}

/// Bounded, isolated preview of the actual stack, including layers above the
/// adjustment. Sampling is done once per open dialog, never per slider tick.
pub struct TonePreview {
    page: Page,
    dpi: u16,
    origin: [usize; 2],
    paper: Rgb,
    original: Option<ToneAdjustment>,
    glaze: Option<crate::glaze::Tone>,
}
impl TonePreview {
    pub fn new(e: &Engine, op: ToneAdjustment, edit: bool, size: usize) -> Option<Self> {
        let d = e.doc();
        let mut p = d.page.clone();
        let original = if edit {
            Some(p.current().adjustment?)
        } else {
            if !insert_tone(&mut p, op, "") {
                return None;
            }
            None
        };
        let detail = matches!(op, ToneAdjustment::Screen(_));
        let origin = Self::sample_area(&mut p, e, edit, size, detail);
        let glaze = (p.current().parent.is_some() && p.layers.iter().any(|l| l.extra.has_pigment))
            .then(|| crate::glaze::Tone::new(d));
        Some(Self {
            page: p,
            dpi: d.settings.dpi,
            origin,
            paper: d.settings.paper,
            original,
            glaze,
        })
    }
    pub(crate) fn sample(p: &mut Page, e: &Engine, edit: bool, size: usize) {
        Self::sample_area(p, e, edit, size, false);
    }
    fn sample_area(p: &mut Page, e: &Engine, edit: bool, size: usize, detail: bool) -> [usize; 2] {
        let d = e.doc();
        let scale = size.clamp(1, 384).min(p.w.max(p.h));
        let (w, h) = if detail {
            (p.w.min(scale), p.h.min(scale))
        } else {
            (
                (p.w * scale / p.w.max(p.h)).max(1),
                (p.h * scale / p.w.max(p.h)).max(1),
            )
        };
        let origin = if detail {
            screen::preview_origin(p, e, edit, w, h)
        } else {
            [0, 0]
        };
        let cols = w.div_ceil(SIDE);
        let src_cols = d.cols();
        let coords = (0..w * h)
            .map(|i| {
                if detail {
                    return (origin[0] + i % w, origin[1] + i / w);
                }
                (
                    ((2 * (i % w) + 1) * d.w) / (2 * w),
                    ((2 * (i / w) + 1) * d.h) / (2 * h),
                )
            })
            .collect::<Vec<_>>();
        for (index, layer) in p.layers.iter_mut().enumerate() {
            if detail {
                layer.adjustment = layer.adjustment.map(|op| op.at_origin(origin));
            }
            let mut ink = Ink::default();
            let mut pigment = Ink::default();
            let mut mask = Matte::default();
            let selection = if !edit && index == p.active {
                e.selection()
            } else {
                None
            };
            if selection.is_some() {
                layer.info.mask = true;
                layer.mask_default = 0;
            }
            if layer.tiles.is_empty()
                && layer.pigment.is_empty()
                && layer.mask.is_empty()
                && selection.is_none()
            {
                continue;
            }
            for (i, &(x, y)) in coords.iter().enumerate() {
                if !layer.pigment.is_empty() {
                    let c = layer.pigment.read(src_cols, x, y, 0);
                    if c[3] != 0 {
                        pigment.set(cols, i % w, i / w, c, 0);
                    }
                }
                if !layer.tiles.is_empty() {
                    let c = layer.tiles.read(src_cols, x, y, 0);
                    if c[3] != 0 {
                        ink.set(cols, i % w, i / w, c, 0);
                    }
                }
                if layer.info.mask {
                    let default = layer.mask_default;
                    let value = selection.map_or_else(
                        || layer.mask.read(src_cols, x, y, default)[0],
                        |s| s.sample(x, y),
                    );
                    if value != default {
                        mask.set(cols, i % w, i / w, [value], default);
                    }
                }
            }
            layer.tiles = ink;
            layer.pigment = pigment;
            layer.mask = mask;
        }
        p.w = w;
        p.h = h;
        origin
    }
    pub fn dimensions(&self) -> (usize, usize) {
        (self.page.w, self.page.h)
    }
    pub fn dpi(&self) -> u16 {
        self.dpi
    }
    pub fn render(&mut self, op: Option<ToneAdjustment>) -> Vec<u8> {
        let p = &mut self.page;
        let op = op.filter(|v| v.valid()).or(self.original);
        let l = &mut p.layers[p.active];
        l.hidden = op.is_none();
        l.adjustment = op.map(|v| v.at_dpi(self.dpi).at_origin(self.origin));
        // The adjustment can sit inside a group that drives a second layer.
        if let Some(tone) = &self.glaze {
            crate::glaze::refresh_page(p, None, tone, &mut BTreeSet::new());
        }
        p.render_all(Some(self.paper), View::DISPLAY)
    }
    pub fn render_with_opacity(&mut self, op: ToneAdjustment, opacity: u8) -> Vec<u8> {
        let i = self.page.active;
        let old = self.page.layers[i].opacity;
        self.page.layers[i].opacity = opacity;
        let result = self.render(Some(op));
        self.page.layers[i].opacity = old;
        result
    }
}

impl Page {
    pub(crate) fn baked_pixels(&self, paper: Option<Rgb>, view: View) -> Ink {
        let mut ink = Ink::default();
        let mut t = vec![0; BYTES];
        let keys: BTreeSet<_> = if paper.is_some() || self.has_screen() {
            (0..self.span() as u32).collect()
        } else {
            self.layers
                .iter()
                .flat_map(|l| l.tiles.keys().copied())
                .collect()
        };
        for k in keys {
            self.compose(k, &mut t, paper, view);
            if paper.is_some() {
                let w = (self.w - k as usize % self.cols() * SIDE).min(SIDE);
                let h = (self.h - k as usize / self.cols() * SIDE).min(SIDE);
                for (row, px) in t.as_chunks_mut::<{ SIDE * 4 }>().0.iter_mut().enumerate() {
                    let left = if row >= h { 0 } else { w * 4 };
                    px[left..].fill(0)
                }
            }
            if t.iter().any(|&a| a != 0) {
                ink.insert(k, Arc::new(t.clone()));
            }
        }
        ink
    }
}

impl Snapshot {
    /// For an interchange format without matching live adjustments. Only the
    /// export copy changes. Its visible composite has no paper or helper pixels.
    pub fn bake_adjustments_for_export(&self) -> Option<Self> {
        let id = self.layers.iter().find(|l| l.adjustment.is_some())?.id;
        let mut result = self.clone();
        let mut rendered = Layer::new(id, "Irism RGB");
        rendered.tiles = self.baked_pixels(None, View::EXPORT);
        result.layers.retain(|l| l.adjustment.is_none());
        for layer in &mut result.layers {
            if layer.parent.is_none() {
                layer.hidden = true;
            }
        }
        result.active = result.layer_count();
        result.layers.push(rendered);
        Some(result)
    }
}
