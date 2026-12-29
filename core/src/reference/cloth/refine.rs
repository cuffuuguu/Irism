//! Reconstruct the continuous sewn surface and refine its curvature before
//! final contact. Shared edges have a single midpoint even along a seam.
use super::*;
use std::collections::HashMap;

struct Edge {
    mid: usize,
    opposite: usize,
    open: bool,
}

// A contact correction at a single refined vertex can exceed an entire
// stitch length in a pinch. Reapply unilateral strain limits from the
// original pattern, not from the already stretched, posed triangles.
fn limit_fold_strain(
    points: &mut [Vec3],
    faces: &[[usize; 3]],
    parts: &[Part],
    limits: &[(usize, [f32; 3])],
    body: &body::Body,
) {
    for _ in 0..6 {
        for &(parent, bound) in limits {
            // Corner triangle j has edges parallel to j, j+1, j+2 of the
            // parent cut. Together the three corners include every edge.
            for j in 0..3 {
                let tri = faces[4 * parent + j];
                for k in 0..3 {
                    let (a, b) = (tri[k], tri[(k + 1) % 3]);
                    let delta = points[b] - points[a];
                    let max = bound[(j + k) % 3];
                    if delta.length_squared() > max * max {
                        let step = delta * (0.5 * (1. - max / delta.length()));
                        points[a] += step;
                        points[b] -= step;
                    }
                }
            }
        }
        for (p, &part) in points.iter_mut().zip(parts) {
            if part == Part::Bodice {
                body.under_fold(p);
            }
        }
    }
}

pub(super) fn finish(
    nodes: Vec<Node>,
    mut faces: Vec<[usize; 3]>,
    seams: Vec<[usize; 2]>,
    mut trim: Vec<[bool; 3]>,
    body: &body::Body,
    detail: bool,
    (f, mut neckline, mut centreline): (&Figure, Vec<usize>, Vec<usize>),
) -> Panels {
    let mut limits = Vec::new();
    if detail && f.gesture == Gesture3::Fold {
        for (i, &tri) in faces.iter().enumerate() {
            if !matches!(nodes[tri[0]].part, Part::Bodice | Part::Sleeve(_)) {
                continue;
            }
            let bound = [0, 1, 2].map(|j| {
                let d = nodes[tri[j]].rest.distance(nodes[tri[(j + 1) % 3]].rest);
                // The new edge is half a stitch. Allow shear and a small
                // absolute tolerance for the curved subdivision stencil.
                0.65 * d + 0.0015
            });
            limits.push((i, bound));
        }
    }
    let mut parts = Vec::new();
    let mut points = Vec::new();
    let mut index: Vec<_> = (0..nodes.len()).collect();
    for [a, b] in seams {
        index[b] = a;
    }
    let mut unique = vec![usize::MAX; nodes.len()];
    for i in faces.iter_mut().flatten() {
        let a = index[*i];
        if unique[a] == usize::MAX {
            unique[a] = points.len();
            points.push(nodes[a].p);
            parts.push(nodes[a].part);
        }
        *i = unique[a];
    }
    for i in neckline.iter_mut().chain(centreline.iter_mut()) {
        *i = unique[index[*i]];
    }
    let mut lower: Vec<bool> = faces
        .iter()
        .map(|t| {
            t.iter()
                .all(|&i| matches!(parts[i], Part::Skirt | Part::Trouser(_)))
                && !matches!(
                    f.garment.kind,
                    GarmentKind::ShortDress | GarmentKind::LongDress
                )
        })
        .collect();
    if detail {
        let mut edges = HashMap::<(usize, usize), Edge>::with_capacity(faces.len() * 2);
        let mut neighbours = vec![(Vec3::ZERO, 0_u32); points.len()];
        let mut tris = Vec::with_capacity(faces.len() * 4);
        let mut bands = Vec::with_capacity(tris.capacity());
        for (&tri, &t) in faces.iter().zip(&trim) {
            let mut mid = [0; 3];
            let mut mask = [false; 3];
            for i in 0..3 {
                let (a, b, c) = (tri[i], tri[(i + 1) % 3], tri[(i + 2) % 3]);
                let key = (a.min(b), a.max(b));
                mask[i] = t[i] && t[(i + 1) % 3];
                mid[i] = if let Some(edge) = edges.get_mut(&key) {
                    // Loop subdivision stencil for an interior edge.
                    points[edge.mid] = (points[a] + points[b]) * 0.375
                        + (points[c] + points[edge.opposite]) * 0.125;
                    edge.open = false;
                    edge.mid
                } else {
                    let id = points.len();
                    points.push((points[a] + points[b]) * 0.5);
                    parts.push(parts[if parts[a] == parts[b] { a } else { c }]);
                    edges.insert(
                        key,
                        Edge {
                            mid: id,
                            opposite: c,
                            open: true,
                        },
                    );
                    for (i, j) in [(a, b), (b, a)] {
                        neighbours[i].0 += points[j];
                        neighbours[i].1 += 1;
                    }
                    id
                };
            }
            for i in 0..3 {
                let prev = (i + 2) % 3;
                tris.push([tri[i], mid[i], mid[prev]]);
                bands.push([t[i], mask[i], mask[prev]]);
            }
            tris.push(mid);
            bands.push(mask);
        }
        // Smooth the interior independently of the open edge curves.
        for (p, (sum, n)) in points.iter_mut().zip(neighbours) {
            if n >= 5 {
                *p = p.lerp(sum / (n as f32), 0.29);
            }
        }
        // Hem, neckline, cuffs and the outside of an open cape. Filter
        // along each boundary only. Using the interior neighbours here
        // would visibly shorten the cloth along its scalloped silhouette.
        let mut rim = Vec::new();
        for (&(a, b), edge) in &edges {
            if edge.open {
                rim.push((a, edge.mid));
                rim.push((edge.mid, b));
            }
        }
        rim.sort_unstable();
        let mut delta = vec![Vec3::ZERO; points.len()];
        for _ in 0..4 {
            for &(a, b) in &rim {
                let step = (points[b] - points[a]) * 0.245;
                delta[a] += step;
                delta[b] -= step;
            }
            for &(a, b) in &rim {
                points[a] += std::mem::take(&mut delta[a]);
                points[b] += std::mem::take(&mut delta[b]);
            }
        }
        let densify = |path: &[usize], closed: bool| {
            let mut result = Vec::with_capacity(path.len() * 2);
            for (i, &a) in path.iter().enumerate() {
                result.push(a);
                if closed || i + 1 < path.len() {
                    let b = path[(i + 1) % path.len()];
                    if let Some(edge) = edges.get(&(a.min(b), a.max(b))) {
                        result.push(edge.mid);
                    }
                }
            }
            result
        };
        neckline = densify(&neckline, true);
        centreline = densify(&centreline, false);
        lower = lower.into_iter().flat_map(|v| [v; 4]).collect();
        faces = tris;
        trim = bands;
        for (p, &part) in points.iter_mut().zip(&parts) {
            let prev = *p;
            body.project(p, prev, part);
        }
        surface::clear(f, &mut points, &faces, &parts);
        if !limits.is_empty() {
            limit_fold_strain(&mut points, &faces, &parts, &limits, body);
        }
    }
    surface::separate(f, &mut points, &faces, &parts, &lower, detail);
    let mut normals = vec![Vec3::ZERO; points.len()];
    for &[a, b, c] in &faces {
        let n = (points[b] - points[a]).cross(points[c] - points[a]);
        for i in [a, b, c] {
            normals[i] += n;
        }
    }
    Panels {
        points,
        normals,
        faces,
        trim,
        lower,
        centreline,
        neckline,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_contact_spike_cannot_stretch_the_subdivided_cuff() {
        let f = Figure::new(Pose::Stand, Gesture3::Fold);
        let body = body::Body::new(&f);
        let mut points = [
            Vec3::ZERO,
            Vec3::X * 0.02,
            Vec3::Y * 0.02,
            Vec3::X * 0.01,
            vec3(0.01, 0.01, 0.),
            Vec3::Y * 0.01,
        ];
        let parts = [Part::Sleeve(0); 6];
        let faces = [[0, 3, 5], [1, 4, 3], [2, 5, 4], [3, 4, 5]];
        let limits = [(0, [0.0145, 0.020, 0.0145])];
        let initial = points;
        limit_fold_strain(&mut points, &faces, &parts, &limits, &body);
        assert_eq!(points, initial);
        points[4].z += 0.06;
        limit_fold_strain(&mut points, &faces, &parts, &limits, &body);
        for face in faces {
            for k in 0..3 {
                assert!(points[face[k]].distance(points[face[(k + 1) % 3]]) < 0.022);
            }
        }
    }
}
