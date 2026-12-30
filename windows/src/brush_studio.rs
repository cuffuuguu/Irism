//! Native visual brush controls and a disposable pad. All pointer handling
//! and drawing use the same coordinates, including mixed-DPI desktops.
use super::*;
use BrushKnob as Knob;

mod drawing;
mod native;
#[cfg(test)]
mod tests;

const WIDTH: i32 = 840;
const HEIGHT: i32 = 548;
const PAD_X: i32 = 432;
const PAD_Y: i32 = 98;
const SLIDER_X: i32 = 160;
const SLIDER_W: i32 = 154;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Control {
    Slider(Knob),
    Value(Knob),
    Tilt,
    Buildup,
    Demo,
    Undo,
    Clear,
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
    Knob::ALL
        .into_iter()
        .flat_map(|k| [Slider(k), Value(k)])
        .chain([
            Tilt, Buildup, Demo, Undo, Clear, Pad, Soft, Linear, Firm, Graph, Mouse, Reset, Save,
            Cancel, Apply,
        ])
}
fn row(k: Knob) -> i32 {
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
            Slider(k) => rect(18 + offset(k), row(k), 304, 27),
            Value(k) => rect(326 + offset(k), row(k) + 2, 72, 23),
            MixPage => rect(432, 11, 132, 27),
            PressurePage => rect(570, 11, 128, 27),
            MixEnabled => rect(432, 303, 212, 26),
            MixRestore => rect(651, 303, 165, 26),
            ColourCard => rect(432, 451, 384, 26),
            Tilt => rect(18, 449, 176, 26),
            Buildup => rect(201, 449, 197, 26),
            Demo => rect(582, 62, 74, 26),
            Undo => rect(662, 62, 74, 26),
            Clear => rect(742, 62, 74, 26),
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
            MixPage => five(
                l,
                [
                    "CSP 水彩",
                    "CSP 水彩",
                    "CSP 水彩",
                    "CSP watercolor",
                    "CSP 수채화",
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
                    "啟用 CSP 混色",
                    "启用 CSP 混色",
                    "CSP 混色を有効化",
                    "Enable CSP mixing",
                    "CSP 혼색 사용",
                ],
            ),
            MixRestore => five(
                l,
                [
                    "還原匯入設定",
                    "恢复导入设置",
                    "読み込み時に戻す",
                    "Restore imported",
                    "가져온 설정 복원",
                ],
            ),
            ColourCard => five(
                l,
                [
                    "有色底試畫 · 橫向拖曳比較混色",
                    "有色底试画 · 横向拖动比较混色",
                    "色付き下地で試す · 横に描いて混色を比較",
                    "Paint over colors · drag across to compare mixing",
                    "색 바탕에 시험 그리기 · 가로로 그어 혼색 비교",
                ],
            ),
            Slider(k) | Value(k) => k.title(l),
            Tilt => l.text("感應傾斜", "傾きを使用", "Use tilt"),
            Buildup => l.text("重疊加深", "重ね塗り", "Build up"),
            Demo => l.text("範例", "見本", "Sample"),
            Undo => l.text("復原", "戻す", "Undo"),
            Clear => l.text("清除", "消去", "Clear"),
            Soft => l.text("輕柔", "ソフト", "Soft"),
            Linear => l.text("線性", "直線", "Linear"),
            Firm => l.text("偏硬", "ハード", "Firm"),
            Reset => l.text("還原調整", "変更を戻す", "Reset edits"),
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
#[cfg(test)]
fn locate(x: i32, y: i32) -> Option<Control> {
    controls().find(|c| hit(c.area(), x, y))
}
fn value(k: Knob, v: f32) -> String {
    match k {
        Knob::CspBleed => format!("{v:.1}"),
        Knob::Diameter | Knob::Curve => format!("{v:.2}"),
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
    transparent: bool,
    clock: Instant,
}
impl Panel {
    fn new(work: &Studio, transparent: bool, dark: bool) -> Option<Self> {
        let s = BrushStudio::new(work, transparent)?;
        Some(Self {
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
            transparent,
            clock: Instant::now(),
        })
    }
    fn controls(&self) -> impl Iterator<Item = Control> + '_ {
        controls()
            .filter(|c| !self.mixing || !matches!(c, Graph | Mouse | Soft | Linear | Firm))
            .chain(
                [MixPage, PressurePage]
                    .into_iter()
                    .filter(|_| self.s.csp_supported()),
            )
            .chain(
                [MixEnabled, MixRestore, ColourCard]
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
            Slider(k) | Value(k) if Knob::CSP.contains(&k) => self.mixing && self.s.csp().is_some(),
            MixPage | PressurePage => self.s.csp_supported(),
            MixEnabled | MixRestore | ColourCard => self.mixing,
            Undo => self.s.trial_count() > 0,
            Clear => self.s.trial_count() > 0 || self.s.has_sample(),
            Tilt => self.s.tilt_supported(),
            _ => true,
        }
    }
    fn selected(&self, c: Control) -> bool {
        let d = self.s.dynamics();
        match c {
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
            Clear => self.s.clear(),
            Demo => self.s.show_sample(),
            Undo => {
                self.s.undo_trial();
            }
            Tilt => self.s.set_tilt(!self.s.dynamics().tilt),
            Buildup => self.s.set_build_up(!self.s.dynamics().build_up),
            Reset => self.s.reset(),
            Save | Cancel | Apply => return Some(c),
            _ => {}
        }
        None
    }
    fn sample(&self, input: Device, mut p: Sample) -> Sample {
        p.x -= PAD_X as f32;
        p.y -= PAD_Y as f32;
        p.ms = self.clock.elapsed().as_millis() as u32;
        if input == Device::Mouse {
            p.pressure = self.mouse_pressure;
        }
        p
    }
    fn begin(&mut self, input: Device, point: Sample, eraser: bool) {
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
            if !self.s.begin_trial(p, eraser) {
                return;
            }
            self.pressure = p.pressure;
            self.input = input;
        }
        self.drag = Some((c, input));
        if c != Pad {
            self.motion(input, point)
        }
    }
    fn motion(&mut self, input: Device, p: Sample) {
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
                let p = self.sample(input, p);
                if p.pressure > 0. {
                    self.pressure = p.pressure;
                    self.s.push_trial(p);
                }
            }
            _ => {}
        }
    }
    fn end(&mut self, input: Device, x: i32, y: i32, cancel: bool) -> Option<Control> {
        let (c, source) = self.drag?;
        if source != input {
            return None;
        }
        self.drag = None;
        self.hover = self.locate(x, y);
        match c {
            Pad => self.s.finish_trial(cancel),
            Slider(_) | Graph | Mouse => {}
            _ if !cancel && self.hover == Some(c) => return self.activate(c),
            _ => {}
        }
        None
    }
}
