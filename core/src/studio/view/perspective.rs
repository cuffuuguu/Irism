//! Vanishing points, fisheye arcs and the 3D camera link all live in
//! unmirrored, unrotated page coordinates. Only ink enters history.
use super::*;
use glam::{DVec2, DVec3, Vec3};
mod menu;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PerspectiveMode {
    One,
    #[default]
    Two,
    Three,
    Fisheye,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AxisTarget {
    Point([f32; 2]),
    Parallel([f32; 2]),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lens {
    pub center: [f32; 2],
    pub radius: f32,
    pub degrees: f32,
}
impl Lens {
    fn scale(self) -> f64 {
        self.radius as f64 / (self.degrees as f64 * std::f64::consts::PI / 720.).tan()
    }
    fn contains(self, p: DVec2) -> bool {
        p.distance(dv(self.center)) <= self.radius as f64 + 0.0001
    }
    // Stereographic projection: every parallel family becomes a pencil
    // of circles (straight diameters are the limiting case).
    fn sphere(self, p: DVec2) -> DVec3 {
        let q = (p - dv(self.center)) / self.scale();
        let r = q.length_squared();
        (q * 2.).extend(1. - r) / (1. + r)
    }
}
fn dv(p: [f32; 2]) -> DVec2 {
    DVec2::from(p.map(f64::from))
}
fn xy(p: DVec2) -> [f32; 2] {
    p.to_array().map(|v| v as f32)
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PerspectiveRuler {
    pub enabled: bool,
    pub visible: bool,
    pub second: bool,
    third: bool,
    pub auto: bool,
    pub mode: PerspectiveMode,
    // A one-point composition has a single movable point and two parallel
    // directions. Do not overwrite the A/B pair used by the other modes.
    one: Option<[f32; 2]>,
    points: [Option<AxisTarget>; 3],
    lens: Option<Lens>,
    // Fractional position relative to the lens, independent of a resize.
    fish: [Option<[f32; 2]>; 3],
    link: Option<(u128, usize, u32)>,
}
impl PerspectiveRuler {
    /// Number of editable vanishing points, not the number of snap directions.
    pub fn count(self) -> usize {
        match self.mode {
            PerspectiveMode::One => 1,
            PerspectiveMode::Two => 2,
            PerspectiveMode::Three | PerspectiveMode::Fisheye => 3,
        }
    }
    fn directions(self) -> usize {
        if self.mode == PerspectiveMode::One {
            3
        } else {
            self.count()
        }
    }
    pub fn axis(self) -> usize {
        if self.third && self.directions() == 3 {
            2
        } else {
            self.second as usize
        }
    }
    pub fn select_axis(&mut self, k: usize) -> bool {
        if k >= self.directions() {
            return false;
        }
        self.second = k == 1;
        self.third = k == 2;
        self.auto = false;
        true
    }
    pub fn linked(self) -> bool {
        self.link.is_some()
    }
    pub fn lens(self, [w, h]: [f32; 2]) -> Lens {
        self.lens.unwrap_or(Lens {
            center: [w * 0.5, h * 0.5],
            radius: (w.min(h) * 0.46).max(0.5),
            degrees: 180.,
        })
    }
    pub fn set_lens(&mut self, lens: Lens) -> bool {
        if !lens.center.iter().all(|v| v.abs() <= 1e6)
            || !(0.5..=300000.).contains(&lens.radius)
            || !(30.0..=180.).contains(&lens.degrees)
        {
            return false;
        }
        self.lens = Some(lens);
        true
    }
    pub fn target(self, size: [f32; 2], k: usize) -> AxisTarget {
        let [w, h] = size;
        if self.mode == PerspectiveMode::One {
            return match k {
                0 => AxisTarget::Point(self.one.unwrap_or([w * 0.5, h * 0.5])),
                1 => AxisTarget::Parallel([1., 0.]),
                _ => AxisTarget::Parallel([0., 1.]),
            };
        }
        if self.mode == PerspectiveMode::Fisheye {
            let lens = self.lens(size);
            let v = self.fish[k].unwrap_or([[-1., 0.], [0., -1.], [0., 0.]][k]);
            return AxisTarget::Point([
                lens.center[0] + v[0] * lens.radius,
                lens.center[1] + v[1] * lens.radius,
            ]);
        }
        self.points[k].unwrap_or(AxisTarget::Point(
            [
                [w * 0.12, h * 0.42],
                [w * 0.88, h * 0.42],
                [w * 0.5, h * 0.065],
            ][k],
        ))
    }
    pub fn handle(self, size: [f32; 2], k: usize) -> [f32; 2] {
        match self.target(size, k) {
            AxisTarget::Point(p) => p,
            AxisTarget::Parallel(v) => {
                xy(dv(size) * 0.5 + dv(v) * size[0].min(size[1]) as f64 * 0.44)
            }
        }
    }
    pub fn points(self, size: [f32; 2]) -> [[f32; 2]; 2] {
        [self.handle(size, 0), self.handle(size, 1)]
    }
    pub fn place(&mut self, size: [f32; 2], second: bool, p: [f32; 2]) -> bool {
        self.place_axis(size, second as usize, p)
    }
    pub fn place_axis(&mut self, size: [f32; 2], k: usize, p: [f32; 2]) -> bool {
        if k >= self.count() || !p.into_iter().all(|v| v.abs() <= 1e6) {
            return false;
        }
        if self.mode == PerspectiveMode::One {
            self.one = Some(p);
            self.link = None;
            return true;
        }
        if (0..self.count()).any(|j| j != k && dv(p).distance(dv(self.handle(size, j))) < 0.001) {
            return false;
        }
        if self.mode == PerspectiveMode::Fisheye {
            let lens = self.lens(size);
            if !lens.contains(dv(p)) {
                return false;
            }
            let rel = xy((dv(p) - dv(lens.center)) / lens.radius as f64);
            if (0..3).any(|j| {
                j != k
                    && lens
                        .sphere(dv(p))
                        .cross(lens.sphere(dv(self.handle(size, j))))
                        .length()
                        < 1e-5
            }) {
                return false;
            }
            self.fish[k] = Some(rel);
        } else {
            self.points[k] = Some(AxisTarget::Point(p));
            self.link = None;
        }
        self.select_axis(k)
    }
    fn from_camera(&mut self, d: &Snapshot, id: u32) -> Option<()> {
        let scene = d.scene(id)?;
        let ([gw, gh], [left, top, right, bottom]) = scene.projection_gate([d.w, d.h]);
        let c = scene.camera;
        let (r, u, v) = c.basis();
        let lens = (gh as f64).min(gw as f64 * 1.4) * 0.5
            / (c.fov as f64 * std::f64::consts::PI / 360.).tan();
        let scale = DVec2::new((right - left) / gw as f64, (bottom - top) / gh as f64);
        let center = DVec2::new((left + right) * 0.5, (top + bottom) * 0.5);
        self.points = [Vec3::X, Vec3::Z, Vec3::Y].map(|axis| {
            let z = v.dot(axis) as f64;
            let q = DVec2::new(r.dot(axis) as f64, -u.dot(axis) as f64) * scale;
            Some(if z.abs() < 1e-6 {
                AxisTarget::Parallel(xy(q.normalize_or_zero()))
            } else {
                AxisTarget::Point(xy(center + q * lens / z))
            })
        });
        self.mode = PerspectiveMode::Three;
        self.link = Some((d.id(), d.page_index(), id));
        Some(())
    }
    fn path(self, size: [f32; 2], k: usize, anchor: DVec2) -> Curve {
        match self.target(size, k) {
            AxisTarget::Parallel(d) => Curve::Straight { dir: dv(d) },
            AxisTarget::Point(q) if self.mode != PerspectiveMode::Fisheye => Curve::Straight {
                dir: dv(q) - anchor,
            },
            AxisTarget::Point(q) => Curve::through(self.lens(size), anchor, dv(q)),
        }
    }
    /// Parametrise a guide with exactly the same circle used by snapping.
    pub fn fisheye_guides(self, size: [f32; 2], axis: usize) -> Vec<Vec<[f32; 2]>> {
        if self.mode != PerspectiveMode::Fisheye || axis >= 3 {
            return vec![];
        }
        let lens = self.lens(size);
        let c = dv(lens.center);
        let r = lens.radius as f64;
        let d = (dv(self.handle(size, axis)) - c).normalize_or_zero();
        let mut guides = vec![];
        for j in -4..=4 {
            let q = if d == DVec2::ZERO {
                c + DVec2::from_angle(std::f64::consts::PI * j as f64 / 9.) * r * 0.7
            } else {
                c + d.perp() * r * (j as f64 * 0.21)
            };
            if let Some(path) = self.path(size, axis, q).guide(lens, q) {
                guides.push(path);
            }
        }
        guides
    }
    pub(in crate::studio) fn stroke(
        self,
        size: [f32; 2],
        start: Sample,
        allowed: bool,
    ) -> Option<PerspectiveStroke> {
        if !allowed || !self.enabled {
            return None;
        }
        let origin = dv([start.x, start.y]);
        if self.mode == PerspectiveMode::Fisheye && !self.lens(size).contains(origin) {
            return None;
        }
        let options = std::array::from_fn(|k| self.path(size, k, origin));
        // Every ray is valid if the stroke begins at the vanishing point.
        // Let the first nonzero movement define it instead of biasing a
        // diagonal stroke towards one of the two parallel axes.
        let at_point = self.mode == PerspectiveMode::One
            && self.auto
            && origin.distance_squared(dv(self.handle(size, 0))) < 1e-12;
        Some(PerspectiveStroke {
            origin,
            curve: options[if at_point { 0 } else { self.axis() }],
            options,
            auto: if self.auto && !at_point {
                self.directions()
            } else {
                0
            },
        })
    }
}
#[derive(Clone, Copy, Debug)]
enum Curve {
    Straight {
        dir: DVec2,
    },
    Arc {
        center: DVec2,
        radius: f64,
        lens: Lens,
    },
}
impl Curve {
    fn through(lens: Lens, p: DVec2, q: DVec2) -> Self {
        let n = lens.sphere(p).cross(lens.sphere(q));
        if n.z.abs() <= n.length() * 1e-7 {
            return Self::Straight {
                dir: if n.length_squared() < 1e-16 {
                    DVec2::ZERO
                } else {
                    q - p
                },
            };
        }
        let center = dv(lens.center) + n.truncate() * (lens.scale() / n.z);
        Self::Arc {
            center,
            radius: p.distance(center),
            lens,
        }
    }
    fn tangent(self, origin: DVec2) -> DVec2 {
        match self {
            Self::Straight { dir } => dir,
            Self::Arc { center, .. } => (origin - center).perp(),
        }
        .normalize_or_zero()
    }
    fn endpoints(self) -> Option<[DVec2; 2]> {
        let Self::Arc {
            center,
            radius,
            lens,
        } = self
        else {
            return None;
        };
        let c = dv(lens.center);
        let axis = center - c;
        let len = axis.length();
        // Intersect the two circles, avoiding subtraction of squared
        // radii of almost straight guides.
        let r = lens.radius as f64;
        let mid = (r * r - lens.scale().powi(2)) / (2. * len);
        if mid.abs() > r + 1e-6 || !radius.is_finite() {
            return None;
        }
        let d = axis / len;
        let h = (r * r - mid * mid).max(0.).sqrt();
        Some([c + d * mid + d.perp() * h, c + d * mid - d.perp() * h])
    }
    fn project(self, origin: DVec2, p: DVec2) -> DVec2 {
        match self {
            Self::Straight { dir } => {
                let d = dir.normalize_or_zero();
                origin + d * (p - origin).dot(d)
            }
            Self::Arc {
                center,
                radius,
                lens,
            } => {
                let Some(d) = (p - center).try_normalize() else {
                    return origin;
                };
                let q = center + d * radius;
                if lens.contains(q) {
                    return q;
                }
                let Some([a, b]) = self.endpoints() else {
                    return origin;
                };
                if p.distance_squared(a) < p.distance_squared(b) {
                    a
                } else {
                    b
                }
            }
        }
    }
    fn arc(self, a: DVec2, b: DVec2, step: f64, mut push: impl FnMut(DVec2, f32)) {
        if let Self::Arc { center, radius, .. } = self {
            let u = a - center;
            let v = b - center;
            let theta = u.perp_dot(v).atan2(u.dot(v));
            let n = (theta.abs() * (radius / (8. * step)).sqrt())
                .ceil()
                .clamp(1., 512.) as usize;
            for j in 1..n {
                let t = j as f64 / n as f64;
                push(center + DVec2::from_angle(t * theta).rotate(u), t as f32);
            }
        }
    }
    fn guide(self, lens: Lens, p: DVec2) -> Option<Vec<[f32; 2]>> {
        let [a, b] = match self {
            Self::Straight { dir } => {
                let v = dir.try_normalize()? * lens.radius as f64;
                [dv(lens.center) - v, dv(lens.center) + v]
            }
            Self::Arc { .. } => self.endpoints()?,
        };
        let mut pts = vec![xy(a)];
        self.arc(a, p, 0.16, |q, _| pts.push(xy(q)));
        pts.push(xy(p));
        self.arc(p, b, 0.16, |q, _| pts.push(xy(q)));
        pts.push(xy(b));
        Some(pts)
    }
}
pub(in crate::studio) struct PerspectiveStroke {
    origin: DVec2,
    curve: Curve,
    options: [Curve; 3],
    auto: usize,
}
impl PerspectiveStroke {
    pub(in crate::studio) fn project(&mut self, p: &mut Sample) {
        let raw = dv([p.x, p.y]);
        let delta = raw - self.origin;
        if self.auto > 0 && delta.length_squared() > 1e-8 {
            let score = |c: Curve| c.tangent(self.origin).dot(delta).abs();
            self.curve = self.options[..self.auto]
                .iter()
                .copied()
                .max_by(|a, b| score(*a).total_cmp(&score(*b)))
                .unwrap();
            self.auto = 0;
        }
        if let Curve::Straight { ref mut dir } = self.curve
            && dir.length_squared() < 1e-12
        {
            *dir = delta;
        }
        let q = self.curve.project(self.origin, raw);
        if q.is_finite() && q.abs().max_element() <= 1e6 {
            [p.x, p.y] = xy(q);
        }
    }
    pub(in crate::studio) fn path(&self, a: Sample, b: Sample, mut visit: impl FnMut(Sample)) {
        self.curve
            .arc(dv([a.x, a.y]), dv([b.x, b.y]), 0.10, |q, t| {
                let [x, y] = xy(q);
                let f = |x: f32, y: f32| x + (y - x) * t;
                visit(Sample {
                    x,
                    y,
                    pressure: f(a.pressure, b.pressure),
                    tilt_x: f(a.tilt_x, b.tilt_x),
                    tilt_y: f(a.tilt_y, b.tilt_y),
                    twist: a.interp_twist(b, t),
                    ms: a
                        .ms
                        .saturating_add((t * b.ms.saturating_sub(a.ms) as f32) as u32),
                });
            })
    }
}
impl Studio {
    pub fn perspective_contact(&self) -> Option<[f32; 2]> {
        let g = self.gesture.as_ref()?;
        g.perspective.as_ref().map(|_| [g.last.x, g.last.y])
    }
    pub fn effective_ruler(&self) -> PerspectiveRuler {
        let mut r = self.view.perspective;
        if let Some((doc, page, id)) = r.link {
            if self.doc().id() != doc
                || self.doc().page_index() != page
                || r.from_camera(self.doc(), id).is_none()
            {
                r.enabled = false;
                r.visible = false;
            }
        }
        r
    }
    pub fn link_ruler(&mut self, id: u32) -> bool {
        let mut r = self.view.perspective;
        if r.from_camera(self.doc(), id).is_none() {
            return false;
        }
        r.visible = true;
        r.auto = true;
        r.enabled = true;
        self.view.perspective = r;
        self.view.snap_enabled = true;
        true
    }
}
