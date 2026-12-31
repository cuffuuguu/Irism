//! Live colour correction. Parameters, optional mask and opacity belong to
//! the layer. Source pixels and the original selection are never rewritten.
use crate::*;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, sync::Arc};
mod clip_map;
mod gradient;
mod histogram;
mod preset;
mod rgb;
mod viewport;
pub use preset::TonePreset;
pub use rgb::RgbCurves;
pub use viewport::{ToneView, ToneViewSource};
mod screen;
pub use clip_map::ClipMap;
pub use gradient::GradientMap;
pub use screen::ScreenTone;
type ClipPoints = Option<Arc<Vec<[u16; 2]>>>;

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
    // Same controls, different transfer functions on a CSP layer.
    ClipBrightness(i16, i16),
    ClipHsv(i16, i16, i16),
    /// Shadows, midtones and highlights. The numeric command edits midtones
    /// and luminance. The Windows editor can switch among all three ranges.
    ClipBalance([[i16; 3]; 3], bool),
    // Black, midpoint, white, output low, output high. Preserve 16-bit precision.
    ClipLevels([u16; 5]),
    ClipCurves([[u16; 2]; 5], u8),
    ClipPosterize(u8),
    ClipThreshold(u8),
    ClipGradientMap,
    GradientMap(GradientMap),
    RgbCurves,
}

#[derive(Clone, Copy)]
pub struct ToneControl {
    pub title: &'static str,
    pub value: i32,
    pub min: i32,
    pub max: i32,
}

impl ToneAdjustment {
    pub const PRESETS: [(&'static str, Self); 11] = [
        ("tone.brightness", Self::Brightness(0, 0)),
        ("tone.hsv", Self::Hsv(0, 0, 0)),
        ("tone.levels", Self::Levels(0, 255, 100, 0, 255)),
        ("tone.curves", Self::Curves([0, 64, 128, 192, 255])),
        ("tone.balance", Self::Balance([0; 3])),
        ("tone.grey", Self::Greyscale),
        ("tone.invert", Self::Invert),
        ("tone.posterize", Self::Posterize(6)),
        ("tone.threshold", Self::Threshold(128)),
        ("tone.gradient", Self::GradientMap(GradientMap::DEFAULT)),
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
            Self::Brightness(..) | Self::ClipBrightness(..) => l.text(
                "亮度／對比度",
                "明るさ・コントラスト",
                "Brightness / contrast",
            ),
            Self::Hsv(..) | Self::ClipHsv(..) => l.text(
                "色相／彩度／明度",
                "色相・彩度・明度",
                "Hue / saturation / brightness",
            ),
            Self::Levels(..) | Self::ClipLevels(_) => l.text("色階補償", "レベル補正", "Levels"),
            Self::RgbCurves | Self::Curves(_) | Self::ClipCurves(..) => {
                l.text("色調曲線", "トーンカーブ", "Tone curve")
            }
            Self::ClipBalance(..) | Self::Balance(_) => {
                l.text("色彩平衡", "カラーバランス", "Colour balance")
            }
            Self::GradientMap(_) | Self::ClipGradientMap => match l {
                Lang::ZhHans => "渐变映射",
                Lang::Ko => "그라데이션 맵",
                _ => l.text("漸層對應", "グラデーションマップ", "Gradient map"),
            },
            Self::Greyscale => l.text("灰階", "グレースケール", "Greyscale"),
            Self::Invert => l.text("色調反轉", "階調の反転", "Invert"),
            Self::Posterize(_) | Self::ClipPosterize(_) => {
                l.text("色階分離", "階調化", "Posterize")
            }
            Self::Threshold(_) | Self::ClipThreshold(_) => l.text("二值化", "二値化", "Threshold"),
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
            Self::Brightness(b, c) | Self::ClipBrightness(b, c) => {
                add(l.text("亮度", "明るさ", "Brightness"), b.into(), -100, 100);
                add(
                    l.text("對比度", "コントラスト", "Contrast"),
                    c.into(),
                    -100,
                    100,
                );
            }
            Self::Hsv(h, s, v) | Self::ClipHsv(h, s, v) => {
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
            Self::ClipLevels(points) => {
                let labels = [
                    l.text("輸入黑點", "入力の黒点", "Input black"),
                    l.text("中間點", "中間点", "Midpoint"),
                    l.text("輸入白點", "入力の白点", "Input white"),
                    l.text("輸出黑點", "出力の黒点", "Output black"),
                    l.text("輸出白點", "出力の白点", "Output white"),
                ];
                for (name, value) in labels.into_iter().zip(points) {
                    add(name, clip_value(value), 0, 255);
                }
            }
            Self::ClipCurves(points, count) => {
                let labels = [
                    l.text("總曲線 1", "合成 1", "Master 1"),
                    l.text("總曲線 2", "合成 2", "Master 2"),
                    l.text("總曲線 3", "合成 3", "Master 3"),
                    l.text("總曲線 4", "合成 4", "Master 4"),
                    l.text("總曲線 5", "合成 5", "Master 5"),
                ];
                for (name, [_, value]) in labels.into_iter().zip(points).take(count as usize) {
                    add(name, clip_value(value), 0, 255);
                }
            }
            Self::Curves(points) => {
                for (label, v) in ["0 →", "64 →", "128 →", "192 →", "255 →"]
                    .into_iter()
                    .zip(points)
                {
                    add(label, v.into(), 0, 255);
                }
            }
            Self::ClipBalance([_, [r, g, b], _], keep) => {
                add(
                    l.text("中調 青 ↔ 紅", "中間調 青緑 ↔ 赤", "Mid cyan ↔ red"),
                    r.into(),
                    -100,
                    100,
                );
                add(
                    l.text("中調 洋紅 ↔ 綠", "中間調 赤紫 ↔ 緑", "Mid magenta ↔ green"),
                    g.into(),
                    -100,
                    100,
                );
                add(
                    l.text("中調 黃 ↔ 藍", "中間調 黄 ↔ 青", "Mid yellow ↔ blue"),
                    b.into(),
                    -100,
                    100,
                );
                add(
                    l.text("保留亮度 0/1", "輝度保持 0/1", "Keep luminance 0/1"),
                    i32::from(keep),
                    0,
                    1,
                );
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
            Self::Posterize(v) | Self::ClipPosterize(v) => {
                add(l.text("色階數", "階調数", "Levels"), v.into(), 2, 255)
            }
            Self::Threshold(v) | Self::ClipThreshold(v) => {
                add(l.text("臨界值", "しきい値", "Threshold"), v.into(), 0, 255)
            }
            Self::Screen(t) => return t.controls(l),
            Self::GradientMap(map) => {
                let smooth = match l {
                    Lang::Zh => "平滑過渡",
                    Lang::ZhHans => "平滑过渡",
                    Lang::Ja => "滑らかに補間",
                    Lang::Ko => "부드러운 전환",
                    Lang::En => "Smooth transitions",
                };
                add(smooth, i32::from(map.smooth()), 0, 1);
            }
            Self::RgbCurves | Self::ClipGradientMap | Self::Greyscale | Self::Invert => {}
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
            Self::GradientMap(map) => Self::GradientMap(map.with_smoothing(v[0] == 1)),
            Self::ClipBrightness(..) => Self::ClipBrightness(v[0] as _, v[1] as _),
            Self::ClipHsv(..) => Self::ClipHsv(v[0] as _, v[1] as _, v[2] as _),
            Self::ClipBalance(mut shifts, _) => {
                shifts[1] = std::array::from_fn(|i| v[i] as i16);
                Self::ClipBalance(shifts, v[3] == 1)
            }
            Self::ClipLevels(mut points) => {
                for (p, &val) in points.iter_mut().zip(v) {
                    if clip_value(*p) != val {
                        *p = val as u16 * 257;
                    }
                }
                Self::ClipLevels(points)
            }
            Self::ClipCurves(mut points, count) => {
                for (p, &val) in points.iter_mut().zip(v) {
                    if clip_value(p[1]) != val {
                        p[1] = val as u16 * 257;
                    }
                }
                Self::ClipCurves(points, count)
            }
            Self::ClipThreshold(_) => Self::ClipThreshold(v[0] as _),
            Self::ClipPosterize(_) => Self::ClipPosterize(v[0] as _),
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
            Self::Brightness(b, c) | Self::ClipBrightness(b, c) => within(b) && within(c),
            Self::Hsv(h, s, v) | Self::ClipHsv(h, s, v) => {
                (-180..=180).contains(&h) && within(s) && within(v)
            }
            Self::ClipBalance(shifts, _) => shifts.into_iter().flatten().all(within),
            Self::ClipLevels([b, m, w, ..]) => b < m && m < w,
            Self::ClipCurves(points, n) => {
                (1..=5).contains(&n) && points[..n as usize].windows(2).all(|v| v[0][0] < v[1][0])
            }
            Self::Levels(b, w, g, ..) => b < w && (5..=1200).contains(&g),
            Self::Balance(o) => o.iter().all(|x| (-255..=255).contains(x)),
            Self::Posterize(n) | Self::ClipPosterize(n) => n >= 2,
            Self::Screen(t) => t.valid(),
            Self::GradientMap(map) => map.valid(),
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
    fn clip_master(self, x: u8) -> f32 {
        let v = f64::from(x);
        let result = match self {
            Self::ClipBrightness(b, c) => {
                let b = f64::from(b);
                let f = f64::from(c) * 0.01;
                if c == 100 {
                    if v + b > 127.5 { 255. } else { 0. }
                } else if c > 0 {
                    (v + b - 127.5) / (1. - f) + 127.5
                } else {
                    (v - 127.5) * (1. + f) + 127.5 + b
                }
            }
            Self::ClipLevels(points) => {
                let [black, mid, white, low, high] = points.map(|n| n as f64 / 65535.);
                let width = (white - black).max(1e-6);
                let exponent = 0.5f64.ln() / ((mid - black) / width).clamp(1e-6, 1. - 1e-6).ln();
                let normalized = ((v / 255. - black) / width).clamp(0., 1.);
                (low + (high - low) * normalized.powf(exponent)) * 255.
            }
            Self::ClipCurves(points, n) => {
                clip_curve(&points[..usize::from(n.min(5))], v * 257.) / 257.
            }
            _ => v,
        };
        result.clamp(0., 255.) as f32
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
            Self::ClipPosterize(n) => ((x as u32 * n as u32 / 256) * 255 / (n - 1) as u32) as u8,
            Self::ClipBrightness(..) | Self::ClipLevels(_) | Self::ClipCurves(..) => {
                self.clip_master(x).round() as u8
            }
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
    /// Long curves retain all original knots. In the five-control editor the
    /// outer knots and the three nearest quartiles remain directly editable.
    pub(crate) fn clip_curve_index(slot: usize, count: usize) -> usize {
        if count <= 5 {
            slot
        } else {
            (slot * (count - 1) + 2) / 4
        }
    }
    // Store the five quick controls in the original compact adjustment and
    // the intervening knots in Extra. Keep one partition for import and edit.
    pub(crate) fn split_clip_nodes(nodes: &[[u16; 2]]) -> Option<(Self, ClipPoints)> {
        if !(1..=32).contains(&nodes.len()) || nodes.windows(2).any(|p| p[0][0] >= p[1][0]) {
            return None;
        }
        let mut points = [[0; 2]; 5];
        let mut rest = Vec::new();
        let mut quick = 0;
        for (i, &point) in nodes.iter().enumerate() {
            if quick < 5 && Self::clip_curve_index(quick, nodes.len()) == i {
                points[quick] = point;
                quick += 1;
            } else {
                rest.push(point);
            }
        }
        Some((
            Self::ClipCurves(points, quick as u8),
            (!rest.is_empty()).then(|| Arc::new(rest)),
        ))
    }
    pub(crate) fn clip_nodes(self, hidden: &ClipPoints) -> Option<Vec<[u16; 2]>> {
        let Self::ClipCurves(points, n) = self else {
            return None;
        };
        if !self.valid() {
            return None;
        }
        if let Some(extra) = hidden {
            let all = self.expand_clip_points(extra)?;
            Some(all[..5 + extra.len()].to_vec())
        } else {
            Some(points[..n as usize].to_vec())
        }
    }
    fn expand_clip_points(self, hidden: &[[u16; 2]]) -> Option<[[u16; 2]; 32]> {
        let Self::ClipCurves(points, 5) = self else {
            return None;
        };
        if !(1..=27).contains(&hidden.len()) {
            return None;
        }
        let count = hidden.len() + 5;
        let mut visible = 0;
        let mut all = [[0; 2]; 32];
        for (i, p) in all.iter_mut().take(count).enumerate() {
            *p = if visible < 5 && Self::clip_curve_index(visible, count) == i {
                visible += 1;
                points[visible - 1]
            } else {
                *hidden.get(i - visible)?
            };
        }
        all[..count]
            .windows(2)
            .all(|pair| pair[0][0] < pair[1][0])
            .then_some(all)
    }
    pub(crate) fn valid_clip_points(self, points: Option<&[[u16; 2]]>) -> bool {
        points.is_none_or(|p| self.expand_clip_points(p).is_some())
    }
    fn clip_master_table(self, hidden: &ClipPoints) -> [f32; 256] {
        if let Some(hidden) = hidden
            && let Some(all) = self.expand_clip_points(hidden)
        {
            let points = &all[..hidden.len() + 5];
            std::array::from_fn(|i| (clip_curve(points, i as f64 * 257.) / 257.) as f32)
        } else {
            std::array::from_fn(|i| self.clip_master(i as u8))
        }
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
        let channel_lut = if let Self::RgbCurves = self {
            layer
                .extra
                .rgb_curves
                .as_ref()
                .map(|curves| *curves.table())
        } else if let Self::GradientMap(map) = self {
            Some(map.ramp())
        } else if let Self::ClipBalance(shifts, keep) = self {
            Some(clip_balance_table(shifts, keep))
        } else if matches!(self, Self::ClipLevels(_) | Self::ClipCurves(..)) {
            let master = self.clip_master_table(&layer.extra.clip_curve_points);
            let channels = layer.extra.clip_curve_channels.as_ref();
            let table: [[u8; 3]; 256] = std::array::from_fn(|i| {
                let triplet = channels
                    .and_then(|t| t.get(i))
                    .copied()
                    .unwrap_or([i as f32; 3]);
                triplet.map(|x| {
                    let j = (x as usize).min(254);
                    (master[j] + (master[j + 1] - master[j]) * (x - j as f32)).round() as u8
                })
            });
            Some(table)
        } else {
            None
        };
        let lut = if channel_lut.is_none() {
            self.ramp()
        } else {
            [0; 256]
        };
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
                Self::ClipHsv(h, s, v) => clip_hsv(c, h, s, v),
                Self::GradientMap(_) => channel_lut.as_ref().unwrap()[GradientMap::luma(c)],
                Self::ClipGradientMap => layer
                    .extra
                    .clip_gradient_map
                    .as_ref()
                    .map_or(c, |m| m.apply(c)),
                Self::RgbCurves
                | Self::ClipLevels(_)
                | Self::ClipCurves(..)
                | Self::ClipBalance(..) => {
                    let Some(table) = channel_lut.as_ref() else {
                        continue;
                    };
                    std::array::from_fn(|i| table[c[i] as usize][i])
                }
                Self::ClipThreshold(t) => {
                    let [r, g, b] = c.map(u32::from);
                    [if (r * 306 + g * 601 + b * 117) >> 10 >= t as u32 {
                        255
                    } else {
                        0
                    }; 3]
                }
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

// The shadow/highlight bounds and gamma parameters match the empirical
// transfer function used by csp-format. Compute once per tile and share the
// operation with IRSP readers on platforms without the CLIP parser.
fn clip_balance_table(shifts: [[i16; 3]; 3], keep: bool) -> [[u8; 3]; 256] {
    let [dark, mid, light] = shifts.map(|row| row.map(f64::from));
    let positive = |x: f64| x.max(0.);
    let negative = |x: f64| (-x).max(0.);
    let mut table = [[0; 3]; 256];
    for c in 0..3 {
        let [d, m, h] = [dark[c], mid[c], light[c]];
        let (black, white, exponent) = if keep {
            let black = (dark.into_iter().map(positive).sum::<f64>() - d).min(254.);
            let white = (255. - light.into_iter().map(negative).sum::<f64>() - h).max(black + 1.);
            let mean = mid.into_iter().sum::<f64>() / 3.;
            (black, white, (mean - m) * 0.0064)
        } else {
            let black = negative(d) * (0.99 - 0.00032 * negative(d));
            let white = 255. - positive(h) * 0.9575;
            let log_gamma = negative(d) * (0.0034 + 3.4e-6 * negative(d)) - positive(d) * 0.00225
                + negative(m) * (0.00466 + 1.88e-5 * negative(m))
                - positive(m) * 0.0055
                + negative(h) * 0.0024
                - positive(h) * 0.00331;
            (black, white, log_gamma)
        };
        let gamma = exponent.exp();
        for (v, row) in table.iter_mut().enumerate() {
            let t = ((v as f64 - black) / (white - black)).clamp(0., 1.);
            row[c] = ((t.powf(gamma) * 255.) as f32).round() as u8;
        }
    }
    table
}

fn clip_value(x: u16) -> i32 {
    (i32::from(x) + 128) / 257
}

// Interpolate the containing quadratic span on the 1/256 grid used by
// csp-format. Do not allocate splines on every tile redraw.
fn clip_curve(points: &[[u16; 2]], x: f64) -> f64 {
    clip_spline(points, x, f64::from)
}
// A tone curve stores 16-bit coordinates. Gradient-map interpolation
// points are floats and must not be rounded to that grid on import.
fn clip_spline<T: Copy>(points: &[[T; 2]], x: f64, value: impl Fn(T) -> f64 + Copy) -> f64 {
    let Some(first) = points.first() else {
        return x;
    };
    let last = points.last().unwrap();
    if x <= value(first[0]) {
        return value(first[1]);
    }
    if x >= value(last[0]) {
        return value(last[1]);
    }
    let linear = |a: [f64; 2], b: [f64; 2]| {
        if b[0] <= a[0] {
            return b[1];
        }
        a[1] + (x - a[0]) * (b[1] - a[1]) / (b[0] - a[0])
    };
    let mut start = first.map(value);
    for i in 1..points.len() - 1 {
        let mid = points[i].map(value);
        let mut stop = points[i + 1].map(value);
        if i + 2 < points.len() {
            stop = [(mid[0] + stop[0]) * 0.5, (mid[1] + stop[1]) * 0.5];
        }
        if x <= stop[0] {
            let sample = |index: u16| -> [f64; 2] {
                let t = f64::from(index) / 256.;
                std::array::from_fn(|k| {
                    start[k]
                        + t * (2. * (mid[k] - start[k]) + t * (stop[k] - 2. * mid[k] + start[k]))
                })
            };
            let (mut a, mut b) = (0, 256);
            while b - a > 1 {
                let m = (a + b) / 2;
                if sample(m)[0] < x {
                    a = m;
                } else {
                    b = m;
                }
            }
            return linear(sample(a), sample(b));
        }
        start = stop;
    }
    linear(start, last.map(value))
}

// CSP's "value" also moves the saturation. Work in chroma coordinates
// so that achromatic pixels stay neutral, including at total desaturation.
fn clip_hsv(rgb: [u8; 3], hue: i16, sat: i16, val: i16) -> [u8; 3] {
    let [r, g, b] = rgb.map(f64::from);
    let top = r.max(g).max(b);
    let width = top - r.min(g).min(b);
    let v = val as f64 / 100.;
    let light = top * (1. - v.abs()) + 255. * v.max(0.);
    if width == 0. || light <= 0. || v == 1. {
        return [light.round() as u8; 3];
    }
    let sector = if r == top {
        (g - b) / width
    } else if g == top {
        2. + (b - r) / width
    } else {
        4. + (r - g) / width
    };
    let h = (sector + hue as f64 / 60.).rem_euclid(6.);
    let saturation = width / top * (1. - v.max(0.));
    let delta = sat as f64 / 100.;
    let (bright, s) = if sat <= 0 {
        (
            light * (1. + delta * saturation / 2.),
            saturation * (1. + delta),
        )
    } else {
        let amount = (delta * (1. - saturation)).min(255. / light - 1.);
        (light * (1. + amount), saturation + amount)
    };
    [0., 4., 2.].map(|phase| {
        let ramp = ((h + phase).rem_euclid(6.) - 3.).abs() - 1.;
        (bright * (1. - s * (1. - ramp.clamp(0., 1.)))).round() as u8
    })
}

fn insert_tone(p: &mut Page, op: ToneAdjustment, name: &str) -> bool {
    if !op.valid() || p.layer_count() >= MAX_LAYERS || !p.parent_unlocked(p.active) {
        return false;
    }
    let mut layer = p.fresh(name);
    layer.kind = Kind::Adjustment;
    layer.adjustment = Some(op);
    if op == ToneAdjustment::RgbCurves {
        Arc::make_mut(&mut layer.extra).rgb_curves = Some(Arc::new(RgbCurves::default()));
    }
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
        self.apply_tone_data(op, lang, opacity, edit, None)
    }
    fn apply_tone_data(
        &mut self,
        op: ToneAdjustment,
        lang: Lang,
        opacity: u8,
        edit: bool,
        curves: Option<Arc<RgbCurves>>,
    ) -> bool {
        let selection = self.selection.clone();
        self.edit(|d| {
            let op = op.at_dpi(d.settings.dpi);
            let p = &mut d.page;
            if edit {
                if !op.valid()
                    || !p.unlocked(p.active)
                    || p.current().adjustment.is_none()
                    || p.current().adjustment == Some(op)
                        && p.current().opacity == opacity
                        && curves
                            .as_ref()
                            .is_none_or(|v| p.layers[p.active].extra.rgb_curves.as_ref() == Some(v))
                {
                    return false;
                }
                let prior = p.current().adjustment.unwrap();
                if std::mem::discriminant(&op) != std::mem::discriminant(&prior) {
                    let extra = Arc::make_mut(&mut p.layers[p.active].extra);
                    extra.clip_curve_channels = None;
                    extra.clip_curve_points = None;
                    extra.clip_gradient_map = None;
                    extra.rgb_curves =
                        (op == ToneAdjustment::RgbCurves).then(|| Arc::new(RgbCurves::default()));
                }
                if let Some(c) = curves {
                    Arc::make_mut(&mut p.layers[p.active].extra).rgb_curves = Some(c);
                }
                p.layers[p.active].adjustment = Some(op);
                p.layers[p.active].opacity = opacity;
                return true;
            }
            if !insert_tone(p, op, op.title(lang)) {
                return false;
            }
            if let Some(c) = curves {
                Arc::make_mut(&mut p.layers[p.active].extra).rgb_curves = Some(c);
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
    /// Move existing CSP master knots without quantizing untouched axes or
    /// changing the imported RGB channels. Node count and X order are fixed.
    pub fn edit_clip_curve_nodes(&mut self, nodes: &[[u16; 2]]) -> bool {
        self.edit_clip_curve_nodes_with_opacity(nodes, self.state.current().opacity)
    }
    pub fn edit_clip_curve_nodes_with_opacity(&mut self, nodes: &[[u16; 2]], opacity: u8) -> bool {
        let Some((op, hidden)) = ToneAdjustment::split_clip_nodes(nodes) else {
            return false;
        };
        self.edit(|d| {
            let i = d.active();
            if !d.unlocked(i)
                || d.clip_curve_nodes(i)
                    .is_none_or(|current| current.len() != nodes.len())
            {
                return false;
            }
            let layer = &mut d.layers[i];
            if layer.adjustment == Some(op)
                && layer.opacity == opacity
                && layer.extra.clip_curve_points == hidden
            {
                return false;
            }
            layer.adjustment = Some(op);
            layer.opacity = opacity;
            Arc::make_mut(&mut layer.extra).clip_curve_points = hidden;
            true
        })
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
    curve_count: Option<usize>,
    original_rgb: Option<Arc<RgbCurves>>,
    edited_rgb: Option<Arc<RgbCurves>>,
    original_clip_points: ClipPoints,
    edited_clip_points: ClipPoints,
    glaze: Option<crate::glaze::Tone>,
}
impl Page {
    /// All CSP master curve knots in increasing input order, in 16-bit units.
    pub fn clip_curve_nodes(&self, index: usize) -> Option<Vec<[u16; 2]>> {
        let layer = self.layers.get(index)?;
        if let Some(curves) = &layer.extra.rgb_curves {
            return Some(curves.points(0)?.to_vec());
        }
        layer.adjustment?.clip_nodes(&layer.extra.clip_curve_points)
    }
    pub fn clip_curve_hidden_points(&self, index: usize) -> usize {
        self.layers
            .get(index)
            .and_then(|l| l.extra.clip_curve_points.as_ref())
            .map_or(0, |p| p.len())
    }
}
impl TonePreview {
    pub fn clip_curve_nodes_for(&self, op: ToneAdjustment) -> Option<Vec<[u16; 2]>> {
        op.clip_nodes(&self.edited_clip_points)
    }
    /// Returns the synchronized quick controls. The preview retains the
    /// remaining knots and can still render the untouched source with None.
    pub fn set_clip_curve_nodes(&mut self, nodes: &[[u16; 2]]) -> Option<ToneAdjustment> {
        if self.curve_count != Some(nodes.len()) {
            return None;
        }
        let (op, hidden) = ToneAdjustment::split_clip_nodes(nodes)?;
        self.edited_clip_points = hidden;
        Some(op)
    }
    /// Master before RGB sub-channel lookups, sampled with all imported knots.
    pub fn clip_master_ramp(&self, op: ToneAdjustment) -> [u8; 256] {
        if matches!(op, ToneAdjustment::ClipCurves(..)) && op.valid() {
            op.clip_master_table(&self.edited_clip_points)
                .map(|v| v.round() as u8)
        } else {
            op.ramp()
        }
    }
    pub fn clip_curve_hidden_points(&self) -> usize {
        self.page.clip_curve_hidden_points(self.page.active)
    }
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
        let original_clip_points = p.layers[p.active].extra.clip_curve_points.clone();
        // The preview checkbox can temporarily remove a new layer's effect.
        // Remember its knot count independently of the visible state.
        let curve_count = p.clip_curve_nodes(p.active).map(|points| points.len());
        let original_rgb = p.layers[p.active].extra.rgb_curves.clone();
        Some(Self {
            edited_rgb: original_rgb.clone(),
            original_rgb,
            curve_count,
            page: p,
            dpi: d.settings.dpi,
            origin,
            paper: d.settings.paper,
            original,
            edited_clip_points: original_clip_points.clone(),
            original_clip_points,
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
        Self::sample_coordinates(
            p,
            if !edit { e.selection() } else { None },
            [w, h],
            src_cols,
            &coords,
            detail.then_some(origin),
            None,
        );
        origin
    }
    fn sample_coordinates(
        p: &mut Page,
        selection: Option<&Selection>,
        [w, h]: [usize; 2],
        src_cols: usize,
        coords: &[(usize, usize)],
        origin: Option<[usize; 2]>,
        stop: Option<&std::sync::atomic::AtomicBool>,
    ) -> bool {
        let cols = w.div_ceil(SIDE);
        // Reuse the source tile addresses across the entire stack. Empty
        // tiles cost a lookup per tile rather than one per sampled pixel.
        let mut groups = vec![Vec::new(); p.span()];
        for (i, &(x, y)) in coords.iter().enumerate() {
            let (key, offset) = at(src_cols, x, y);
            groups[key as usize].push((i as u32, offset as u16));
        }
        let occupied: Vec<_> = groups
            .iter()
            .enumerate()
            .filter(|(_, g)| !g.is_empty())
            .collect();
        for (index, layer) in p.layers.iter_mut().enumerate() {
            if stop.is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Relaxed)) {
                return false;
            }
            if let Some(origin) = origin {
                layer.adjustment = layer.adjustment.map(|op| op.at_origin(origin));
            }
            let mut ink = Ink::default();
            let mut pigment = Ink::default();
            let mut mask = Matte::default();
            let selection = if index == p.active { selection } else { None };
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
            for &(key, indices) in &occupied {
                let key = key as u32;
                let colour = layer.tiles.get(&key);
                let tint = layer.pigment.get(&key);
                let matte = layer.mask.get(&key);
                if colour.is_none() && tint.is_none() && matte.is_none() && selection.is_none() {
                    continue;
                }
                for &(i, j) in indices {
                    let (i, j) = (i as usize, j as usize);
                    if let Some(tile) = tint
                        && tile[4 * j + 3] != 0
                    {
                        pigment.set(
                            cols,
                            i % w,
                            i / w,
                            tile[4 * j..4 * j + 4].try_into().unwrap(),
                            0,
                        );
                    }
                    if let Some(tile) = colour
                        && tile[4 * j + 3] != 0
                    {
                        ink.set(
                            cols,
                            i % w,
                            i / w,
                            tile[4 * j..4 * j + 4].try_into().unwrap(),
                            0,
                        );
                    }
                    if layer.info.mask {
                        let default = layer.mask_default;
                        let value = selection.map_or_else(
                            || matte.map_or(default, |m| m[j]),
                            |s| s.sample(coords[i].0, coords[i].1),
                        );
                        if value != default {
                            mask.set(cols, i % w, i / w, [value], default);
                        }
                    }
                }
            }
            layer.tiles = ink;
            layer.pigment = pigment;
            layer.mask = mask;
        }
        p.w = w;
        p.h = h;
        true
    }
    pub fn dimensions(&self) -> (usize, usize) {
        (self.page.w, self.page.h)
    }
    pub fn dpi(&self) -> u16 {
        self.dpi
    }
    pub fn render(&mut self, op: Option<ToneAdjustment>) -> Vec<u8> {
        let p = &mut self.page;
        let preview = op.filter(|v| v.valid());
        let op = preview.or(self.original);
        let l = &mut p.layers[p.active];
        if self.original_rgb.is_some() {
            let curves = if preview.is_some() {
                &self.edited_rgb
            } else {
                &self.original_rgb
            };
            Arc::make_mut(&mut l.extra).rgb_curves.clone_from(curves);
        }
        if self.original_clip_points.is_some() {
            let points = if preview.is_some() {
                &self.edited_clip_points
            } else {
                &self.original_clip_points
            };
            Arc::make_mut(&mut l.extra)
                .clip_curve_points
                .clone_from(points);
        }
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
        let mut keys: BTreeSet<_> = if paper.is_some() || self.has_screen() {
            (0..self.span() as u32).collect()
        } else {
            self.layers
                .iter()
                .flat_map(|l| l.tiles.keys().copied())
                .collect()
        };
        if self.has_borders() { self.grow_border_keys(&mut keys) }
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
