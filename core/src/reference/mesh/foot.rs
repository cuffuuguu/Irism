//! The heel, instep and sole form one sweep with an opening at the ankle.
//! At the forefoot the curved distal rim divides into five shared toe webs.
use super::*;

const MM: f32 = 0.001;

// Longitudinal station in millimetres, half breadth, lateral displacement,
// height of the central sole and dorsum above the supporting plane.
const PROFILE: &[[f32; 5]] = &[
    [-61., 11., -1., 17., 48.],
    [-55., 23., -1., 6., 61.],
    [-44., 30., -1., 1., 66.],
    [-31., 33., -1., 0., 68.],
    [-13., 35., -1., 0., 70.],
    [6., 36., -2., 0., 70.],
    [23., 36., -4., 2., 69.],
    [41., 36., -6., 6., 65.],
    [57., 37., -7., 8., 61.],
    [74., 39., -6., 6., 53.],
    [91., 43., -4., 3., 46.],
    [106., 48., -2., 0., 40.],
    [119., 51., 0., 0., 36.],
    [130., 52., 1., 0., 32.],
    [140., 51., 1., 1., 30.],
];
// Web landmarks from little toe to hallux. The toe pads step backwards
// towards the lateral border rather than forming a row of equal cylinders.
const X: [f32; 6] = [-51., -35., -18., 1., 22., 50.];
const Z: [f32; 6] = [125., 130., 140., 149., 157., 153.];
const TIPS: [f32; 5] = [148., 162., 177., 190., 196.];

fn swell(v: f32, centre: f32, half: f32) -> f32 {
    (1. - ((v - centre) / half).powi(2)).max(0.).powi(2)
}

// The extensor tendons fan out from a narrow group under the ankle
// retinaculum. Their crests terminate at the individual knuckle rows.
fn dorsum(x: f32, z: f32) -> f32 {
    let t = ((z - 36.) / 100.).clamp(0., 1.);
    let mut lift = 0.;
    for j in 0..5 {
        let target = (X[j] + X[j + 1]) * 0.5;
        let ray = target * (0.27 + 0.73 * t);
        let width = if j == 4 { 9.5 } else { 6.8 };
        let joint = 0.5 * (Z[j] + Z[j + 1]) - 19.;
        lift += 1.55 * swell(x, ray, width) * swell(z, 87., 52.)
            + 2.55 * swell(x, target, 0.75 * (X[j + 1] - X[j])) * swell(z, joint, 24.);
    }
    lift
}

struct Axes {
    ankle: Vec3,
    right: Vec3,
    up: Vec3,
    forward: Vec3,
    floor: f32,
    planted: bool,
    width: f32,
    medial: f32,
}
impl Axes {
    fn new(f: &Figure, i: usize) -> Self {
        let [_, knee, ankle, toe] = LEGS[i].map(|j| f[j]);
        let bone = (toe - ankle).try_normalize().unwrap_or(Vec3::Z);
        let roll = Quat::from_axis_angle(bone, f.limb_roll[2 + i].to_radians());
        let floor = -f.position.y / f.scale;
        let h = ankle.y - floor;
        let contact = matches!(
            f.pose,
            Pose::Stand
                | Pose::Sit
                | Pose::Walk
                | Pose::Balance
                | Pose::Stretch
                | Pose::Lean
                | Pose::Squat
                | Pose::Lunge
                | Pose::DrawCut
        ) || f.pose == Pose::Kneel && i == 0;
        let planted =
            contact && (0.05..0.149).contains(&h) && (toe.y - floor - 0.034).abs() < 0.038;
        // Toe handles lie at the knuckle, about 46 mm below the ankle.
        // Remove that neutral pitch. A trailing support can lift its heel
        // while the metatarsal pads and tips still meet the floor.
        let level = bone.with_y(0.).try_normalize().unwrap_or(Vec3::Z);
        let (forward, up) = if planted {
            let pitch = ((h / 0.146_f32.hypot(0.078)).asin() - 0.078_f32.atan2(0.146)).max(0.);
            let (s, c) = pitch.sin_cos();
            (level * c - Vec3::Y * s, Vec3::Y * c + level * s)
        } else if matches!(f.pose, Pose::Run | Pose::Leap) && h > 0.08 {
            // Leave clearance under the distal pads of a pointed trailing
            // foot. Rotate about the ankle; never pull a raised leg down.
            let pitch = (bone.y.clamp(-1., 1.).asin() + 0.27)
                .max(0.37 - ((h - 0.004) / 0.213).min(1.).asin());
            let (s, c) = pitch.sin_cos();
            (level * c + Vec3::Y * s, Vec3::Y * c - level * s)
        } else {
            let shin = (knee - ankle).normalize_or_zero();
            let reference = if matches!(f.pose, Pose::Recline | Pose::Kneel) {
                shin
            } else {
                Vec3::Y
            };
            let normal = reference
                .reject_from_normalized(bone)
                .try_normalize()
                .unwrap_or_else(|| bone.any_orthonormal_vector());
            let (s, c) = 0.27_f32.sin_cos();
            (bone * c + normal * s, normal * c - bone * s)
        };
        let up = roll * up;
        let forward = roll * forward;
        let right = up.cross(forward).normalize_or_zero();
        Self {
            ankle,
            right,
            up,
            forward,
            floor,
            planted,
            width: f.limb_thickness(1.94, true).clamp(0.82, 1.19),
            medial: if i == 0 { 1. } else { -1. },
        }
    }
    fn point(&self, x: f32, y: f32, z: f32) -> Vec3 {
        let mut p = self.ankle
            + (self.right * (x * self.width) + self.up * (y - 78.) + self.forward * z) * MM;
        if self.planted {
            // Load the plantar pads without flattening the arch or moving
            // the ankle joint. This correction vanishes at the collar.
            let load = (1. - (y / 64.).clamp(0., 1.)).powi(2);
            p.y -= load * (self.ankle.y - self.floor - 0.078).min(0.003);
            // A raised heel bends at the metatarsophalangeal joints.
            // Unroll the distal pads instead of burying them in the floor.
            p.y += (z - 146.).max(0.) * (-self.forward.y).max(0.) * MM;
            p.y = p.y.max(self.floor);
        }
        p
    }
}

#[derive(Default)]
struct Foot {
    points: Vec<Vec3>,
    triangles: Vec<[usize; 3]>,
}
impl Foot {
    fn vertex(&mut self, p: Vec3) -> usize {
        self.points.push(p);
        self.points.len() - 1
    }
    fn strip(&mut self, from: &[usize], to: &[usize], skip: std::ops::Range<usize>) {
        for i in 0..from.len() {
            if skip.contains(&i) {
                continue;
            }
            let j = (i + 1) % from.len();
            let (a, b, c, d) = (from[i], to[i], to[j], from[j]);
            if b != c {
                self.triangles.push([a, b, c]);
            }
            if a != d {
                self.triangles.push([a, c, d]);
            }
        }
    }
    fn build(f: &Figure, i: usize, n: usize, fine: bool) -> (Self, Vec<usize>) {
        let axes = Axes::new(f, i);
        let mut mesh = Self::default();
        let count = n * 5;
        let half = count / 2;
        let left = (half + 2) / 6;
        let right = half - left;
        let mut last = vec![mesh.vertex(axes.point(0., 33., -63.)); count];
        let mut openings = Vec::new();
        let steps = if fine { 2 } else { 1 };
        for k in 0..=(PROFILE.len() - 1) * steps {
            let idx = k / steps;
            let next = (idx + 1).min(PROFILE.len() - 1);
            let mut station = PROFILE[idx];
            if k % steps != 0 {
                for (j, x) in station.iter_mut().enumerate() {
                    *x = ((PROFILE[idx][j] + PROFILE[next][j]) * 9.
                        - PROFILE[idx.saturating_sub(1)][j]
                        - PROFILE[(next + 1).min(PROFILE.len() - 1)][j])
                        / 16.;
                }
            }
            let [z, rx, centre, base, height] = station;
            let mut row = Vec::with_capacity(count);
            for j in 0..count {
                if k > 2 * steps && k < 7 * steps && j > left && j < right {
                    // Interior of the ankle aperture has no skin samples.
                    row.push(0);
                    continue;
                }
                let index = j.min(count - j);
                let u = -(PI * index as f32 / half as f32).cos();
                let medial = u * axes.medial;
                let arch = (1. - ((z - 57.) / 63.).powi(2)).max(0.).powi(2);
                let round = (1. - u * u).max(0.).sqrt();
                let x = rx * u + centre * axes.medial;
                let middle = base + (height - base) * 0.42;
                // The inner arch rises towards the navicular. The lateral
                // border remains close to the ground and carries weight.
                let top = middle + (height - middle) * round + round * medial * arch * 8.;
                let bottom = base.max(0.)
                    + (middle - base) * (1. - (1. - u.powi(4)).max(0.).sqrt())
                    + arch * (1. - u * u) * (medial * 11. + medial.max(0.) * 10.);
                let y = if j <= half { top } else { bottom.max(0.) };
                let mut p = axes.point(x, y, z);
                let blend = ((z - 87.) / 53.).clamp(0., 1.);
                if blend > 0. {
                    let (a, b, c) = forefoot(&axes, n, index, j <= half);
                    // Redistribute transverse distances before the webs
                    // divide. Only the last few millimetres scallop.
                    let t = ((z - 71.) / 69.).clamp(0., 1.);
                    let width = t * t * (3. - 2. * t);
                    p = axes.point(
                        x + (a - x) * width,
                        y + (b - y) * blend.powi(5),
                        z + (c - 140.) * blend,
                    );
                }
                if fine && j <= half {
                    let dx = (p - axes.ankle).dot(axes.right) * axes.medial / (axes.width * MM);
                    let dz = (p - axes.ankle).dot(axes.forward) / MM;
                    p += axes.up * MM * round * dorsum(dx, dz);
                }
                // The upper and lower web edges share a single vertex.
                if idx == PROFILE.len() - 1 && j > half && index % (n / 2) == 0 {
                    row.push(row[index]);
                } else {
                    row.push(mesh.vertex(p));
                }
            }
            let hole = (2 * steps..=7 * steps).contains(&k);
            let skip = if hole && k != 2 * steps {
                left..right
            } else {
                0..0
            };
            mesh.strip(&last, &row, skip);
            if hole {
                openings.push(row[left..=right].to_vec());
            }
            last = row;
        }
        let mut rim = openings[0].clone();
        for row in &openings[1..] {
            rim.push(*row.last().unwrap());
        }
        rim.extend(
            openings.last().unwrap()[..right - left]
                .iter()
                .rev()
                .copied(),
        );
        for row in openings[1..openings.len() - 1].iter().rev() {
            rim.push(row[0]);
        }
        // The malleoli sit at different heights on either side. Transport
        // this contour halfway from the sole to the shin in dorsiflexion.
        let knee = f[LEGS[i][1]];
        let shin = (knee - axes.ankle).normalize_or_zero();
        let axis = (shin + axes.up).try_normalize().unwrap_or(axes.up);
        let tilt = Quat::from_rotation_arc(axes.up, axis);
        let mut collar = Vec::new();
        for &id in &rim {
            let v = mesh.points[id] - axes.ankle;
            let q = vec3(v.dot(axes.right) / 0.026, 0., v.dot(axes.forward) / 0.043)
                .normalize_or_zero();
            let outside = -axes.medial * q.x;
            let knob = outside.abs().powi(5);
            let x = q.x * (30. + 6. * knob) * axes.width;
            let y = 1. - outside * 4.5;
            let achilles = if q.z < 0. {
                3.4 * swell(q.x, 0., 0.49)
            } else {
                0.
            };
            let z = q.z * (if q.z > 0. { 40. } else { 41. }) - 2. - outside * 3. - achilles;
            let p = axes.ankle + tilt * (axes.right * x + axes.forward * z) * MM + axis * (y * MM);
            collar.push(mesh.vertex(p));
        }
        mesh.strip(&rim, &collar, 0..0);
        // Remove the square corners of the ankle aperture. The fixed collar
        // and loaded pads retain the two malleoli and both points of support.
        let mut acc = vec![(Vec3::ZERO, 0_f32); mesh.points.len()];
        for _ in 0..3 {
            acc.fill((Vec3::ZERO, 0.));
            for &[a, b, c] in &mesh.triangles {
                for (i, j, k) in [(a, b, c), (b, c, a), (c, a, b)] {
                    acc[i].0 += mesh.points[j] + mesh.points[k];
                    acc[i].1 += 2.;
                }
            }
            for (p, (sum, count)) in mesh.points[..collar[0]].iter_mut().zip(&acc) {
                let v = *p - axes.ankle;
                if v.dot(axes.forward) < 0.078 && v.dot(axes.up) > -0.060 && *count > 0. {
                    *p = p.lerp(*sum / *count, 0.31);
                }
            }
        }
        for digit in 0..5 {
            let start = digit * n / 2;
            let root: Vec<_> = (0..n)
                .map(|k| {
                    last[if k <= n / 2 {
                        start + k
                    } else {
                        (count - start - n + k) % count
                    }]
                })
                .collect();
            mesh.toe(&axes, n, digit, root);
        }
        (mesh, collar)
    }

    fn toe(&mut self, axes: &Axes, n: usize, index: usize, mut last: Vec<usize>) {
        let j = if axes.medial > 0. { index } else { 4 - index };
        let width = X[j + 1] - X[j];
        let centre = (X[j] + X[j + 1]) * 0.5;
        let base = Z[j].max(Z[j + 1]) + 1.;
        let length = TIPS[j] - base;
        let steps = match n {
            4 => 4,
            6 => 6,
            _ => 13,
        };
        let lift = [1.9, 1.2, 0.6, 0.3, 0.][j];
        let amplitude = [17.5, 19., 21., 22., 27.][j];
        for k in 1..=steps {
            let t = if n == 12 {
                [
                    0.11, 0.22, 0.32, 0.428, 0.49, 0.54, 0.61, 0.722, 0.81, 0.861, 0.93, 0.985, 1.,
                ][k - 1]
            } else {
                k as f32 / steps as f32
            };
            let knuckle = (1. - ((t - 0.3) / 0.26).powi(2)).max(0.).powi(2);
            let pad = (1. - ((t - 0.73) / 0.30).powi(2)).max(0.);
            let round = (1. - ((t - 0.69).max(0.) / 0.31).powi(2)).max(0.).sqrt();
            let radius = 0.5 * width * round * (0.91 + 0.042 * knuckle + 0.078 * pad - 0.047 * t);
            let z = base + t * length;
            let x = axes.medial * (centre + t * [-0.3, -0.6, -0.75, -1., -1.65][j]);
            let mid = amplitude * (0.56 - 0.19 * t + 0.055 * knuckle) + lift;
            let ring = if k == steps {
                vec![self.vertex(axes.point(x, mid, z)); n]
            } else {
                (0..n)
                    .map(|v| {
                        let (s, c) = (TAU * v as f32 / n as f32).sin_cos();
                        let level = if s > 0. {
                            let dorsal = amplitude * (0.435 + 0.025 * knuckle - 0.056 * t);
                            let mut top = mid + round * dorsal * s * (1. + 0.35 * c * c);
                            // Flatten the nail bed into the toe surface.
                            // A shallow cuticle and a broad distal plane
                            // keep the toe cap distinct without a decal.
                            if n == 12 && c.abs() < 0.64 {
                                let bed = ((t - 0.49) / 0.05).clamp(0., 1.)
                                    * ((0.93 - t) / 0.069).clamp(0., 1.);
                                let plane =
                                    amplitude * (0.934 - 0.22 * (t - 0.54) - 0.055 * c * c) + lift;
                                top += bed * (plane - top) - 0.58 * swell(t, 0.485, 0.055);
                            }
                            top
                        } else {
                            let bottom = (1.6 + lift - 2.3 * pad).max(0.);
                            mid + (bottom - mid) * round * (-s) * (1. + 0.41 * c * c)
                        };
                        self.vertex(axes.point(x - c * radius, level, z))
                    })
                    .collect()
            };
            self.strip(&last, &ring, 0..0);
            last = ring;
        }
    }
}

fn forefoot(axes: &Axes, n: usize, index: usize, top: bool) -> (f32, f32, f32) {
    let half = n / 2;
    let u = if axes.medial > 0. {
        index
    } else {
        5 * half - index
    };
    let j = (u / half).min(4);
    let t = (u - j * half) as f32 / half as f32;
    let arc = (PI * t).sin().max(0.);
    let x = X[j] + (X[j + 1] - X[j]) * t;
    let z = Z[j] + (Z[j + 1] - Z[j]) * t;
    let base = 13. + 2.5 * (x / 50.).powi(2);
    let y = if top {
        base + arc * [7., 9., 10., 11., 13.5][j]
    } else {
        base - arc * (base - 1.)
    };
    (x * axes.medial, y, z + arc * 1.8)
}

impl Sculpt {
    pub(super) fn foot(&mut self, f: &Figure, i: usize, ankle: &[Vertex]) {
        let sides = if self.fine {
            12
        } else if self.detail {
            6
        } else {
            4
        };
        let (mesh, collar) = Foot::build(f, i, sides, self.fine);
        let mut normals = vec![Vec3::ZERO; mesh.points.len()];
        for &[a, b, c] in &mesh.triangles {
            let n = (mesh.points[b] - mesh.points[a]).cross(mesh.points[c] - mesh.points[a]);
            for j in [a, b, c] {
                normals[j] += n;
            }
        }
        let mut verts: Vec<_> = mesh
            .points
            .iter()
            .zip(normals)
            .map(|(&p, n)| self.vertex(p, n))
            .collect();
        let middle = collar.iter().map(|&j| verts[j].point).sum::<Vec3>() / collar.len() as f32;
        for &j in &collar {
            let outward = (verts[j].point - middle).normalize_or_zero();
            verts[j].normal = verts[j].normal.lerp(outward, 0.56).normalize_or_zero();
        }
        let rim: Vec<_> = collar.into_iter().map(|j| verts[j]).collect();
        self.join_rims(ankle, &rim);
        self.faces.extend(mesh.triangles.iter().map(|t| Face {
            verts: t.map(|j| verts[j]),
            color: PORCELAIN,
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn both_feet_are_connected_disks_with_only_the_shin_ring_open() {
        for pose in [Pose::Stand, Pose::Sit, Pose::Run, Pose::Leap, Pose::Kneel] {
            for i in 0..2 {
                let f = Figure::new(pose, Gesture3::Relax);
                for n in [4, 6, 12] {
                    let (mesh, collar) = Foot::build(&f, i, n, n == 12);
                    let mut edges = HashSet::new();
                    for tri in &mesh.triangles {
                        for k in 0..3 {
                            let a = tri[k];
                            let b = tri[(k + 1) % 3];
                            assert_ne!(a, b);
                            assert!(edges.insert((a, b)), "reversed or duplicated face");
                        }
                    }
                    let boundary = edges
                        .iter()
                        .filter(|&&(a, b)| !edges.contains(&(b, a)))
                        .count();
                    assert_eq!(boundary, collar.len());
                    assert_eq!(
                        mesh.points.len() + mesh.triangles.len(),
                        1 + (edges.len() + boundary) / 2
                    );
                    for k in 0..collar.len() {
                        assert!(edges.contains(&(collar[k], collar[(k + 1) % collar.len()])));
                    }
                }
            }
        }
    }

    #[test]
    fn loaded_feet_contact_both_pads_and_keep_a_medial_arch() {
        for pose in [Pose::Stand, Pose::Sit, Pose::Walk] {
            let f = Figure::new(pose, Gesture3::Relax);
            for i in 0..2 {
                let a = Axes::new(&f, i);
                let (mesh, _) = Foot::build(&f, i, 12, true);
                assert!(mesh.points.iter().all(|v| v.is_finite() && v.y >= -1e-5));
                let mut heel = f32::INFINITY;
                let mut ball = heel;
                let mut inside = heel;
                let mut outer = heel;
                for &p in &mesh.points {
                    let v = p - a.ankle;
                    let z = v.dot(a.forward);
                    let x = v.dot(a.right) * a.medial;
                    if z < -0.01 {
                        heel = heel.min(p.y);
                    }
                    if (0.09..0.20).contains(&z) {
                        ball = ball.min(p.y);
                    }
                    if (0.045..0.070).contains(&z) {
                        if x > 0.006 {
                            inside = inside.min(p.y);
                        }
                        if x < -0.006 {
                            outer = outer.min(p.y);
                        }
                    }
                }
                assert!(ball < 0.002, "{pose:?} side {i}: ball {ball}");
                if pose == Pose::Walk && i == 1 {
                    assert!(heel > 0.02);
                } else {
                    assert!(heel < 0.002, "{pose:?} side {i}: heel {heel}");
                    assert!(inside.is_finite() && inside > outer + 0.007);
                }
            }
        }
    }

    #[test]
    fn air_poses_retain_clearance_and_roll_does_not_move_the_hinge() {
        for pose in [Pose::Run, Pose::Leap] {
            let mut f = Figure::new(pose, Gesture3::Relax);
            for i in 0..2 {
                let (mesh, _) = Foot::build(&f, i, 12, true);
                assert!(mesh.points.iter().all(|p| p.y > 0.), "{pose:?} side {i}");
                let a = Axes::new(&f, i);
                f.limb_roll[i + 2] = 35.;
                let b = Axes::new(&f, i);
                assert_eq!(a.ankle, b.ankle);
                assert!(a.right.dot(b.right) < 0.9);
            }
        }
    }
}
