use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrushDetail {
    Entry, Exit, SpeedSize, SpeedOpacity, SpeedCurve,
    Grain, Period, PaperAngle, Relief, Edge, EdgePower,
    Particles, ParticleSize, ScatterBias, ScatterTurn,
    DualDepth, DualScale, DualAngle,
}
use BrushDetail::*;

impl BrushDetail {
    pub const STROKE: [Self; 5] = [Entry, Exit, SpeedSize, SpeedOpacity, SpeedCurve];
    pub const PAPER: [Self; 6] = [Grain, Period, PaperAngle, Relief, Edge, EdgePower];
    pub const PATTERN: [Self; 7] = [Particles, ParticleSize, ScatterBias, ScatterTurn, DualDepth, DualScale, DualAngle];

    pub(super) fn titles(self) -> [&'static str; 5] {
        match self {
            Entry => ["起筆漸細", "起笔渐细", "入りの長さ", "Taper in", "시작 길이"],
            Exit => ["收筆漸細", "收笔渐细", "抜きの長さ", "Taper out", "끝 길이"],
            SpeedSize => ["速度與筆徑", "速度与笔径", "速度とサイズ", "Speed → size", "속도와 크기"],
            SpeedOpacity => ["速度與不透明度", "速度与不透明度", "速度と不透明度", "Speed → opacity", "속도와 불투명도"],
            SpeedCurve => ["速度曲線", "速度曲线", "速度カーブ", "Speed curve", "속도 곡선"],
            Grain => ["紙紋濃度", "纸纹浓度", "紙質濃度", "Paper texture", "종이 질감"],
            Period => ["紋理間距", "纹理间距", "紙目の間隔", "Grain spacing", "종이결 간격"],
            PaperAngle => ["紙紋角度", "纸纹角度", "紙質の角度", "Grain angle", "종이결 각도"],
            Relief => ["筆壓與紙紋", "笔压与纸纹", "筆圧と紙質濃度", "Pressure → texture", "필압과 질감"],
            Edge => ["水彩邊界寬度", "水彩边界宽度", "水彩境界の幅", "Watercolour edge", "수채 경계 폭"],
            EdgePower => ["邊界濃度", "边界浓度", "境界の濃度", "Edge intensity", "경계 농도"],
            Particles => ["粒子密度", "粒子密度", "粒子密度", "Particle density", "입자 밀도"],
            ParticleSize => ["粒子尺寸", "粒子大小", "粒子サイズ", "Particle size", "입자 크기"],
            ScatterBias => ["中心聚集度", "中心聚集度", "粒子の偏り", "Centre bias", "중앙 집중도"],
            ScatterTurn => ["隨機旋轉", "随机旋转", "ランダム回転", "Random rotation", "무작위 회전"],
            DualDepth => ["副筆尖濃度", "副笔尖浓度", "第2先端の濃度", "Second tip depth", "보조 펜촉 농도"],
            DualScale => ["副筆尖縮放", "副笔尖缩放", "第2先端の倍率", "Second tip scale", "보조 펜촉 배율"],
            DualAngle => ["副筆尖角度", "副笔尖角度", "第2先端の角度", "Second tip angle", "보조 펜촉 각도"],
        }
    }
    pub(super) fn unit(self) -> &'static str {
        match self {
            Entry | Exit | Period | Edge | ParticleSize => " px",
            DualAngle | PaperAngle => "°",
            Particles | SpeedCurve => "",
            _ => " %",
        }
    }
    pub(super) fn limits(self) -> [f32; 2] {
        match self {
            Entry | Exit => [0., 512.],
            SpeedSize | SpeedOpacity | ScatterBias => [-100., 100.],
            SpeedCurve => [0.25, 4.],
            Period => [1., 128.],
            DualAngle | PaperAngle => [-180., 180.],
            Edge => [0., 16.],
            Particles => [0., 8.],
            ParticleSize => [0.5, 128.],
            DualScale => [5., 1000.],
            _ => [0., 100.],
        }
    }
    pub(super) fn step(self) -> f32 {
        match self {
            SpeedCurve => 0.05,
            Particles | Edge | ParticleSize => 0.5,
            _ => 1.,
        }
    }
}

impl BrushStudio {
    pub fn native_water(&self) -> bool {
        self.csp_supported() && self.pad.imported.as_ref()
            .is_none_or(|tip| tip.format != BrushFormat::Sut && tip.original_csp().is_none())
    }
    pub fn supports_ribbon(&self) -> bool {
        self.pad.imported.as_ref().is_some_and(|t| t.tip_count() > 0 && !t.is_spray())
    }
    pub fn ribbon(&self) -> bool {
        self.supports_ribbon() && self.edit.dynamics.feel.particles == 0.
            && self.edit.dynamics.feel.ribbon.unwrap_or_else(|| self.pad.imported.as_ref().unwrap().is_ribbon())
    }
    pub fn dual_tip(&self) -> bool {
        self.pad.imported.as_ref().is_some_and(|t| t.has_secondary())
    }
    pub fn perceptual(&self) -> bool {
        self.edit.dynamics.feel.perceptual.unwrap_or_else(||
            self.pad.imported.as_ref().is_some_and(|b| b.csp_mixer(96).1.is_some()))
    }
    pub fn set_antialias(&mut self, level: u8) {
        if self.pending.is_none() && level <= 3 {
            self.edit.dynamics.feel.antialias = level;
            self.replay = true;
        }
    }
    pub fn toggle_ribbon(&mut self) {
        if self.pending.is_none() && self.supports_ribbon() {
            let enabled = !self.ribbon();
            self.edit.dynamics.feel.ribbon = Some(enabled);
            if enabled { self.edit.dynamics.feel.particles = 0.; }
            self.replay = true;
        }
    }
    pub fn toggle_perceptual(&mut self) {
        if self.pending.is_none() && self.csp_supported() {
            self.edit.dynamics.feel.perceptual = Some(!self.perceptual());
            self.replay = true;
        }
    }
    pub fn toggle_fine_blend(&mut self) {
        if self.pending.is_none() && self.csp_supported() {
            self.edit.dynamics.feel.fine_blend ^= true;
            self.replay = true;
        }
    }
    pub fn toggle_vivid(&mut self) {
        if self.pending.is_none() {
            self.edit.dynamics.feel.vivid ^= true;
            self.replay = true;
        }
    }
    pub(super) fn detail_value(&self, k: BrushDetail) -> f32 {
        let f = self.edit.dynamics.feel;
        let controls = || self.pad.imported.as_ref().map(|t| t.controls()).unwrap_or_default();
        match k {
            Entry => f.entry, Exit => f.exit,
            SpeedSize => f.speed_size * 100., SpeedOpacity => f.speed_opacity * 100.,
            SpeedCurve => f.speed_curve, Grain => f.grain * 100., Period => f.period,
            PaperAngle => f.angle, Relief => f.relief * 100.,
            Edge => f.edge, EdgePower => f.edge_power * 100., Particles => f.particles,
            ParticleSize => f.particle_size, ScatterBias => f.scatter_bias * 100.,
            ScatterTurn => f.scatter_turn * 100., DualDepth => controls().dual_depth * 100.,
            DualScale => controls().dual_scale * 100.,
            DualAngle => {
                let a = controls().dual_angle;
                if a.abs() <= 180. { a } else { (a + 180.).rem_euclid(360.) - 180. }
            }
        }
    }
    pub(super) fn set_detail(&mut self, k: BrushDetail, v: f32) -> bool {
        let f = &mut self.edit.dynamics.feel;
        match k {
            Entry => f.entry = v, Exit => f.exit = v,
            SpeedSize => f.speed_size = v / 100., SpeedOpacity => f.speed_opacity = v / 100.,
            SpeedCurve => f.speed_curve = v, Grain => f.grain = v / 100., Period => f.period = v,
            PaperAngle => f.angle = v, Relief => f.relief = v / 100.,
            Edge => f.edge = v, EdgePower => f.edge_power = v / 100., Particles => f.particles = v,
            ParticleSize => f.particle_size = v, ScatterBias => f.scatter_bias = v / 100.,
            ScatterTurn => f.scatter_turn = v / 100.,
            DualDepth | DualScale | DualAngle => {
                if !self.dual_tip() { return false; }
                let tip = Arc::make_mut(self.pad.imported.as_mut().unwrap());
                let mut c = tip.controls();
                match k {
                    DualDepth => c.dual_depth = v / 100.,
                    DualScale => c.dual_scale = v / 100.,
                    _ => c.dual_angle = v,
                }
                tip.preset.tip_controls = Some(c);
            }
        }
        self.replay = true;
        true
    }
}
