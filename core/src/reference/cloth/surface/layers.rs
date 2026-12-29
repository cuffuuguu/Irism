//! One-sided contact for two independently sewn garments. A shirt is free
//! to slide over the waistband, including where a seated lap turns upward.
//! The inner garment is fixed only during this final surface pass.
use super::*;

fn segment_intersects(node: &Bounds, p: Vec3, q: Vec3) -> bool {
    node.lo.cmple(p.max(q)).all() && node.hi.cmpge(p.min(q)).all()
}

impl Skin {
    // The nearest Euclidean point may be on the wrong side of a fold, or
    // just underneath a belt edge. Trace toward the OUTSIDE of the cut and
    // select the last facing intersection, with a finite search corridor.
    fn last_layer(&self, i: usize, p: Vec3, dir: Vec3, range: f32, farthest: &mut f32) {
        let b = &self.bounds[i];
        if !segment_intersects(b, p + dir * *farthest, p + dir * range) {
            return;
        }
        let [a, c] = b.pair;
        if !b.leaf {
            self.last_layer(a, p, dir, range, farthest);
            self.last_layer(c, p, dir, range, farthest);
            return;
        }
        for t in &self.tris[a..c] {
            let cos = t.normal.dot(dir);
            if cos < 0.12 {
                continue;
            }
            let distance = (t.a - p).dot(t.normal) / cos;
            if distance <= *farthest || distance > range {
                continue;
            }
            let q = p + dir * distance;
            if (t.b - t.a).cross(q - t.a).dot(t.normal) >= -1e-8
                && (t.c - t.b).cross(q - t.b).dot(t.normal) >= -1e-8
                && (t.a - t.c).cross(q - t.c).dot(t.normal) >= -1e-8
            {
                *farthest = distance;
            }
        }
    }
    fn lift(&self, p: Vec3, dir: Vec3, gap: f32) -> Vec3 {
        if self.bounds.is_empty() || self.bounds[0].distance2(p) > 0.081 * 0.081 {
            return Vec3::ZERO;
        }
        let mut t = -gap;
        self.last_layer(0, p, dir, 0.078, &mut t);
        let geometric = dir * (t + gap);
        // Maintain clearance for grazing contact and at an open waistband.
        let close = self.nearest(p, dir, 0.024);
        let side = close.offset.dot(close.normal);
        if close.distance2 > gap * gap && side >= -0.2 * close.distance2.sqrt() {
            return geometric;
        }
        let mut local = close.normal * (gap - side).max(0.);
        if local.dot(dir) < 0. {
            local = Vec3::ZERO;
        }
        if local.length_squared() > geometric.length_squared() {
            local
        } else {
            geometric
        }
    }
}

pub(in crate::reference::cloth) fn separate(
    f: &Figure,
    points: &mut [Vec3],
    faces: &[[usize; 3]],
    parts: &[Part],
    lower: &[bool],
    detail: bool,
) {
    if f.garment.bottom == Bottom::Off {
        return;
    }
    let [hip, chest] = [Joint::Pelvis, Joint::Chest].map(|j| f[j]);
    let basis = f.axes();
    let up = (chest - hip).try_normalize().unwrap_or(basis * Vec3::Y);
    let front = basis * Vec3::Z;
    let knees = (f[Joint::KneeL] + f[Joint::KneeR]) * 0.5;
    let flex = (knees - hip).normalize_or_zero().dot(front).clamp(0., 1.);
    let radius = |p: Vec3| {
        let radial = (p - hip)
            .reject_from_normalized(up)
            .try_normalize()
            .unwrap_or(front);
        // At the lap in a flexed posture the outer layer moves upward.
        let rise = flex * radial.dot(front).max(0.) * 1.6;
        (radial + up * rise).normalize_or_zero()
    };
    let inner: Vec<_> = faces
        .iter()
        .zip(lower)
        .filter_map(|(&tri, &is_lower)| is_lower.then_some(tri))
        .collect();
    let outer: Vec<_> = faces
        .iter()
        .copied()
        .filter(|tri| tri.iter().all(|&i| parts[i] == Part::Bodice))
        .collect();
    if inner.is_empty() || outer.is_empty() {
        return;
    }
    let obstacle = Skin::new(points, &inner);
    let gap = 0.0045 + f.garment.thickness * 0.008;
    let mut indices = Vec::new();
    let mut map = vec![usize::MAX; points.len()];
    for &i in outer.iter().flatten() {
        if map[i] == usize::MAX {
            map[i] = indices.len();
            indices.push(i);
        }
    }
    let mut pushes = vec![Vec3::ZERO; indices.len()];
    let mut neighbours = vec![(Vec3::ZERO, 0u32); indices.len()];
    for iter in 0..if detail { 4 } else { 2 } {
        for (&i, push) in indices.iter().zip(&mut pushes) {
            let p = points[i];
            *push = obstacle.lift(p, radius(p), gap);
        }
        if iter >= 1 {
            for &tri in &outer {
                let [a, b, c] = tri.map(|i| points[i]);
                let mut check = |p: Vec3, which: &[usize]| {
                    let q = obstacle.lift(p, radius(p), gap * 0.83);
                    for &j in which {
                        let push = &mut pushes[map[j]];
                        if q.length_squared() > push.length_squared() {
                            *push = q;
                        }
                    }
                };
                check((a + b + c) / 3., &tri);
                for j in 0..3 {
                    let i = tri[j];
                    let k = tri[(j + 1) % 3];
                    if i < k {
                        check((points[i] + points[k]) * 0.5, &[i, k]);
                    }
                }
            }
        }
        // Spread an outward reaction on the material graph. Average only the
        // impulse, never the positions, so dry creases away from contact stay.
        neighbours.fill((Vec3::ZERO, 0));
        for &tri in &outer {
            let [a, b, c] = tri.map(|v| map[v]);
            for (i, j, k) in [(a, b, c), (b, c, a), (c, a, b)] {
                neighbours[i].0 += pushes[j] + pushes[k];
                neighbours[i].1 += 2;
            }
        }
        for (j, &i) in indices.iter().enumerate() {
            let (sum, n) = neighbours[j];
            let smooth = sum * (0.68 / n.max(1) as f32);
            let correction = if smooth.length_squared() > pushes[j].length_squared() {
                smooth
            } else {
                pushes[j]
            };
            points[i] += correction.clamp_length_max(if iter == 0 { 0.040 } else { 0.021 });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn facing_layers_select_outer_fold_without_dragging_the_air_gap() {
        let vertices = [0., 0.016]
            .into_iter()
            .flat_map(|z| {
                [
                    vec3(-0.15, -0.15, z),
                    vec3(0.15, -0.15, z),
                    vec3(0., 0.15, z),
                ]
            })
            .collect::<Vec<_>>();
        let skin = Skin::new(&vertices, &[[0, 1, 2], [3, 4, 5]]);
        let p = Vec3::Z * (-0.007);
        let lifted = p + skin.lift(p, Vec3::Z, 0.005);
        assert!((lifted.z - 0.021).abs() < 1e-6);
        assert_eq!(skin.lift(Vec3::Z * 0.032, Vec3::Z, 0.005), Vec3::ZERO);
        assert_eq!(skin.lift(Vec3::X * 0.3, Vec3::Z, 0.005), Vec3::ZERO);
    }
}
