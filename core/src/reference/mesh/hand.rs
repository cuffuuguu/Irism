//! Palm and fingers share the scalloped contour at the four interdigital webs.
//! Dimensions in the profiles below are millimetres in the figure's local frame.
use super::*;

const MM: f32 = 0.001;
const MAX_RING: usize = 80;
type Rim = [Vertex; MAX_RING];

impl Sculpt {
    fn finger_sides(&self) -> usize {
        if self.fine {
            20
        } else if self.detail {
            12
        } else {
            8
        }
    }
    fn hand_strip(&mut self, a: &Rim, b: &Rim, count: usize) {
        for i in 0..count {
            let j = (i + 1) % count;
            // Apex rings collapse to a point. Emit just the incident fan.
            if a[i].point != a[j].point {
                self.faces.push(Face {
                    verts: [a[i], a[j], b[j]],
                    color: PORCELAIN,
                });
            }
            if b[i].point != b[j].point {
                self.faces.push(Face {
                    verts: [a[i], b[j], b[i]],
                    color: PORCELAIN,
                });
            }
        }
    }

    pub(super) fn hand(
        &mut self,
        wrist: Vec3,
        palm: Vec3,
        thumb_axis: Vec3,
        inward: Vec3,
        cupped: bool,
        waving: bool,
    ) {
        let (_, along, radial) = Self::frame(wrist, palm, thumb_axis);
        let face = radial.cross(along);
        let sign = if face.dot(inward) < 0. { -1. } else { 1. };
        let flex = face * sign;
        let n = self.finger_sides();
        let half = n / 2;
        let span = n * 2;
        let hand_length = wrist.distance(palm).clamp(0.085, 0.126);
        let at = |t: f32, r: f32, d: f32| {
            wrist + along * (hand_length * t) + (radial * r + flex * d) * MM
        };
        // The palm flattens and cups transversely towards the metacarpals.
        // The ulnar border is shorter and rolls forward toward the little finger.
        let arch = if cupped {
            8.
        } else if waving {
            2.
        } else {
            5.
        };
        let rows: [Ring; 10] = [
            (-0.105, 0., 0., 0.),
            (-0.046, 24., 17., 0.),
            (0.018, 28., 20., 0.),
            (0.13, 30., 20., 0.08),
            (0.31, 35., 19.5, 0.31),
            (0.50, 39., 17., 0.50),
            (0.69, 40.5, 15., 0.72),
            (0.81, 40., 14.2, 0.9),
            (0.89, 39.5, 12.8, 1.),
            (0.98, 39., 10., 1.),
        ];
        let last = rows.len() - 1;
        let surface = |k: usize, j: usize| {
            let (t, width, depth, weight) = rows[k];
            let i = j.min(2 * span - j);
            let u = i as f32 * 2. / span as f32 - 1.;
            let side = if j <= span { sign } else { -sign };
            let curve = (1. - u * u).max(0.);
            let round = curve.sqrt();
            let flat = round * (1. + 0.47 * u * u);
            let wave = (PI * (i % half) as f32 / half as f32).sin();
            let pad = if side > 0. {
                // Thenar and hypothenar masses framing the hollow of the palm.
                (u * u * 16. + 2.5 * u - 2.5) * (1. - (t - 0.43).abs() * 2.4).max(0.)
            } else {
                wave * weight * 1.15
            };
            let hollow = arch * (u - 0.12).powi(2) * weight;
            let recession = (0.098 * (u - 0.23).powi(2)) * weight;
            let thickness = if k == last {
                depth * wave
            } else {
                (depth + pad) * (round + (flat - round) * weight)
            };
            at(
                t - recession + if k == last { 0.045 * wave } else { 0. },
                width * u,
                hollow + side * thickness,
            )
        };
        let count = 2 * span;
        let mut prev = [Vertex::default(); MAX_RING];
        for k in 0..=last {
            let mut ring = [Vertex::default(); MAX_RING];
            for (j, v) in ring[..count].iter_mut().enumerate() {
                let across = surface(k, (j + 1) % count) - surface(k, (j + count - 1) % count);
                let slope = surface((k + 1).min(last), j) - surface(k.saturating_sub(1), j);
                let normal = if k == 0 { -along } else { across.cross(slope) };
                *v = self.vertex(surface(k, j), normal);
            }
            if k != 0 {
                self.hand_strip(&prev, &ring, count);
            }
            prev = ring;
        }
        // Each child rim reuses a dorsal and a palmar arc. At the web the
        // two arcs coincide, so no cap or sphere is needed at a knuckle.
        for i in 0..4 {
            let mut root = [Vertex::default(); MAX_RING];
            for (j, v) in root[..n].iter_mut().enumerate() {
                let idx = if j <= half {
                    i * half + j
                } else {
                    count - (i * half + n - j)
                };
                *v = prev[idx % count];
            }
            let anchor = (surface(last, i * half) + surface(last, (i + 1) * half)) * 0.5;
            let spread: f32 = if waving {
                [-18., -6., 3., 14.][i]
            } else if cupped {
                [-2., -0.6, 0.3, 1.5][i]
            } else {
                [-6., -1.7, 1.2, 4.2][i]
            };
            let direction = (along + radial * spread.to_radians().tan()).normalize();
            let hinge = direction.cross(face).normalize();
            // Absolute flexion of proximal, middle and distal phalanges.
            let angles: [f32; 3] = if waving {
                [[5., 12., 17.], [2., 7., 10.], [0., 3., 5.], [-3., 2., 5.]][i]
            } else if cupped {
                [
                    [14., 49., 75.],
                    [11., 45., 70.],
                    [7., 39., 66.],
                    [5., 36., 59.],
                ][i]
            } else {
                [
                    [17., 51., 70.],
                    [14., 43., 60.],
                    [10., 34., 50.],
                    [7., 25., 35.],
                ][i]
            };
            let [a, b, c] = angles.map(|deg| {
                let (s, t) = deg.to_radians().sin_cos();
                direction * t + flex * s
            });
            let length = [58., 73., 80., 73.][i] * MM;
            let radius = [8.15, 9.15, 9.55, 9.4][i] * MM;
            let pip = anchor + a * (length * 0.455);
            let dip = pip + b * (length * 0.295);
            let tip = dip + c * (length * 0.25);
            self.hand_finger(
                root,
                n,
                hinge,
                radius,
                &[
                    (anchor.lerp(pip, 0.39), a, 1.03, 1.06),
                    (anchor.lerp(pip, 0.76), a, 0.95, 0.91),
                    (pip, (a + b).normalize(), 0.99, 0.98),
                    (pip.lerp(dip, 0.28), b, 0.90, 0.88),
                    (pip.lerp(dip, 0.73), b, 0.84, 0.82),
                    (dip, (b + c).normalize(), 0.87, 0.84),
                    (dip.lerp(tip, 0.38), c, 0.81, 0.80),
                    (tip - c * radius * 0.53, c, 0.76, 0.68),
                    (tip - c * radius * 0.19, c, 0.57, 0.45),
                    (tip, c, 0., 0.),
                ],
            );
        }

        // Oppose the thumb from the heel of the hand instead of curling it
        // around the same axis as the four fingers. The broad base is buried
        // in the thenar pad and tapers toward its single interphalangeal joint.
        let base = at(0.18, 12., 4.);
        let saddle = at(0.39, 25., 10.);
        let [knuckle, joint, end] = if cupped {
            [at(0.55, 37., 17.), at(0.76, 42., 18.), at(0.96, 42., 14.)]
        } else if waving {
            [at(0.54, 43., 9.), at(0.71, 64., 11.), at(0.88, 79., 9.)]
        } else {
            [at(0.54, 39., 16.), at(0.77, 49., 22.), at(0.99, 50., 27.)]
        };
        let a = (knuckle - saddle).normalize();
        let b = (joint - knuckle).normalize();
        let c = (end - joint).normalize();
        let hinge = b.cross(face).normalize();
        let mut root = [Vertex::default(); MAX_RING];
        root.fill(self.vertex(base, -a));
        self.hand_finger(
            root,
            n,
            hinge,
            0.0125,
            &[
                (saddle, a, 1.36, 1.21),
                (saddle.lerp(knuckle, 0.6), a, 1.18, 1.09),
                (knuckle, (a + b).normalize(), 1.07, 1.03),
                (knuckle.lerp(joint, 0.49), b, 0.91, 0.93),
                (joint, (b + c).normalize(), 0.94, 0.89),
                (joint.lerp(end, 0.42), c, 0.87, 0.87),
                (end - c * 0.007, c, 0.85, 0.78),
                (end - c * 0.0025, c, 0.62, 0.5),
                (end, c, 0., 0.),
            ],
        );
    }

    /// A cylindrical power grip. Positive grip_axis points to the thumb.
    /// The handle is a 14 mm radius cylinder through the palm contact.
    pub(super) fn closed_hand(&mut self, wrist: Vec3, palm: Vec3, grip_axis: Vec3, inward: Vec3) {
        let (_, along, shaft) = Self::frame(wrist, palm, grip_axis);
        let face = shaft.cross(along);
        let sign = if face.dot(inward) < 0. { -1. } else { 1. };
        let flex = face * sign;
        let centre = wrist.lerp(palm, 0.74) + flex * 0.025;
        let n = self.finger_sides();
        let half = n / 2;
        let span = 2 * n;
        let count = 4 * n;
        let at = |x: f32, y: f32, z: f32| centre + (shaft * x + along * y + flex * z) * MM;
        // Cross-sections from wrist to metacarpal heads. The palm rolls
        // round the underside, leaving a concavity in contact with the grip.
        // Rows are (fraction of wrist-to-handle length, width, depth, cup).
        let rows: [Ring; 9] = [
            (-0.14, 0., 0., 0.),
            (-0.065, 24., 17., 0.),
            (0.02, 28., 20., 0.),
            (0.23, 33., 19., 0.12),
            (0.48, 37., 18., 0.43),
            (0.71, 39., 16., 0.71),
            (0.89, 40., 13., 0.86),
            (1., 40., 11., 0.96),
            (1., 40., 9., 1.),
        ];
        let last = rows.len() - 1;
        let palm_length = wrist.distance(palm) * 0.74;
        let surface = |k: usize, j: usize| {
            let i = j.min(count - j);
            let u = i as f32 * 2. / span as f32 - 1.;
            let side = if j <= span { sign } else { -sign };
            let (t, width, depth, cup) = rows[k];
            let wave = (PI * (i % half) as f32 / half as f32).sin();
            let edge = (1. - u * u).max(0.).sqrt();
            let round = edge * (1. + 0.44 * u * u);
            let x = u * width;
            if k == last {
                // The four paired scallops are the first finger rings.
                let angle = (36. - 11. * (u - 0.22).powi(2)).to_radians();
                let radius = 24.6 - side * wave * depth;
                let (s, c) = angle.sin_cos();
                return at(x, radius * s, -radius * c);
            }
            let heel = 1. - ((t - 0.49) * 2.).abs().min(1.);
            let pad = if side > 0. {
                (10. * u * u + 2. * u - 1.) * heel
            } else {
                1.8 * wave * cup
            };
            let y = (t - 1.) * palm_length - 0.004 * (u - 0.22).powi(2) * cup;
            let z = -25. - cup * 2. + side * (depth + pad) * round + cup * 3. * u * u;
            // At the two rows closest to the handle, limit each palmar
            // sample to a tangent plane outside the cylindrical surface.
            let z = if y.abs() < 0.016 { z.min(-15.2) } else { z };
            centre + along * y + (shaft * x + flex * z) * MM
        };
        let mut prev = [Vertex::default(); MAX_RING];
        for k in 0..=last {
            let mut ring = [Vertex::default(); MAX_RING];
            for (j, v) in ring[..count].iter_mut().enumerate() {
                let tangent = surface(k, (j + 1) % count) - surface(k, (j + count - 1) % count);
                let slope = surface((k + 1).min(last), j) - surface(k.saturating_sub(1), j);
                let normal = if k == 0 { -along } else { tangent.cross(slope) };
                *v = self.vertex(surface(k, j), normal);
            }
            if k > 0 {
                self.hand_strip(&prev, &ring, count);
            }
            prev = ring;
        }

        // Wrist roll is carried by the shaft frame. Relative finger lengths
        // determine how far the fingertips reach round the far side. Widen
        // the two interphalangeal joints and round the distal pads.
        for finger in 0..4 {
            let mut root = [Vertex::default(); MAX_RING];
            for (j, v) in root[..n].iter_mut().enumerate() {
                let i = finger * half;
                let idx = if j <= half {
                    i + j
                } else {
                    count - (i + n - j)
                };
                *v = prev[idx % count];
            }
            let x = -30. + 20. * finger as f32;
            let start = 36. - 11. * (x / 40. - 0.22).powi(2);
            let curl = [150., 172., 186., 172.][finger];
            let radius = [8.3, 9.1, 9.6, 9.4][finger];
            let rings = [
                (0.11, 1.02, 1.02),
                (0.23, 0.97, 0.96),
                (0.34, 0.94, 0.94),
                (0.44, 1., 0.99),
                (0.55, 0.93, 0.90),
                (0.66, 0.89, 0.85),
                (0.74, 0.92, 0.91),
                (0.83, 0.86, 0.84),
                (0.90, 0.80, 0.76),
                (0.95, 0.70, 0.67),
                (0.986, 0.45, 0.43),
                (1., 0., 0.),
            ]
            .map(|(u, width, depth): (f32, f32, f32)| {
                let (s, c) = (start + u * curl).to_radians().sin_cos();
                let radial = 15.0 + radius * depth.max(0.72);
                let point = at(x * (1. - 0.05 * u), radial * s, -radial * c);
                (point, along * c + flex * s, width, depth)
            });
            self.hand_finger(root, n, shaft, radius * MM, &rings);
        }

        // The thumb approaches from the thenar side of the palm, passes
        // behind the shaft, then lies diagonally across the curled fingers.
        let base = at(13., -55., -22.);
        let saddle = at(26., -46., -13.);
        let knuckle = at(40., -30., 10.);
        let joint = at(33., -15., 33.);
        let end = at(10., 6., 40.);
        let a = (knuckle - saddle).normalize();
        let b = (joint - knuckle).normalize();
        let c = (end - joint).normalize();
        let root = [self.vertex(base, -a); MAX_RING];
        self.hand_finger(
            root,
            n,
            (shaft + flex * 0.2).normalize(),
            0.012,
            &[
                (saddle, a, 1.32, 1.14),
                (saddle.lerp(knuckle, 0.47), a, 1.16, 1.16),
                (saddle.lerp(knuckle, 0.78), a, 1.04, 1.06),
                (knuckle, (a + b).normalize(), 1.04, 1.02),
                (knuckle.lerp(joint, 0.5), b, 0.93, 0.92),
                (joint, (b + c).normalize(), 0.94, 0.91),
                (joint.lerp(end, 0.45), c, 0.87, 0.83),
                (end - c * 0.009, c, 0.82, 0.79),
                (end - c * 0.003, c, 0.62, 0.55),
                (end, c, 0., 0.),
            ],
        );
    }

    fn hand_finger(
        &mut self,
        mut prev: Rim,
        n: usize,
        hinge: Vec3,
        radius: f32,
        rows: &[(Vec3, Vec3, f32, f32)],
    ) {
        let section = |i: usize, x: f32, z: f32| {
            let (p, t, w, d) = rows[i];
            let normal = hinge.cross(t).normalize();
            p + (t.cross(normal) * (x * w) + normal * (z * d)) * radius
        };
        for (i, &(_, t, w, _)) in rows.iter().enumerate() {
            let mut ring = [Vertex::default(); MAX_RING];
            for (j, v) in ring[..n].iter_mut().enumerate() {
                let (s, c) = (TAU * j as f32 / n as f32).sin_cos();
                let p = section(i, -c, s);
                let tangent = section(i, s, c) - rows[i].0;
                let slope = section((i + 1).min(rows.len() - 1), -c, s)
                    - section(i.saturating_sub(1), -c, s);
                *v = self.vertex(p, if w == 0. { t } else { tangent.cross(slope) });
            }
            self.hand_strip(&prev, &ring, n);
            prev = ring;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grip_surrounds_the_tool_and_keeps_a_clear_bore() {
        let wrist = vec3(-0.15, 1.04, 0.11);
        let q = Quat::from_rotation_z(0.76) * Quat::from_rotation_x(-0.31);
        let along = q * Vec3::Y;
        let shaft = q * Vec3::X;
        let palm = wrist + along * 0.105;
        for inward in [q * Vec3::Z, q * Vec3::NEG_Z] {
            let centre = wrist.lerp(palm, 0.74) + inward * 0.025;
            let mut previous = 0;
            for quality in [Quality::Drag, Quality::Preview, Quality::Fine] {
                let mut mesh = Sculpt::new(quality);
                mesh.closed_hand(wrist, palm, shaft, inward);
                assert!(mesh.faces.len() > previous);
                previous = mesh.faces.len();
                let mut contact = [[false; 4]; 4];
                let mut edges = std::collections::BTreeMap::new();
                for tri in &mesh.faces {
                    let points = tri.verts.map(|v| {
                        assert!(v.normal.is_normalized() && v.point.is_finite());
                        v.point
                    });
                    let [a, b, c] = points;
                    for i in 0..3 {
                        let key = |p: Vec3| p.to_array().map(f32::to_bits);
                        let start = key(points[i]);
                        let end = key(points[(i + 1) % 3]);
                        assert_ne!(start, end);
                        *edges.entry((start, end)).or_insert(0usize) += 1;
                    }
                    for p in [
                        a,
                        b,
                        c,
                        (a + b) * 0.5,
                        (b + c) * 0.5,
                        (c + a) * 0.5,
                        (a + b + c) / 3.,
                    ] {
                        let offset = p - centre;
                        let gap = offset.reject_from_normalized(shaft).length();
                        assert!(gap > 0.014, "inside handle at {p:?}, radius {gap}");
                        if gap < 0.0175 {
                            let x = offset.dot(shaft);
                            for (i, touches) in contact.iter_mut().enumerate() {
                                if (x - (-0.03 + 0.020 * i as f32)).abs() < 0.009 {
                                    for (j, axis) in
                                        [along, -along, inward, -inward].into_iter().enumerate()
                                    {
                                        touches[j] |= offset.dot(axis) > 0.78 * gap;
                                    }
                                }
                            }
                        }
                    }
                }
                assert!(
                    edges
                        .iter()
                        .all(|(&(a, b), &count)| count == 1 && edges.contains_key(&(b, a)))
                );
                // Each digit has contact on the knuckle, far and palm sides.
                for ring in contact {
                    assert!(ring[0] && ring[2] && ring[3], "{ring:?}");
                }
            }
        }
    }

    #[test]
    fn finger_webs_and_tips_have_no_open_edges() {
        for quality in [Quality::Drag, Quality::Preview, Quality::Fine] {
            for (cupped, waving) in [(false, false), (true, false), (false, true)] {
                for inward in [Vec3::Z, Vec3::NEG_Z] {
                    let mut mesh = Sculpt::new(quality);
                    mesh.hand(Vec3::ZERO, Vec3::Y * 0.105, Vec3::X, inward, cupped, waving);
                    let mut edges = std::collections::BTreeMap::new();
                    for face in &mesh.faces {
                        let points = face.verts.map(|v| {
                            assert!(v.point.is_finite() && v.normal.is_normalized());
                            v.point
                                .to_array()
                                .map(|x| if x == 0. { 0 } else { x.to_bits() })
                        });
                        for i in 0..3 {
                            let a = points[i];
                            let b = points[(i + 1) % 3];
                            assert_ne!(a, b);
                            let counts = edges.entry((a.min(b), a.max(b))).or_insert([0u8; 2]);
                            counts[usize::from(a > b)] += 1;
                        }
                    }
                    assert!(!edges.is_empty() && edges.values().all(|&e| e == [1, 1]));
                }
            }
        }
    }
}
