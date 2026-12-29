//! CPU-only atlas observations. The camera-space primitives are unions of
//! tapered capsules and oriented ellipsoids. The nearest surface owns each
//! sample for landmark visibility, while both sides contribute to row depth.
use super::*;
use crate::reference::pose::{
    ARMS,
    Joint::{self, *},
    LEGS,
};
use glam::{Quat, Vec3, vec3};

fn bit(j: Joint) -> u32 {
    1 << (j as u32)
}
fn mm(z: f32) -> u16 {
    (1000. * z + 0.5).clamp(1., 65535.) as u16
}

struct View {
    lens: f32,
    right: Vec3,
    down: Vec3,
    forward: Vec3,
    offset: Vec3,
}

impl View {
    fn new(f: &Figure, c: Camera) -> Self {
        let (r, u, z) = c.basis();
        let delta = f.position - (c.focus - z * c.distance);
        let local = Quat::from_rotation_y(-f.yaw.to_radians());
        Self {
            lens: H as f32 * 0.5 / (0.5 * c.fov.to_radians()).tan(),
            right: local * r,
            down: local * (-u),
            forward: local * z,
            offset: vec3(delta.dot(r), -delta.dot(u), delta.dot(z)),
        }
    }
    fn vector(&self, p: Vec3) -> Vec3 {
        vec3(p.dot(self.right), p.dot(self.down), p.dot(self.forward))
    }
    fn screen(&self, p: Vec3) -> [f32; 2] {
        let k = self.lens / p.z;
        [W as f32 * 0.5 + p.x * k, H as f32 * 0.5 + p.y * k]
    }
    // Conservative bounds from the projected sphere's tangent rays.
    fn bounds(&self, p: Vec3, r: f32) -> [f32; 4] {
        if p.z <= r {
            return [0., 0., W as f32, H as f32];
        }
        let d = p.z * p.z - r * r;
        let k = self.lens / d;
        let x = W as f32 * 0.5 + p.x * p.z * k;
        let y = H as f32 * 0.5 + p.y * p.z * k;
        let w = r * (p.x * p.x + d).sqrt() * k;
        let h = r * (p.y * p.y + d).sqrt() * k;
        [x - w, y - h, x + w, y + h]
    }
}

#[derive(Clone, Copy)]
struct Pixel {
    z: f32,
    mask: u32,
}

struct Buffer {
    pixels: [[Pixel; W]; H],
    bands: [Band; H],
    inverse_lens: f32,
}

impl Buffer {
    fn new(view: &View) -> Self {
        Self {
            pixels: [[Pixel {
                z: f32::INFINITY,
                mask: 0,
            }; W]; H],
            bands: [Band {
                left: W as u8,
                near: u16::MAX,
                ..Band::default()
            }; H],
            inverse_lens: 1. / view.lens,
        }
    }
    // Iterate only the projected bounding rectangle. Row reductions are
    // maintained during rasterization, so there is no full-frame readback.
    #[inline]
    fn draw(
        &mut self,
        bounds: [f32; 4],
        mask: u32,
        intersect: impl Fn(Vec3) -> Option<(f32, f32)>,
    ) {
        let [l, t, r, b] = bounds;
        let x0 = (l + 0.5) as usize;
        let x1 = ((r + 0.5) as usize).min(W);
        if x0 >= x1 {
            return;
        }
        for y in (t + 0.5) as usize..((b + 0.5) as usize).min(H) {
            let row = &mut self.bands[y];
            let dy = (y as f32 + 0.5 - H as f32 * 0.5) * self.inverse_lens;
            let mut near = f32::INFINITY;
            let mut far = 0_f32;
            for (dx, pixel) in self.pixels[y][x0..x1].iter_mut().enumerate() {
                let x = x0 + dx;
                let ray = vec3(
                    (x as f32 + 0.5 - W as f32 * 0.5) * self.inverse_lens,
                    dy,
                    1.,
                );
                let Some((lo, hi)) = intersect(ray) else {
                    continue;
                };
                if hi < 0.021 {
                    continue;
                }
                let lo = lo.max(0.021);
                near = near.min(lo);
                far = far.max(hi);
                if lo < pixel.z {
                    if pixel.mask == 0 {
                        row.left = row.left.min(x as u8);
                        row.right = row.right.max(x as u8);
                        row.count += 1;
                    }
                    *pixel = Pixel { z: lo, mask };
                }
            }
            if far > 0. {
                row.near = row.near.min(mm(near));
                row.far = row.far.max(mm(far));
            }
        }
    }

    // Transform a ray to the unit sphere. Anchor the quadratic at the
    // centre's axial depth so distant thin limbs retain f32 precision.
    fn ellipsoid(&mut self, view: &View, p: Vec3, axes: [Vec3; 3], mask: u32) {
        let radius = axes
            .iter()
            .map(|a| a.length_squared())
            .fold(0., f32::max)
            .sqrt();
        let [x, y, z] = axes.map(|v| v / v.length_squared());
        let local = |u: Vec3| vec3(x.dot(u), y.dot(u), z.dot(u));
        let centre = local(p);
        self.draw(view.bounds(p, radius), mask, |ray| {
            let v = local(ray);
            let offset = centre - v * p.z;
            let a = v.length_squared();
            let b = v.dot(offset);
            let det = b * b - a * (offset.length_squared() - 1.);
            if det < 0. {
                return None;
            }
            let half = det.sqrt();
            Some((p.z + (b - half) / a, p.z + (b + half) / a))
        });
    }

    // Envelope of spheres with linearly changing centre and radius.
    // The extrema are either on an end sphere, or on the conical side
    // where minimizing distance^2 - radius^2 gives t in [0,1].
    fn capsule(&mut self, view: &View, a: Vec3, b: Vec3, ra: f32, rb: f32, mask: u32) {
        let [x, y, r, s] = view.bounds(a, ra);
        let [u, v, m, n] = view.bounds(b, rb);
        let bounds = [x.min(u), y.min(v), r.max(m), s.max(n)];
        let d = b - a;
        let dr = rb - ra;
        let len2 = d.length_squared() - dr * dr;
        let inv = 1. / len2.max(1e-12);
        self.draw(bounds, mask, |ray| {
            let mut near = f32::INFINITY;
            let mut far = f32::NEG_INFINITY;
            let q = ray.length_squared();
            let iq = 1. / q;
            let origin = ray * a.z - a;
            let dot = origin.dot(ray);
            let c = origin.length_squared() - ra * ra;
            let det = dot * dot - q * c;
            if det >= 0. {
                let h = det.sqrt();
                near = a.z - (dot + h) * iq;
                far = a.z - (dot - h) * iq;
            }
            let end = ray * b.z - b;
            let last = end.dot(ray);
            let det = last * last - q * (end.length_squared() - rb * rb);
            if det >= 0. {
                let h = det.sqrt();
                near = near.min(b.z - (last + h) * iq);
                far = far.max(b.z - (last - h) * iq);
            }
            if len2 > 1e-12 {
                let t0 = origin.dot(d) + ra * dr;
                let td = ray.dot(d);
                let aa = q - td * td * inv;
                let bb = dot - td * t0 * inv;
                let cc = c - t0 * t0 * inv;
                let det = bb * bb - aa * cc;
                if det >= 0. && aa.abs() > 1e-7 {
                    let h = det.sqrt();
                    for z in [(-bb - h) / aa, (-bb + h) / aa] {
                        let t = t0 + td * z;
                        if t >= 0. && t <= len2 {
                            near = near.min(a.z + z);
                            far = far.max(a.z + z);
                        }
                    }
                }
            }
            (near <= far).then_some((near, far))
        });
    }

    fn visibility(&self, [x, y]: [f32; 2], radius: f32, j: Joint) -> u8 {
        // At least one pixel centre even for a distant fingertip.
        let r = radius.max(0.72);
        let mut total = 0;
        let mut visible = 0;
        for (iy, row) in self
            .pixels
            .iter()
            .enumerate()
            .take((y + r + 1.) as usize)
            .skip((y - r) as usize)
        {
            let dy = iy as f32 + 0.5 - y;
            for (ix, cell) in row
                .iter()
                .enumerate()
                .take((x + r + 1.) as usize)
                .skip((x - r) as usize)
            {
                let dx = ix as f32 + 0.5 - x;
                if dx * dx + dy * dy <= r * r {
                    total += 1;
                    visible += u32::from(cell.mask & bit(j) != 0);
                }
            }
        }
        ((255 * visible + total / 2) / total.max(1)) as u8
    }
}

mod relight;
pub(super) use relight::{normal, sample_light};

// Share a single depth/ownership rasterizer. Keep the large buffer on this
// stack frame, regardless of which descriptor the caller wants to extract.
fn rasterize<T>(
    f: &Figure,
    c: Camera,
    extract: impl FnOnce(&View, &Buffer, [Landmark; 20], &[Vec3; 20]) -> Option<T>,
) -> Option<T> {
    if !c.valid() || !f.scale.is_finite() || f.scale <= 0. {
        return None;
    }
    let view = View::new(f, c);
    let scale = f.scale;
    let positions = Joint::ALL.map(|j| view.offset + view.vector(f[j] * scale));
    let p = |j: Joint| positions[j as usize];
    let profile = f.torso_profile();
    let head = f.head_scale();
    let mut radii = [0.; 20];
    radii[..4].copy_from_slice(&[profile[4].2, profile[11].2, profile[18].1, 0.077 * head]);
    for [a, b, c, d] in ARMS {
        radii[a as usize] = 0.067 * f.limb_thickness(0., false);
        radii[b as usize] = 0.042 * f.limb_thickness(1., false);
        radii[c as usize] = 0.028 * f.limb_thickness(2., false);
        radii[d as usize] = 0.036;
    }
    for [a, b, c, d] in LEGS {
        radii[a as usize] = 0.091 * f.limb_thickness(0., true);
        radii[b as usize] = 0.058 * f.limb_thickness(1., true);
        radii[c as usize] = 0.037 * f.limb_thickness(2., true);
        radii[d as usize] = 0.043;
    }
    let r = |j: Joint| radii[j as usize] * scale;
    let mut points = [Landmark::default(); 20];
    for j in Joint::ALL {
        let v = p(j);
        let [x, y] = view.screen(v);
        if !(0.021..=65.535).contains(&v.z)
            || !(0. ..=W as f32).contains(&x)
            || !(0. ..=H as f32).contains(&y)
        {
            return None;
        }
        points[j as usize] = Landmark {
            x: (x * (65535. / W as f32) + 0.5) as u16,
            y: (y * (65535. / H as f32) + 0.5) as u16,
            depth: mm(v.z),
            visibility: 0,
            radius: (r(j) * view.lens / v.z * 16. + 0.5).clamp(1., 255.) as u8,
        };
    }

    let mut buffer = Buffer::new(&view);
    let body = f.axes();
    let axes = |q: Quat| [Vec3::X, Vec3::Y, Vec3::Z].map(|v| view.vector(q * v) * scale);
    let [side, up, front] = axes(body);
    let neck = (f[Head] - f[Neck])
        .try_normalize()
        .unwrap_or(body * Vec3::Y);
    let head_frame = Quat::from_rotation_arc(body * Vec3::Y, neck)
        * body
        * Quat::from_rotation_x(-0.14)
        * Quat::from_rotation_y(f.gaze.to_radians());
    let [sx, sy, sz] = axes(head_frame).map(|v| v * head);
    buffer.ellipsoid(
        &view,
        p(Head) + sy * 0.006 - sz * 0.007,
        [sx * 0.077, sy * 0.115, sz * 0.098],
        bit(Head),
    );
    buffer.capsule(
        &view,
        p(Neck),
        p(Head),
        r(Neck),
        0.044 * scale,
        bit(Neck) | bit(Head),
    );

    // Overlapping transverse sections retain the waist, rib cage, pelvis
    // and changing build, without generating the detailed drawing mesh.
    let spine = f.shape().spine();
    let hip = (p(HipL) - p(HipR)).try_normalize().unwrap_or(side / scale);
    let hip_front = hip.cross(up).try_normalize().unwrap_or(front / scale);
    let hip_side = up.cross(hip_front).normalize_or_zero() * scale;
    for (k, h, mask) in [
        (4, 0.131, bit(Pelvis)),
        (8, 0.160, bit(Pelvis) | bit(Chest)),
        (11, 0.163, bit(Chest)),
        (14, 0.063, bit(Chest) | bit(Neck)),
    ] {
        let (t, rx, rz, offset, _) = profile[k];
        let centre = if t < 0.343 {
            p(Pelvis).lerp(p(Chest), t / 0.343)
        } else {
            p(Chest).lerp(p(Neck), (t - 0.343) / 0.221)
        };
        let (x, z) = if k == 4 {
            (hip_side, hip_front * scale)
        } else {
            (side, front)
        };
        let relief = 0.5 * f.bust_relief(t, 0.47);
        buffer.ellipsoid(
            &view,
            centre + z * (offset + relief),
            [x * rx, up * (h * spine), z * (rz + relief)],
            mask,
        );
    }
    let collar = p(Chest).lerp(p(Neck), 0.69);
    buffer.capsule(
        &view,
        collar,
        p(Neck),
        scale * 0.072,
        r(Neck),
        bit(Chest) | bit(Neck),
    );
    for [a, b, c, d] in ARMS {
        buffer.capsule(
            &view,
            collar,
            p(a),
            0.079 * scale,
            r(a),
            bit(Chest) | bit(a),
        );
        buffer.capsule(&view, p(a), p(b), r(a), r(b), bit(a) | bit(b));
        let forearm = p(b).lerp(p(c), 0.27);
        let radius = 0.047 * f.limb_thickness(1.27, false) * scale;
        buffer.capsule(&view, p(b), forearm, r(b), radius, bit(b));
        buffer.capsule(&view, forearm, p(c), radius, r(c), bit(b) | bit(c));
        buffer.capsule(&view, p(c), p(d), r(c), r(d), bit(c) | bit(d));
        buffer.capsule(
            &view,
            p(d),
            p(d).lerp(p(c), -0.43),
            r(d),
            0.024 * scale,
            bit(d),
        );
    }
    for [a, b, c, d] in LEGS {
        buffer.capsule(&view, p(a), p(b), r(a), r(b), bit(a) | bit(b));
        let calf = p(b).lerp(p(c), 0.32);
        let radius = 0.065 * f.limb_thickness(1.32, true) * scale;
        buffer.capsule(&view, p(b), calf, r(b), radius, bit(b));
        buffer.capsule(&view, calf, p(c), radius, r(c), bit(b) | bit(c));
        let heel = p(c) + (p(c) - p(b)).normalize_or_zero() * (0.031 * scale);
        buffer.capsule(&view, p(c), heel, r(c), 0.046 * scale, bit(c));
        buffer.capsule(&view, heel, p(d), 0.046 * scale, r(d), bit(c) | bit(d));
    }
    extract(&view, &buffer, points, &positions)
}

pub(super) fn observe(f: &Figure, c: Camera) -> Option<Observation> {
    rasterize(f, c, |view, buffer, mut points, positions| {
        for j in Joint::ALL {
            let point = &mut points[j as usize];
            point.visibility = buffer.visibility(
                view.screen(positions[j as usize]),
                f32::from(point.radius) / 16.,
                j,
            );
        }
        let mut rows = Vec::with_capacity(H);
        for (y, mut row) in buffer.bands.into_iter().enumerate() {
            if row.count != 0 {
                row.y = y as u8;
                rows.push(row);
            }
        }
        if rows.is_empty() {
            return None;
        }
        Some(Observation { points, rows })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reference::{Gesture3, Pose};

    #[test]
    fn observation_matches_the_renderer_across_profiles_and_views() {
        for index in 0..super::super::rigs::VARIANTS {
            let mut f = super::super::rigs::build(Pose::Stand, Gesture3::Open, index);
            f.yaw = 13.;
            f.position = vec3(0.4, 0.08, -0.27);
            for yaw in [0., 90., 207.] {
                let c = Camera {
                    focus: f.world(f[Pelvis]),
                    distance: 4.9,
                    roll: 16.,
                    yaw,
                    pitch: -12.,
                    ..Camera::default()
                };
                let obs = observe(&f, c).unwrap();
                for j in Joint::ALL {
                    let [x, y, z] = c.project(f.world(f[j]), W, H).unwrap();
                    let mark = obs.points[j as usize];
                    assert!((x * 65535. / W as f32 - mark.x as f32).abs() <= 1.);
                    assert!((y * 65535. / H as f32 - mark.y as f32).abs() <= 1.);
                    assert!((z * 1000. - mark.depth as f32).abs() < 1.);
                    assert!(mark.radius > 0);
                }
                assert!(obs.rows.len() > 20);
                assert!(obs.rows.windows(2).all(|p| p[0].y < p[1].y));
                for row in &obs.rows {
                    assert!(row.left <= row.right && usize::from(row.right) < W);
                    assert!(row.count > 0 && row.count <= row.right - row.left + 1);
                    assert!(row.near > 0 && row.near <= row.far);
                }
            }
        }
    }

    #[test]
    fn front_surface_owns_visibility_but_back_surface_still_sets_far() {
        let f = Figure::new(Pose::Stand, Gesture3::Relax);
        let view = View::new(&f, Camera::default());
        let mut buffer = Buffer::new(&view);
        let center = [W as f32 * 0.5, H as f32 * 0.5];
        for (depth, j) in [(4., HandL), (2., HandR)] {
            buffer.capsule(
                &view,
                vec3(-0.25, 0., depth),
                vec3(0.25, 0., depth),
                0.1,
                0.1,
                bit(j),
            );
        }
        assert_eq!(buffer.visibility(center, 1.5, HandR), 255);
        assert_eq!(buffer.visibility(center, 1.5, HandL), 0);
        let row = buffer.bands[H / 2];
        assert_eq!(row.count, row.right - row.left + 1);
        assert!(row.near.abs_diff(1900) < 3 && row.far.abs_diff(4100) < 3);
    }

    #[test]
    fn perspective_swaps_near_and_far_shoulders_in_opposite_views() {
        let f = Figure::new(Pose::Stand, Gesture3::Relax);
        for yaw in [90., -90.] {
            let c = Camera {
                yaw,
                pitch: 0.,
                distance: 4.,
                ..Camera::default()
            };
            let obs = observe(&f, c).unwrap();
            let left = obs.points[ShoulderL as usize];
            let right = obs.points[ShoulderR as usize];
            assert_eq!(left.depth < right.depth, yaw > 0.);
        }
        let c = Camera {
            focus: vec3(0., 0., 10.),
            yaw: 180.,
            pitch: 0.,
            ..Camera::default()
        };
        assert!(observe(&f, c).is_none());
    }
}
