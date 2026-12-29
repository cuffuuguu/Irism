//! Narrow phase for the final, subdivided cloth. Work in figure-local
//! metres against the same curved triangles used to draw the mannequin.
use super::*;
use crate::reference::mesh::collision_surface;
mod layers;
pub(super) use layers::separate;

#[derive(Clone, Copy)]
struct Triangle {
    a: Vec3,
    b: Vec3,
    c: Vec3,
    normal: Vec3,
}

impl Triangle {
    fn new([a, b, c]: [Vec3; 3]) -> Option<Self> {
        let normal = (b - a).cross(c - a).try_normalize()?;
        Some(Self { a, b, c, normal })
    }
    fn centroid(self) -> Vec3 {
        (self.a + self.b + self.c) / 3.
    }

    // Closest point on the closed triangle (including edges and corners).
    fn closest(self, p: Vec3) -> Vec3 {
        let Self { a, b, c, .. } = self;
        let ab = b - a;
        let ac = c - a;
        let ap = p - a;
        let d1 = ab.dot(ap);
        let d2 = ac.dot(ap);
        if d1 <= 0. && d2 <= 0. {
            return a;
        }
        let bp = p - b;
        let d3 = ab.dot(bp);
        let d4 = ac.dot(bp);
        if d3 >= 0. && d4 <= d3 {
            return b;
        }
        let vc = d1 * d4 - d3 * d2;
        if vc <= 0. && d1 >= 0. && d3 <= 0. {
            return a + ab * (d1 / (d1 - d3));
        }
        let cp = p - c;
        let d5 = ab.dot(cp);
        let d6 = ac.dot(cp);
        if d6 >= 0. && d5 <= d6 {
            return c;
        }
        let vb = d5 * d2 - d1 * d6;
        if vb <= 0. && d2 >= 0. && d6 <= 0. {
            return a + ac * (d2 / (d2 - d6));
        }
        let va = d3 * d6 - d5 * d4;
        if va <= 0. && d4 >= d3 && d5 >= d6 {
            return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
        }
        a + ab * (vb / (va + vb + vc)) + ac * (vc / (va + vb + vc))
    }
}

struct Bounds {
    lo: Vec3,
    hi: Vec3,
    // For leaves, start and end in the reordered triangle array.
    // Otherwise, child indices in the flat bounding volume hierarchy.
    pair: [usize; 2],
    leaf: bool,
}

impl Bounds {
    fn distance2(&self, p: Vec3) -> f32 {
        p.distance_squared(p.clamp(self.lo, self.hi))
    }
}

struct Skin {
    tris: Vec<Triangle>,
    bounds: Vec<Bounds>,
}

struct Hit {
    distance2: f32,
    offset: Vec3,
    normal: Vec3,
}

impl Skin {
    fn new(points: &[Vec3], faces: &[[usize; 3]]) -> Self {
        let tris = faces
            .iter()
            .filter_map(|face| Triangle::new(face.map(|i| points[i])))
            .collect();
        let mut skin = Self {
            tris,
            bounds: Vec::with_capacity(faces.len() / 2),
        };
        if !skin.tris.is_empty() {
            skin.build(0, skin.tris.len());
        }
        skin
    }
    fn build(&mut self, start: usize, end: usize) -> usize {
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        let items = &mut self.tris[start..end];
        for t in items.iter() {
            lo = lo.min(t.a).min(t.b).min(t.c);
            hi = hi.max(t.a).max(t.b).max(t.c);
        }
        let at = self.bounds.len();
        let leaf = items.len() <= 6;
        self.bounds.push(Bounds {
            lo,
            hi,
            pair: [start, end],
            leaf,
        });
        if !leaf {
            let size = hi - lo;
            let axis = if size.x >= size.y.max(size.z) {
                0
            } else if size.y >= size.z {
                1
            } else {
                2
            };
            let mid = (start + end) / 2;
            items.select_nth_unstable_by(mid - start, |a, b| {
                a.centroid()[axis].total_cmp(&b.centroid()[axis])
            });
            let left = self.build(start, mid);
            let right = self.build(mid, end);
            self.bounds[at].pair = [left, right];
        }
        at
    }

    fn visit(&self, at: usize, p: Vec3, radial: Vec3, hit: &mut Hit) {
        let node = &self.bounds[at];
        let [a, b] = node.pair;
        if node.leaf {
            for tri in &self.tris[a..b] {
                // At a pinched armpit the opposing chest wall may be
                // closer than the sleeve's arm. Never drive it through
                // the arm in search of a gap that is too small to exist.
                if tri.normal.dot(radial) < -0.35 {
                    continue;
                }
                let offset = p - tri.closest(p);
                let d = offset.length_squared();
                if d < hit.distance2 {
                    *hit = Hit {
                        distance2: d,
                        offset,
                        normal: tri.normal,
                    };
                }
            }
        } else {
            let da = self.bounds[a].distance2(p);
            let db = self.bounds[b].distance2(p);
            let (near, far) = if da <= db {
                ((a, da), (b, db))
            } else {
                ((b, db), (a, da))
            };
            if near.1 < hit.distance2 {
                self.visit(near.0, p, radial, hit);
            }
            if far.1 < hit.distance2 {
                self.visit(far.0, p, radial, hit);
            }
        }
    }

    fn nearest(&self, p: Vec3, radial: Vec3, radius: f32) -> Hit {
        let mut hit = Hit {
            distance2: radius * radius,
            offset: Vec3::ZERO,
            normal: Vec3::ZERO,
        };
        if !self.bounds.is_empty() && self.bounds[0].distance2(p) < hit.distance2 {
            self.visit(0, p, radial, &mut hit);
        }
        hit
    }
}

impl Hit {
    fn correction(&self, gap: f32) -> Vec3 {
        let d = self.distance2.sqrt();
        let side = self.offset.dot(self.normal);
        if d < 1e-6 {
            return self.normal * (gap - side);
        }
        if side >= 0. && d >= gap {
            return Vec3::ZERO;
        }
        // Reject grazing hits at an open or filtered boundary. Their
        // tangent-plane extension is not a physical contact surface.
        if side.abs() < 0.25 * d {
            return Vec3::ZERO;
        }
        let dir = self.offset * (side.signum() / d);
        dir * (gap - d * side.signum()).max(0.)
    }
}

fn radial(f: &Figure, part: Part, p: Vec3) -> Vec3 {
    let joints = match part {
        Part::Sleeve(i) => ARMS[i],
        Part::Trouser(i) => LEGS[i],
        _ => return Vec3::ZERO,
    };
    let [a, b, c, _] = joints.map(|j| f[j]);
    let delta = |a: Vec3, b: Vec3| {
        let v = b - a;
        p - a - v * ((p - a).dot(v) / v.length_squared().max(1e-9)).clamp(0., 1.)
    };
    let upper = delta(a, b);
    let lower = delta(b, c);
    if upper.length_squared() < lower.length_squared() {
        upper
    } else {
        lower
    }
    .normalize_or_zero()
}

// Solve vertices first. Where a chord cuts across a convex knee or elbow,
// its endpoints can both be clear. Test face interiors as well, spreading
// their correction to all three endpoints without scaling it by valence.
fn resolve(
    skin: &Skin,
    points: &mut [Vec3],
    faces: &[[usize; 3]],
    gap: f32,
    axis: impl Fn(usize, Vec3) -> Vec3,
) {
    let mut distances = Vec::with_capacity(points.len());
    for (i, p) in points.iter_mut().enumerate() {
        let hit = skin.nearest(*p, axis(i, *p), 0.045);
        *p += hit.correction(gap);
        distances.push(hit.distance2.sqrt());
    }

    let mut pushes = vec![Vec3::ZERO; points.len()];
    for &[a, b, c] in faces {
        let [pa, pb, pc] = [a, b, c].map(|i| points[i]);
        let span = pa
            .distance_squared(pb)
            .max(pb.distance_squared(pc))
            .max(pc.distance_squared(pa))
            .sqrt();
        let near = distances[a].min(distances[b]).min(distances[c]);
        if near > span + gap {
            continue;
        }
        let mut check = |sample: Vec3, ids: &[usize]| {
            let hit = skin.nearest(sample, axis(ids[0], sample), (span + gap).min(0.045));
            let push = hit.correction(gap * 0.84);
            for &j in ids {
                if pushes[j].length_squared() < push.length_squared() {
                    pushes[j] = push;
                }
            }
        };
        check((pa + pb + pc) / 3., &[a, b, c]);
        // Ordinary short edges are protected by the vertex clearance.
        // Shared edges are visited once on consistently wound panels.
        for (u, v) in [(a, b), (b, c), (c, a)] {
            if u < v && points[u].distance_squared(points[v]) > 0.019 * 0.019 {
                check((points[u] + points[v]) * 0.5, &[u, v]);
            }
        }
    }
    for (i, p) in points.iter_mut().enumerate() {
        if pushes[i] != Vec3::ZERO {
            *p += pushes[i];
            let hit = skin.nearest(*p, axis(i, *p), 0.018);
            *p += hit.correction(gap);
        }
    }
}

pub(super) fn clear(f: &Figure, points: &mut [Vec3], faces: &[[usize; 3]], parts: &[Part]) {
    if points.is_empty() {
        return;
    }
    // Head, hands and feet overlap the capped neck, wrists and ankles.
    // Leave those accessories to the dynamics pass: a finger brushing
    // the hem must not be treated as the inside of the skirt.
    let (vertices, triangles, trunk_end) = collision_surface(f);
    let skin = Skin::new(&vertices, &triangles[..trunk_end]);
    let gap = 0.0032 + 0.007 * f.garment.thickness;
    resolve(&skin, points, faces, gap, |i, p| radial(f, parts[i], p));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contact_has_no_attraction_and_skips_degenerate_triangles() {
        let skin = Skin::new(&[Vec3::ZERO, Vec3::X, Vec3::Y], &[[0, 0, 0], [0, 1, 2]]);
        let anchor = vec3(0.2, 0.2, 0.);
        let free = anchor + Vec3::Z * 0.012;
        let mut points = [anchor - Vec3::Z * 0.007, anchor, free];
        resolve(&skin, &mut points, &[], 0.004, |_, _| Vec3::ZERO);
        for p in &points[..2] {
            assert!(p.distance(anchor + Vec3::Z * 0.004) < 1e-6);
        }
        assert_eq!(points[2], free);
        assert_eq!(
            skin.nearest(anchor, -Vec3::Z, 0.02).correction(0.004),
            Vec3::ZERO
        );
    }

    #[test]
    fn a_protrusion_between_clear_vertices_lifts_the_face() {
        let skin = Skin::new(
            &[
                vec3(-0.003, -0.003, 0.),
                vec3(0.003, -0.003, 0.),
                vec3(0., 0.003, 0.),
            ],
            &[[0, 1, 2]],
        );
        let mut points = [
            vec3(-0.012, -0.008, -0.001),
            vec3(0.012, -0.008, -0.001),
            vec3(0., 0.016, -0.001),
        ];
        resolve(&skin, &mut points, &[[0, 1, 2]], 0.004, |_, _| Vec3::ZERO);
        assert!(points.iter().all(|p| p.z >= 0.003));
    }

    #[test]
    fn hierarchy_finds_nearest_face_independent_of_input_order() {
        let mut vertices = Vec::new();
        let mut faces = Vec::new();
        for i in (0..30).rev() {
            let a = Vec3::X * i as f32;
            let k = vertices.len();
            vertices.extend([a, a + Vec3::X * 0.5, a + Vec3::Y]);
            faces.push([k, k + 1, k + 2]);
        }
        let skin = Skin::new(&vertices, &faces);
        for i in 0..30 {
            let hit = skin.nearest(vec3(i as f32 + 0.1, 0.2, -0.005), Vec3::ZERO, 0.04);
            assert!(hit.correction(0.003).distance(Vec3::Z * 0.008) < 1e-5);
        }
    }
}
