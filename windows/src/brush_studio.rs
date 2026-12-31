//! Native visual brush controls and a disposable pad. All pointer handling
//! and drawing use the same coordinates, including mixed-DPI desktops.
use super::*;
use BrushKnob as Knob;
use BrushDetail as Detail;

mod drawing;
pub(crate) mod input_report;
mod native;

const WIDTH: i32 = 840;
const HEIGHT: i32 = 548;
const PAD_X: i32 = 432;
const PAD_Y: i32 = 98;
const SLIDER_X: i32 = 160;
const SLIDER_W: i32 = 154;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Control {
    Section(u8),
    Smoothing(u8),
    Vivid,
    Perceptual,
    FineBlend,
    Ribbon,
    Slider(Knob),
    Value(Knob),
    Tilt,
    Buildup,
    Demo,
    Undo,
    Clear,
    CopyInput,
    Pad,
    Soft,
    Linear,
    Firm,
    Graph,
    Mouse,
    Reset,
    Save,
    Cancel,
    Apply,
    MixPage,
    PressurePage,
    MixEnabled,
    MixRestore,
    ColourCard,
}
use Control::*;

fn controls() -> impl Iterator<Item = Control> {
    (0..4).map(Section).chain(Knob::ALL
        .into_iter()
        .flat_map(|k| [Slider(k), Value(k)]))
        .chain([
            Tilt, Buildup, Demo, Undo, Clear, CopyInput, Pad, Soft, Linear, Firm, Graph, Mouse,
            Reset, Save, Cancel, Apply,
        ])
}
fn row(k: Knob) -> i32 {
    if let Knob::Detail(d) = k {
        if let Some(i) = Detail::STROKE.iter().position(|v| *v == d) {
            return [158, 188, 251, 281, 311][i];
        }
        let i = Detail::PAPER.iter().position(|v| *v == d)
            .or_else(|| Detail::PATTERN.iter().position(|v| *v == d)).unwrap();
        return 119 + i as i32 * 30 + if i >= 4 { 36 } else { 0 };
    }
    if let Some(i) = Knob::CSP.iter().position(|&v| v == k) {
        return 335 + 28 * i as i32;
    }
    let i = Knob::ALL.iter().position(|&v| v == k).unwrap() as i32;
    85 + 29 * i + if i >= 5 { 31 } else { 0 }
}
fn offset(k: Knob) -> i32 {
    if Knob::CSP.contains(&k) { 414 } else { 0 }
}
fn five(l: Lang, words: [&'static str; 5]) -> &'static str {
    words[match l {
        Lang::Zh => 0,
        Lang::ZhHans => 1,
        Lang::Ja => 2,
        Lang::En => 3,
        Lang::Ko => 4,
    }]
}
impl Control {
    fn area(self) -> RECT {
        match self {
            Section(i) => rect(18 + i as i32 * 96, 55, 92, 26),
            Smoothing(i) => rect(18 + i as i32 * 96, 118, 92, 27),
            Vivid => rect(18, 351, 380, 28),
            Ribbon => rect(18, 393, 380, 28),
            Slider(k) => rect(18 + offset(k), row(k), 304, 27),
            Value(k) => rect(326 + offset(k), row(k) + 2, 72, 23),
            MixPage => rect(432, 11, 132, 27),
            PressurePage => rect(570, 11, 128, 27),
            MixEnabled => rect(432, 303, 212, 26),
            MixRestore => rect(651, 303, 165, 26),
            ColourCard => rect(432, 451, 121, 26),
            Perceptual => rect(559, 451, 124, 26),
            FineBlend => rect(689, 451, 127, 26),
            Tilt => rect(18, 449, 176, 26),
            Buildup => rect(201, 449, 197, 26),
            Demo => rect(582, 62, 74, 26),
            Undo => rect(662, 62, 74, 26),
            Clear => rect(742, 62, 74, 26),
            CopyInput => rect(706, 276, 110, 23),
            Pad => rect(
                PAD_X,
                PAD_Y,
                BrushStudio::WIDTH as i32,
                BrushStudio::HEIGHT as i32,
            ),
            Soft => rect(582, 303, 74, 26),
            Linear => rect(662, 303, 74, 26),
            Firm => rect(742, 303, 74, 26),
            Graph => rect(432, 340, 205, 104),
            Mouse => rect(432, 451, 384, 26),
            Reset => rect(707, 11, 109, 27),
            Save => rect(18, 503, 210, 32),
            Cancel => rect(604, 503, 98, 32),
            Apply => rect(710, 503, 106, 32),
        }
    }
    fn label(self, l: Lang) -> &'static str {
        match self {
            Section(0) => five(l, ["基本", "基本", "基本", "Basic", "기본"]),
            Section(1) => five(l, ["運筆", "运笔", "ストローク", "Stroke", "획"]),
            Section(2) => five(l, ["紙紋與邊界", "纸纹与边缘", "紙質と境界", "Paper", "질감과 경계"]),
            Section(_) => five(l, ["散布與筆尖", "散布与笔尖", "散布と先端", "Pattern", "분사와 펜촉"]),
            Smoothing(0) => five(l, ["無", "无", "なし", "None", "없음"]),
            Smoothing(1) => five(l, ["弱", "弱", "弱", "Weak", "약"]),
            Smoothing(2) => five(l, ["中", "中", "中", "Medium", "중"]),
            Smoothing(_) => five(l, ["強", "强", "強", "Strong", "강"]),
            Vivid => five(l, ["鮮豔水彩邊界", "鲜艳水彩边缘", "水彩境界を鮮やかに", "Vivid watercolour edge", "선명한 수채 경계"]),
            Ribbon => five(l, ["彩帶模式", "丝带模式", "リボン", "Ribbon", "리본"]),
            Perceptual => five(l, ["感知混色", "感知混色", "知覚的混色", "Perceptual", "지각 혼색"]),
            FineBlend => five(l, ["細緻暈染", "细致晕染", "高品質なにじみ", "Fine blending", "고품질 번짐"]),
            MixPage => five(
                l,
                [
                    "水彩混色",
                    "水彩混色",
                    "水彩混色",
                    "Watercolour",
                    "수채 혼색",
                ],
            ),
            PressurePage => five(
                l,
                [
                    "筆壓曲線",
                    "笔压曲线",
                    "筆圧カーブ",
                    "Pressure curve",
                    "필압 곡선",
                ],
            ),
            MixEnabled => five(
                l,
                [
                    "混合底色",
                    "混合底色",
                    "下地混色を有効にする",
                    "Mix with underlying paint",
                    "바탕색 혼합",
                ],
            ),
            MixRestore => five(
                l,
                [
                    "還原混色",
                    "恢复混色",
                    "混色を初期化",
                    "Reset mixing",
                    "혼색 초기화",
                ],
            ),
            ColourCard => five(
                l,
                [
                    "試畫底色",
                    "试画底色",
                    "下地色を表示",
                    "Colour card",
                    "바탕색 표시",
                ],
            ),
            Slider(k) | Value(k) => k.title(l),
            Tilt => l.text("感應傾斜", "傾きを使用", "Use tilt"),
            Buildup => l.text("重疊加深", "重ね塗り", "Build up"),
            Demo => l.text("範例", "見本", "Sample"),
            Undo => l.text("復原", "戻す", "Undo"),
            Clear => l.text("清除", "消去", "Clear"),
            CopyInput => five(
                l,
                [
                    "相容性回報…",
                    "兼容性反馈…",
                    "互換性報告…",
                    "Issue report…",
                    "호환성 보고…",
                ],
            ),
            Soft => l.text("輕柔", "ソフト", "Soft"),
            Linear => l.text("線性", "直線", "Linear"),
            Firm => l.text("偏硬", "ハード", "Firm"),
            Reset => l.text("還原調整", "変更を戻す", "Reset edits"),
            Save if l == Lang::Ko => "★  즐겨찾기에 저장 후 적용",
            Save => l.text(
                "★  另存常用筆刷並使用",
                "★  お気に入りに保存して使用",
                "★  Save favourite and use",
            ),
            Cancel => l.text("取消", "キャンセル", "Cancel"),
            Apply => l.text("套用", "適用", "Apply"),
            Mouse => l.text("滑鼠模擬筆壓", "マウスの筆圧", "Mouse pressure"),
            Graph => Knob::Curve.title(l),
            Pad => l.text("試畫區", "試し描き", "Test pad"),
        }
    }
}

fn value(k: Knob, v: f32) -> String {
    match k {
        Knob::CspBleed => format!("{v:.1}"),
        Knob::Diameter | Knob::Curve | Knob::Detail(Detail::SpeedCurve) => format!("{v:.2}"),
        _ if v.fract().abs() > 0.04 => format!("{v:.1}"),
        _ => format!("{v:.0}"),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Device {
    Mouse,
    Ink(u32),
    WinTab,
}

struct Panel {
    section: u8,
    mixing: bool,
    s: BrushStudio,
    lang: Lang,
    dark: bool,
    focus: Option<Control>,
    hover: Option<Control>,
    drag: Option<(Control, Device)>,
    mouse_pressure: f32,
    pressure: f32,
    input: Device,
    report: input_report::Report,
    contact_clock: Option<input_report::ContactClock>,
    streams: pen::Streams,
    waiting_pressure: Option<(bool, f32)>,
    view_scale: f32,
    transparent: bool,
    clock: Instant,
}
impl Panel {
    fn new(work: &Studio, transparent: bool, dark: bool) -> Option<Self> {
        let s = BrushStudio::new(work, transparent)?;
        Some(Self {
            section: 0,
            mixing: s.csp_supported(),
            s,
            lang: work.lang(),
            dark,
            focus: None,
            hover: None,
            drag: None,
            mouse_pressure: 1.,
            pressure: 0.5,
            input: Device::Mouse,
            report: Default::default(),
            contact_clock: None,
            streams: Default::default(),
            waiting_pressure: None,
            view_scale: 1.,
            transparent,
            clock: Instant::now(),
        })
    }
    fn controls(&self) -> impl Iterator<Item = Control> + '_ {
        let details: &[Detail] = match self.section {
            1 => &Detail::STROKE, 2 => &Detail::PAPER, 3 => &Detail::PATTERN, _ => &[],
        };
        controls()
            .filter(|c| self.section == 0 || !matches!(c, Slider(_) | Value(_) | Tilt | Buildup))
            .filter(|c| !self.mixing || !matches!(c, Graph | Mouse | Soft | Linear | Firm))
            .chain(details.iter().copied().flat_map(|k| [Slider(Knob::Detail(k)), Value(Knob::Detail(k))]))
            .chain((0..4).map(Smoothing).filter(|_| self.section == 1))
            .chain([Vivid].into_iter().filter(|_| self.section == 2))
            .chain([Ribbon].into_iter().filter(|_| self.section == 3))
            .chain(
                [MixPage, PressurePage]
                    .into_iter()
                    .filter(|_| self.s.csp_supported()),
            )
            .chain(
                [MixEnabled, MixRestore, ColourCard, Perceptual, FineBlend]
                    .into_iter()
                    .filter(|_| self.mixing),
            )
            .chain(
                Knob::CSP
                    .into_iter()
                    .filter(|_| self.mixing)
                    .flat_map(|k| [Slider(k), Value(k)]),
            )
    }
    fn locate(&self, x: i32, y: i32) -> Option<Control> {
        self.controls().find(|c| hit(c.area(), x, y))
    }
    fn enabled(&self, c: Control) -> bool {
        match c {
            Ribbon => self.s.supports_ribbon(),
            Perceptual | FineBlend => self.mixing && self.s.csp().is_some(),
            Slider(Knob::Detail(d)) | Value(Knob::Detail(d)) => match d {
                Detail::DualDepth | Detail::DualScale | Detail::DualAngle => self.s.dual_tip(),
                _ => true,
            },
            Slider(k) | Value(k) if Knob::CSP.contains(&k) => self.mixing && self.s.csp().is_some(),
            MixPage | PressurePage => self.s.csp_supported(),
            MixEnabled | MixRestore | ColourCard => self.mixing,
            Undo => self.s.trial_count() > 0,
            Clear => self.s.trial_count() > 0 || self.s.has_sample() || self.report.has_input(),
            CopyInput => self.report.has_input(),
            Tilt => self.s.tilt_supported(),
            _ => true,
        }
    }
    fn selected(&self, c: Control) -> bool {
        let d = self.s.dynamics();
        match c {
            Section(i) => self.section == i,
            Smoothing(i) => d.feel.antialias == i,
            Vivid => d.feel.vivid,
            Ribbon => self.s.ribbon(),
            Perceptual => self.s.perceptual(),
            FineBlend => d.feel.fine_blend,
            MixPage => self.mixing,
            PressurePage => !self.mixing,
            MixEnabled => self.s.csp().is_some(),
            ColourCard => self.s.coloured_pad(),
            Tilt => self.s.tilt_supported() && d.tilt,
            Buildup => d.build_up,
            Soft => d.gamma == 0.55,
            Linear => d.gamma == 1.,
            Firm => d.gamma == 1.8,
            _ => false,
        }
    }
    fn cycle(&mut self, back: bool) {
        let candidates: Vec<_> = self
            .controls()
            .filter(|c| *c != Pad && self.enabled(*c))
            .collect();
        let len = candidates.len();
        let position = candidates.iter().position(|c| Some(*c) == self.focus);
        let index = match position {
            Some(p) if back => (p + len - 1) % len,
            Some(p) => (p + 1) % len,
            None if back => len - 1,
            None => 0,
        };
        self.focus = Some(candidates[index])
    }
    fn adjust(&mut self, c: Control, step: f32) {
        if !self.enabled(c) {
            return;
        }
        match c {
            Slider(k) | Value(k) => {
                let [lo, hi] = k.limits();
                self.s
                    .set(k, (self.s.value(k) + step * k.step()).clamp(lo, hi));
            }
            Graph => {
                self.s.set(
                    Knob::Curve,
                    (self.s.value(Knob::Curve) + step * 0.01).clamp(0.1, 5.),
                );
            }
            Mouse => {
                self.mouse_pressure = (self.mouse_pressure + step * 0.01).clamp(0.01, 1.);
                self.pressure = self.mouse_pressure;
                self.input = Device::Mouse;
            }
            _ => {}
        }
    }
    fn activate(&mut self, c: Control) -> Option<Control> {
        if !self.enabled(c) {
            return None;
        }
        match c {
            Section(i) => self.section = i,
            Smoothing(i) => self.s.set_antialias(i),
            Vivid => self.s.toggle_vivid(),
            Ribbon => self.s.toggle_ribbon(),
            Perceptual => self.s.toggle_perceptual(),
            FineBlend => self.s.toggle_fine_blend(),
            MixPage | PressurePage => self.mixing = c == MixPage,
            MixEnabled => self.s.enable_csp(self.s.csp().is_none()),
            MixRestore => self.s.reset_csp(),
            ColourCard => self.s.set_coloured_pad(!self.s.coloured_pad()),
            Slider(k) | Value(k) => return Some(Value(k)),
            Soft | Linear | Firm => {
                self.s.set(
                    Knob::Curve,
                    match c {
                        Soft => 0.55,
                        Firm => 1.8,
                        _ => 1.,
                    },
                );
            }
            Clear | Demo => {
                if c == Clear {
                    self.s.clear()
                } else {
                    self.s.show_sample()
                }
                self.report = Default::default();
                self.contact_clock = None;
                self.input = Device::Mouse;
                self.pressure = self.mouse_pressure;
            }
            Undo => {
                self.s.undo_trial();
            }
            Tilt => self.s.set_tilt(!self.s.dynamics().tilt),
            Buildup => self.s.set_build_up(!self.s.dynamics().build_up),
            Reset => self.s.reset(),
            Save | Cancel | Apply | CopyInput => return Some(c),
            _ => {}
        }
        None
    }
    fn set_client_width(&mut self, width: i32) {
        // GDI maps the entire logical dialog to the actual client area.
        // Large brushes may also be capped on the pad. That cap changes
        // diameter only and must not affect path correction.
        if width > 0 {
            self.view_scale = width as f32 / WIDTH as f32;
        }
    }
    fn sample(&mut self, input: Device, mut p: Sample) -> Sample {
        p.x -= PAD_X as f32;
        p.y -= PAD_Y as f32;
        let now = self.clock.elapsed().as_millis() as u32;
        p.ms = if matches!(input, Device::Ink(_)) {
            self.streams.ink_ms(p.ms, now, self.drag.is_none())
        } else {
            now
        };
        if input == Device::Mouse {
            p.pressure = self.mouse_pressure;
        }
        p
    }
    fn begin(&mut self, input: Device, point: Sample, eraser: bool) {
        self.begin_reported(input, point, eraser, Some(point.pressure))
    }
    fn begin_reported(
        &mut self,
        input: Device,
        point: Sample,
        eraser: bool,
        reported: Option<f32>,
    ) {
        if self.drag.is_some() {
            return;
        }
        let Some(c) = self.locate(point.x as i32, point.y as i32) else {
            return;
        };
        if !self.enabled(c) {
            return;
        }
        self.focus = Some(c);
        if c == Pad {
            let p = self.sample(input, point);
            // Some pens report contact just before the first positive pressure.
            // Keep ownership through that interval without painting a dot.
            if matches!(input, Device::Ink(_)) && reported == Some(0.) {
                self.waiting_pressure = Some((eraser, self.view_scale));
            } else if !self.s.begin_trial_at_scale(p, eraser, self.view_scale) {
                return;
            }
            self.pressure = p.pressure;
            self.input = input;
            self.contact_clock = None;
            self.report.start(input, reported, eraser);
            self.report.record_twist(input, p.twist);
        }
        self.drag = Some((c, input));
        if c != Pad {
            self.motion(input, point)
        }
    }
    fn motion(&mut self, input: Device, p: Sample) {
        self.motion_reported(input, p, Some(p.pressure))
    }
    fn motion_reported(&mut self, input: Device, p: Sample, reported: Option<f32>) {
        let Some((c, source)) = self.drag else {
            self.hover = self.locate(p.x as i32, p.y as i32);
            return;
        };
        if input != source {
            return;
        }
        match c {
            Slider(k) => {
                let t = (p.x - (SLIDER_X + offset(k)) as f32) / SLIDER_W as f32;
                self.s.set(k, k.from_position(t));
            }
            Graph => {
                let r = c.area();
                let x = (p.x - r.left as f32) / (r.right - r.left) as f32;
                let y = (r.bottom as f32 - p.y) / (r.bottom - r.top) as f32;
                self.s.drag_curve(x, y);
            }
            Mouse => {
                self.pressure = ((p.x - 570.) / 186.).clamp(0.01, 1.);
                self.mouse_pressure = self.pressure;
                self.input = Device::Mouse;
            }
            Pad => {
                self.report.sample(input, reported);
                self.report.record_twist(input, p.twist);
                let p = self.sample(input, p);
                if p.pressure == 0. && self.waiting_pressure.is_none() && reported == Some(0.) {
                    self.pressure = 0.;
                    self.s.push_trial(p);
                }
                if p.pressure > 0. {
                    self.pressure = p.pressure;
                    if let Some((erase, scale)) = self.waiting_pressure {
                        if self.s.begin_trial_at_scale(p, erase, scale) {
                            self.waiting_pressure = None;
                        }
                    } else {
                        self.s.push_trial(p);
                    }
                }
            }
            _ => {}
        }
    }
    fn interrupt_pad(&mut self, device: Device) {
        if self.drag == Some((Pad, device)) {
            self.report.interrupted(device);
        }
        self.end(device, -1, -1, true);
    }
    fn end(&mut self, input: Device, x: i32, y: i32, cancel: bool) -> Option<Control> {
        let (c, source) = self.drag?;
        if source != input {
            return None;
        }
        self.drag = None;
        self.hover = self.locate(x, y);
        match c {
            Pad => {
                self.waiting_pressure = None;
                self.contact_clock = None;
                self.s.finish_trial(cancel)
            }
            Slider(_) | Graph | Mouse => {}
            _ if !cancel && self.hover == Some(c) => return self.activate(c),
            _ => {}
        }
        None
    }
}
