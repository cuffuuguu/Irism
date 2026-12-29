//! A brush edit transaction with its own raster canvas. Pen samples stay in
//! device space until replay so pressure and stabilization remain editable.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrushKnob {
    Diameter,
    Hardness,
    Spacing,
    Aspect,
    Angle,
    Opacity,
    Flow,
    Minimum,
    Pressure,
    Stabilizer,
    Curve,
}
impl BrushKnob {
    pub const ALL: [Self; 11] = [
        Self::Diameter,
        Self::Hardness,
        Self::Spacing,
        Self::Aspect,
        Self::Angle,
        Self::Opacity,
        Self::Flow,
        Self::Minimum,
        Self::Pressure,
        Self::Stabilizer,
        Self::Curve,
    ];
    pub fn title(self, l: Lang) -> &'static str {
        match self {
            Self::Diameter => l.text("筆刷尺寸", "ブラシサイズ", "Size"),
            Self::Hardness => l.text("硬度", "硬さ", "Hardness"),
            Self::Spacing => l.text("間距", "間隔", "Spacing"),
            Self::Aspect => l.text("筆尖厚度", "厚さ", "Roundness"),
            Self::Angle => l.text("角度", "角度", "Angle"),
            Self::Opacity => l.text("不透明度", "不透明度", "Opacity"),
            Self::Flow => l.text("流量", "流量", "Flow"),
            Self::Minimum => l.text("最小直徑", "最小サイズ", "Min. diameter"),
            Self::Pressure => l.text("壓感控制濃度", "濃度への筆圧", "Pressure opacity"),
            Self::Stabilizer => l.text("防手震", "手ブレ補正", "Stabilizer"),
            Self::Curve => l.text("筆壓曲線", "筆圧カーブ", "Pressure curve"),
        }
    }
    pub fn unit(self) -> &'static str {
        match self {
            Self::Diameter => " px",
            Self::Angle => "°",
            Self::Curve => "",
            _ => " %",
        }
    }
    pub fn limits(self) -> [f32; 2] {
        match self {
            Self::Diameter => [0.25, 2048.],
            Self::Angle => [-180., 180.],
            Self::Aspect => [5., 100.],
            Self::Opacity => [100. / 255., 100.],
            Self::Flow | Self::Spacing => [1., 100.],
            Self::Curve => [0.1, 5.],
            _ => [0., 100.],
        }
    }
    pub fn step(self) -> f32 {
        match self {
            Self::Curve => 0.01,
            Self::Diameter => 0.25,
            _ => 1.,
        }
    }
    /// The diameter and pressure controls give fine brushes and near-linear
    /// response enough room to adjust without typing.
    pub fn from_position(self, t: f32) -> f32 {
        let t = t.clamp(0., 1.);
        let [lo, hi] = self.limits();
        let v = match self {
            Self::Diameter => lo * (hi / lo).powf(t),
            Self::Curve => {
                if t < 0.5 {
                    lo.powf(1. - 2. * t)
                } else {
                    hi.powf(2. * t - 1.)
                }
            }
            _ => lo + t * (hi - lo),
        };
        ((v / self.step()).round() * self.step()).clamp(lo, hi)
    }
    pub fn position(self, v: f32) -> f32 {
        let [lo, hi] = self.limits();
        let v = v.clamp(lo, hi);
        match self {
            Self::Diameter => (v / lo).ln() / (hi / lo).ln(),
            Self::Curve => {
                if v < 1. {
                    0.5 - 0.5 * v.ln() / lo.ln()
                } else {
                    0.5 + 0.5 * v.ln() / hi.ln()
                }
            }
            _ => (v - lo) / (hi - lo),
        }
    }
}

#[derive(Clone, Copy)]
struct Settings {
    brush: Brush,
    dynamics: Dynamics,
}
struct Trial {
    points: Vec<Sample>,
    erase: bool,
}

/// Discard this object to cancel. Only apply() can mutate the caller's
/// settings. No document, selection or undo data is copied into this object.
pub struct BrushStudio {
    original: Settings,
    edit: Settings,
    pad: Studio,
    blank: Snapshot,
    transparent: bool,
    strokes: Vec<Trial>,
    pending: Option<Trial>,
    sample: bool,
    replay: bool,
    pixels: Vec<u8>,
}

impl BrushStudio {
    pub const WIDTH: usize = 384;
    pub const HEIGHT: usize = 176;
    pub const MAX_TRIALS: usize = 16;
    const MAX_POINTS: usize = 4096;
    const MAX_DIAMETER: f32 = 96.;

    pub fn new(work: &Studio, transparent: bool) -> Option<Self> {
        if !work.tool.paints() || work.busy() {
            return None;
        }
        let mut pad = Studio::new(Engine::new(Self::WIDTH, Self::HEIGHT, 1)?);
        pad.tool = work.tool;
        pad.prefs.gamma = work.prefs.gamma;
        pad.prefs.lang = work.lang();
        pad.imported = work.imported.clone();
        pad.brush = work.brush;
        pad.dynamics = work.dynamics;
        let [r, g, b] = work.brush.rgb.map(u32::from);
        let dark = r * 54 + g * 183 + b * 19 < 136 * 256;
        let erasing = transparent || work.tool == Tool::Erase;
        pad.e.state.settings.paper = if dark || erasing {
            [247, 247, 249]
        } else {
            [48, 51, 58]
        };
        if erasing {
            pad.e.fill([65, 71, 82, 255]);
        } else if matches!(work.tool, Tool::Blur | Tool::Smudge | Tool::Glaze) {
            // Dry pigment for tools which operate on paint already laid down.
            for i in 0..9 {
                let x = 36. + i as f32 * 43.;
                pad.e.shape(
                    Shape::Line,
                    [x, 5.],
                    [x - 26., 171.],
                    Brush {
                        diameter: 19.,
                        rgb: if i % 2 == 0 {
                            [90, 132, 150]
                        } else {
                            [206, 145, 119]
                        },
                        ..Default::default()
                    },
                    Dynamics::default(),
                );
            }
        }
        let original = Settings {
            brush: work.brush,
            dynamics: work.dynamics,
        };
        let blank = pad.e.snapshot()?;
        let mut session = Self {
            original,
            edit: original,
            pad,
            blank,
            transparent,
            strokes: vec![],
            pending: None,
            sample: true,
            replay: true,
            pixels: vec![0; Self::WIDTH * Self::HEIGHT * 4],
        };
        session.show_sample();
        Some(session)
    }
    pub fn title(&self) -> &str {
        self.pad.brush_title()
    }
    pub fn brush(&self) -> Brush {
        self.edit.brush
    }
    pub fn dynamics(&self) -> Dynamics {
        self.edit.dynamics
    }
    pub fn value(&self, k: BrushKnob) -> f32 {
        let b = self.edit.brush;
        let d = self.edit.dynamics;
        match k {
            BrushKnob::Diameter => b.diameter,
            BrushKnob::Opacity => 100. * b.opacity as f32 / 255.,
            BrushKnob::Angle => {
                if d.angle.abs() <= 180. {
                    d.angle
                } else {
                    (d.angle + 180.).rem_euclid(360.) - 180.
                }
            }
            BrushKnob::Hardness => d.hardness * 100.,
            BrushKnob::Flow => d.flow * 100.,
            BrushKnob::Spacing => d.spacing * 100.,
            BrushKnob::Aspect => d.aspect * 100.,
            BrushKnob::Minimum => d.min_size * 100.,
            BrushKnob::Pressure => d.opacity_pressure * 100.,
            BrushKnob::Stabilizer => d.stabilizer * 100.,
            BrushKnob::Curve => d.gamma,
        }
    }
    pub fn set(&mut self, k: BrushKnob, v: f32) -> bool {
        let [lo, hi] = k.limits();
        if self.pending.is_some() || !(lo..=hi).contains(&v) {
            return false;
        }
        let d = &mut self.edit.dynamics;
        match k {
            BrushKnob::Diameter => self.edit.brush.diameter = v,
            BrushKnob::Opacity => self.edit.brush.opacity = (v * 255. / 100.).round().max(1.) as u8,
            BrushKnob::Angle => d.angle = v,
            BrushKnob::Curve => d.gamma = v,
            BrushKnob::Flow => d.flow = v / 100.,
            BrushKnob::Hardness => d.hardness = v / 100.,
            BrushKnob::Spacing => d.spacing = v / 100.,
            BrushKnob::Aspect => d.aspect = v / 100.,
            BrushKnob::Minimum => d.min_size = v / 100.,
            BrushKnob::Pressure => d.opacity_pressure = v / 100.,
            BrushKnob::Stabilizer => d.stabilizer = v / 100.,
        }
        self.replay = true;
        true
    }
    pub fn tilt_supported(&self) -> bool {
        (!self.transparent && self.pad.imported.is_some())
            || self.edit.brush.tip == Tip::Pencil
            || matches!(self.edit.dynamics.nib, Nib::Flat | Nib::Chalk)
    }
    pub fn set_tilt(&mut self, enabled: bool) {
        if self.pending.is_none() && self.tilt_supported() {
            self.edit.dynamics.tilt = enabled;
            self.replay = true;
        }
    }
    pub fn set_build_up(&mut self, enabled: bool) {
        if self.pending.is_none() {
            self.edit.dynamics.build_up = enabled;
            self.replay = true;
        }
    }
    /// Keep the brush's power response distinct from device calibration.
    pub fn curve_at(&self, x: f32) -> f32 {
        x.clamp(0., 1.).powf(self.edit.dynamics.gamma)
    }
    pub fn drag_curve(&mut self, x: f32, y: f32) -> bool {
        if !x.is_finite() || !y.is_finite() {
            return false;
        }
        let gamma = y.clamp(0.001, 0.999).ln() / x.clamp(0.025, 0.975).ln();
        self.set(
            BrushKnob::Curve,
            ((gamma * 100.).round() / 100.).clamp(0.1, 5.),
        )
    }
    pub fn calibrated(&self, pressure: f32) -> f32 {
        pressure.clamp(0., 1.).powf(self.pad.prefs.gamma)
    }
    /// Predicted diameter in document pixels and maximum single-dab opacity,
    /// before tip texture and after the device and brush pressure curves.
    pub fn response(&self, pressure: f32) -> [f32; 2] {
        if !pressure.is_finite() || pressure <= 0. {
            return [0., 0.];
        }
        let q = self.curve_at(self.calibrated(pressure));
        let b = self.edit.brush;
        let d = self.edit.dynamics;
        let source = if self.transparent {
            None
        } else {
            self.pad.imported.as_deref()
        };
        let geom = crate::brush::dab_geometry(b, d, q, [0., 0.], source, 1, 0.);
        let opacity = source.map_or(q, |v| v.opacity_at(q));
        let peak = b.opacity as f32 / 255.
            * d.flow
            * (1. - d.opacity_pressure * (1. - opacity))
            * source.map_or(1., |v| v.flow_at(q));
        [geom.radius * 2., peak]
    }
    pub fn reset(&mut self) {
        if self.pending.is_none() {
            self.edit = self.original;
            self.replay = true;
        }
    }
    pub fn preview_scale(&self) -> f32 {
        (Self::MAX_DIAMETER / self.edit.brush.diameter).min(1.)
    }
    pub fn trial_count(&self) -> usize {
        if self.sample { 0 } else { self.strokes.len() }
    }
    pub fn has_sample(&self) -> bool {
        self.sample
    }
    pub fn show_sample(&mut self) {
        self.clear();
        self.sample = true;
        let points = (0..=96)
            .map(|i| {
                let t = i as f32 / 96.;
                let a = t * std::f32::consts::TAU;
                Sample::new(
                    38. + 308. * t,
                    88. - 35. * a.sin(),
                    (a * 0.5).sin().max(0.03),
                )
                .pen(28., 18. * a.sin(), i * 5)
            })
            .collect();
        self.strokes.push(Trial {
            points,
            erase: self.transparent,
        });
        self.replay = true;
    }
    pub fn clear(&mut self) {
        self.pending = None;
        self.pad.cancel();
        self.strokes.clear();
        self.sample = false;
        self.replay = true;
    }
    pub fn undo_trial(&mut self) -> bool {
        if self.pending.is_some() || self.sample || self.strokes.pop().is_none() {
            return false;
        }
        self.replay = true;
        true
    }
    fn replay_if_needed(&mut self) {
        if !self.replay {
            return;
        }
        self.pad.install(Engine::from_snapshot(self.blank.clone()));
        self.pad.brush = self.edit.brush;
        self.pad.brush.diameter *= self.preview_scale();
        self.pad.dynamics = self.edit.dynamics;
        for stroke in &self.strokes {
            if self.pad.begin(stroke.points[0], stroke.erase, None) {
                for p in &stroke.points[1..] {
                    self.pad.update(*p)
                }
                self.pad.finish();
            }
        }
        self.replay = false;
    }
    pub fn begin_trial(&mut self, p: Sample, eraser: bool) -> bool {
        if self.pending.is_some()
            || !p.valid()
            || p.pressure <= 0.
            || !(0.0..Self::WIDTH as f32).contains(&p.x)
            || !(0.0..Self::HEIGHT as f32).contains(&p.y)
        {
            return false;
        }
        if self.sample {
            self.clear()
        }
        self.replay_if_needed();
        let erase = eraser || self.transparent;
        if !self.pad.begin(p, erase, None) {
            return false;
        }
        self.pending = Some(Trial {
            points: vec![p],
            erase,
        });
        true
    }
    pub fn push_trial(&mut self, mut p: Sample) {
        let Some(trial) = self.pending.as_mut() else {
            return;
        };
        if !p.valid() || p.pressure <= 0. {
            return;
        }
        p.x = p.x.clamp(-1., Self::WIDTH as f32 + 1.);
        p.y = p.y.clamp(-1., Self::HEIGHT as f32 + 1.);
        if trial.points.len() >= Self::MAX_POINTS {
            // Bound replay cost for a continuous scribble. Preserve both ends.
            let mut n = 0;
            trial.points.retain(|_| {
                n += 1;
                n % 2 != 0
            });
        }
        trial.points.push(p);
        self.pad.update(p);
    }
    pub fn finish_trial(&mut self, cancel: bool) {
        let Some(trial) = self.pending.take() else {
            return;
        };
        if cancel {
            self.pad.cancel();
            return;
        }
        self.pad.finish();
        if self.strokes.len() == Self::MAX_TRIALS {
            self.strokes.remove(0);
            self.replay = true;
        }
        self.strokes.push(trial);
    }
    /// Re-render once per requested frame, even when many slider events arrive.
    pub fn pixels(&mut self) -> &[u8] {
        self.replay_if_needed();
        self.pad.e.render(&mut self.pixels, true);
        &self.pixels
    }
    /// Apply the brush and optional favourite together. Validate first, so a
    /// full favourites list or an invalid name leaves the editor untouched.
    pub fn apply(&self, work: &mut Studio, favorite: Option<&str>) -> Result<(), String> {
        let l = work.lang();
        if self.pending.is_some()
            || work.busy()
            || work.tool != self.pad.tool
            || work.imported_id() != self.pad.imported_id()
            || !self.edit.brush.valid()
            || !self.edit.dynamics.valid()
        {
            return Err(l
                .text(
                    "請先結束筆觸，再調整原本選取的筆刷。",
                    "描画を終了し、元のブラシを選択してください。",
                    "Finish the stroke and select the original brush.",
                )
                .into());
        }
        if let Some(name) = favorite {
            let mut preset = work.current_brush(name.trim().into());
            preset.size = self.edit.brush.diameter;
            preset.opacity = self.edit.brush.opacity;
            preset.dynamics = self.edit.dynamics;
            if self.pad.imported.is_some() && preset.library_id.is_none() {
                return Err(l
                    .text(
                        "請先將筆尖匯入本機筆刷庫。",
                        "先にブラシをライブラリに読み込んでください。",
                        "Import the tip into the local library first.",
                    )
                    .into());
            }
            if work.prefs.favorites.len() >= 64 {
                return Err(l
                    .text(
                        "已收藏 64 支筆刷。請先移除一支。",
                        "お気に入りは 64 本までです。先に 1 本削除してください。",
                        "The 64 favourite slots are full. Remove a favourite first.",
                    )
                    .into());
            }
            if preset.name.is_empty()
                || preset.name.chars().any(char::is_control)
                || !preset.valid()
            {
                return Err(l
                    .text(
                        "請輸入較短的筆刷名稱。",
                        "短いブラシ名を入力してください。",
                        "Enter a short brush name.",
                    )
                    .into());
            }
            work.prefs.favorites.push(preset);
        }
        work.brush.diameter = self.edit.brush.diameter;
        work.brush.opacity = self.edit.brush.opacity;
        work.dynamics = self.edit.dynamics;
        work.remember();
        Ok(())
    }
}
