//! Small, deterministic software renderer. Near-plane clipping, perspective
//! correct normals, filtered spot and parallel shadows, short-range contact
//! occlusion, and an optional reflected view of the scene for rainy ground.
use super::*;
use glam::{Vec2, vec2};
use rayon::prelude::*;
mod values;
pub use values::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Quality {
    Drag,
    Preview,
    Fine,
}
pub const MAX_RENDER_PIXELS: usize = 4_194_304;
mod diagnostics;
pub use diagnostics::FrameAudit;

#[derive(Clone, Copy)]
struct Frame {
    eye: Vec3,
    right: Vec3,
    up: Vec3,
    view: Vec3,
    center: Vec2,
    lens: f32,
    parallel: bool,
    w: usize,
    h: usize,
}
impl Camera {
    /// Logical viewport pixels, followed by positive axial depth in metres.
    pub fn project(self, p: Vec3, w: usize, h: usize) -> Option<[f32; 3]> {
        let frame = Frame::new(self, w, h);
        let off = p - frame.eye;
        let depth = off.dot(frame.view);
        if depth < 0.021 {
            return None;
        }
        let xy = frame.screen(off, depth);
        Some([xy.x, xy.y, depth])
    }
    pub fn drag_delta(self, dx: f32, dy: f32, depth: f32, w: usize, h: usize) -> Vec3 {
        let frame = Frame::new(self, w, h);
        (frame.right * dx - frame.up * dy) * depth / frame.lens
    }
    pub fn pan_pixels(&mut self, dx: f32, dy: f32, w: usize, h: usize) {
        let amount = self.distance / Frame::new(*self, w, h).lens;
        self.pan(-dx * amount, dy * amount)
    }
}
impl Frame {
    fn new(cam: Camera, w: usize, h: usize) -> Self {
        let (right, up, view) = cam.basis();
        Self {
            eye: cam.eye(),
            right,
            up,
            view,
            center: vec2(w as f32, h as f32) * 0.5,
            lens: (h as f32).min(w as f32 * 1.4).max(1.) * 0.5 / (cam.fov.to_radians() * 0.5).tan(),
            parallel: false,
            w,
            h,
        }
    }
    fn lamp(l: Light, sz: usize) -> Self {
        let view = (l.aim - l.position).try_normalize().unwrap_or(Vec3::NEG_Y);
        let right = view.cross(Vec3::Y).try_normalize().unwrap_or(Vec3::X);
        let up = right.cross(view);
        Self {
            eye: l.position,
            right,
            up,
            view,
            center: Vec2::splat(sz as f32 * 0.5),
            lens: sz as f32 * 0.5 / (l.cone * 0.61).clamp(18., 69.).to_radians().tan(),
            parallel: false,
            w: sz,
            h: sz,
        }
    }
    /// Fit an orthographic shadow map to the casters in light space.
    /// Independent of camera position and lamp distance, including depth.
    fn sun(l: Light, sz: usize, faces: &[Face]) -> Self {
        let mut frame = Self::lamp(l, sz);
        let mut low = Vec3::splat(f32::INFINITY);
        let mut high = Vec3::splat(f32::NEG_INFINITY);
        for face in faces {
            if below_floor(face) {
                continue;
            }
            for v in face.verts {
                let p = v.point;
                let s = vec3(p.dot(frame.right), p.dot(frame.up), p.dot(frame.view));
                low = low.min(s);
                high = high.max(s);
            }
        }
        if !low.is_finite() {
            low = Vec3::ZERO;
            high = low;
        }
        let mid = (low + high) * 0.5;
        frame.eye = frame.right * mid.x + frame.up * mid.y + frame.view * (low.z - 1.);
        frame.lens = (sz as f32 - 8.) / (high - low).truncate().max_element().max(0.5);
        frame.parallel = true;
        frame
    }
    #[inline]
    fn screen(&self, off: Vec3, depth: f32) -> Vec2 {
        let scale = if self.parallel {
            self.lens
        } else {
            self.lens / depth
        };
        self.center + vec2(off.dot(self.right), -off.dot(self.up)) * scale
    }
    #[inline]
    // Intersect the viewing ray with y=0. Estimate the projected footprint
    // separately for each family of grid lines, including rolled cameras.
    fn guide_alpha(&self, x: usize, y: usize, shader: &Shader<'_>, pass: &Pass) -> u8 {
        let ray = self.ray(x, y);
        if self.eye.y < 0.01 || ray.y >= -0.0001 {
            return 0;
        }
        let depth = -self.eye.y / ray.y;
        if depth > 12.0 {
            return 0;
        }
        let p = self.eye + ray * depth;
        let derivative = |axis: Vec3| (axis - ray * (axis.y / ray.y)) * (depth / self.lens);
        let (dx, dy) = (derivative(self.right), derivative(self.up));
        let stroke = |u: f32, du: f32, dv: f32| {
            let width = du.hypot(dv).max(0.0001);
            let d = ((u * 2.).round() * 0.5 - u).abs();
            (1. - falloff(0., 1.35, d / width)) * (1. - falloff(0.04, 0.19, width))
        };
        let line = stroke(p.x, dx.x, dy.x).max(stroke(p.z, dx.z, dy.z));
        // Catch the actual cast shadow of feet and supports without
        // introducing an opaque floor into a transparent drawing study.
        let light = shader.scene.light;
        let (toward, beam) = if shader.scene.directional {
            (-shader.key.frame.view, 1.)
        } else {
            let dir = (light.position - p).normalize_or_zero();
            (dir, falloff(shader.cone[0], shader.cone[1], -shader.key.frame.view.dot(dir)))
        };
        let shade = if toward.y > 0. && beam > 0. {
            (1. - shader.key.visibility(p, Vec3::Y, toward.y, shader.detail))
                * beam * light.power.clamp(0., 1.)
        } else { 0. };
        let contact = if shader.detail && depth < 8. {
            1. - pass.contact(p, Vec3::Y, x, y, depth)
        } else { 0. };
        ((104. * line + 54. * shade + 120. * contact).min(190.)
            * (1. - falloff(4., 12., depth))).round() as u8
    }
    #[inline]
    fn ray(&self, x: usize, y: usize) -> Vec3 {
        let xy = (vec2(x as f32 + 0.5, y as f32 + 0.5) - self.center) / self.lens;
        self.view + self.right * xy.x - self.up * xy.y
    }
}

#[derive(Default, Clone, Copy)]
struct Surface {
    n: Vec3,
    color: Rgb,
}
struct Pass {
    frame: Frame,
    q: Vec<f32>,
    data: Vec<Surface>,
}
const NEAR: f32 = 0.02;
fn below_floor(f: &Face) -> bool {
    f.verts.iter().all(|v| v.point.y <= 0.00001)
}
impl Pass {
    fn draw(frame: Frame, faces: &[Face], shade: bool) -> Self {
        let mut pass = Self {
            frame,
            q: vec![0.; frame.w * frame.h],
            data: if shade {
                vec![Surface::default(); frame.w * frame.h]
            } else {
                Vec::new()
            },
        };
        for f in faces {
            if !shade && below_floor(f) {
                continue;
            }
            let d = f.verts.map(|v| (v.point - frame.eye).dot(frame.view));
            if d.iter().all(|&z| z < NEAR) {
                continue;
            }
            if d.iter().all(|&z| z >= NEAR) {
                pass.triangle(f.verts, d, f.color);
                continue;
            }
            let mut clipped = [(Vertex::default(), 0.); 4];
            let mut count = 0;
            for k in 0..3 {
                let j = (k + 1) % 3;
                if d[k] >= NEAR {
                    clipped[count] = (f.verts[k], d[k]);
                    count += 1;
                }
                if (d[k] >= NEAR) != (d[j] >= NEAR) {
                    clipped[count] = (
                        f.verts[k].lerp(f.verts[j], (NEAR - d[k]) / (d[j] - d[k])),
                        NEAR,
                    );
                    count += 1;
                }
            }
            for j in 2..count {
                let v = [clipped[0], clipped[j - 1], clipped[j]];
                pass.triangle(v.map(|p| p.0), v.map(|p| p.1), f.color);
            }
        }
        pass
    }
    fn triangle(&mut self, v: [Vertex; 3], d: [f32; 3], color: Rgb) {
        let frame = self.frame;
        let [a, b, c] = [0, 1, 2].map(|i| frame.screen(v[i].point - frame.eye, d[i]));
        let min = a.min(b.min(c)).floor();
        let max = a.max(b.max(c)).ceil();
        let x0 = min.x as usize;
        let y0 = min.y as usize;
        let x1 = (max.x as usize).min(frame.w);
        let y1 = (max.y as usize).min(frame.h);
        let area = (b - a).perp_dot(c - a);
        if x0 >= x1 || y0 >= y1 || area.abs() < 0.00001 {
            return;
        }
        // Orthographic light depth interpolates linearly, while the
        // perspective camera and spot interpolate reciprocal depth.
        let q = Vec3::from_array(if frame.parallel { d } else { d.map(f32::recip) });
        let u = b - a;
        let t = c - a;
        let dx = vec3(u.y - t.y, t.y, -u.y) / area;
        let dy = vec3(t.x - u.x, -t.x, u.x) / area;
        // Depth-only pass: intersect the three edge half-spaces once per
        // scanline. A near-clipped roof often spans the entire lamp map.
        if self.data.is_empty() {
            let dz = q.dot(dx);
            for y in y0..y1 {
                let row = Vec3::X + dy * (y as f32 + 0.5 - a.y);
                let mut lo = x0;
                let mut hi = x1;
                for (slope, start) in dx.to_array().into_iter().zip(row.to_array()) {
                    if slope == 0. {
                        if start < -0.00001 {
                            hi = 0;
                            break;
                        }
                        continue;
                    }
                    let limit = a.x - 0.5 - (start + 0.00001) / slope;
                    if slope > 0. {
                        lo = lo.max(limit.ceil() as usize);
                    } else {
                        hi = hi.min((limit.floor() + 1.) as usize);
                    }
                }
                if lo >= hi {
                    continue;
                }
                let base = q.dot(row + dx * (lo as f32 + 0.5 - a.x));
                for (x, dest) in self.q[y * frame.w + lo..y * frame.w + hi]
                    .iter_mut()
                    .enumerate()
                {
                    let z = base + dz * x as f32;
                    let val = if frame.parallel { z.recip() } else { z };
                    *dest = dest.max(val);
                }
            }
            return;
        }
        for y in y0..y1 {
            let row = Vec3::X + dy * (y as f32 + 0.5 - a.y);
            for x in x0..x1 {
                let bary = row + dx * (x as f32 + 0.5 - a.x);
                if bary.min_element() < -0.00001 {
                    continue;
                }
                let idx = y * frame.w + x;
                let weight = q * bary;
                let depth = weight.element_sum();
                if depth <= self.q[idx] {
                    continue;
                }
                self.q[idx] = depth;
                let n = (v[0].normal * weight.x + v[1].normal * weight.y + v[2].normal * weight.z)
                    .normalize_or_zero();
                self.data[idx] = Surface { n, color };
            }
        }
    }
    #[inline]
    fn visibility(&self, p: Vec3, n: Vec3, cosine: f32, detail: bool) -> f32 {
        let v = self.frame;
        let off = p - v.eye;
        let d = off.dot(v.view);
        if d <= NEAR {
            return 1.;
        }
        let texel = if v.parallel { 1. / v.lens } else { d / v.lens };
        let bias = texel * (0.91 + 1.31 * (1. - cosine));
        let off = off + n * bias;
        let q = (off.dot(v.view) - 0.002 - bias * 0.46).max(NEAR).recip();
        let uv = v.screen(off, off.dot(v.view));
        if uv.x < 2. || uv.y < 2. || uv.x >= v.w as f32 - 2. || uv.y >= v.h as f32 - 2. {
            return 1.;
        }
        let center = uv.y as usize * v.w + uv.x as usize;
        if !detail {
            return (self.q[center] <= q) as u8 as f32;
        }
        // Area overlap of a two-texel box with each of its nine neighbours.
        let wx = uv.x.fract();
        let wy = uv.y.fract();
        let line = |i: usize| {
            (self.q[i - 1] <= q) as u8 as f32 * (1. - wx)
                + (self.q[i] <= q) as u8 as f32
                + (self.q[i + 1] <= q) as u8 as f32 * wx
        };
        (line(center - v.w) * (1. - wy) + line(center) + line(center + v.w) * wy) * 0.25
    }
    fn contact(&self, p: Vec3, n: Vec3, x: usize, y: usize, depth: f32) -> f32 {
        let f = self.frame;
        let scale = (f.lens / depth).clamp(8., 4000.);
        let mut occ = 0.;
        let near = (scale * 0.017).round().max(1.) as usize;
        let far = (scale * 0.049).round().max(2.) as usize;
        for radius in [near, far] {
            let a = x.wrapping_sub(radius);
            let b = x + radius;
            let c = y.wrapping_sub(radius);
            let d = y + radius;
            for (sx, sy) in [
                (a, y),
                (b, y),
                (x, c),
                (x, d),
                (a, c),
                (b, d),
                (a, d),
                (b, c),
            ] {
                if sx >= f.w || sy >= f.h {
                    continue;
                }
                let z = self.q[sy * f.w + sx];
                if z <= 0. || (z.recip() - depth).abs() > 0.178 {
                    continue;
                }
                let delta = f.eye + f.ray(sx, sy) / z - p;
                let dist = delta.length();
                occ += (n.dot(delta) / dist.max(0.001) - 0.102).max(0.) * (1. - dist * 5.6).max(0.);
            }
        }
        (1. - occ * 0.118).max(0.34)
    }
}

struct Palette {
    zenith: Vec3,
    horizon: Vec3,
    ground: Vec3,
    ambient: Vec3,
    edge: Vec3,
}
impl Palette {
    fn new(env: Environment) -> Self {
        use Environment::*;
        let (zenith, horizon, ground, ambient, edge) = match env {
            Studio => (
                [139, 153, 172],
                [209, 217, 221],
                [180, 189, 192],
                vec3(0.84, 0.944, 1.11),
                vec3(0.62, 0.77, 0.89),
            ),
            Sun => (
                [65, 144, 215],
                [229, 239, 243],
                [183, 173, 155],
                vec3(0.721, 0.863, 1.227),
                vec3(0.85, 0.91, 1.),
            ),
            Sunset => (
                [103, 87, 136],
                [253, 179, 113],
                [146, 115, 108],
                vec3(0.872, 0.662, 0.91),
                vec3(1.41, 0.73, 0.38),
            ),
            Night => (
                [9, 17, 33],
                [55, 79, 109],
                [87, 105, 123],
                vec3(0.36, 0.597, 1.116),
                vec3(0.192, 0.364, 0.763),
            ),
            Overcast => (
                [89, 113, 134],
                [197, 213, 216],
                [156, 164, 162],
                vec3(0.8, 0.93, 1.15),
                vec3(0.52, 0.72, 0.81),
            ),
            Forest => (
                [67, 110, 108],
                [177, 206, 159],
                [111, 137, 102],
                vec3(0.69, 1.053, 0.875),
                vec3(0.57, 0.98, 0.78),
            ),
        };
        Self {
            zenith: rgb(zenith),
            horizon: rgb(horizon),
            ground: rgb(ground),
            ambient,
            edge,
        }
    }
}
#[inline]
fn rgb(c: Rgb) -> Vec3 {
    Vec3::from_array(c.map(|x| x as f32))
}
#[inline]
fn falloff(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
/// A broad, unshadowed fill from the shelter's strip fixture. Keep this
/// anchored to the prop when the artist moves or tilts the shelter.
struct Strip {
    center: Vec3,
    axis: Vec3,
    half_length: f32,
    down: Vec3,
}
impl Strip {
    fn from_prop(prop: &Prop) -> Self {
        let q = Quat::from_rotation_y(prop.yaw.to_radians())
            * Quat::from_rotation_x(prop.pitch.to_radians())
            * Quat::from_rotation_z(prop.roll.to_radians());
        Self {
            center: prop.position + q * (vec3(0., 2.155, 0.18) * prop.scale),
            axis: q * Vec3::X,
            half_length: prop.scale.x * 0.608,
            down: q * Vec3::NEG_Y,
        }
    }
    fn irradiance(&self, p: Vec3, n: Vec3) -> f32 {
        let d = p - self.center;
        let height = d.dot(self.down);
        if !(0.0..3.8).contains(&height) {
            return 0.;
        }
        let along = d.dot(self.axis).clamp(-self.half_length, self.half_length);
        let to_strip = self.axis * along - d;
        let d2 = to_strip.length_squared();
        let inv = (0.09 + d2).sqrt().recip();
        let facing = (n.dot(to_strip) * inv + 0.42).max(0.);
        let spread = (height * inv).sqrt() * (1. - falloff(4.8, 14.44, d2));
        spread * facing * 1.15 / (1.0 + d2)
    }
}

struct Shader<'a> {
    scene: &'a Scene,
    key: Pass,
    palette: Palette,
    main: Vec3,
    cone: [f32; 2],
    detail: bool,
    strips: Vec<Strip>,
}
impl Shader<'_> {
    fn new<'a>(scene: &'a Scene, faces: &[Face], quality: Quality, size: usize) -> Shader<'a> {
        let l = scene.light;
        let size = match quality {
            Quality::Drag => size.clamp(128, 256),
            Quality::Preview => (size * 2).clamp(320, 768),
            Quality::Fine => (size * 2).clamp(768, 1280),
        };
        let frame = if scene.directional {
            Frame::sun(l, size, faces)
        } else {
            Frame::lamp(l, size)
        };
        let main = if l.warmth >= 0. {
            Vec3::ONE.lerp(vec3(1.267, 0.578, 0.245), l.warmth)
        } else {
            Vec3::ONE.lerp(vec3(0.384, 0.652, 1.322), -l.warmth)
        };
        Shader {
            scene,
            key: Pass::draw(frame, faces, false),
            palette: Palette::new(scene.environment),
            main,
            cone: [
                (l.cone * 0.58).to_radians().cos(),
                (l.cone * 0.335).to_radians().cos(),
            ],
            detail: quality != Quality::Drag,
            strips: scene
                .props
                .iter()
                .filter(|p| {
                    !scene.figures_only
                        && scene.environment == Environment::Night
                        && p.kind == PropKind::Shelter
                })
                .map(Strip::from_prop)
                .collect(),
        }
    }
    #[inline]
    fn light(&self, p: Vec3, n: Vec3, view: Vec3, albedo: Vec3, occlusion: f32, wet: bool) -> Vec3 {
        let l = self.scene.light;
        let delta = l.position - p;
        let (toward, beam, attenuation) = if self.scene.directional {
            (-self.key.frame.view, 1., 1.)
        } else {
            let toward = delta.normalize_or_zero();
            let aim = -self.key.frame.view.dot(toward);
            (
                toward,
                falloff(self.cone[0], self.cone[1], aim),
                (5.76 / (2.4 + delta.length_squared())).min(1.8),
            )
        };
        let incidence = n.dot(toward).max(0.);
        let visible = if incidence * beam > 0. {
            self.key.visibility(p, n, incidence, self.detail)
        } else {
            0.
        };
        let energy = l.power * attenuation * visible * beam;
        let half = (toward + view).normalize_or_zero();
        let specular = n.dot(half).max(0.);
        let specular = if wet {
            0.82 * specular.powi(59) + 0.16 * specular.powi(12)
        } else {
            0.111 * specular.powi(31)
        };
        let fill = l.ambient * (0.85 + 0.36 * n.y);
        let rim = (1. - n.dot(view).clamp(0., 1.)).powi(3);
        let ambient =
            self.palette.ambient * fill + vec3(0.39, 0.295, 0.23) * l.ambient * (-n.y).max(0.);
        let mut diffuse = ambient + self.main * energy * incidence;
        if !self.strips.is_empty() {
            let strip = self.strips.iter().map(|s| s.irradiance(p, n)).sum::<f32>();
            diffuse += vec3(1.18, 0.83, 0.48) * strip * (l.ambient * 5.8).min(1.);
        }
        let edge = self.palette.edge * rim * (0.17 + 0.14 * n.y) * (l.ambient * 5.).min(1.);
        let result = (albedo * albedo * diffuse
            + 65025. * (self.main * (energy * specular) + edge))
            * occlusion;
        let color = vec3(result.x.sqrt(), result.y.sqrt(), result.z.sqrt());
        // A gentle shoulder preserves modelling on brightly lit porcelain.
        let peak = color.max_element();
        if peak > 199. {
            let over = peak - 199.;
            color * ((199. + 56. * over / (56. + over)) / peak)
        } else {
            color
        }
    }
    fn sky(&self, dir: Vec3) -> Vec3 {
        let t = falloff(0., 0.48, dir.y).sqrt();
        self.palette.horizon.lerp(self.palette.zenith, t)
    }
    fn ground(&self, p: Vec3, view: Vec3, dist: f32, lens: f32, ao: f32) -> Vec3 {
        let mut base = self.palette.ground;
        if self.scene.grid {
            let width = (dist / lens * 1.315).max(0.0019);
            let grid = |x: f32| ((x * 2.).round() - x * 2.).abs() * 0.5;
            let line = grid(p.x).min(grid(p.z) * view.y.abs().max(0.16));
            let value = (1. - falloff(0., width, line)) * (1. - falloff(4., 12., dist));
            base *= 1. - 0.231 * value;
        }
        if self.scene.rain {
            // Broken lane markings stay fixed in world coordinates during an orbit.
            if (p.z - 1.34).abs() < 0.029
                || (p.z - 3.217).abs() < 0.049 && p.x.rem_euclid(2.8) < 1.627
            {
                base *= 1.53;
            }
        }
        self.light(p, Vec3::Y, view, base, ao, self.scene.rain)
    }
    fn reflect(&self, f: Frame, faces: &[Face]) -> Pass {
        let flip = vec3(1., -1., 1.);
        let mirror = Frame {
            eye: f.eye * flip,
            view: f.view * flip,
            right: f.right * flip,
            up: f.up * flip,
            w: f.w.div_ceil(2),
            h: f.h.div_ceil(2),
            center: f.center * 0.5,
            lens: f.lens * 0.5,
            parallel: false,
        };
        Pass::draw(mirror, faces, true)
    }
    fn reflection_sample(&self, r: &Pass, x: usize, y: usize, dist: f32) -> Vec3 {
        let stripe = x as f32 / 13.;
        let seed = (y as u32).wrapping_mul(1009).wrapping_add(stripe as u32);
        let t = stripe.fract();
        let ripple = hash(seed) * (1. - t) + hash(seed.wrapping_add(1)) * t;
        let sy = (y as f32 * 0.5 + (ripple - 0.5) * r.frame.h as f32 * 0.017) as usize;
        let sy = sy.min(r.frame.h - 1);
        let i = sy * r.frame.w + x / 2;
        let ray = r.frame.ray(x / 2, sy);
        let q = r.q[i];
        if q > 0. && q.recip() > dist - 0.02 {
            self.surface(r, i, ray, 1.)
        } else {
            self.sky(ray.normalize_or_zero())
        }
    }
    fn surface(&self, pass: &Pass, i: usize, ray: Vec3, ao: f32) -> Vec3 {
        let Surface { mut n, color } = pass.data[i];
        if color == LAMP {
            return rgb(LAMP);
        }
        let view = -ray.normalize_or_zero();
        if n.dot(view) < 0. {
            n = -n
        }
        let p = pass.frame.eye + ray / pass.q[i];
        self.light(p, n, view, rgb(color), ao, false)
    }
    fn pixel(&self, pass: &Pass, reflection: Option<&Pass>, x: usize, y: usize) -> Rgba {
        let f = pass.frame;
        let ray = f.ray(x, y);
        let view = -ray.normalize_or_zero();
        let i = y * f.w + x;
        let q = pass.q[i];
        let floor = if !self.scene.figures_only && ray.y < -0.0001 && f.eye.y >= 0.01 {
            -f.eye.y / ray.y
        } else {
            f32::INFINITY
        };
        let dist = q.recip().min(floor);
        let p = f.eye + ray * dist;
        let mut color = if !dist.is_finite() || dist >= 52. {
            self.sky(-view)
        } else if floor <= dist
            || (self.scene.rain && p.y.abs() < 0.0005 && pass.data[i].n.y > 0.999)
        {
            let ao = if self.detail && dist < 10. {
                pass.contact(p, Vec3::Y, x, y, dist)
            } else {
                1.
            };
            let mut c = self.ground(p, view, dist, f.lens, ao);
            if let Some(r) = reflection {
                let fresnel = 0.204 + 0.47 * (1. - view.y.abs()).powi(3);
                c = c.lerp(self.reflection_sample(r, x, y, dist), fresnel);
            }
            c
        } else {
            let ao = if self.detail {
                pass.contact(p, pass.data[i].n, x, y, dist)
            } else {
                1.
            };
            self.surface(pass, i, ray, ao)
        };
        if dist.is_finite() {
            color = color.lerp(
                self.palette.horizon,
                falloff(3.75, if self.scene.rain { 14. } else { 17. }, dist),
            );
        }
        let ndc = (vec2(x as f32, y as f32) - f.center) / f.center;
        color *= 1. - 0.054 * ndc.length_squared();
        [color.x as u8, color.y as u8, color.z as u8, 255]
    }
}
fn hash(mut v: u32) -> f32 {
    v ^= v >> 16;
    v = v.wrapping_mul(0x7feb352d);
    v ^= v >> 15;
    v = v.wrapping_mul(0x846ca68b);
    v ^= v >> 16;
    v as f32 / (u32::MAX as f32)
}
/// Resolve high-contrast stair steps before applying value bands. Reject
/// continuous ramps, flat interiors, and isolated one-pixel highlights.
fn resolve_edges(pixels: &mut [u8], width: usize, height: usize) {
    if width < 3 || height < 3 {
        return;
    }
    let source = pixels.to_vec();
    let src = source.as_chunks::<4>().0;
    pixels
        .par_chunks_mut(width * 4)
        .enumerate()
        .for_each(|(y, row)| {
            if y == 0 || y + 1 == height {
                return;
            }
            for (x, dst) in row
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .enumerate()
                .take(width - 1)
                .skip(1)
            {
                let i = y * width + x;
                let val = |i: usize| {
                    i32::from(src[i][1]) * 2 + i32::from(src[i][0]) + i32::from(src[i][2])
                };
                let dx = (val(i - 1) - val(i + 1)).abs();
                let dy = (val(i - width) - val(i + width)).abs();
                if dx.max(dy) < 92 || dx.min(dy) < 32 {
                    continue;
                }
                let weight = dx.min(dy) * 4 / dx.max(dy) + 1;
                for c in 0..3 {
                    let mean = i32::from(src[i - 1][c])
                        + i32::from(src[i + 1][c])
                        + i32::from(src[i - width][c])
                        + i32::from(src[i + width][c]);
                    dst[c] = ((i32::from(src[i][c]) * (32 - 4 * weight) + mean * weight + 16) / 32)
                        as u8;
                }
            }
        });
}
fn rain_streaks(pixels: &mut [u8], pass: &Pass) {
    let f = pass.frame;
    for k in 0..(f.w * f.h / 287).min(4800) as u32 {
        let x = hash(k * 5 + 1) * f.w as f32;
        let y = hash(k * 5 + 2) * f.h as f32;
        let dist = 1.37 + hash(k * 5 + 3) * 7.;
        let start = f.eye + f.ray(x as usize, y as usize) * dist;
        if start.y < 0. && f.eye.y > 0. {
            continue;
        }
        let length = f.lens * 0.082 / dist;
        let alpha = (0.054 + 0.224 * hash(k * 5 + 4)) * (1. - dist / 11.);
        for j in 0..length as usize {
            let xx = x - j as f32 * 0.164;
            let yy = y as usize + j;
            if xx < 0. || xx as usize + 1 >= f.w || yy >= f.h {
                break;
            }
            let i = yy * f.w + xx as usize;
            if pass.q[i] * dist > 1. {
                continue;
            }
            let a = alpha * (1. - (2. * j as f32 / length - 1.).abs());
            for (idx, t) in [(i, 1. - xx.fract()), (i + 1, xx.fract())] {
                for c in &mut pixels[idx * 4..idx * 4 + 3] {
                    *c = (*c as f32 * (1. - a * t) + 235. * a * t) as u8
                }
            }
        }
    }
}
impl Scene {
    /// Opaque sRGB bytes. Invalid or unbounded requests return an empty buffer.
    pub fn render(&self, cam: Camera, w: usize, h: usize, quality: Quality) -> Vec<u8> {
        let mode = if self.monochrome {
            ValueMode::Gray
        } else {
            ValueMode::Color
        };
        self.render_mode(cam, w, h, quality, mode)
    }

    /// Override the saved monochrome preference for a single observer.
    pub fn render_mode(
        &self,
        cam: Camera,
        w: usize,
        h: usize,
        quality: Quality,
        mode: ValueMode,
    ) -> Vec<u8> {
        if w == 0
            || h == 0
            || w.saturating_mul(h) > MAX_RENDER_PIXELS
            || !cam.valid()
            || !self.valid()
        {
            return vec![];
        }
        self.render_pass(cam, w, h, quality, mode, false)
    }
    pub(super) fn render_layer(&self, w: usize, h: usize, quality: Quality) -> Vec<u8> {
        if !self.figures_only {
            return self.render(self.camera, w, h, quality);
        }
        if w == 0 || h == 0 || w.saturating_mul(h) > MAX_RENDER_PIXELS || !self.valid() {
            return vec![];
        }
        self.render_pass(
            self.camera,
            w,
            h,
            quality,
            if self.monochrome {
                ValueMode::Gray
            } else {
                ValueMode::Color
            },
            true,
        )
    }
    fn render_pass(
        &self,
        cam: Camera,
        w: usize,
        h: usize,
        quality: Quality,
        mode: ValueMode,
        transparent: bool,
    ) -> Vec<u8> {
        let frame = Frame::new(cam, w, h);
        let mut faces = geometry_at(self, quality);
        // Wet pavement is already an analytic receiver. A coplanar mesh
        // would obscure the reflected scene from the mirrored camera.
        if self.rain && !self.figures_only && frame.eye.y > 0. {
            faces.retain(|f| !below_floor(f));
        }
        let shader = Shader::new(self, &faces, quality, w.max(h));
        let pass = Pass::draw(frame, &faces, true);
        let reflected =
            (self.rain && !self.figures_only && quality != Quality::Drag && frame.eye.y > 0.)
                .then(|| shader.reflect(frame, &faces));
        let mut pixels = vec![0; w * h * 4];
        pixels
            .par_chunks_mut(w * 4)
            .enumerate()
            .for_each(|(y, row)| {
                for (x, p) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    if self.figures_only && pass.q[y * w + x] == 0. {
                        let alpha = if self.grid { frame.guide_alpha(x, y, &shader, &pass) } else { 0 };
                        *p = if transparent {
                            if alpha > 0 { [78, 95, 113, alpha] } else { [0; 4] }
                        } else {
                            [mix(222, 78, alpha), mix(224, 95, alpha), mix(227, 113, alpha), 255]
                        };
                    } else {
                        *p = shader.pixel(&pass, reflected.as_ref(), x, y);
                    }
                }
            });
        if quality != Quality::Drag && !transparent {
            resolve_edges(&mut pixels, w, h);
        }
        if self.rain && !self.figures_only {
            rain_streaks(&mut pixels, &pass)
        }
        mode.apply(&mut pixels);
        pixels
    }
}
