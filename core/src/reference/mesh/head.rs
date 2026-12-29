//! A continuous study head. Dimensions are in millimetres in the head frame.
//! Planes are modelled in the surface, including in the shadow pass.
use super::*;

mod planes;
use planes::Planes;

fn bell(x: f32, radius: f32) -> f32 {
    (-(x / radius).powi(2)).exp()
}

/// Insert Catmull-Rom midsections through the jaw, cranium and ear rim.
/// The original landmark sections are retained in both render modes.
fn sections<const N: usize>(rows: &[[f32; N]], fine: bool) -> Vec<[f32; N]> {
    if !fine {
        return rows.to_vec();
    }
    let mut result = Vec::with_capacity(rows.len() * 2 - 1);
    for (i, &row) in rows.iter().enumerate() {
        result.push(row);
        if i + 1 < rows.len() {
            let left = rows[i.saturating_sub(1)];
            let right = rows[(i + 2).min(rows.len() - 1)];
            result.push(std::array::from_fn(|j| {
                let next = rows[i + 1][j];
                ((9. * (row[j] + next) - left[j] - right[j]) / 16.)
                    .clamp(row[j].min(next), row[j].max(next))
            }));
        }
    }
    result
}

impl Sculpt {
    pub(super) fn head(&mut self, f: &Figure, marks: bool) {
        let body = f.axes();
        let neck = (f[Head] - f[Neck])
            .try_normalize()
            .unwrap_or(body * Vec3::Y);
        // Transport the torso frame to the neck before turning the head.
        // Compensate for the forward rake built into the standing neck.
        let rot = Quat::from_rotation_arc(body * Vec3::Y, neck)
            * body
            * Quat::from_rotation_x(-0.14)
            * Quat::from_rotation_y(f.gaze.to_radians());
        let unit = f.head_scale() * 0.001;
        let planes = Planes::new(f);
        let shape = planes.shape;
        let world = |p: Vec3| f[Head] + rot * (p * unit);
        let sides = if self.fine {
            96
        } else if self.detail {
            64
        } else {
            32
        };
        // Bias longitude samples towards the nose and lips, retaining a
        // uniformly closed back and exact vertices on the midline.
        let angles: Vec<_> = (0..sides)
            .map(|i| {
                let t = TAU * i as f32 / sides as f32;
                (t - 0.48 * t.sin()).sin_cos()
            })
            .collect();
        let rows = sections(planes.profile(), self.fine);
        let mut points = Vec::with_capacity(rows.len() * sides);
        for &profile in &rows {
            for &(s, c) in &angles {
                points.push(planes.proportions(planes.point(profile, s, c, f.build)));
            }
        }
        let mut last = vec![Vertex::default(); sides];
        let mut ring = last.clone();
        for (row, profile) in rows.iter().enumerate() {
            for (i, v) in ring.iter_mut().enumerate() {
                let j = row * sides + i;
                let n = if row == 0 {
                    Vec3::NEG_Y
                } else if row + 1 == rows.len() {
                    Vec3::Y
                } else {
                    let p = points[j];
                    let left = points[row * sides + (i + sides - 1) % sides];
                    let right = points[row * sides + (i + 1) % sides];
                    let across = (p - left).normalize_or_zero() + (right - p).normalize_or_zero();
                    let up = (p - points[j - sides]).normalize_or_zero()
                        + (points[j + sides] - p).normalize_or_zero();
                    across.cross(up)
                };
                *v = self.vertex(world(points[j]), rot * n);
            }
            if row > 0 {
                for i in 0..sides {
                    let j = (i + 1) % sides;
                    self.quad([last[i], last[j], ring[j], ring[i]], PORCELAIN);
                }
                if marks {
                    let guide_scale = unit * self.scale.x;
                    let edge = |a: Vertex, b: Vertex| {
                        let amount =
                            (2. * guide_scale / a.point.distance(b.point).max(0.0001)).min(0.45);
                        let mut p = a.lerp(b, amount);
                        p.point += p.normal * (guide_scale * 0.72);
                        p
                    };
                    for i in [0, sides / 2] {
                        let l = (i + sides - 1) % sides;
                        let r = (i + 1) % sides;
                        self.quad(
                            [
                                edge(last[i], last[l]),
                                edge(last[i], last[r]),
                                edge(ring[i], ring[r]),
                                edge(ring[i], ring[l]),
                            ],
                            MARK,
                        );
                    }
                    if profile[0] == planes.eye {
                        for i in 0..sides {
                            let j = (i + 1) % sides;
                            self.quad(
                                [
                                    edge(last[i], ring[i]),
                                    edge(last[j], ring[j]),
                                    edge(ring[j], last[j]),
                                    edge(ring[i], last[i]),
                                ],
                                MARK,
                            );
                        }
                    }
                }
            }
            std::mem::swap(&mut last, &mut ring);
        }
        // The ear turns back from the cheek. Concentric contours form the
        // bowl, rolled helix and lobe; their outer edge sinks into the skull.
        let count = if self.fine {
            36
        } else if self.detail {
            20
        } else {
            12
        };
        // Profile the helix independently of the inner cartilage. Normals
        // come from the warped shell so the lobe rolls into the jaw.
        let ear = sections(
            &[
                [0., 70.],
                [0.19, 71.],
                [0.36, 75.],
                [0.5, 76.],
                [0.66, 75.],
                [0.78, 77.5],
                [0.87, 78.5],
                [0.97, 77.],
                [1., 72.],
                [0.9, 58.],
            ],
            self.fine,
        );
        for side in [-1., 1.] {
            let mut shell = Vec::with_capacity(count * ear.len());
            for &[radius, depth] in &ear {
                for i in 0..count {
                    let (s, c) = (TAU * i as f32 / count as f32).sin_cos();
                    let h = radius * if planes.anime { 23. } else { 27. } * s;
                    let z = -3. - 0.19 * h - side * radius * c * (13.8 + h * 0.13);
                    let lobe = bell(h + 20., 9.);
                    let flare = 0.26 * (3. - z) - 0.006 * h * h - 1.45 * lobe;
                    let tragus = 3.2 * bell(z - 5., 4.5) * bell(h + 3., 6.);
                    let x = depth + flare + tragus + shape * 1.45 + (f.build - 1.) * 4.
                        - if planes.anime { 2.5 } else { 0. };
                    shell.push(planes.proportions(vec3(
                        side * x,
                        h - if planes.anime { 20. } else { 15. },
                        z,
                    )));
                }
            }
            for k in 0..ear.len() {
                for (i, v) in ring[..count].iter_mut().enumerate() {
                    let j = k * count + i;
                    let n = if k == 0 {
                        Vec3::X * side
                    } else {
                        let tangent = shell[k * count + (i + 1) % count]
                            - shell[k * count + (i + count - 1) % count];
                        let radial =
                            shell[(k + 1).min(ear.len() - 1) * count + i] - shell[j - count];
                        radial.cross(tangent)
                    };
                    *v = self.vertex(world(shell[j]), rot * n);
                }
                if k > 0 {
                    for i in 0..count {
                        let j = (i + 1) % count;
                        self.quad([last[i], ring[i], ring[j], last[j]], PORCELAIN);
                    }
                }
                std::mem::swap(&mut last, &mut ring);
            }
        }
    }
}
