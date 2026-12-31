//! Editable overrides for native and imported strokes. Defaults preserve
//! established pixel output and are omitted from legacy preset records.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BrushFeel {
    /// Hard pixel, narrow, normal or soft coverage transition.
    pub antialias: u8,
    pub entry: f32,
    pub exit: f32,
    pub speed_size: f32,
    pub speed_opacity: f32,
    pub speed_curve: f32,
    pub native_paint: Option<CspPaint>,
    pub perceptual: Option<bool>,
    pub fine_blend: bool,
    pub grain: f32,
    pub period: f32,
    pub angle: f32,
    pub relief: f32,
    pub edge: f32,
    pub edge_power: f32,
    pub vivid: bool,
    pub particles: f32,
    pub particle_size: f32,
    pub scatter_bias: f32,
    pub scatter_turn: f32,
    pub ribbon: Option<bool>,
}

impl Default for BrushFeel {
    fn default() -> Self {
        Self {
            antialias: 2, entry: 0., exit: 0.,
            speed_size: 0., speed_opacity: 0., speed_curve: 1.,
            native_paint: None, perceptual: None, fine_blend: false,
            grain: 0., period: 4., angle: 0., relief: 0.,
            edge: 0., edge_power: 0.45, vivid: false,
            particles: 0., particle_size: 3., scatter_bias: 0., scatter_turn: 0.,
            ribbon: None,
        }
    }
}

impl BrushFeel {
    pub(super) fn unchanged(&self) -> bool { self == &Self::default() }
    pub(super) fn valid(&self) -> bool {
        self.antialias <= 3
            && [self.entry, self.exit].iter().all(|x| (0.0..=512.).contains(x))
            && [self.speed_size, self.speed_opacity, self.scatter_bias].iter().all(|x| (-1.0..=1.).contains(x))
            && (0.25..=4.).contains(&self.speed_curve)
            && self.native_paint.is_none_or(CspPaint::valid)
            && [self.grain, self.relief, self.edge_power, self.scatter_turn].iter().all(|x| (0.0..=1.).contains(x))
            && (1.0..=128.).contains(&self.period)
            && (-180.0..=180.).contains(&self.angle)
            && (0.0..=16.).contains(&self.edge)
            && (0.0..=8.).contains(&self.particles)
            && (0.5..=128.).contains(&self.particle_size)
    }
    pub(super) fn tapered(&self) -> bool { self.entry > 0. || self.exit > 0. }
    pub(super) fn resample(&self) -> bool {
        self.tapered() || self.speed_size != 0. || self.speed_opacity != 0.
            || self.particles > 0. || self.native_paint.is_some()
    }
    pub fn speed_factor(&self, speed: Option<f32>, amount: f32) -> f32 {
        let Some(v) = speed.filter(|v| *v >= 0. && v.is_finite()) else { return 1. };
        if amount == 0. { return 1.; }
        let response = (v / (v + 0.65)).powf(self.speed_curve);
        (1. + amount * response).clamp(0.03, 2.)
    }
    pub(super) fn size_factor(&self, distance: f32, length: f32, speed: Option<f32>) -> f32 {
        let scale = self.speed_factor(speed, self.speed_size);
        if !self.tapered() || length <= 1. { return scale; }
        // Preserve the apex even when the two ramps exceed the path.
        let compress = (length / (self.entry + self.exit)).min(1.);
        let ramp = |x: f32, width: f32| {
            if width <= 0. { return 1.; }
            let t = (x / (width * compress)).clamp(0., 1.);
            0.04 + 0.96 * t * t * (3. - 2. * t)
        };
        scale * ramp(distance, self.entry) * ramp(length - distance, self.exit)
    }
    pub(super) fn edge_width(&self) -> f32 {
        match self.antialias { 0 => 0., 1 => 0.5, 3 => 2., _ => 1. }
    }
    pub(super) fn paper(&self, q: f32) -> Option<Paper> {
        if self.grain <= 0. { return None; }
        let (s, c) = self.angle.to_radians().sin_cos();
        Some(Paper {
            x: c / self.period, y: s / self.period,
            depth: self.grain * (1. - self.relief * (1. - q)),
        })
    }
}

pub(super) struct Paper { x: f32, y: f32, depth: f32 }
impl Paper {
    // Integer lattice noise interpolated in document space, shared by all
    // dabs and all symmetry arms. No phase tied to a pointer packet.
    pub(super) fn coverage(&self, x: usize, y: usize) -> f32 {
        let u = x as f32 * self.x + y as f32 * self.y;
        let v = y as f32 * self.x - x as f32 * self.y;
        let (a, b) = (u.floor() as i32, v.floor() as i32);
        let row = |j: i32| {
            let f = u - a as f32;
            noise(a as usize, j as usize, 45) * (1. - f)
                + noise((a + 1) as usize, j as usize, 45) * f
        };
        let f = v - b as f32;
        1. - self.depth * (row(b) * (1. - f) + row(b + 1) * f)
    }
}

impl Stroke {
    pub(super) fn native_spacing(&self, p: Sample) -> f32 {
        let d = self.dynamics;
        let pressure = p.pressure.powf(d.gamma);
        let size = self.brush.diameter * (d.min_size + (1. - d.min_size) * pressure);
        (size * d.spacing * self.size_factor()).max(0.42)
    }
    pub(super) fn size_factor(&self) -> f32 {
        self.dynamics.feel.size_factor(self.distance, self.total_distance, self.speed)
    }
    pub(super) fn is_ribbon(&self) -> bool {
        self.imported.as_ref().is_some_and(|b| {
            self.dynamics.feel.ribbon.unwrap_or_else(|| b.is_ribbon())
                && b.tip_count() > 0 && !b.is_spray() && self.dynamics.feel.particles == 0.
        })
    }
    pub(super) fn edge_settings(&self, dpi: u16) -> Option<[f32; 4]> {
        let f = &self.dynamics.feel;
        if f.edge > 0. {
            Some([f.edge, f.edge * 0.4, f.edge_power, 0.65 * f.edge_power])
        } else {
            self.imported.as_ref()?.water_edge_at(dpi)
        }
    }
}
