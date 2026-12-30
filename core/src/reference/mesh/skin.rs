//! One indexed skin from the neck to the wrists and ankles. Each arm grows
//! out of a hole in the rib cage. The thighs share a saddle across the pelvis.
//! All adjoining patches share positions, smoothing and normals at the join.
use super::*;

// Cubic midpoint with tangent directions projected onto the two tangent
// planes. It is symmetric in the endpoints, so adjacent patches agree.
fn curved_midpoint(a: Vertex, b: Vertex) -> Vertex {
    let d = b.point - a.point;
    let correction = b.normal * d.dot(b.normal) - a.normal * d.dot(a.normal);
    Vertex {
        point: (a.point + b.point) * 0.5 + correction * 0.125,
        normal: (a.normal + b.normal).normalize_or_zero(),
    }
}

// Symmetric integer weights keep opposing edges bit-identical. The two
// projections are the Hermite tangents at each end, limited near a crease.
fn sample(a: Vertex, b: Vertex, i: usize, n: usize) -> Vertex {
    if i == 0 {
        return a;
    }
    if i == n {
        return b;
    }
    if n == 2 {
        return curved_midpoint(a, b);
    }
    let u = i as f32 / n as f32;
    let v = (n - i) as f32 / n as f32;
    let d = b.point - a.point;
    let turn = a.normal.dot(b.normal).clamp(0., 1.);
    let correction = b.normal * (u * d.dot(b.normal)) - a.normal * (v * d.dot(a.normal));
    Vertex {
        point: (a.point * v + b.point * u) + correction * (u * v * turn),
        normal: (a.normal * v + b.normal * u).normalize_or_zero(),
    }
}

#[derive(Default)]
struct Surface {
    points: Vec<Vec3>,
    weights: Vec<f32>,
    faces: Vec<[usize; 4]>,
    guides: Vec<[usize; 2]>,
    ends: Vec<Vec<usize>>,
}
impl Surface {
    fn add(&mut self, p: Vec3, weight: f32) -> usize {
        self.points.push(p);
        self.weights.push(weight);
        self.points.len() - 1
    }
    fn strip(&mut self, a: &[usize], b: &[usize], hole: impl Fn(usize) -> bool, mark: bool) {
        let n = a.len();
        debug_assert_eq!(n, b.len());
        for i in 0..n {
            if hole(i) {
                continue;
            }
            let j = (i + 1) % n;
            self.faces.push([a[i], a[j], b[j], b[i]]);
            if mark {
                self.guides.push([b[i], b[j]])
            }
            if i == 0 || i == n / 2 {
                self.guides.push([a[i], b[i]])
            }
        }
    }

    fn render(mut self, sculpt: &mut Sculpt, marks: bool) -> [Vec<Vertex>; 4] {
        // Relax only the transition loops and the nearby tissue. Wrist and
        // ankle anchors must keep their exact positions under IK changes.
        let mut sum = vec![Vec3::ZERO; self.points.len()];
        let mut count = vec![0.; sum.len()];
        for pass in 0..4 {
            sum.fill(Vec3::ZERO);
            for face in &self.faces {
                for j in 0..4 {
                    let k = face[j];
                    if self.weights[k] > 0. {
                        sum[k] += self.points[face[(j + 1) % 4]] + self.points[face[(j + 3) % 4]];
                        if pass == 0 {
                            count[k] += 2.;
                        }
                    }
                }
            }
            for (i, p) in self.points.iter_mut().enumerate() {
                if count[i] > 0. {
                    *p = p.lerp(sum[i] / count[i], self.weights[i]);
                }
            }
        }
        sum.fill(Vec3::ZERO);
        for face in &self.faces {
            let [a, b, c, d] = face.map(|i| self.points[i]);
            let n = (c - a).cross(d - b).normalize_or_zero();
            for &i in face {
                sum[i] += n;
            }
        }
        let verts: Vec<_> = self
            .points
            .iter()
            .zip(sum)
            .map(|(&p, n)| sculpt.vertex(p, n))
            .collect();
        let n = if sculpt.fine {
            3
        } else if sculpt.detail {
            2
        } else {
            1
        };
        for face in self.faces {
            let corners = face.map(|i| verts[i]);
            if !sculpt.detail {
                sculpt.quad(corners, PORCELAIN);
                continue;
            }
            let [a, b, c, d] = corners;
            let mut previous = [Vertex::default(); 4];
            for v in 0..=n {
                let left = sample(a, d, v, n);
                let right = sample(b, c, v, n);
                let mut row = [Vertex::default(); 4];
                for u in 0..=n {
                    let p = sample(left, right, u, n);
                    row[u] = if u == 0 || v == 0 || u == n || v == n {
                        p
                    } else {
                        let q = sample(sample(a, b, u, n), sample(d, c, u, n), v, n);
                        p.lerp(q, 0.5)
                    };
                    if u > 0 && v > 0 {
                        sculpt.quad(
                            [previous[u - 1], previous[u], row[u], row[u - 1]],
                            PORCELAIN,
                        );
                    }
                }
                previous = row;
            }
        }
        // Forward the exact subdivided boundaries to their distal meshes.
        // Only the separate garment-contact proxy needs four internal caps.
        let mut rims: [Vec<Vertex>; 4] = Default::default();
        for (id, end) in self.ends.into_iter().enumerate() {
            let center = end.iter().map(|&i| verts[i].point).sum::<Vec3>() / end.len() as f32;
            for i in 0..end.len() {
                let a = verts[end[i]];
                let b = verts[end[(i + 1) % end.len()]];
                for k in 0..n {
                    let l = sample(a, b, k, n);
                    if id != 0 {
                        rims[id - 1].push(l);
                        if !sculpt.contact_caps {
                            continue;
                        }
                    }
                    let r = sample(a, b, k + 1, n);
                    let normal = (l.point - center)
                        .cross(r.point - center)
                        .normalize_or_zero();
                    sculpt.faces.push(Face {
                        verts: [
                            l,
                            r,
                            Vertex {
                                point: center,
                                normal,
                            },
                        ],
                        color: PORCELAIN,
                    });
                }
            }
        }
        if marks {
            let scale = sculpt.scale.x;
            for [i, j] in self.guides {
                let [a, b] = [verts[i], verts[j]];
                let side = (b.point - a.point)
                    .cross(a.normal + b.normal)
                    .normalize_or_zero()
                    * 0.00265
                    * scale;
                let lift = |v: Vertex, s: f32| Vertex {
                    point: v.point + v.normal * (0.00170 * scale) + side * s,
                    ..v
                };
                for k in 0..n {
                    let l = sample(a, b, k, n);
                    let r = sample(a, b, k + 1, n);
                    sculpt.quad([lift(l, 1.), lift(r, 1.), lift(r, -1.), lift(l, -1.)], MARK);
                }
            }
        }
        rims
    }
}

fn bump(t: f32, center: f32, width: f32) -> f32 {
    let x = (t - center) / width;
    (1. - x * x).max(0.).powi(2)
}

impl Sculpt {
    pub(super) fn anatomy(&mut self, f: &Figure, marks: bool) -> [Vec<Vertex>; 4] {
        Surface::build(f, self.detail).render(self, marks)
    }
}

impl Surface {
    fn build(f: &Figure, detail: bool) -> Self {
        let axis = f.axes();
        let (x, up, z) = (axis * Vec3::X, axis * Vec3::Y, axis * Vec3::Z);
        let hips = (f[HipL] - f[HipR]).try_normalize().unwrap_or(x);
        let form = f.shape().taper();
        let stylized = f.style == ModelStyle::Anime;
        let mut surface = Surface::default();
        let n = if detail { 32 } else { 16 };
        let span = n / 8;
        let mut trunk: Vec<Vec<usize>> = Vec::new();
        let profile = f.torso_profile();
        for (k, &(t, rx, rz, d, guide)) in profile.iter().enumerate().skip(4) {
            let origin = if t < 0.343 {
                f[Pelvis].lerp(f[Chest], t / 0.343)
            } else {
                f[Chest].lerp(f[Neck], (t - 0.343) / 0.221)
            };
            let side = hips
                .lerp(x, (t / 0.206).clamp(0., 1.))
                .try_normalize()
                .unwrap_or(x);
            let row: Vec<_> = (0..n)
                .map(|j| {
                    let (s, c) = (TAU * j as f32 / n as f32).sin_cos();
                    // Taper into the sternum and the groove along the spine.
                    // Move the high points of the shoulder blades off centre.
                    let chest = bump(t, 0.39 + 0.016 * form, 0.084) * bump(s.abs(), 0.48, 0.59);
                    let clavicle =
                        bump(t, 0.478 + 0.022 * s.abs(), 0.032) * bump(s.abs(), 0.49, 0.55);
                    let back = bump(t, 0.408, 0.145) * bump(s.abs(), 0.54, 0.49);
                    let belly = bump(t, 0.122, 0.115) * bump(s, 0., 0.7);
                    let abdomen = bump(t, 0.236, 0.167) * bump(s.abs(), 0.25, 0.305);
                    let oblique = bump(t, 0.198, 0.108) * bump(s.abs(), 0.76, 0.26);
                    let hollow = bump(t, 0.17, 0.044) * bump(s, 0., 0.11);
                    let relief = if stylized {
                        // Sweep a single long arc over each side of the rib
                        // cage. Shoulder and hip landmarks stay in place.
                        if c > 0. {
                            (0.012 - 0.006 * form)
                                * f.pectoral_weight()
                                * bump(t, 0.382 + 0.022 * form, 0.115)
                                * bump(s.abs(), 0.43, 0.67)
                                + 0.003 * clavicle
                                + 0.003 * belly
                        } else {
                            0.005 * back - 0.003 * bump(s, 0., 0.34)
                        }
                    } else if c > 0. {
                        chest * (0.021 - 0.005 * form)
                            + clavicle * (0.009 + 0.002 * form)
                            + belly * 0.006
                            + abdomen * (0.006 + 0.003 * form)
                            + oblique * (0.006 + 0.002 * form)
                            - hollow * 0.003
                    } else {
                        0.014 * back - 0.009 * bump(s, 0., 0.29)
                            + 0.006 * bump(s.abs(), 0.25, 0.24) * bump(t, 0.23, 0.175)
                    };
                    let height =
                        (if stylized { 0.002 } else { 0.005 }) * bump(t, 0.525, 0.035) * s.abs();
                    let chest_offset = if c > 0. { f.bust_relief(t, s) } else { 0. };
                    let p = origin
                        + side * (rx * s)
                        + z * (d + c * (rz + relief) + chest_offset)
                        + up * height;
                    let smooth = if k <= 5 || ((11..=17).contains(&k) && s.abs() > 0.65) {
                        0.27
                    } else {
                        0.045
                    };
                    surface.add(p, if stylized { smooth + 0.065 } else { smooth })
                })
                .collect();
            if let Some(last) = trunk.last() {
                // Extra local stations capture the lower return and the
                // change of slope towards the clavicle. Keep the armholes
                // and all non-stylised topology unchanged.
                let mut previous = last;
                let intermediate: Vec<usize>;
                if detail && stylized && f.base == BodyBase::Female && (10..=12).contains(&k) {
                    let t0 = profile[k - 1].0;
                    intermediate = (0..n)
                        .map(|j| {
                            let (s, c) = (TAU * j as f32 / n as f32).sin_cos();
                            let p = surface.points[last[j]].lerp(surface.points[row[j]], 0.5);
                            let corr = if c > 0. {
                                f.bust_relief((t0 + t) * 0.5, s)
                                    - 0.5 * (f.bust_relief(t0, s) + f.bust_relief(t, s))
                            } else {
                                0.
                            };
                            surface.add(p + z * corr, 0.09)
                        })
                        .collect();
                    surface.strip(last, &intermediate, |_| false, false);
                    previous = &intermediate;
                }
                surface.strip(
                    previous,
                    &row,
                    |j| (13..=16).contains(&k) && (span..3 * span).contains(&(j % (n / 2))),
                    guide,
                );
            }
            trunk.push(row);
        }
        let neck = f[Neck];
        let neck_up = (f[Head] - neck).try_normalize().unwrap_or(up);
        let flex = Quat::from_rotation_arc(up, neck_up);
        let mut last = trunk.last().unwrap().clone();
        for (t, rx, rz) in [
            (0.11, 0.051, 0.052),
            (0.31, 0.045, 0.049),
            (0.56, 0.045, 0.05),
            (0.78, 0.031, 0.035),
        ] {
            let q = Quat::IDENTITY.slerp(flex, (t * 2.0f32).min(1.));
            let row: Vec<_> = (0..n)
                .map(|j| {
                    let (s, c) = (TAU * j as f32 / n as f32).sin_cos();
                    let thickness = f.build.sqrt() * if stylized { 0.83 } else { 1. };
                    let p = neck.lerp(f[Head], t)
                        + q * (x * ((rx + 0.008 * form) * s) + z * ((rz + 0.006 * form) * c))
                            * thickness;
                    surface.add(p, 0.06)
                })
                .collect();
            surface.strip(&last, &row, |_| false, false);
            last = row;
        }
        surface.ends.push(last);
        let saddle: Vec<_> = (1..8)
            .map(|j| {
                let angle = std::f32::consts::PI * j as f32 / 8.;
                let (s, c) = angle.sin_cos();
                surface.add(
                    f[Pelvis] + up * (0.018 - 0.123 * s) + z * (profile[4].2 * c - 0.02),
                    0.26,
                )
            })
            .collect();
        for i in 0..2 {
            // Follow the edges of the opening in the positive orientation
            // of the outward pointing arm, independently of the arm pose.
            let l = if i == 0 { 5 * span } else { span };
            let r = l + 2 * span;
            let mut shoulder = Vec::new();
            shoulder.extend_from_slice(&trunk[8][l..r]);
            for row in &trunk[8..12] {
                shoulder.push(row[r]);
            }
            shoulder.extend(trunk[12][l + 1..=r].iter().rev().copied());
            for row in trunk[9..=12].iter().rev() {
                shoulder.push(row[l]);
            }
            surface.limb(f, ARMS[i], shoulder, false);
            let mut hip: Vec<_> = (0..=n / 2)
                .map(|j| trunk[0][(n + i * (n / 2) - j) % n])
                .collect();
            if i == 0 {
                hip.extend(saddle.iter().rev().copied())
            } else {
                hip.extend(saddle.iter().copied())
            }
            surface.limb(f, LEGS[i], hip, true);
        }
        surface
    }

    fn limb(&mut self, f: &Figure, joints: [Joint; 4], mut last: Vec<usize>, leg: bool) {
        let [a, b, c, _] = joints.map(|j| f[j]);
        let front = f.axes() * Vec3::Z;
        let (x, axis, z) = Sculpt::frame(a, b, front);
        let end = (c - b).try_normalize().unwrap_or(axis);
        let arc = Quat::from_rotation_arc(axis, end);
        let n = last.len();
        let side = f.axes()
            * Vec3::X
            * (if matches!(joints[0], ShoulderL | HipL) {
                1.
            } else {
                -1.
            });
        let up = f.axes() * Vec3::Y;
        let bend = ((1. - axis.dot(end)) * 1.6).clamp(0., 1.);
        let stylized = f.style == ModelStyle::Anime;
        let profile: &[Ring] = if leg {
            &[
                (0.171, 0.089, 0.107, -0.004),
                (0.34, 0.084, 0.099, 0.003),
                (0.53, 0.073, 0.087, 0.007),
                (0.746, 0.059, 0.072, 0.006),
                (0.865, 0.055, 0.064, 0.002),
                (0.955, 0.053, 0.061, 0.),
                (1., 0.054, 0.062, 0.),
                (1.045, 0.053, 0.061, 0.),
                (1.12, 0.056, 0.062, -0.004),
                (1.244, 0.059, 0.07, -0.014),
                (1.334, 0.059, 0.069, -0.016),
                (1.47, 0.054, 0.064, -0.017),
                (1.62, 0.043, 0.052, -0.012),
                (1.778, 0.033, 0.042, -0.006),
                (1.908, 0.0295, 0.035, -0.003),
            ]
        } else {
            &[
                (0.19, 0.062, 0.068, -0.001),
                (0.306, 0.055, 0.058, -0.003),
                (0.469, 0.049, 0.056, 0.002),
                (0.685, 0.045, 0.053, 0.003),
                (0.856, 0.038, 0.041, 0.),
                (0.955, 0.038, 0.04, 0.),
                (1., 0.039, 0.04, 0.),
                (1.045, 0.04, 0.041, 0.),
                (1.13, 0.046, 0.045, 0.),
                (1.237, 0.048, 0.046, 0.),
                (1.394, 0.042, 0.041, 0.),
                (1.624, 0.034, 0.034, 0.),
                (1.809, 0.028, 0.031, 0.),
                (1.90, 0.0255, 0.029, 0.),
            ]
        };
        for (k, &(t, rx, rz, d)) in profile.iter().enumerate() {
            let p = if t < 1. {
                a.lerp(b, t)
            } else {
                b.lerp(c, t - 1.)
            };
            let near = (t - 1.).abs() < 0.06;
            let p = if near { p.lerp(b, bend * 0.85) } else { p };
            let q = Quat::IDENTITY.slerp(arc, ((t - 0.928) / 0.144).clamp(0., 1.));
            let w = f.limb_thickness(t, leg);
            let row: Vec<_> = (0..n)
                .map(|j| {
                    let (s, h) = (TAU * j as f32 / n as f32).sin_cos();
                    let radial = q * (x * s + z * h);
                    let lateral = radial.dot(side);
                    let mass = if leg {
                        0.005 * bump(t, 0.43, 0.36) * bump(lateral, 0.61, 0.6)
                            + 0.006 * bump(t, 0.76, 0.143) * bump(lateral, -0.54, 0.44)
                            + 0.004 * bump(t, 1.26, 0.21) * bump(lateral, -0.62, 0.51)
                            + 0.004 * bump(t, 1., 0.14) * h.max(0.).powi(4)
                    } else {
                        0.004 * bump(t, 0.53, 0.28) * h.max(0.)
                            + 0.005 * bump(t, 0.25, 0.18) * lateral.max(0.)
                            + 0.003 * bump(t, 1.27, 0.27) * lateral.max(0.)
                    };
                    let (relief, shift) = if stylized { (0.27, 0.67) } else { (1., 1.) };
                    let pos = p
                        + q * (x * (rx * s * w) + z * (rz * h * w + d * shift))
                        + radial * (mass * relief);
                    let smooth = if k == 0 {
                        0.24
                    } else if near {
                        0.26
                    } else if t > 1.8 {
                        0.
                    } else {
                        0.04
                    };
                    self.add(
                        pos,
                        if stylized && t < 1.8 {
                            smooth + 0.055
                        } else {
                            smooth
                        },
                    )
                })
                .collect();
            if k == 0 {
                // Register the two perimeters cyclically. This permits a raised
                // arm and a seated thigh without reversing the spiral of faces.
                let cost = |shift: usize| -> f32 {
                    (0..n)
                        .map(|j| {
                            self.points[last[(j + shift) % n]].distance_squared(self.points[row[j]])
                        })
                        .sum()
                };
                let start = (0..n).min_by(|&i, &j| cost(i).total_cmp(&cost(j))).unwrap();
                last.rotate_left(start);
                let middle: Vec<_> = (0..n)
                    .map(|j| {
                        let origin = self.points[last[j]];
                        let target = self.points[row[j]];
                        let from = origin - a;
                        let outward = (target - p).normalize_or_zero();
                        let delta = if leg {
                            let seat = (-from.dot(front) / 0.12).clamp(0., 1.);
                            let under = (-from.dot(up) / 0.095).clamp(0., 1.);
                            side * (0.02 * outward.dot(side).max(0.))
                                - front * (0.033 * seat)
                                - up * (0.022 * under + 0.014 * seat)
                        } else {
                            let height = (from.dot(up) / 0.052).clamp(-1., 1.);
                            let outer = outward.dot(side).max(0.);
                            let top = height.max(0.);
                            up * (0.033 * top - 0.024 * (-height).max(0.))
                                + side * (0.021 * outer + 0.009 * top)
                                + front * (0.018 * outward.dot(front))
                        };
                        let bulge = if stylized {
                            if leg { 0.8 } else { 0.64 }
                        } else {
                            1.
                        };
                        self.add(origin.lerp(target, 0.48) + delta * bulge, 0.235)
                    })
                    .collect();
                self.strip(&last, &middle, |_| false, false);
                last = middle;
            }
            self.strip(
                &last,
                &row,
                |_| false,
                matches!(t, 1. | 0.53 | 0.469 | 1.778 | 1.809),
            );
            last = row;
        }
        self.ends.push(last);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn bust_moves_only_the_anterior_chest_along_the_local_front_axis() {
        for style in ModelStyle::ALL {
            for base in BodyBase::ALL {
                let mut f = Figure::new(Pose::Lean, Gesture3::Open);
                f.set_shape(base.shape());
                f.style = style;
                let to_local = f.axes().inverse();
                f.bust = 0.;
                let first = Surface::build(&f, true);
                f.bust = 1.;
                let last = Surface::build(&f, true);
                assert_eq!(first.faces, last.faces);
                let mut farthest = 0.0_f32;
                for (a, b) in first.points.into_iter().zip(last.points) {
                    let d = to_local * (b - a);
                    if d.length_squared() < 1e-12 {
                        continue;
                    }
                    let p = to_local * (a - f[Pelvis]);
                    assert!(p.z > 0. && p.y > 0.22 && p.y < 0.49, "changed at {p:?}");
                    assert!(d.x.abs() < 1e-6 && d.y.abs() < 1e-6 && d.z > 0.);
                    farthest = farthest.max(d.z);
                }
                match base {
                    BodyBase::Male => assert_eq!(farthest, 0.),
                    BodyBase::Female => assert!(farthest > 0.03),
                }
            }
        }
    }

    #[test]
    fn no_open_or_reversed_edges_in_the_shoulder_and_hip_bridges() {
        for detail in [false, true] {
            for (pose, gesture) in [
                (Pose::Stand, Gesture3::Raise),
                (Pose::Sit, Gesture3::Fold),
                (Pose::Squat, Gesture3::Relax),
            ] {
                let surface = Surface::build(&Figure::new(pose, gesture), detail);
                let mut edges = HashSet::new();
                for quad in surface.faces {
                    for i in 0..4 {
                        let a = quad[i];
                        let b = quad[(i + 1) % 4];
                        assert!(surface.points[a].is_finite());
                        assert!(edges.insert((a, b)), "Duplicate edge {a} -> {b}");
                    }
                }
                let boundary = edges
                    .iter()
                    .filter(|&&(a, b)| !edges.contains(&(b, a)))
                    .count();
                // The only boundaries meet the head, hands and feet.
                assert_eq!(boundary, if detail { 32 + 4 * 24 } else { 16 + 4 * 16 });
            }
        }
    }
}
