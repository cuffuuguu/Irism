mod auxiliary;
mod edge;
mod ribbon;
mod spray;
mod symmetry;
mod wet;
use crate::*;
mod freestyle;
pub use freestyle::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tip {
    Ink,
    Pencil,
    Eraser,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Brush {
    pub tip: Tip,
    pub diameter: f32,
    pub rgb: Rgb,
    pub opacity: u8,
}
impl Default for Brush {
    fn default() -> Self {
        Self {
            tip: Tip::Ink,
            diameter: 16.,
            rgb: [33, 42, 56],
            opacity: 255,
        }
    }
}
impl Brush {
    pub(crate) fn valid(&self) -> bool {
        self.diameter.is_finite()
            && self.diameter > 0.
            && self.diameter <= 2048.
            && self.opacity != 0
    }
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Nib {
    #[default]
    Round,
    Airbrush,
    Flat,
    Water,
    Smudge,
    Blur,
    Chalk,
    Glaze,
    Marker,
    Spray,
}
impl Nib {
    pub const ALL: [Self; 10] = [
        Self::Round,
        Self::Airbrush,
        Self::Flat,
        Self::Water,
        Self::Smudge,
        Self::Blur,
        Self::Chalk,
        Self::Glaze,
        Self::Marker,
        Self::Spray,
    ];
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dynamics {
    pub nib: Nib,
    pub min_size: f32,
    pub opacity_pressure: f32,
    pub gamma: f32,
    pub hardness: f32,
    pub flow: f32,
    pub spacing: f32,
    pub angle: f32,
    pub aspect: f32,
    pub stabilizer: f32,
    pub tilt: bool,
    pub build_up: bool,
}
impl Default for Dynamics {
    fn default() -> Self {
        Self {
            nib: Nib::Round,
            min_size: 0.08,
            opacity_pressure: 0.,
            gamma: 1.,
            hardness: 1.,
            flow: 1.,
            spacing: 0.13,
            angle: 0.,
            aspect: 1.,
            stabilizer: 0.,
            tilt: true,
            build_up: false,
        }
    }
}
impl Dynamics {
    pub fn preset(nib: Nib) -> Self {
        let mut d = Self {
            nib,
            ..Self::default()
        };
        match nib {
            Nib::Airbrush => {
                d.hardness = 0.;
                d.flow = 0.15;
                d.opacity_pressure = 0.9;
                d.min_size = 0.7;
                d.build_up = true
            }
            Nib::Flat => {
                d.angle = -36.;
                d.aspect = 0.32;
                d.spacing = 0.06;
                d.min_size = 0.18
            }
            Nib::Water => {
                d.flow = 0.26;
                d.hardness = 0.47;
                d.build_up = true;
                d.min_size = 0.4;
                d.opacity_pressure = 0.7
            }
            Nib::Smudge | Nib::Blur => {
                d.flow = 0.55;
                d.hardness = 0.2;
                d.build_up = true;
                d.min_size = 0.47
            }
            Nib::Chalk => {
                d.hardness = 0.76;
                d.aspect = 0.65;
                d.opacity_pressure = 0.7
            }
            Nib::Marker => {
                d.min_size = 0.9;
                d.hardness = 0.94;
                d.aspect = 0.54;
                d.angle = 35.
            }
            Nib::Spray => {
                d.flow = 0.4;
                d.spacing = 0.08;
                d.min_size = 0.5;
                d.build_up = true
            }
            Nib::Glaze => {
                d.hardness = 0.45;
                d.min_size = 0.3;
                d.opacity_pressure = 0.48
            }
            _ => (),
        }
        d
    }
    pub fn valid(&self) -> bool {
        [
            self.min_size,
            self.flow,
            self.hardness,
            self.stabilizer,
            self.opacity_pressure,
        ]
        .iter()
        .all(|v| (0.0..=1.).contains(v))
            && (0.1..=5.).contains(&self.gamma)
            && (0.01..=1.).contains(&self.spacing)
            && (0.05..=1.).contains(&self.aspect)
            && self.angle.is_finite()
            && self.angle.abs() <= 3600.
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    pub x: f32,
    pub y: f32,
    pub pressure: f32,
    pub tilt_x: f32,
    pub tilt_y: f32,
    pub ms: u32,
}
impl Sample {
    pub fn new(x: f32, y: f32, pressure: f32) -> Self {
        Self {
            x,
            y,
            pressure,
            tilt_x: 0.,
            tilt_y: 0.,
            ms: 0,
        }
    }
    pub fn pen(mut self, x_degrees: f32, y_degrees: f32, millis: u32) -> Self {
        self.tilt_x = x_degrees;
        self.tilt_y = y_degrees;
        self.ms = millis;
        self
    }
    pub(crate) fn valid(&self) -> bool {
        self.x.abs() <= 1_000_000.
            && self.y.abs() <= 1_000_000.
            && self.pressure.is_finite()
            && self.tilt_x.abs() <= 90.
            && self.tilt_y.abs() <= 90.
    }
    fn interp(self, p: Self, t: f32) -> Self {
        Self {
            x: self.x + t * (p.x - self.x),
            y: self.y + t * (p.y - self.y),
            pressure: self.pressure + t * (p.pressure - self.pressure),
            tilt_x: self.tilt_x + t * (p.tilt_x - self.tilt_x),
            tilt_y: self.tilt_y + t * (p.tilt_y - self.tilt_y),
            ms: p.ms,
        }
    }
}
pub(crate) struct DabGeometry {
    pub radius: f32,
    pub aspect: f32,
    pub angle: f32,
}
/// Single geometry calculation for actual stamping and the view-only cursor.
pub(crate) fn dab_geometry(
    b: Brush,
    d: Dynamics,
    q: f32,
    tilt: [f32; 2],
    imported: Option<&ImportedBrush>,
    serial: u32,
    heading: f32,
) -> DabGeometry {
    let size = imported.map_or(q, |v| v.size_at(q));
    let scale = imported.map_or(1., |v| v.scale(serial));
    let radius = (b.diameter * 0.5 * (d.min_size + (1. - d.min_size) * size) * scale).max(0.5);
    let mut aspect = d.aspect;
    let mut angle = d.angle.to_radians();
    if let Some(brush) = imported {
        angle += brush.rotation(serial, heading)
    }
    let [tx, ty] = tilt;
    if d.tilt
        && (tx != 0. || ty != 0.)
        && (imported.is_some() || b.tip == Tip::Pencil || d.nib == Nib::Flat || d.nib == Nib::Chalk)
    {
        aspect *= 1. - (tx.hypot(ty) / 140.).min(0.75);
        angle += ty.atan2(tx);
    }
    DabGeometry {
        radius,
        aspect,
        angle,
    }
}
pub(crate) struct Stroke {
    distance: f32,
    total_distance: f32,
    dab_serial: u32,
    edge_coverage: Matte,
    ribbon: ribbon::Ribbon,
    dual: auxiliary::DualStroke,
    secondary_rgb: Rgb,
    seed: u32,
    brush: Brush,
    wet: Vec<wet::Load>,
    dynamics: Dynamics,
    imported: Option<Arc<ImportedBrush>>,
    to_next: f32,
    heading: f32,
    last: Sample,
    raw: Sample,
    initial: Snapshot,
    keys: BTreeSet<u32>,
    coverage: Matte,
    live_source: bool,
    lookup: BTreeMap<u32, Vec<u8>>,
    tone: crate::glaze::Tone,
    path: Vec<Sample>,
    serial: u32,
    ruler: Symmetry,
    copies: Vec<SymmetryTransform>,
    touched: u16,
}
pub(crate) fn noise(x: usize, y: usize, seed: u32) -> f32 {
    let n = (x as u32).wrapping_mul(73856093)
        ^ (y as u32).wrapping_mul(19349663)
        ^ seed.wrapping_mul(0x967a889b);
    let v = (n ^ (n >> 13)).wrapping_mul(0x85ebca6b);
    (v >> 24) as f32 / 255.
}
impl Engine {
    pub(crate) fn cursor_dab(&self) -> (u32, f32) {
        self.pending
            .as_ref()
            .map_or((1, 0.), |s| (s.serial.max(1), s.heading))
    }
    pub fn begin(&mut self, b: Brush, p: Sample) -> bool {
        self.begin_with(b, Dynamics::default(), p)
    }
    pub fn begin_with(&mut self, b: Brush, d: Dynamics, p: Sample) -> bool {
        self.begin_imported(b, d, p, None)
    }
    pub fn begin_imported(
        &mut self,
        b: Brush,
        d: Dynamics,
        p: Sample,
        imported: Option<Arc<ImportedBrush>>,
    ) -> bool {
        self.begin_symmetric(b, d, p, imported, Symmetry::default())
    }
    pub fn begin_symmetric(
        &mut self,
        b: Brush,
        d: Dynamics,
        p: Sample,
        imported: Option<Arc<ImportedBrush>>,
        ruler: Symmetry,
    ) -> bool {
        self.begin_coloured(b, d, p, imported, ruler, [255; 3])
    }
    pub(crate) fn begin_coloured(
        &mut self,
        b: Brush,
        d: Dynamics,
        mut p: Sample,
        imported: Option<Arc<ImportedBrush>>,
        ruler: Symmetry,
        secondary_rgb: Rgb,
    ) -> bool {
        if !ruler.valid() {
            return false;
        }
        if self.quick.is_some() {
            return self.edit_quick(|q| q.begin_coloured(b, d, p, imported, ruler, secondary_rgb));
        }
        if self.is_drawing()
            || !self.state.editable(self.state.active)
            || !p.valid()
            || !b.valid()
            || !d.valid()
            || d.flow == 0.
        {
            return false;
        }
        let layer = self.state.current();
        if !self.target.supported(layer)
            || self.target == Target::Pixels && self.state.glaze_missing(self.state.active)
            || self.target == Target::Pixels
                && !matches!(layer.kind, Kind::Paint | Kind::Flats | Kind::Glaze)
        {
            return false;
        }
        if self.target == Target::Pixels && layer.alpha_lock && b.tip == Tip::Eraser {
            return false;
        }
        self.limit_hit = false;
        p.pressure = p.pressure.clamp(0., 1.);
        let mut stroke = Stroke {
            distance: 0.,
            total_distance: 0.,
            dab_serial: 0,
            edge_coverage: Matte::default(),
            ribbon: Default::default(),
            dual: Default::default(),
            secondary_rgb,
            seed: self.state.version() as u32,
            brush: b,
            wet: Vec::new(),
            dynamics: d,
            imported,
            to_next: 0.,
            heading: 0.,
            last: p,
            raw: p,
            initial: self.state.clone(),
            keys: BTreeSet::new(),
            coverage: Matte::default(),
            live_source: self.target == Target::Pixels
                && layer.kind == Kind::Paint
                && self
                    .state
                    .cleanup_index(self.state.active)
                    .is_some_and(|i| !self.state.layers[i].hidden),
            lookup: BTreeMap::new(),
            tone: if d.nib == Nib::Glaze || layer.kind == Kind::Glaze {
                crate::glaze::Tone::new(&self.state)
            } else {
                crate::glaze::Tone::default()
            },
            path: vec![p],
            serial: 0,
            ruler,
            copies: ruler
                .copies([self.state.page.w as f32, self.state.page.h as f32])
                .collect(),
            touched: 0,
        };
        self.first_stamp(&mut stroke, p);
        self.preview_cleanup_stroke(
            &stroke.initial,
            &mut stroke.lookup,
            &stroke.coverage,
            p,
            p,
            b.diameter,
        );
        if stroke.live_source {
            for copy in &stroke.copies {
                let q = copy.position(p);
                self.preview_cleanup_stroke(
                    &stroke.initial,
                    &mut stroke.lookup,
                    &stroke.coverage,
                    q,
                    q,
                    b.diameter,
                );
            }
        }
        self.pending = Some(stroke);
        true
    }
    pub fn push(&mut self, mut p: Sample) {
        if self.quick.is_some() {
            return self.edit_quick(|q| q.push(p));
        }
        if !p.valid() {
            return;
        }
        let Some(mut s) = self.pending.take() else {
            return;
        };
        p.pressure = p.pressure.clamp(0., 1.);
        let a = s.last;
        let dist = (p.x - a.x).hypot(p.y - a.y);
        let factor = 1. - s.dynamics.stabilizer * 0.91 / (1. + dist / 95.);
        let previous_input = s.raw;
        s.raw = p;
        let mut to = if s.dynamics.stabilizer == 0. {
            p
        } else if s
            .imported
            .as_ref()
            .is_some_and(|b| b.format == BrushFormat::Sut)
            && (1..=100).contains(&p.ms.wrapping_sub(previous_input.ms))
        {
            let dt = p.ms.wrapping_sub(previous_input.ms) as f32;
            let velocity = (p.x - previous_input.x).hypot(p.y - previous_input.y) / dt;
            let level = s
                .imported
                .as_ref()
                .unwrap()
                .csp_stabilizer(s.dynamics.stabilizer, velocity);
            if level > 0. {
                wet::smooth(a, previous_input, p, level)
            } else {
                p
            }
        } else {
            a.interp(p, factor)
        };
        to.pressure = p.pressure;
        self.segment(&mut s, to);
        self.preview_cleanup_stroke(
            &s.initial,
            &mut s.lookup,
            &s.coverage,
            a,
            to,
            s.brush.diameter,
        );
        if s.live_source {
            for copy in &s.copies {
                self.preview_cleanup_stroke(
                    &s.initial,
                    &mut s.lookup,
                    &s.coverage,
                    copy.position(a),
                    copy.position(to),
                    s.brush.diameter,
                );
            }
        }
        self.pending = Some(s)
    }
    fn segment(&mut self, s: &mut Stroke, p: Sample) {
        let a = s.last;
        let dist = (p.x - a.x).hypot(p.y - a.y);
        if dist == 0. && p.pressure == a.pressure {
            return;
        }
        let d = s.dynamics;
        if let Some(brush) = s.imported.clone() {
            // Carry the next stamp across tablet packets. Otherwise, slowly
            // moving the pen will collapse a spaced pattern into a solid line.
            let start_distance = s.distance;
            let is_ribbon = brush.is_ribbon();
            if dist > 0. {
                s.heading = (p.y - a.y).atan2(p.x - a.x);
                let mut offset = if is_ribbon { f32::INFINITY } else { s.to_next };
                let mut aux = if s.dual.enabled {
                    s.dual.next
                } else {
                    f32::INFINITY
                };
                if s.dual.number == 0 && aux == 0. {
                    aux = dist.min(0.42);
                }
                if s.serial == 0 && offset == 0. {
                    offset = dist.min(0.42);
                }
                for _ in 0..1_500_000 {
                    let station = offset.min(aux);
                    if station > dist || self.limit_hit {
                        break;
                    }
                    let point = a.interp(p, station / dist);
                    s.distance = start_distance + station;
                    if aux <= offset {
                        self.secondary_stamp(s, point);
                        aux += brush
                            .dual_step(s.brush.diameter, point.pressure.powf(d.gamma))
                            .unwrap_or(0.42);
                    } else {
                        self.stamp(s, point);
                        offset += imported_spacing(&brush, s.brush, d, point.pressure);
                    }
                }
                s.to_next = (offset - dist).max(0.);
                s.dual.next = (aux - dist).max(0.);
                if is_ribbon {
                    s.distance = start_distance;
                    self.ribbon_segment(s, a, p);
                }
                s.distance = start_distance + dist;
            } else if p.pressure > a.pressure && !is_ribbon {
                if s.dual.enabled && !s.dual.frozen {
                    self.secondary_stamp(s, p);
                    s.dual.next = brush
                        .dual_step(s.brush.diameter, p.pressure.powf(d.gamma))
                        .unwrap_or(0.42);
                }
                self.stamp(s, p);
                s.to_next = imported_spacing(&brush, s.brush, d, p.pressure);
            }
        } else {
            let spacing = (s.brush.diameter
                * d.spacing
                * (d.min_size + (1. - d.min_size) * a.pressure.min(p.pressure).powf(d.gamma)))
            .max(0.42);
            let count = (dist / spacing).ceil().clamp(1., 750_000.) as u32;
            for j in 1..=count {
                self.stamp(s, a.interp(p, j as f32 / count as f32));
                if self.limit_hit {
                    break;
                }
            }
        }
        s.last = p;
        if s.path.len() == MAX_POINTS {
            for j in 1..MAX_POINTS / 2 {
                s.path[j] = s.path[2 * j]
            }
            s.path.truncate(MAX_POINTS / 2)
        }
        s.path.push(p)
    }
    fn stamp(&mut self, s: &mut Stroke, p: Sample) {
        if p.pressure <= 0. || self.limit_hit {
            return;
        }
        s.serial = s.serial.wrapping_add(1);
        let b = s.brush;
        let d = s.dynamics;
        let q = if d.gamma == 1. {
            p.pressure
        } else {
            p.pressure.powf(d.gamma)
        };
        let imported = s.imported.as_deref();
        let mut geometry =
            dab_geometry(b, d, q, [p.tilt_x, p.tilt_y], imported, s.serial, s.heading);
        if let Some(brush) = imported {
            let scale = brush.csp_envelope(s.distance, s.total_distance)[0];
            if scale <= 0. {
                return;
            }
            geometry.radius = (geometry.radius * scale).max(0.5);
            if brush.is_spray() {
                self.spray_stamp(s, p, q, &geometry);
                return;
            }
        }
        s.dab_serial = s.serial;
        self.deposit(s, p, q, &geometry)
    }
    fn deposit(&mut self, s: &mut Stroke, p: Sample, q: f32, geometry: &DabGeometry) {
        for arm in 0..=s.copies.len() {
            if self.limit_hit {
                break;
            }
            if !s.repeats(p, arm, geometry.aspect) {
                self.stamp_arm(s, p, q, geometry, arm);
            }
        }
    }
    fn stamp_arm(&mut self, s: &mut Stroke, p: Sample, q: f32, geometry: &DabGeometry, arm: usize) {
        let mut b = s.brush;
        let d = s.dynamics;
        let imported = s.imported.as_deref();
        let mut alpha_scale = 1.;
        if let Some(brush) = imported {
            b.rgb = brush.pattern_color_seeded(b.rgb, s.secondary_rgb, s.dab_serial, q, s.seed);
            alpha_scale = brush.csp_envelope(s.distance, s.total_distance)[1];
        }
        let second = if s.dual.secondary {
            let brush = imported.unwrap();
            let taper = brush.csp_envelope(s.distance, s.total_distance)[0];
            brush.dual_mask(b.diameter * taper, q, s.dual.number, s.heading)
        } else {
            None
        };
        let edge = imported.is_some_and(|v| v.has_water_edge())
            && b.tip != Tip::Eraser
            && self.target == Target::Pixels;
        let DabGeometry {
            radius: rad,
            aspect,
            angle,
        } = *geometry;
        let copy = arm.checked_sub(1).map(|i| s.copies[i]);
        let p = copy.map_or(p, |m| m.position(p));
        let custom = imported.map(|v| v.dab(rad * 2., s.dab_serial));
        let shaped = custom.as_ref().is_some_and(|v| v.shaped());
        // A rotated rectangular mask can extend outside the inscribed circle.
        let range = if second.is_some() {
            rad + 0.5
        } else if shaped {
            rad * std::f32::consts::SQRT_2 + 0.5
        } else {
            rad + 0.5
        };
        let page = &mut self.state.page;
        let x0 = (p.x - range).floor() as usize;
        let x1 = ((p.x + range).ceil() as usize).min(page.w);
        let y0 = (p.y - range).floor() as usize;
        let y1 = ((p.y + range).ceil() as usize).min(page.h);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let cols = page.cols();
        let index = page.active;
        let source = &s.initial.layers[index];
        let (sn, cs) = angle.sin_cos();
        let [cs, sn] = copy.map_or([cs, sn], |m| m.vector([cs, sn]));
        let reflected = copy.is_some_and(|m| m.reflected);
        let opacity = imported.map_or(q, |v| v.opacity_at(q));
        let peak = alpha_scale
            * b.opacity as f32
            * d.flow
            * (1. - d.opacity_pressure * (1. - opacity))
            * imported.map_or(1., |v| v.flow_at(q));
        let layer = &mut page.layers[index];
        let lock = layer.alpha_lock;
        let erase = b.tip == Tip::Eraser;
        let flats = (layer.kind == Kind::Flats || layer.extra.flats.is_some())
            && self.target == Target::Pixels;
        let linked = layer.extra.has_pigment && self.target == Target::Pixels;
        let original = if linked {
            &source.pigment
        } else {
            &source.tiles
        };
        let opacity = layer.opacity;
        let sample = |sp: Sample| {
            let x = sp.x.floor() as usize;
            let y = sp.y.floor() as usize;
            if x >= page.w || y >= page.h {
                return [0; 4];
            }
            (if linked { &layer.pigment } else { &layer.tiles }).read(cols, x, y, 0)
        };
        let wet = if !erase
            && self.target == Target::Pixels
            && d.nib == Nib::Water
            && let Some(cfg) = imported.and_then(|v| v.csp_paint_at(q))
        {
            if s.wet.len() <= arm {
                s.wet.resize_with(arm + 1, wet::Load::default);
            }
            Some(s.wet[arm].prepare(p, rad, b.rgb, cfg, |x, y| {
                if x < 0. || y < 0. || x >= page.w as f32 || y >= page.h as f32 {
                    return [0; 4];
                }
                let (x, y) = (x as usize, y as usize);
                let mut c = original.read(cols, x, y, 0);
                if let Some(sel) = &self.selection {
                    c[3] = mul(c[3], sel.sample(x, y));
                }
                c
            }))
        } else {
            None
        };
        let mut color = b.rgb;
        let mut carry = None;
        if wet.is_none() && !erase && matches!(d.nib, Nib::Water | Nib::Smudge) {
            let c = sample(if d.nib == Nib::Smudge {
                copy.map_or(s.last, |m| m.position(s.last))
            } else {
                p
            });
            if d.nib == Nib::Smudge {
                if c[3] == 0 {
                    return;
                }
                carry = Some(c);
            }
            color = std::array::from_fn(|i| {
                mix(
                    b.rgb[i],
                    c[i],
                    if d.nib == Nib::Smudge {
                        255
                    } else {
                        mul(142, c[3])
                    },
                )
            })
        }
        let fixed = !d.build_up
            && b.tip != Tip::Pencil
            && (!matches!(d.nib, Nib::Blur | Nib::Smudge | Nib::Water))
            && (b.opacity < 255
                || d.flow < 1.
                || d.hardness < 1.
                || d.opacity_pressure > 0.
                || self.selection.is_some()
                || d.nib == Nib::Chalk
                || imported.is_some());
        if !fixed
            && !edge
            && !s.dual.enabled
            && s.ribbon.slice.is_none()
            && (imported.is_none()
                || wet.is_some() && !shaped && imported.is_some_and(|v| v.grain_size().is_none()))
            && self.target == Target::Pixels
            && self.selection.is_none()
            && !lock
            && !flats
            && !linked
            && !erase
            && aspect == 1.
            && b.tip == Tip::Ink
            && matches!(d.nib, Nib::Water | Nib::Airbrush | Nib::Round)
            && (rad >= 32. || wet.is_some())
        {
            let dab = crate::parallel::RoundDab {
                px: p.x,
                py: p.y,
                radius: rad,
                hardness: d.hardness,
                peak,
                rgb: color,
                bounds: [x0, y0, x1, y1],
                cols,
            };
            s.touched |= 1 << arm;
            let ok = if let Some(w) = wet.as_ref() {
                dab.paint_tiles(
                    &mut layer.tiles,
                    &mut s.keys,
                    &mut self.dirty,
                    &mut self.active_tiles,
                    |buf, x, y| w.tile(&dab, buf, x, y),
                )
            } else {
                dab.paint(
                    &mut layer.tiles,
                    &mut s.keys,
                    &mut self.dirty,
                    &mut self.active_tiles,
                )
            };
            if !ok {
                self.limit_hit = true
            }
            if s.live_source && !self.limit_hit {
                // Match the preview to the stroke without picking up the
                // temporary cleanup layer as a second paint source.
                let temporary = &mut page.layers[index + 1].tiles;
                let mut active = temporary.len();
                if let Some(w) = &wet {
                    dab.paint_tiles(
                        temporary,
                        &mut s.keys,
                        &mut self.dirty,
                        &mut active,
                        |buf, x, y| w.tile(&dab, buf, x, y),
                    );
                } else {
                    dab.paint(temporary, &mut s.keys, &mut self.dirty, &mut active);
                }
            }
            return;
        }
        for ty in y0 / SIDE..=(y1 - 1) / SIDE {
            for tx in x0 / SIDE..=(x1 - 1) / SIDE {
                let k = (ty * cols + tx) as u32;
                let default = match self.target {
                    Target::Mask => layer.info.mask_default,
                    Target::Influence => layer.influence_default(),
                    _ => 0,
                };
                let existed = match self.target {
                    Target::Pixels if linked => layer.pigment.contains_key(&k),
                    Target::Pixels => layer.tiles.contains_key(&k),
                    Target::Mask => layer.mask.contains_key(&k),
                    Target::Divider => layer.divider.contains_key(&k),
                    Target::Influence => layer.guard.contains_key(&k),
                };
                if !existed {
                    if self.target == Target::Pixels && (lock || erase && !flats) {
                        continue;
                    }
                    if self.active_tiles >= MAX_TILES {
                        self.limit_hit = true;
                        return;
                    }
                    self.active_tiles += 1;
                }
                let glaze =
                    if d.nib == Nib::Glaze && !erase && self.target == Target::Pixels && !linked {
                        Some(s.lookup.entry(k).or_insert_with(|| {
                            let mut out = vec![0; BYTES];
                            s.initial.compose(
                                k,
                                &mut out,
                                None,
                                View {
                                    helpers: false,
                                    top: index,
                                },
                            );
                            out
                        }))
                    } else {
                        None
                    };
                let coverage =
                    if fixed || (s.live_source && !erase && source.tiles.contains_key(&k)) {
                        Some(s.coverage.edit(k, 0))
                    } else {
                        None
                    };
                let mut edge_mask = edge.then(|| s.edge_coverage.edit(k, 0));
                let applying_second = s.dual.secondary;
                let mut pair = if s.dual.enabled {
                    let Some(masks) = s.dual.tile(arm, k) else {
                        self.limit_hit = true;
                        return;
                    };
                    Some(masks)
                } else {
                    None
                };
                let mut coverage = coverage;
                let old = original.get(&k);
                let (tile, mut protect) = match self.target {
                    Target::Mask => (layer.mask.edit(k, default), None),
                    Target::Divider => (layer.divider.edit(k, 0), None),
                    Target::Influence => (layer.guard.edit(k, default), None),
                    Target::Pixels if linked => (layer.pigment.edit(k, 0), None),
                    Target::Pixels => (
                        layer.tiles.edit(k, 0),
                        if flats {
                            Some(layer.guard.edit(k, 0))
                        } else {
                            None
                        },
                    ),
                };
                s.keys.insert(k);
                self.dirty.insert(k);
                for y in y0.max(ty * SIDE)..y1.min((ty + 1) * SIDE) {
                    let dy = y as f32 + 0.5 - p.y;
                    for x in x0.max(tx * SIDE)..x1.min((tx + 1) * SIDE) {
                        let dx = x as f32 + 0.5 - p.x;
                        let (gx, gy) = if custom.is_some()
                            || b.tip == Tip::Pencil
                            || matches!(d.nib, Nib::Chalk | Nib::Spray)
                        {
                            copy.map_or((x, y), |m| m.texture(x, y))
                        } else {
                            (x, y)
                        };
                        let mut alpha = if let Some(stamp) = &second {
                            let value = stamp.coverage(
                                cs * dx + sn * dy,
                                if reflected {
                                    sn * dx - cs * dy
                                } else {
                                    cs * dy - sn * dx
                                },
                            );
                            if value <= 0. {
                                continue;
                            }
                            value * peak
                        } else if let (Some(slice), Some(dab)) = (s.ribbon.slice, custom.as_ref()) {
                            let u = cs * dx + sn * dy;
                            let v = cs * dy - sn * dx;
                            let ink = slice.coverage(
                                u,
                                if reflected { -v } else { v },
                                d.hardness,
                                |x, y| dab.shape(x, y),
                            );
                            if ink <= 0. {
                                continue;
                            }
                            peak * ink
                        } else if let Some(dab) = custom.as_ref().filter(|_| shaped) {
                            let u = cs * dx + sn * dy;
                            let v = (cs * dy - sn * dx) / aspect;
                            let mut ink = dab.shape(u, if reflected { -v } else { v });
                            if ink == 0. {
                                continue;
                            }
                            if d.hardness < 1. {
                                let f = ((rad - u.abs().max(v.abs()))
                                    / (rad * (1. - d.hardness)).max(0.5))
                                .clamp(0., 1.);
                                ink *= f * f * (3. - 2. * f)
                            }
                            peak * ink
                        } else {
                            let d2 = if aspect == 1. {
                                dx * dx + dy * dy
                            } else {
                                let u = cs * dx + sn * dy;
                                let v = (cs * dy - sn * dx) / aspect;
                                u * u + v * v
                            };
                            if d2 >= range * range {
                                continue;
                            }
                            let dist = d2.sqrt();
                            let mut alpha = peak * (range - dist).min(1.);
                            if d.hardness < 1. {
                                let f =
                                    ((range - dist) / (rad * (1. - d.hardness)).max(0.5)).min(1.);
                                alpha *= f * f * (3. - 2. * f)
                            }
                            if b.tip == Tip::Pencil {
                                alpha *= (0.12 + 0.45 * q)
                                    * (0.15 + noise(gx, gy, 0) * 0.85)
                                    * (1. - 0.55 * d2 / (range * range))
                            } else if d.nib == Nib::Chalk {
                                alpha *= (0.12 + noise(gx, gy, 3) * 0.88)
                                    * (0.55 + 0.45 * noise(gx / 5, gy / 4, 19))
                            } else if d.nib == Nib::Spray {
                                if noise(gx, gy, s.serial) > 0.085 * (1. - dist / range) {
                                    continue;
                                }
                                alpha *= 0.6 + noise(gx, gy, 7) * 0.4;
                            }
                            alpha
                        };
                        if let Some((a, b)) = pair.as_mut() {
                            if peak <= 0. || alpha <= 0. {
                                continue;
                            }
                            let j = y % SIDE * SIDE + x % SIDE;
                            let v = ((alpha / peak) * 255.).round() as u8;
                            if applying_second {
                                b[j] = b[j].max(v);
                            } else {
                                a[j] = a[j].max(v);
                            }
                            let brush = imported.unwrap();
                            if a[j] == 0 && !brush.dual_outside() {
                                continue;
                            }
                            alpha =
                                peak * brush.dual_combine(a[j] as f32 / 255., b[j] as f32 / 255.);
                        }
                        if let Some(dab) = &custom {
                            alpha = 255. * dab.apply_texture(gx, gy, alpha / 255., q);
                        }
                        let mut a = alpha.round() as u8;
                        if let Some(sel) = &self.selection {
                            a = mul(a, sel.sample(x, y))
                        }
                        if a == 0 {
                            continue;
                        }
                        let i = y % SIDE * SIDE + x % SIDE;
                        if self.target != Target::Pixels {
                            let v = match self.target {
                                Target::Mask => {
                                    if erase {
                                        255
                                    } else {
                                        grey(color)
                                    }
                                }
                                _ => {
                                    if erase {
                                        0
                                    } else {
                                        255
                                    }
                                }
                            };
                            if self.target == Target::Influence
                                && let Some(cov) = coverage.as_mut()
                            {
                                if a <= cov[i] {
                                    continue;
                                }
                                cov[i] = a;
                                tile[i] = source.guard.get(&k).map_or(default, |t| t[i]);
                            }
                            tile[i] = mix(tile[i], v, a);
                            continue;
                        }
                        let j = i * 4;
                        let dst = &mut tile[j..j + 4];
                        if lock && dst[3] == 0 {
                            continue;
                        }
                        if let Some(g) = protect.as_mut() {
                            g[i] = 255
                        }
                        if !fixed && let Some(cov) = coverage.as_mut() {
                            // Retracing the same fully opaque colour can change
                            // the live view even when the raw pixel is equal.
                            cov[i] = cov[i].max(a);
                        } else if let Some(cov) = coverage.as_mut() {
                            if a <= cov[i] {
                                continue;
                            }
                            cov[i] = a;
                            if let Some(t) = old {
                                dst.copy_from_slice(&t[j..j + 4])
                            } else {
                                dst.fill(0)
                            }
                        }
                        if let Some(mask) = edge_mask.as_mut() {
                            mask[i] = mask[i].max(a);
                        }
                        s.touched |= 1 << arm;
                        if let Some(w) = &wet {
                            w.apply(dst, dx, dy, a, lock);
                        } else if erase {
                            dst[3] = mul(dst[3], 255 - a);
                            if dst[3] == 0 {
                                dst.fill(0)
                            }
                        } else {
                            let mut c = color;
                            if let Some(t) = glaze.as_ref() {
                                if t[j + 3] == 0 {
                                    continue;
                                }
                                let visible = mul(opacity, s.initial.mask_at(index, x, y));
                                c = s.tone.tint(color, &t[j..j + 4], mul(a, visible))
                            } else if d.nib == Nib::Blur {
                                let mut sums = [0u32; 4];
                                let r = (rad * 0.18).round().clamp(1., 12.) as usize;
                                for v in [y.saturating_sub(r), y, (y + r).min(page.h - 1)] {
                                    for u in [x.saturating_sub(r), x, (x + r).min(page.w - 1)] {
                                        let src = original.read(cols, u, v, 0);
                                        for a in 0..3 {
                                            sums[a] += src[a] as u32 * src[3] as u32
                                        }
                                        sums[3] += src[3] as u32;
                                    }
                                }
                                let avg = if sums[3] == 0 {
                                    [0; 3]
                                } else {
                                    std::array::from_fn(|j| (sums[j] / sums[3]) as u8)
                                };
                                let opacity = if lock {
                                    dst[3]
                                } else {
                                    mix(dst[3], (sums[3] / 9) as u8, a)
                                };
                                for j in 0..3 {
                                    dst[j] = if dst[3] == 0 {
                                        avg[j]
                                    } else {
                                        mix(dst[j], avg[j], a)
                                    }
                                }
                                dst[3] = opacity;
                                if opacity == 0 {
                                    dst.fill(0)
                                }
                                continue;
                            }
                            if let Some(carried) = carry {
                                a = mul(a, carried[3])
                            }
                            if lock {
                                for j in 0..3 {
                                    dst[j] = mix(dst[j], c[j], a)
                                }
                            } else {
                                over(dst, c, a as u32)
                            }
                        }
                    }
                }
                if linked {
                    crate::glaze::preview(
                        layer,
                        &s.initial,
                        &s.tone,
                        &mut s.lookup,
                        k,
                        [
                            x0.saturating_sub(tx * SIDE),
                            y0.saturating_sub(ty * SIDE),
                            (x1 - tx * SIDE).min(SIDE),
                            (y1 - ty * SIDE).min(SIDE),
                        ],
                    );
                }
            }
        }
    }
    pub fn cancel(&mut self) {
        if self.quick.is_some() {
            return self.edit_quick(Engine::cancel);
        }
        if let Some(s) = self.pending.take() {
            self.dirty.extend(s.keys);
            self.state = s.initial;
            self.active_tiles = self.state.total_tiles()
        }
    }
    pub fn end(&mut self) -> bool {
        if self.quick.is_some() {
            return self.edit_quick(Engine::end);
        }
        let Some(mut s) = self.pending.take() else {
            return false;
        };
        if s.dynamics.stabilizer != 0. && s.raw.pressure > 0. {
            let p = s.raw;
            self.segment(&mut s, p)
        }
        if !self.limit_hit
            && let Some(corrected) = s
                .imported
                .as_ref()
                .and_then(|b| b.csp_finish(&s.path, s.brush.diameter))
        {
            self.replay_finish(&mut s, corrected);
        }
        if !self.limit_hit
            && s.dual.enabled
            && s.dual.number > 1
            && s.imported.as_ref().is_some_and(|b| b.dual_subtracts())
        {
            s.dual.freeze_secondary();
            let path = std::mem::take(&mut s.path);
            self.replay_finish(&mut s, path);
        }
        if !self.limit_hit && s.serial == 0 && s.imported.as_ref().is_some_and(|b| b.is_ribbon()) {
            let p = s
                .path
                .iter()
                .copied()
                .max_by(|a, b| a.pressure.total_cmp(&b.pressure))
                .unwrap_or(s.raw);
            self.stamp(&mut s, p);
        }
        if !self.limit_hit && !s.edge_coverage.is_empty() {
            self.finish_water_edge(&mut s);
        }
        let i = self.state.active;
        let l = &mut self.state.page.layers[i];
        let prev = &s.initial.layers[i];
        let mask_default = l.mask_default;
        let influence = l.influence_default();
        if s.live_source {
            self.dirty.extend(s.keys.iter().copied());
        }
        s.keys.retain(|&k| {
            l.tiles.compact(k, 0);
            l.pigment.compact(k, 0);
            l.mask.compact(k, mask_default);
            l.guard.compact(k, influence);
            l.divider.compact(k, 0);
            l.tiles.get(&k) != prev.tiles.get(&k)
                || l.pigment.get(&k) != prev.pigment.get(&k)
                || l.mask.get(&k) != prev.mask.get(&k)
                || l.guard.get(&k) != prev.guard.get(&k)
                || l.divider.get(&k) != prev.divider.get(&k)
        });
        let _ = l;
        self.finish_cleanup_preview(&s.initial);
        self.active_tiles = self.state.total_tiles();
        if self.active_tiles > MAX_TILES {
            self.limit_hit = true
        }
        if self.limit_hit || s.keys.is_empty() {
            self.dirty.extend(s.keys);
            self.state = s.initial;
            self.active_tiles = self.state.total_tiles();
            return false;
        }
        let l = &mut self.state.page.layers[i];
        if self.target == Target::Pixels && l.kind == Kind::Paint {
            let extra = Arc::make_mut(&mut l.extra);
            s.record_traces(extra);
        }
        self.commit_stroke(s.initial, s.keys)
    }
}

fn imported_spacing(brush: &ImportedBrush, b: Brush, d: Dynamics, pressure: f32) -> f32 {
    let q = brush.size_at(pressure.powf(d.gamma));
    brush.csp_spacing(d, b.diameter * (d.min_size + (1. - d.min_size) * q))
}
