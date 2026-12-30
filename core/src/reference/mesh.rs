//! Procedural, rounded cross-sections for each part of the mannequin.
//! Every visible form is geometry in the same world as the shadow pass.
use super::*;
mod cloth;
mod foot;
mod gesture;
mod hand;

mod head;
mod imported;
mod seat;
mod skin;
use Joint::*;
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Default)]
pub(super) struct Vertex {
    pub point: Vec3,
    pub normal: Vec3,
}
impl Vertex {
    pub(super) fn lerp(self, b: Self, t: f32) -> Self {
        Self {
            point: self.point.lerp(b.point, t),
            normal: self.normal.lerp(b.normal, t),
        }
    }
}
pub(super) struct Face {
    pub verts: [Vertex; 3],
    pub color: Rgb,
}
pub(super) const LAMP: Rgb = [255, 242, 191];
const PORCELAIN: Rgb = [211, 213, 215];
const MARK: Rgb = [106, 115, 129];

type Ring = (f32, f32, f32, f32);
struct Sculpt {
    faces: Vec<Face>,
    offset: Vec3,
    orientation: Quat,
    scale: Vec3,
    steps: usize,
    detail: bool,
    fine: bool,
    contact_caps: bool,
    wrist: Vec<Vertex>,
    wrist_roll: f32,
}
impl Sculpt {
    fn new(quality: Quality) -> Self {
        let detail = quality != Quality::Drag;
        Self {
            faces: Vec::new(),
            offset: Vec3::ZERO,
            orientation: Quat::IDENTITY,
            scale: Vec3::ONE,
            steps: if detail { 20 } else { 10 },
            detail,
            fine: quality == Quality::Fine,
            contact_caps: false,
            wrist: Vec::new(),
            wrist_roll: 0.,
        }
    }
    fn vertex(&self, p: Vec3, n: Vec3) -> Vertex {
        Vertex {
            point: self.offset + self.orientation * (self.scale * p),
            normal: self.orientation * (n / self.scale).normalize_or_zero(),
        }
    }
    fn quad(&mut self, v: [Vertex; 4], color: Rgb) {
        let [a, b, c, d] = v;
        self.faces.push(Face {
            verts: [a, b, c],
            color,
        });
        self.faces.push(Face {
            verts: [a, c, d],
            color,
        });
    }
    // Register two rings by shortest total seam length, then zip them
    // monotonically. Different tessellation rates need no extra T-junctions.
    fn join_rims(&mut self, start: &[Vertex], end: &[Vertex]) {
        let (m, n) = (start.len(), end.len());
        let cost = |shift: usize| {
            (0..n)
                .map(|i| {
                    let j = (shift + (i * m + n / 2) / n) % m;
                    start[j].point.distance_squared(end[i].point)
                })
                .sum::<f32>()
        };
        let shift = (0..m).min_by(|&a, &b| cost(a).total_cmp(&cost(b))).unwrap();
        let mut i = 0;
        let mut j = 0;
        while i < m || j < n {
            let a = start[(i + shift) % m];
            let b = end[j % n];
            let verts = if j == n || (i < m && (2 * i + 1) * n <= (2 * j + 1) * m) {
                i += 1;
                [a, start[(i + shift) % m], b]
            } else {
                j += 1;
                [a, end[j % n], b]
            };
            self.faces.push(Face {
                verts,
                color: PORCELAIN,
            });
        }
    }
    fn solid(&mut self, center: Vec3, size: Vec3, color: Rgb) {
        let radii = size * 0.5;
        for (x, y, z) in [
            (Vec3::X, Vec3::Y, Vec3::Z),
            (Vec3::Y, Vec3::Z, Vec3::X),
            (Vec3::Z, Vec3::X, Vec3::Y),
        ] {
            for sign in [-1., 1.] {
                let points = [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)].map(|(a, b)| {
                    self.vertex(center + radii * (z * sign + x * a + y * b), z * sign)
                });
                self.quad(points, color)
            }
        }
    }
    fn frame(a: Vec3, b: Vec3, toward: Vec3) -> (Vec3, Vec3, Vec3) {
        let axis = (b - a).try_normalize().unwrap_or(Vec3::Y);
        let across = axis
            .cross(toward)
            .try_normalize()
            .unwrap_or_else(|| axis.any_orthonormal_vector());
        (across, axis, across.cross(axis))
    }
    fn loft(&mut self, a: Vec3, b: Vec3, toward: Vec3, profile: &[Ring], color: Rgb, sides: usize) {
        let (x, _, z) = Self::frame(a, b, toward);
        let mut last = [Vertex::default(); 32];
        let mut ring = last;
        for (k, &(t, rx, rz, offset)) in profile.iter().enumerate() {
            let base = a.lerp(b, t) + z * offset;
            let (t0, x0, z0, d0) = profile[k.saturating_sub(1)];
            let (t1, x1, z1, d1) = profile[(k + 1).min(profile.len() - 1)];
            for (i, v) in ring[..sides].iter_mut().enumerate() {
                let (s, c) = (TAU * i as f32 / sides as f32).sin_cos();
                let p = base + x * (rx * s) + z * (rz * c);
                let slope =
                    (b - a) * (t1 - t0) + x * ((x1 - x0) * s) + z * ((z1 - z0) * c + d1 - d0);
                let tangent = x * (rx.max(0.0001) * c) - z * (rz.max(0.0001) * s);
                *v = self.vertex(p, tangent.cross(slope));
            }
            if k > 0 {
                for i in 0..sides {
                    let j = (i + 1) % sides;
                    self.quad([last[i], last[j], ring[j], ring[i]], color);
                }
            }
            std::mem::swap(&mut last, &mut ring);
        }
    }
    fn oval(&mut self, p: Vec3, axis: Vec3, front: Vec3, size: Vec3, color: Rgb, sides: usize) {
        let mut rings = [(0., 0., 0., 0.); 17];
        let count = (sides / 2).clamp(4, 16);
        for (j, r) in rings[..=count].iter_mut().enumerate() {
            let (s, c) = (PI * (j as f32 / count as f32 - 0.5)).sin_cos();
            *r = (s, c * size.x, c * size.z, 0.);
        }
        self.loft(p, p + axis * size.y, front, &rings[..=count], color, sides)
    }
    fn rod(&mut self, a: Vec3, b: Vec3, r: f32, c: Rgb) {
        self.loft(
            a,
            b,
            Vec3::Z,
            &[(0., r, r, 0.), (1., r, r, 0.)],
            c,
            if self.detail { 8 } else { 5 },
        )
    }
    fn barrel(&mut self, p: Vec3, r: f32, h: f32, c: Rgb) {
        self.loft(
            p,
            p + Vec3::Y * h,
            Vec3::Z,
            &[
                (0., 0., 0., 0.),
                (0., r, r, 0.),
                (0.016, r, r, 0.),
                (0.984, r, r, 0.),
                (1., r, r, 0.),
                (1., 0., 0., 0.),
            ],
            c,
            self.steps,
        );
    }
    fn mannequin(&mut self, f: &Figure, marks: bool) -> usize {
        self.offset = f.position;
        self.orientation = Quat::from_rotation_y(f.yaw.to_radians());
        self.scale = Vec3::splat(f.scale);
        let axis = f.axes();
        let front = axis * Vec3::Z;
        let up = axis * Vec3::Y;
        let side = axis * Vec3::X;
        let mut rims = self.anatomy(f, marks);
        let trunk_end = self.faces.len();
        self.head(f, marks);
        for (i, &s) in [-1., 1.].iter().enumerate() {
            let [_, _, wrist, palm] = ARMS[i].map(|j| f[j]);
            self.wrist = std::mem::take(&mut rims[2 * i]);
            self.wrist_roll = f.limb_roll[i].to_radians();
            let thumb_axis = match f.gesture {
                Gesture3::Wave if i == 0 => side * -s,
                Gesture3::WaveLeft if i == 1 => side * -s,
                Gesture3::Raise => side * -s,
                Gesture3::Cup | Gesture3::Read | Gesture3::Umbrella => up,
                _ => front,
            };
            let cupped = matches!(f.gesture, Gesture3::Read | Gesture3::Cup)
                || f.gesture == Gesture3::Umbrella && i == 0;
            let inward = match f.gesture {
                Gesture3::Wave if i == 0 => front,
                Gesture3::WaveLeft if i == 1 => front,
                Gesture3::Raise => front,
                _ => side * -s,
            };
            if let Some(toward) = f.peace[i] {
                self.peace_hand(wrist, palm, toward, i == 1);
            } else if f.reach.is_some_and(|g| g.paired || g.left as usize == i)
                || matches!(
                    f.gesture,
                    Gesture3::DrawCut | Gesture3::Strike | Gesture3::Counter
                )
            {
                self.action_hand(f, i);
            } else {
                self.hand(
                    wrist,
                    palm,
                    thumb_axis,
                    inward,
                    cupped,
                    matches!(f.gesture, Gesture3::Raise)
                        || (i == 0 && f.gesture == Gesture3::Wave)
                        || (i == 1 && f.gesture == Gesture3::WaveLeft),
                );
            }
            self.foot(f, i, &rims[2 * i + 1]);
        }
        trunk_end
    }
    fn prop(&mut self, p: &Prop) {
        use PropKind::*;
        self.offset = p.position;
        self.orientation = Quat::from_rotation_y(p.yaw.to_radians())
            * Quat::from_rotation_x(p.pitch.to_radians())
            * Quat::from_rotation_z(p.roll.to_radians());
        self.scale = p.scale;
        let c = p.tint;
        if let Some(asset) = p.asset.as_deref() {
            self.imported(asset, p.kind, c);
            return;
        }
        let steel = [82, 97, 112];
        let dark = [57, 68, 81];
        let silver = [156, 166, 169];
        match p.kind {
            Box => self.solid(vec3(0., 0.3, 0.), Vec3::splat(0.6), c),
            Sphere => self.oval(
                vec3(0., 0.328, 0.),
                Vec3::Y,
                Vec3::Z,
                Vec3::splat(0.328),
                c,
                if self.detail { 32 } else { 16 },
            ),
            Cylinder => self.barrel(Vec3::ZERO, 0.258, 0.723, c),
            Plane => self.solid(vec3(0., -0.012, 0.), vec3(2., 0.024, 2.), c),
            Platform => self.solid(vec3(0., 0.092, 0.), vec3(1.9, 0.184, 1.56), c),
            Wall => self.solid(vec3(0., 1.23, 0.), vec3(2.49, 2.46, 0.09), c),
            Chair | Bench | Table => {
                let chair = p.kind == Chair;
                let table = p.kind == Table;
                let width = if chair {
                    0.493
                } else if table {
                    1.34
                } else {
                    2.28
                };
                let height = if table { 0.752 } else { 0.425 };
                let depth = if table { 0.711 } else { 0.482 };
                let n = if table { 1 } else { 4 };
                for k in 0..n {
                    self.solid(
                        vec3(
                            0.,
                            height - 0.023,
                            (k as f32 + 0.5) * depth / n as f32 - depth * 0.5,
                        ),
                        vec3(width, 0.046, depth / n as f32 - 0.01),
                        c,
                    );
                }
                for s in [-1., 1.] {
                    let x = (width * 0.5 - 0.073 - width * 0.06) * s;
                    self.solid(
                        vec3(x, height - 0.071, 0.),
                        vec3(0.051, 0.054, depth - 0.017),
                        steel,
                    );
                    for d in [-1., 1.] {
                        self.solid(
                            vec3(x, height * 0.5 - 0.044, d * (depth * 0.5 - 0.07)),
                            vec3(0.045, height - 0.087, 0.043),
                            steel,
                        );
                    }
                    if !table {
                        self.solid(
                            vec3(x, height + 0.171, -depth * 0.5 - 0.047),
                            vec3(0.044, 0.541, 0.048),
                            steel,
                        );
                        self.solid(
                            vec3(x, height - 0.061, -depth * 0.5),
                            vec3(0.04, 0.043, 0.094),
                            steel,
                        );
                    }
                }
                if !table {
                    for j in 0..3 {
                        self.solid(
                            vec3(0., height + 0.178 + j as f32 * 0.108, -depth * 0.5),
                            vec3(width, 0.094, 0.041),
                            c,
                        );
                    }
                }
            }

            Shelter => {
                self.solid(vec3(0., 2.242, 0.), vec3(3.34, 0.086, 1.426), c);
                self.solid(vec3(0., 2.187, 0.655), vec3(3.34, 0.069, 0.066), steel);
                self.solid(vec3(0., 2.179, 0.18), vec3(1.258, 0.043, 0.162), dark);
                self.solid(vec3(0., 2.155, 0.18), vec3(1.216, 0.021, 0.132), LAMP);
                for s in [-1., 1.] {
                    let x = s * 1.402;
                    self.solid(vec3(x, 1.1, -0.52), vec3(0.077, 2.202, 0.084), steel);
                    self.solid(vec3(x, 2.142, -0.034), vec3(0.075, 0.115, 1.17), steel);
                    self.solid(vec3(x, 0.051, -0.52), vec3(0.12, 0.102, 0.12), dark);
                    for k in 0..3 {
                        self.solid(
                            vec3(x, 0.36 + k as f32 * 0.073, -0.127),
                            vec3(0.027, 0.035, 0.733),
                            silver,
                        );
                    }
                    self.solid(vec3(x, 0.372, 0.241), vec3(0.034, 0.303, 0.036), steel);
                }
                self.solid(vec3(0., 0.143, -0.52), vec3(2.79, 0.046, 0.039), steel);
                self.solid(vec3(0., 2.041, -0.52), vec3(2.79, 0.058, 0.053), steel);
                for x in [-0.647, 0.647] {
                    self.solid(vec3(x, 1.09, -0.52), vec3(0.028, 1.883, 0.027), steel);
                }
                for y in [0.31, 0.419, 1.186, 1.252] {
                    self.solid(vec3(0., y, -0.5), vec3(2.8, 0.021, 0.012), silver);
                }
                self.barrel(vec3(-1.756, 0., 0.514), 0.026, 1.92, steel);
                self.barrel(vec3(-1.756, 0., 0.514), 0.064, 0.133, dark);
                let stop = vec3(-1.756, 1.897, 0.541);
                self.loft(
                    stop,
                    stop + Vec3::Z * 0.054,
                    Vec3::Y,
                    &[
                        (0., 0., 0., 0.),
                        (0., 0.19, 0.19, 0.),
                        (1., 0.19, 0.19, 0.),
                        (1., 0., 0., 0.),
                    ],
                    [225, 141, 75],
                    self.steps,
                );
                self.solid(stop + Vec3::Z * 0.056, vec3(0.24, 0.056, 0.012), LAMP);
                self.solid(vec3(-1.756, 1.276, 0.568), vec3(0.236, 0.421, 0.04), silver);
                for n in 0..7 {
                    self.solid(
                        vec3(-1.756, 1.416 - n as f32 * 0.046, 0.591),
                        vec3(0.17, 0.008, 0.008),
                        dark,
                    );
                }
            }
            Window => {
                for s in [-1., 1.] {
                    self.solid(vec3(s * 0.79, 1.38, 0.), vec3(0.043, 1.429, 0.104), c);
                    self.solid(vec3(0., 1.38 + s * 0.697, 0.), vec3(1.61, 0.045, 0.104), c);
                }
                self.solid(vec3(0., 1.38, 0.), vec3(0.034, 1.39, 0.061), c);
                self.solid(vec3(0., 1.537, 0.), vec3(1.58, 0.029, 0.061), c);
                self.solid(vec3(0., 0.641, 0.), vec3(1.733, 0.046, 0.241), silver);
            }
            Steps => {
                for j in 0..6 {
                    let h = (j + 1) as f32 * 0.166;
                    self.solid(
                        vec3(0., h * 0.5, -(j as f32 + 0.5) * 0.312),
                        vec3(1.42, h, 0.312),
                        c,
                    );
                }
            }
            Cup => {
                self.loft(
                    Vec3::ZERO,
                    Vec3::Y,
                    Vec3::Z,
                    &[
                        (-0.066, 0., 0., 0.),
                        (-0.066, 0.042, 0.042, 0.),
                        (-0.062, 0.044, 0.044, 0.),
                        (0.054, 0.052, 0.052, 0.),
                        (0.062, 0.053, 0.053, 0.),
                        (0.064, 0.051, 0.051, 0.),
                        (0.064, 0.048, 0.048, 0.),
                        (0.056, 0.047, 0.047, 0.),
                        (0.046, 0.046, 0.046, 0.),
                    ],
                    c,
                    self.steps,
                );
                self.barrel(vec3(0., 0.044, 0.), 0.046, 0.003, [71, 43, 29]);
            }
            Book => {
                self.solid(Vec3::ZERO, vec3(0.232, 0.231, 0.028), [231, 223, 195]);
                for d in [-1., 1.] {
                    self.solid(vec3(0., 0., d * 0.016), vec3(0.238, 0.239, 0.006), c)
                }
                self.solid(vec3(-0.119, 0., 0.), vec3(0.012, 0.241, 0.037), c);
            }
            Umbrella => {
                self.barrel(vec3(0., -0.145, 0.), 0.009, 0.935, steel);
                self.barrel(vec3(0., -0.173, 0.), 0.016, 0.221, dark);
                self.loft(
                    Vec3::ZERO,
                    Vec3::Y,
                    Vec3::Z,
                    &[
                        (0.452, 0.635, 0.635, 0.),
                        (0.582, 0.52, 0.52, 0.),
                        (0.672, 0.354, 0.354, 0.),
                        (0.727, 0.179, 0.179, 0.),
                        (0.746, 0., 0., 0.),
                    ],
                    c,
                    12,
                );
                for j in 0..12 {
                    let (x, z) = (TAU * j as f32 / 12.).sin_cos();
                    self.rod(
                        vec3(x * 0.632, 0.456, z * 0.632),
                        vec3(x * 0.351, 0.668, z * 0.351),
                        0.005,
                        steel,
                    );
                    self.rod(
                        vec3(x * 0.351, 0.668, z * 0.351),
                        vec3(0., 0.711, 0.),
                        0.005,
                        steel,
                    );
                }
            }
        }
    }
}

pub(super) fn head_probe(f: &Figure) -> Vec<Face> {
    let mut s = Sculpt::new(Quality::Drag);
    s.offset = f.position;
    s.orientation = Quat::from_rotation_y(f.yaw.to_radians());
    s.scale = Vec3::splat(f.scale);
    s.head(f, false);
    s.faces
}

#[cfg(test)]
pub(super) fn geometry(scene: &Scene, detail: bool) -> Vec<Face> {
    geometry_at(scene, if detail { Quality::Fine } else { Quality::Drag })
}

pub(super) fn geometry_at(scene: &Scene, quality: Quality) -> Vec<Face> {
    let mut mesh = Sculpt::new(quality);
    mesh.faces.reserve(
        scene.figures.len()
            * match quality {
                Quality::Fine => 66000,
                Quality::Preview => 29000,
                Quality::Drag => 9000,
            }
            + scene.props.len() * 150,
    );
    for f in &scene.figures {
        let start = mesh.faces.len();
        let skin_end = mesh.mannequin(f, scene.construction);
        mesh.garment(f, &scene.props);
        if scene.seat_guides && f.pose == Pose::Sit {
            let visible = if scene.figures_only {
                &[][..]
            } else {
                scene.props.as_slice()
            };
            mesh.seat_guide(f, start..skin_end, visible);
        }
    }
    if !scene.figures_only {
        for p in &scene.props {
            mesh.prop(p)
        }
    }
    mesh.faces
}

impl Figure {
    /// Count actual generated figure triangles, excluding construction lines,
    /// garments, accessories, and zero-area cap triangles.
    pub fn surface_triangles(&self, quality: Quality) -> usize {
        let mut mesh = Sculpt::new(quality);
        mesh.mannequin(self, false);
        mesh.faces
            .iter()
            .filter(|face| {
                let [a, b, c] = face.verts.map(|v| v.point);
                (b - a).cross(c - a).length_squared() > 0.
            })
            .count()
    }
}

/// Indexed local skin for the final contact pass. The first `body_count`
/// triangles form the closed neck-to-wrist and neck-to-ankle surface.
pub(super) fn collision_surface(f: &Figure) -> (Vec<Vec3>, Vec<[usize; 3]>, usize) {
    let mut local = f.clone();
    local.position = Vec3::ZERO;
    local.yaw = 0.;
    local.scale = 1.;
    let mut mesh = Sculpt::new(Quality::Fine);
    mesh.contact_caps = true;
    let trunk_end = mesh.mannequin(&local, false);
    let mut points = Vec::with_capacity(mesh.faces.len() / 2);
    let mut triangles = Vec::with_capacity(mesh.faces.len());
    let mut indices = std::collections::HashMap::with_capacity(mesh.faces.len() / 2);
    let mut body_count = 0;
    for (k, face) in mesh.faces.iter().enumerate() {
        let [a, b, c] = face.verts.map(|v| v.point);
        let normal = (b - a).cross(c - a);
        if normal.length_squared() == 0. {
            continue;
        }
        let mut tri = face.verts.map(|v| {
            let key = v
                .point
                .to_array()
                .map(|x| if x == 0. { 0 } else { x.to_bits() });
            *indices.entry(key).or_insert_with(|| {
                points.push(v.point);
                points.len() - 1
            })
        });
        if k < trunk_end {
            body_count += 1;
        } else if normal.dot(face.verts.iter().map(|v| v.normal).sum::<Vec3>()) < 0. {
            tri.swap(1, 2);
        }
        triangles.push(tri);
    }
    (points, triangles, body_count)
}

#[cfg(test)]
mod density_tests {
    use super::*;
    #[test]
    fn count_generated_triangles_and_verify_closed_contact_skin() {
        let f = Figure::new(Pose::Stand, Gesture3::Relax);
        let counts =
            [Quality::Drag, Quality::Preview, Quality::Fine].map(|q| f.surface_triangles(q));
        let [drag, preview, fine] = counts;
        // Previous fine grid: 2,192 quads subdivided into four, the 64x38
        // head and two 20x6 ears, both hands, two feet and ten toes.
        let old_emitted =
            2192 * 8 + 64 * 38 * 2 + 2 * 20 * 6 * 2 + 2 * 1920 + 2 * 20 * 10 * 2 + 10 * 5 * 10 * 2;
        let mut mesh = Sculpt::new(Quality::Fine);
        mesh.mannequin(&f, false);
        eprintln!(
            "Emitted fine triangles {old_emitted} -> {}, nonzero drag / preview / fine {counts:?}",
            mesh.faces.len()
        );
        assert!(drag < preview && preview < 30_000 && fine > 2 * old_emitted);
        let (positions, triangles, n) = collision_surface(&f);
        // Only the collision proxy closes the two wrist and ankle rings.
        assert_eq!(triangles.len(), fine + 4 * 24 * 3);
        assert!(positions.iter().all(|p| p.is_finite()));
        let mut edges = std::collections::HashSet::new();
        for tri in &triangles[..n] {
            for i in 0..3 {
                assert!(edges.insert((tri[i], tri[(i + 1) % 3])));
            }
        }
        assert!(n > 35_000 && edges.iter().all(|&(a, b)| edges.contains(&(b, a))));
    }
}
