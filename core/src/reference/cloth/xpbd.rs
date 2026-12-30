//! Static draping from a posed seed. The unposed cut supplies lengths
//! and masses. Hinges relax towards flat fabric. Rebuilding from the
//! seed makes edits independent of FPS.
use super::*;
use std::{cmp::Reverse, collections::BinaryHeap};

struct Edge {
    a: usize,
    b: usize,
    length: f32,
    alpha: f32,
    lambda: f32,
}

impl Edge {
    fn solve(&mut self, x: &mut [Vec3], w: &[f32]) {
        let (a, b) = (self.a, self.b);
        let d = x[b] - x[a];
        let len = d.length();
        if len < 1e-7 {
            return;
        }
        let dl = (self.length - len - self.alpha * self.lambda) / (w[a] + w[b] + self.alpha);
        self.lambda += dl;
        let push = d * (dl / len);
        x[a] -= push * w[a];
        x[b] += push * w[b];
    }
}

// Signed dihedral about a->b, with c and d opposite the shared edge.
// The two face normals are consistently oriented even for mirrored panels.
fn angle(e: Vec3, u: Vec3, v: Vec3) -> f32 {
    e.dot(u.cross(v)).atan2(e.length() * u.dot(v))
}
struct Fold {
    ids: [usize; 4],
    rest_angle: f32,
    limit: f32,
    alpha: f32,
    lambda: f32,
}
impl Fold {
    fn solve(&mut self, x: &mut [Vec3], w: &[f32]) {
        let [a, b, c, d] = self.ids;
        let e = x[b] - x[a];
        let r = x[c] - x[a];
        let s = x[d] - x[a];
        let u = e.cross(r);
        let v = s.cross(e);
        let l2 = e.length_squared();
        let uu = u.length_squared();
        let vv = v.length_squared();
        if l2 < 1e-10 || uu.min(vv) < 1e-8 * l2 {
            return;
        }
        // C(theta) is linear for small folds. At a tight bend a fabric
        // with finite gauge resists folding back through itself. Using
        // its derivative in the XPBD update keeps this branch continuous.
        let theta = angle(e, u, v);
        let excess = (theta.abs() - self.limit).max(0.);
        let err = theta - self.rest_angle + theta.signum() * (4. * excess * excess);
        let derivative = 1. + 8. * excess;
        let gc = u * (-l2.sqrt() / uu);
        let gd = v * (-l2.sqrt() / vv);
        let gb = -(gc * e.dot(r) + gd * e.dot(s)) / l2;
        let ga = -gb - gc - gd;
        let denom = w[a] * ga.length_squared()
            + w[b] * gb.length_squared()
            + w[c] * gc.length_squared()
            + w[d] * gd.length_squared();
        let dl = -(err + self.alpha * self.lambda) / (denom * derivative * derivative + self.alpha);
        self.lambda += dl;
        let dl = dl * derivative;
        x[a] += ga * (dl * w[a]);
        x[b] += gb * (dl * w[b]);
        x[c] += gc * (dl * w[c]);
        x[d] += gd * (dl * w[d]);
    }
}

// Weld seams exactly. Keep each side's own material coordinates while
// building the constraints, including at seams between disjoint patterns.
fn weld(nodes: &[Node], seams: &[[usize; 2]]) -> Vec<usize> {
    fn root(parent: &[usize], mut i: usize) -> usize {
        while parent[i] != i {
            i = parent[i];
        }
        i
    }
    let mut parent: Vec<_> = (0..nodes.len()).collect();
    for &[a, b] in seams {
        let (a, b) = (root(&parent, a), root(&parent, b));
        if nodes[b].pinned {
            parent[a] = b;
        } else {
            parent[b] = a;
        }
    }
    for i in 0..parent.len() {
        parent[i] = root(&parent, i);
    }
    parent
}

fn constraints(
    nodes: &[Node],
    triangles: &[[usize; 3]],
    parent: &[usize],
    g: Garment,
    dt: f32,
) -> (Vec<Edge>, Vec<Fold>) {
    let mut sides = Vec::with_capacity(triangles.len() * 3);
    for &[a, b, c] in triangles {
        for (a, b, c) in [(a, b, c), (b, c, a), (c, a, b)] {
            sides.push((a.min(b), a.max(b), c));
        }
    }
    sides.sort_unstable();
    let mut edges = Vec::with_capacity(sides.len() / 2);
    let mut folds = Vec::with_capacity(sides.len() / 2);
    let inv_dt2 = 1. / (dt * dt);
    let bending = inv_dt2 * 0.31
        / ((1. + 180. * g.stiffness.powi(3)) * (1. + 2.4 * g.thickness * g.thickness));
    let mut i = 0;
    while i < sides.len() {
        let (a, b, c) = sides[i];
        i += 1;
        let e = nodes[b].rest - nodes[a].rest;
        let len = e.length();
        if len < 1e-6 || parent[a] == parent[b] {
            continue;
        }
        let r = nodes[c].rest - nodes[a].rest;
        // A quad diagonal subtends a near-right angle on both sides.
        // Lower diagonal stiffness lets the weave shear under bias loads.
        let mut diagonal = false;
        if i < sides.len() && (sides[i].0, sides[i].1) == (a, b) {
            let d = sides[i].2;
            i += 1;
            let s = nodes[d].rest - nodes[a].rest;
            let u = e.cross(r);
            let v = s.cross(e);
            let h = u.length().min(v.length()) / len;
            if h > 1e-5 {
                diagonal = r.dot(r - e).abs() < 0.48 * u.length()
                    && s.dot(s - e).abs() < 0.48 * v.length();
                // Keep the signed dihedrals along the warp of the pressed
                // panel. This stores both mountain and valley directions
                // while allowing wind and contact to unfold each hinge.
                let pressed = g.pleats != 0
                    && (g.pieces().1 == Bottom::Skirt
                        || matches!(g.kind, GarmentKind::ShortDress | GarmentKind::LongDress))
                    && [a, b, c, d].iter().all(|&j| nodes[j].part == Part::Skirt)
                    && (b - a == g.pleats as usize * 4 || b - a == g.pleats as usize * 6);
                let rest_angle = if pressed {
                    angle(e, u, v).clamp(-1.32, 1.32)
                } else {
                    0.
                };
                folds.push(Fold {
                    ids: [a, b, c, d].map(|j| parent[j]),
                    rest_angle,
                    limit: 1.42 - (0.008 * g.thickness / h).min(0.68),
                    // Angular gradients scale with inverse triangle altitude.
                    alpha: if pressed {
                        bending.min(1.8 - 1.4 * g.stiffness)
                    } else {
                        bending
                    } / (h * h),
                    lambda: 0.,
                });
            }
        }
        edges.push(Edge {
            a: parent[a],
            b: parent[b],
            length: len,
            alpha: inv_dt2 * if diagonal { 0.00056 } else { 0.000002 },
            lambda: 0.,
        });
    }
    (edges, folds)
}

// Multi-source shortest paths on the sewn cloth. The straight distance to
// an attachment cannot exceed the length of a path through the fabric.
// This unilateral bound arrests long-range stretch without resisting sag.
fn limits(
    nodes: &[Node],
    edges: &[Edge],
    parent: &[usize],
) -> (Vec<(usize, f32)>, Vec<Vec<usize>>) {
    let mut adj = vec![Vec::new(); nodes.len()];
    for (k, e) in edges.iter().enumerate() {
        adj[e.a].push(k);
        adj[e.b].push(k);
    }
    let mut queue = BinaryHeap::new();
    let mut path = vec![(0, f32::INFINITY); nodes.len()];
    for (i, n) in nodes.iter().enumerate() {
        if n.pinned && parent[i] == i {
            path[i] = (i, 0.);
            queue.push(Reverse((0u32, i)));
        }
    }
    // Nonnegative distances have the same ordering as their IEEE bits.
    while let Some(Reverse((bits, i))) = queue.pop() {
        let (pin, len) = path[i];
        if len.to_bits() != bits {
            continue;
        }
        for &k in &adj[i] {
            let e = &edges[k];
            let j = if e.a == i { e.b } else { e.a };
            let next = len + e.length;
            if next < path[j].1 {
                path[j] = (pin, next);
                queue.push(Reverse((next.to_bits(), j)));
            }
        }
    }
    for (i, list) in adj.iter_mut().enumerate() {
        for k in list {
            let e = &edges[*k];
            *k = if e.a == i { e.b } else { e.a };
        }
    }
    (path, adj)
}

// Vertex/face contacts across panels and within folds. A reusable spatial
// hash stores vertices, so a wide triangle never needs its own allocation.
struct Contacts {
    gap: f32,
    heads: Vec<usize>,
    next: Vec<usize>,
    cells: Vec<[i32; 3]>,
}
impl Contacts {
    fn new(n: usize) -> Self {
        Self {
            gap: 0.005,
            heads: vec![usize::MAX; (n * 2).next_power_of_two()],
            next: vec![0; n],
            cells: vec![[0; 3]; n],
        }
    }
    fn bucket(&self, [i, j, k]: [i32; 3]) -> usize {
        ((i as usize).wrapping_mul(73856093)
            ^ (j as usize).wrapping_mul(19349663)
            ^ (k as usize).wrapping_mul(83492791))
            & (self.heads.len() - 1)
    }
    fn solve(
        &mut self,
        x: &mut [Vec3],
        old: &[Vec3],
        w: &[f32],
        faces: &[[usize; 3]],
        adj: &[Vec<usize>],
    ) {
        let gap = self.gap;
        let band = gap + 0.007;
        let cell = |p: Vec3| (p * 20.).floor().as_ivec3().to_array();
        self.heads.fill(usize::MAX);
        for (i, &p) in x.iter().enumerate() {
            if adj[i].is_empty() {
                continue;
            }
            let key = cell(p);
            let h = self.bucket(key);
            self.cells[i] = key;
            self.next[i] = self.heads[h];
            self.heads[h] = i;
        }
        for &[a, b, c] in faces {
            let base = x[a];
            let e = x[b] - base;
            let f = x[c] - base;
            let n = e.cross(f);
            let area = n.length_squared();
            if area < 1e-14 {
                continue;
            }
            let normal = n / area.sqrt();
            let lo = base.min(x[b]).min(x[c]) - Vec3::splat(band);
            let hi = base.max(x[b]).max(x[c]) + Vec3::splat(band);
            let low = cell(lo);
            let high = cell(hi);
            // Bound work for pathological input during an extreme pose edit.
            if (hi - lo).max_element() > 0.5 {
                continue;
            }
            for i in low[0]..=high[0] {
                for j in low[1]..=high[1] {
                    for k in low[2]..=high[2] {
                        let key = [i, j, k];
                        let mut next = self.heads[self.bucket(key)];
                        while next != usize::MAX {
                            let p = next;
                            next = self.next[p];
                            if p == a || p == b || p == c || self.cells[p] != key {
                                continue;
                            }
                            let r = x[p] - base;
                            let dist = r.dot(normal);
                            if dist.abs() >= band {
                                continue;
                            }
                            let u = r.cross(f).dot(n) / area;
                            let v = e.cross(r).dot(n) / area;
                            let t = 1. - u - v;
                            if u.min(v).min(t) < 0.
                                || adj[p].iter().any(|&q| q == a || q == b || q == c)
                            {
                                continue;
                            }
                            // Retain the previous side through small crossings.
                            let before =
                                (old[p] - old[a]).dot((old[b] - old[a]).cross(old[c] - old[a]));
                            let side = if before == 0. {
                                dist.signum()
                            } else {
                                before.signum()
                            };
                            let depth = gap - side * dist;
                            if depth <= 0. {
                                continue;
                            }
                            let mass = w[p] + t * t * w[a] + u * u * w[b] + v * v * w[c];
                            if mass < 1e-5 {
                                continue;
                            }
                            // A crossing can exceed one fabric thickness. A
                            // gap-sized correction would leave the point on
                            // the wrong side at the start of the next step.
                            let relative = (x[p] - old[p])
                                - (x[a] - old[a]) * t
                                - (x[b] - old[b]) * u
                                - (x[c] - old[c]) * v;
                            let slip = relative - normal * normal.dot(relative);
                            let friction = slip.clamp_length_max(0.16 * depth);
                            // A pinned vertex just grazing the far edge can
                            // leave a vanishing free barycentric weight.
                            let largest = w[p].max(t * w[a]).max(u * w[b]).max(v * w[c]);
                            let push =
                                (normal * (side * depth) - friction) / mass.max(0.65 * largest);
                            x[p] += push * w[p];
                            x[a] -= push * (t * w[a]);
                            x[b] -= push * (u * w[b]);
                            x[c] -= push * (v * w[c]);
                        }
                    }
                }
            }
        }
    }
}

pub(super) fn relax(
    nodes: &mut [Node],
    triangles: &[[usize; 3]],
    seams: &[[usize; 2]],
    spans: &[[usize; 2]],
    body: &body::Body,
    g: Garment,
    detail: bool,
) {
    simulate(
        nodes,
        triangles,
        seams,
        spans,
        |p, prev, part| body.project(p, prev, part),
        g,
        detail,
    );
}

// Edge lengths and bias shear preserve most area. Limit the remaining
// distortion at pinches to prevent sliver faces and folded-over cuffs.
fn preserve_area(x: &mut [Vec3], w: &[f32], [i, j, k]: [usize; 3], twice_rest: f32) {
    let normal = (x[j] - x[i]).cross(x[k] - x[i]);
    let area = normal.length();
    let bound = area.clamp(0.89 * twice_rest, 1.11 * twice_rest);
    if area == bound || area < 1e-10 {
        return;
    }
    let n = normal / area;
    let a = (x[j] - x[k]).cross(n);
    let b = (x[k] - x[i]).cross(n);
    let c = -a - b;
    let denom = w[i] * a.length_squared() + w[j] * b.length_squared() + w[k] * c.length_squared();
    let delta = 0.46 * (bound - area) / denom.max(1e-8);
    x[i] += a * (delta * w[i]);
    x[j] += b * (delta * w[j]);
    x[k] += c * (delta * w[k]);
}

// Lump each triangle's mass by corner angle. Alternating diagonals give
// grid vertices four or eight triangles, but the same integrated angle.
// Thus a square panel does not acquire a checkerboard of heavy particles.
fn masses(nodes: &[Node], triangles: &[[usize; 3]], parent: &[usize], areas: &[f32]) -> Vec<f32> {
    let mut mass = vec![0.; nodes.len()];
    for (&tri, &area) in triangles.iter().zip(areas) {
        let [a, b, c] = tri.map(|i| nodes[i].rest);
        let first = area.atan2((b - a).dot(c - a)) / std::f32::consts::PI;
        let second = area.atan2((a - b).dot(c - b)) / std::f32::consts::PI;
        for (i, fraction) in tri.into_iter().zip([first, second, 1. - first - second]) {
            mass[parent[i]] += area * fraction.max(0.);
        }
    }
    mass
}

// Two-sided pressure follows the current surface and reverses with
// crosswind. A smaller tangential drag still carries an edge-on cape.
fn wind_load(x: &[Vec3], faces: &[[usize; 3]], wind: f32, load: &mut [Vec3]) {
    load.fill(Vec3::ZERO);
    for &[a, b, c] in faces {
        let n = (x[b] - x[a]).cross(x[c] - x[a]);
        let area = n.length();
        if area < 1e-10 {
            continue;
        }
        let incidence = n.x / area;
        let pressure =
            (Vec3::X * (0.42 * area) + n * (1.18 * incidence * incidence.abs())) * (wind / 3.);
        for i in [a, b, c] {
            load[i] += pressure;
        }
    }
}

// The limb is threaded through each trouser section. At a deep bend the
// closest point on the two bones can abruptly switch from thigh to shin.
// Preserve the threading by limiting axial slip and crossing to the far
// side. These inequalities exert no force inside the available travel.
struct LegGuide {
    i: usize,
    axis: Vec3,
    radial: Vec3,
    free_inward: f32,
    slide: f32,
}
fn leg_guides(nodes: &[Node], g: Garment) -> Vec<LegGuide> {
    let mut guides = Vec::new();
    let mut start = 0;
    while start < nodes.len() {
        let n = nodes[start];
        let Part::Trouser(_) = n.part else {
            start += 1;
            continue;
        };
        let mut end = start + 1;
        // Level courses in the cut are circular sections of one leg.
        // The contoured crotch and the seat are deliberately left free.
        while end < nodes.len()
            && nodes[end].part == n.part
            && (nodes[end].rest.y - n.rest.y).abs() < 1e-6
        {
            end += 1;
        }
        let count = end - start;
        if count >= 8 {
            let ring = &nodes[start..end];
            let centre = ring.iter().map(|n| n.p).sum::<Vec3>() / count as f32;
            let diameter = |j: usize| ring[j].p - ring[j + count / 2].p;
            let axis = diameter(0).cross(diameter(count / 4)).normalize_or_zero();
            let cuff = end == nodes.len() || nodes[end].part != n.part;
            for (j, node) in ring.iter().enumerate() {
                let v = node.p - centre;
                let normal = v - axis * v.dot(axis);
                guides.push(LegGuide {
                    i: start + j,
                    axis,
                    radial: normal.normalize_or_zero(),
                    free_inward: normal.length() * 0.50,
                    slide: if cuff {
                        0.023 + 0.012 * g.looseness
                    } else {
                        0.038 + 0.023 * g.looseness
                    },
                });
            }
        }
        start = end;
    }
    guides
}
fn preserve_threading(guides: &[LegGuide], nodes: &[Node], x: &mut [Vec3]) {
    for guide in guides {
        let i = guide.i;
        let d = x[i] - nodes[i].p;
        let sliding = guide.axis.dot(d);
        x[i] += guide.axis * (sliding.clamp(-guide.slide, guide.slide) - sliding)
            + guide.radial * (-guide.free_inward - d.dot(guide.radial)).max(0.);
    }
}
fn simulate(
    nodes: &mut [Node],
    triangles: &[[usize; 3]],
    seams: &[[usize; 2]],
    spans: &[[usize; 2]],
    project: impl Fn(&mut Vec3, Vec3, Part),
    g: Garment,
    detail: bool,
) {
    let (steps, passes, dt) = if detail {
        (34, 3, 1. / 66.)
    } else {
        (12, 2, 1. / 42.)
    };
    let parent = weld(nodes, seams);
    let guides = leg_guides(nodes, g);
    let lengths: Vec<_> = spans
        .iter()
        .map(|&[i, j]| {
            (
                parent[i],
                parent[j],
                nodes[i].rest.distance(nodes[j].rest) * 1.065,
            )
        })
        .collect();
    let faces: Vec<_> = triangles.iter().map(|tri| tri.map(|i| parent[i])).collect();
    let areas: Vec<_> = triangles
        .iter()
        .map(|tri| {
            let [a, b, c] = tri.map(|i| nodes[i].rest);
            (b - a).cross(c - a).length()
        })
        .collect();
    let (mut edges, mut folds) = constraints(nodes, triangles, &parent, g, dt);
    let (path, adj) = limits(nodes, &edges, &parent);
    let mut contact = Contacts::new(nodes.len());
    contact.gap = 0.0025 + 0.010 * g.thickness;
    let mut x: Vec<_> = nodes.iter().map(|n| n.p).collect();
    let mut old = x.clone();
    let mass = masses(nodes, triangles, &parent, &areas);
    let mean = mass.iter().sum::<f32>() / mass.iter().filter(|&&m| m > 0.).count().max(1) as f32;
    let mut load = vec![Vec3::ZERO; nodes.len()];
    // Pressure is integrated by equal thirds, so use that same area
    // measure for its acceleration even at alternating diagonal vertices.
    let mut exposed = vec![0.; nodes.len()];
    if g.wind != 0. {
        for (face, &area) in faces.iter().zip(&areas) {
            for &i in face {
                exposed[i] += area / 3.;
            }
        }
    }
    let mut w = vec![0.; nodes.len()];
    let mut free = Vec::new();
    for (i, n) in nodes.iter().enumerate() {
        if !n.pinned && parent[i] == i {
            w[i] = if mass[i] > 0. {
                (mean / mass[i]).clamp(0.48, 2.4)
            } else {
                1.
            };
            free.push(i);
        }
    }
    let wind = g.wind * 13. / (0.91 + 0.48 * g.thickness);
    for step in 0..steps {
        if wind != 0. {
            wind_load(&x, &faces, wind, &mut load);
        }
        // Damp transients from first contact and remove momentum during
        // the last passes. No spring pulls free vertices back to the seed.
        let damping = if step == 1 {
            0.
        } else if step + 4 >= steps {
            0.52
        } else {
            0.91
        };
        for &i in &free {
            let motion = ((x[i] - old[i]) * damping).clamp_length_max(dt * 1.8);
            old[i] = x[i];
            let pressure = if wind == 0. {
                Vec3::ZERO
            } else {
                (load[i] / exposed[i].max(1e-9)).clamp_length_max(23.)
            };
            x[i] += motion + (pressure - Vec3::Y * 9.81) * (dt * dt);
        }
        for e in &mut edges {
            e.lambda = 0.;
        }
        for fold in &mut folds {
            fold.lambda = 0.;
        }
        for pass in 0..passes {
            for &(i, j, max) in &lengths {
                let delta = x[j] - x[i];
                let length = delta.length();
                if length > max && w[i] + w[j] > 0. {
                    let push = delta * ((length - max) * 0.68 / (length * (w[i] + w[j])));
                    x[i] += push * w[i];
                    x[j] -= push * w[j];
                }
            }
            for &i in &free {
                let (pin, len) = path[i];
                if len.is_finite() {
                    x[i] = x[pin] + (x[i] - x[pin]).clamp_length_max(len * 1.025);
                }
            }
            if (step + pass) % 2 == 0 {
                for e in &mut edges {
                    e.solve(&mut x, &w);
                }
                for fold in &mut folds {
                    fold.solve(&mut x, &w);
                }
            } else {
                for e in edges.iter_mut().rev() {
                    e.solve(&mut x, &w);
                }
                for fold in folds.iter_mut().rev() {
                    fold.solve(&mut x, &w);
                }
            }
            if pass + 1 == passes {
                for (&tri, &area) in faces.iter().zip(&areas) {
                    preserve_area(&mut x, &w, tri, area);
                }
                contact.solve(&mut x, &old, &w, &faces, &adj);
            }
            if pass + 1 == passes || (detail && pass == 0) {
                preserve_threading(&guides, nodes, &mut x);
                for &i in &free {
                    project(&mut x[i], old[i], nodes[i].part);
                    x[i].y = x[i].y.max(0.003);
                }
            }
        }
    }
    // The chords of a wide skirt can cut through a curved knee even when
    // every particle clears the body. Add virtual particles on edges and
    // faces, distributing their contact impulses to the sewn vertices.
    for _ in 0..if detail { 3 } else { 1 } {
        let mut contact_sample = |indices: &[usize]| {
            let mut mass = 0.;
            let mut centre = Vec3::ZERO;
            for &i in indices {
                mass += w[i];
                centre += x[i];
            }
            if mass == 0. {
                return;
            }
            centre /= indices.len() as f32;
            let mut p = centre;
            project(&mut p, centre, nodes[indices[0]].part);
            let push = (p - centre).clamp_length_max(0.007) * (indices.len() as f32 / mass);
            for &i in indices {
                x[i] += push * w[i];
            }
        };
        for edge in &edges {
            contact_sample(&[edge.a, edge.b]);
        }
        for tri in &faces {
            contact_sample(tri);
        }
        preserve_threading(&guides, nodes, &mut x);
        for &i in &free {
            let prev = x[i];
            project(&mut x[i], prev, nodes[i].part);
            x[i].y = x[i].y.max(0.003);
        }
    }
    for (i, n) in nodes.iter_mut().enumerate() {
        if !n.pinned {
            n.p = x[parent[i]];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bent_leg_section_allows_slack_but_cannot_invert_or_escape() {
        let nodes: Vec<_> = (0..16)
            .map(|i| {
                let (s, c) = (std::f32::consts::TAU * i as f32 / 16.).sin_cos();
                let rest = vec3(0.07 * s, -0.4, 0.07 * c);
                Node {
                    rest,
                    p: Quat::from_rotation_x(1.15) * rest,
                    pinned: false,
                    part: Part::Trouser(0),
                }
            })
            .collect();
        let limits = leg_guides(&nodes, Garment::default());
        assert_eq!(limits.len(), 16);
        let mut x: Vec<_> = nodes.iter().map(|n| n.p).collect();
        let guide = &limits[0];
        x[0] += guide.axis * 0.012 - guide.radial * 0.009;
        let free = x[0];
        preserve_threading(&limits, &nodes, &mut x);
        assert_eq!(free, x[0]);
        x[0] = nodes[0].p + guide.axis * 0.19 - guide.radial * 0.15;
        preserve_threading(&limits, &nodes, &mut x);
        let d = x[0] - nodes[0].p;
        assert!((d.dot(guide.axis) - guide.slide).abs() < 1e-5);
        assert!((d.dot(guide.radial) + guide.free_inward).abs() < 1e-5);
    }

    fn particle(p: Vec3, pinned: bool) -> Node {
        Node {
            rest: p,
            p,
            pinned,
            part: Part::Cape,
        }
    }

    #[test]
    fn sewn_sheet_sags_while_its_pins_and_contact_hold() {
        let sheet = |support: f32| {
            let mut nodes = Vec::new();
            let mut faces = Vec::new();
            let mut seams = Vec::new();
            for panel in 0..2 {
                for row in 0..8 {
                    for col in 0..4 {
                        let p = vec3((panel * 3 + col) as f32 * 0.03, 1., row as f32 * 0.03);
                        let i = nodes.len();
                        nodes.push(particle(p, row == 0));
                        if panel == 1 && col == 0 {
                            seams.push([i - 29, i]);
                        }
                        if row > 0 && col > 0 {
                            faces.extend([[i - 5, i - 4, i], [i - 5, i, i - 1]]);
                        }
                    }
                }
            }
            simulate(
                &mut nodes,
                &faces,
                &seams,
                &[],
                |p, _, _| p.y = p.y.max(support),
                Garment::default(),
                true,
            );
            for [a, b] in seams {
                assert_eq!(nodes[a].p, nodes[b].p);
            }
            for n in &nodes {
                if n.pinned {
                    assert_eq!(n.p, n.rest);
                }
                assert!(n.p.is_finite() && n.p.y >= support);
            }
            nodes[31].p
        };
        let hanging = sheet(0.);
        assert!(hanging.y < 0.95);
        assert!(sheet(0.99).y > hanging.y);
        assert_eq!(sheet(0.), hanging);
    }

    #[test]
    fn an_elastic_edge_resists_both_tension_and_compression() {
        for length in [0.01, 0.12] {
            let mut edge = Edge {
                a: 0,
                b: 1,
                length: 0.04,
                alpha: 0.01,
                lambda: 0.,
            };
            let mut x = [Vec3::ZERO, Vec3::X * length];
            edge.solve(&mut x, &[0., 1.]);
            assert_eq!(x[0], Vec3::ZERO);
            assert!((x[1].x - edge.length).abs() < 0.001);
            assert_ne!(edge.lambda, 0.);
        }
    }

    #[test]
    fn a_fold_resists_bending_to_either_side() {
        for sign in [-1., 1.] {
            let mut x = [Vec3::ZERO, Vec3::X, Vec3::Y, vec3(0., -1., sign * 0.5)];
            let mut fold = Fold {
                ids: [0, 1, 2, 3],
                rest_angle: 0.,
                limit: 1.4,
                alpha: 0.1,
                lambda: 0.,
            };
            fold.solve(&mut x, &[0., 0., 0., 1.]);
            assert!(x[3].z.abs() < 0.2);
        }
    }

    #[test]
    fn area_projection_controls_both_collapse_and_expansion() {
        for h in [0.02, 0.2] {
            let mut x = [Vec3::ZERO, Vec3::X * 0.1, Vec3::Y * h];
            preserve_area(&mut x, &[0., 0., 1.], [0, 1, 2], 0.01);
            assert!((x[2].y - 0.1).abs() < (h - 0.1).abs());
            assert_eq!(x[1], Vec3::X * 0.1);
        }
    }

    #[test]
    fn equal_area_grid_distributes_mass_independently_of_diagonal() {
        let nodes = [Vec3::ZERO, Vec3::X, Vec3::X + Vec3::Y, Vec3::Y].map(|p| particle(p, false));
        for faces in [[[0, 1, 2], [0, 2, 3]], [[0, 1, 3], [1, 2, 3]]] {
            let m = masses(&nodes, &faces, &[0, 1, 2, 3], &[1., 1.]);
            for weight in m {
                assert!((weight - 0.5).abs() < 1e-5);
            }
            let (edges, _) =
                constraints(&nodes, &faces, &[0, 1, 2, 3], Garment::default(), 1. / 66.);
            let warp = edges.iter().find(|e| e.length == 1.).unwrap();
            let bias = edges.iter().find(|e| e.length > 1.).unwrap();
            assert!(bias.alpha > 50. * warp.alpha);
        }
    }

    #[test]
    fn crosswind_catches_broadside_fabric_from_either_side() {
        let panel = [Vec3::ZERO, Vec3::Y, Vec3::Z];
        let mut load = [Vec3::ZERO; 3];
        wind_load(&panel, &[[0, 1, 2]], 1., &mut load);
        let pressure = load[0].x;
        wind_load(&panel, &[[0, 2, 1]], -1., &mut load);
        assert!((load[0].x + pressure).abs() < 1e-6);
        wind_load(&[Vec3::ZERO, Vec3::X, Vec3::Z], &[[0, 1, 2]], 1., &mut load);
        assert!(load[0].x > 0. && pressure > 3. * load[0].x);
    }

    #[test]
    fn non_adjacent_vertex_is_pushed_back_to_its_previous_side() {
        let mut x = [
            Vec3::ZERO,
            Vec3::X * 0.04,
            Vec3::Y * 0.04,
            vec3(0.01, 0.01, -0.009),
        ];
        let mut before = x;
        before[3].z = 0.008;
        let mut hash = Contacts::new(4);
        hash.solve(
            &mut x,
            &before,
            &[0., 0., 0., 1.],
            &[[0, 1, 2]],
            &[vec![1], vec![2], vec![0], vec![4]],
        );
        assert!((x[3].z - hash.gap).abs() < 1e-6);
    }
}
