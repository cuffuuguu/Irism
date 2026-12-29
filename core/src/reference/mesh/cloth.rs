//! Emit the settled geometry to the ordinary colour, depth and shadow passes.
use super::{Face, Figure, GarmentKind, Sculpt, Vec3, vec3};
use crate::reference::cloth::{Panels, panels};

impl Sculpt {
    pub(super) fn garment(&mut self, f: &Figure, props: &[super::Prop]) {
        if f.garment.kind == GarmentKind::Off {
            return;
        }
        let cloth = panels(f, self.detail, props);
        let vertices: Vec<_> = cloth
            .points
            .iter()
            .zip(&cloth.normals)
            .map(|(&p, &n)| self.vertex(p, n))
            .collect();
        self.faces.reserve(cloth.faces.len());
        for ((&tri, &trim), &lower) in cloth.faces.iter().zip(&cloth.trim).zip(&cloth.lower) {
            let (cloth_color, hem_color) = if lower {
                ([108, 133, 158], [89, 111, 133])
            } else {
                match f.garment.kind {
                    GarmentKind::ShortSleeve => ([192, 206, 213], [156, 176, 188]),
                    GarmentKind::LongSleeve => ([168, 189, 205], [139, 161, 181]),
                    _ => ([144, 172, 190], [112, 141, 161]),
                }
            };
            let verts = tri.map(|i| vertices[i]);
            if let Some(i) =
                (0..3).find(|&i| trim[i] != trim[(i + 1) % 3] && trim[i] != trim[(i + 2) % 3])
            {
                // Split the border triangles at the hem instead of colouring
                // an entire row of coarse physics particles as a thick band.
                let [a, b, c] = [i, (i + 1) % 3, (i + 2) % 3].map(|i| verts[i]);
                let width =
                    (0.145 + 0.39 * f.garment.thickness) * if self.detail { 1. } else { 0.5 };
                let (t, tip, base) = if trim[i] {
                    (width, hem_color, cloth_color)
                } else {
                    (1. - width, cloth_color, hem_color)
                };
                let ab = a.lerp(b, t);
                let ac = a.lerp(c, t);
                self.faces.push(Face {
                    verts: [a, ab, ac],
                    color: tip,
                });
                self.quad([ab, b, c, ac], base);
                if !trim[i] && self.detail {
                    let gauge = (0.00055 + 0.007 * f.garment.thickness) * self.scale.x;
                    let inset = |mut v: super::Vertex| {
                        v.point -= v.normal * gauge;
                        v
                    };
                    self.quad([b, c, inset(c), inset(b)], hem_color);
                }
            } else {
                self.faces.push(Face {
                    verts,
                    color: cloth_color,
                });
            }
        }
        if f.garment.kind == GarmentKind::LongSleeve {
            self.shirt_details(f, &cloth);
        }
    }
    // Trim follows the settled material edges, including a curved spine,
    // a twisting torso and a larger or smaller neck. Nothing is screen-aligned.
    fn shirt_details(&mut self, f: &Figure, cloth: &Panels) {
        if cloth.neckline.len() < 8 || cloth.centreline.len() < 2 {
            return;
        }
        let basis = f.axes();
        let up = basis * Vec3::Y;
        let front = basis * Vec3::Z;
        let across = basis * Vec3::X;
        let collar = &cloth.neckline;
        let count = collar.len();
        let centre = collar.iter().map(|&i| cloth.points[i]).sum::<Vec3>() / count as f32;
        let band = [176, 190, 198];
        let facing = [202, 215, 220];
        let ring = |j: usize| {
            let p = cloth.points[collar[j % count]];
            let radial = (p - centre)
                .reject_from_normalized(up)
                .try_normalize()
                .unwrap_or(front);
            let along = (j.min(count - j) as f32 / count as f32) * 2.;
            let lift = (0.021 + 0.012 * (along * 4.).min(1.)) * f.build.sqrt();
            let inside = p - radial * 0.003 + up * lift;
            let point = (1. - ((along - 0.18) / 0.16).abs()).clamp(0., 1.);
            let drop = 0.013 + point * 0.056;
            let turn = 0.025 + 0.026 * point;
            let outer = p + radial * turn - up * drop + front * point * 0.014;
            let n = (radial * 0.83 + up * 0.61).normalize();
            [
                self.vertex(p, radial),
                self.vertex(inside, radial),
                self.vertex(inside, n),
                self.vertex(outer, n),
            ]
        };
        let bands: Vec<_> = (0..=count).map(ring).collect();
        for j in 0..count {
            let [a, b, c, d] = bands[j];
            let [e, h, k, l] = bands[j + 1];
            self.quad([a, e, h, b], band);
            // Open the two collar points at the centre front.
            if j >= count / 40 && j + count / 40 < count {
                self.quad([c, d, l, k], facing);
            }
        }
        let path = &cloth.centreline;
        let mut last: Option<[super::Vertex; 2]> = None;
        let mut last_p = cloth.points[path[0]];
        let mut to_button = 0.056;
        for (i, &idx) in path.iter().enumerate() {
            let p = cloth.points[idx];
            let tangent = cloth.points[path[(i + 1).min(path.len() - 1)]]
                - cloth.points[path[i.saturating_sub(1)]];
            let mut n = cloth.normals[idx].try_normalize().unwrap_or(front);
            if n.dot(front) < 0. {
                n = -n;
            }
            n = (n + front * 0.37).normalize();
            let mut width = n.cross(tangent).try_normalize().unwrap_or(across);
            if width.dot(across) < 0. {
                width = -width;
            }
            let mid = p + n * 0.0022;
            let edge = [
                self.vertex(mid - width * 0.012, n),
                self.vertex(mid + width * 0.012, n),
            ];
            if let Some([a, b]) = last {
                self.quad([a, edge[0], edge[1], b], band);
            }
            let step = last_p.distance(p);
            if to_button <= step && step > 0.00001 {
                let centre = last_p.lerp(p, (to_button / step).clamp(0., 1.)) + n * 0.0048;
                self.oval(
                    centre,
                    n,
                    width,
                    vec3(0.0057, 0.0019, 0.0057),
                    [231, 233, 227],
                    if self.detail { 10 } else { 6 },
                );
                to_button += 0.079;
            }
            to_button -= step;
            last_p = p;
            last = Some(edge);
        }
    }
}
