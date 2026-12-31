//! A regular material grid mapped to editable destination knots. The smooth
//! mode samples a tensor Catmull–Rom surface. Inverting convex bilinear
//! patches keeps adjacent cells continuous, with no diagonal fold or cracks.
use super::*;
use glam::DVec2 as V;
const LIMIT: usize = 12;
#[derive(Clone, Debug, PartialEq)]
pub struct MeshGrid {
    bounds: [usize; 4],
    cols: usize,
    rows: usize,
    knots: Vec<[f64; 2]>,
    pub smooth: bool,
}
impl MeshGrid {
    pub fn new(bounds: [usize; 4], cols: usize, rows: usize) -> Option<Self> {
        let [l, t, r, b] = bounds;
        if l >= r
            || t >= b
            || r > MAX_DIM
            || b > MAX_DIM
            || !(2..=LIMIT).contains(&cols)
            || !(2..=LIMIT).contains(&rows)
        {
            return None;
        }
        let mut knots = Vec::with_capacity(cols * rows);
        for y in 0..rows {
            for x in 0..cols {
                knots.push([
                    l as f64 + (r - l) as f64 * x as f64 / (cols - 1) as f64,
                    t as f64 + (b - t) as f64 * y as f64 / (rows - 1) as f64,
                ]);
            }
        }
        Some(Self {
            bounds,
            cols,
            rows,
            knots,
            smooth: true,
        })
    }
    pub fn bounds(&self) -> [usize; 4] {
        self.bounds
    }
    pub fn dimensions(&self) -> [usize; 2] {
        [self.cols, self.rows]
    }
    pub fn knots(&self) -> &[[f64; 2]] {
        &self.knots
    }
    pub fn set(&mut self, i: usize, p: [f64; 2]) -> bool {
        if i >= self.knots.len() || !p.into_iter().all(|v| v.abs() < 1e6) {
            return false;
        }
        self.knots[i] = p;
        true
    }
    pub fn reset(&mut self) {
        let smooth = self.smooth;
        *self = Self::new(self.bounds, self.cols, self.rows).unwrap();
        self.smooth = smooth;
    }
    pub fn changed(&self) -> bool {
        let base = Self::new(self.bounds, self.cols, self.rows).unwrap();
        self.knots
            .iter()
            .zip(base.knots)
            .any(|(p, q)| (p[0] - q[0]).abs().max((p[1] - q[1]).abs()) > 1e-7)
    }
    pub fn remesh(&self, cols: usize, rows: usize) -> Option<Self> {
        let mut next = Self::new(self.bounds, cols, rows)?;
        next.smooth = self.smooth;
        for p in &mut next.knots {
            *p = self.point(*p);
        }
        next.prepare()?;
        Some(next)
    }
    fn eval(&self, u: f64, v: f64) -> V {
        let axis = |t: f64, n: usize| (t.floor().max(0.) as usize).min(n - 2);
        let (x, y) = (axis(u, self.cols), axis(v, self.rows));
        let interp = |i: usize, n: usize, t: f64, get: &dyn Fn(usize) -> V| {
            let (a, b) = (get(i), get(i + 1));
            if !self.smooth || n == 2 || t == 0. || t == 1. {
                return a.lerp(b, t);
            }
            let before = if i == 0 { a * 2. - b } else { get(i - 1) };
            let after = if i + 2 >= n { b * 2. - a } else { get(i + 2) };
            let m = (b - before) * 0.5;
            let q = (after - a) * 0.5;
            a + t * (m + t * (3. * (b - a) - 2. * m - q + t * (2. * (a - b) + m + q)))
        };
        interp(y, self.rows, v - y as f64, &|j| {
            interp(x, self.cols, u - x as f64, &|i| {
                V::from(self.knots[j * self.cols + i])
            })
        })
    }
    pub fn point(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        let [l, t, r, b] = self.bounds.map(|p| p as f64);
        let point = V::new(x, y);
        let p = point.clamp(V::new(l, t), V::new(r, b));
        (self.eval(
            (p.x - l) * (self.cols - 1) as f64 / (r - l),
            (p.y - t) * (self.rows - 1) as f64 / (b - t),
        ) + point
            - p)
            .to_array()
    }
    pub fn prepare(&self) -> Option<MeshWarp> {
        MeshWarp::new(self)
    }
}
#[derive(Clone, Copy)]
struct Patch {
    a: V,
    b: V,
    c: V,
    d: V,
    lo: V,
    hi: V,
    origin: V,
}
impl Patch {
    fn invert(&self, p: V) -> Option<V> {
        const TOL: f64 = 1e-7;
        if p.x < self.lo.x - TOL
            || p.y < self.lo.y - TOL
            || p.x > self.hi.x + TOL
            || p.y > self.hi.y + TOL
        {
            return None;
        }
        let q = p - self.a;
        let det = self.b.perp_dot(self.c);
        let sign = det.signum();
        let a = -self.b.perp_dot(self.d) * sign;
        let b = q.perp_dot(self.d) * sign - det.abs();
        let c = q.perp_dot(self.c) * sign;
        let disc = b * b - 4. * a * c;
        if disc < 0. {
            return None;
        }
        // Choose the root with the orientation of this patch. Rationalise
        // the numerator near the affine limit to avoid subtractive loss.
        let u = if b <= 0. {
            2. * c / (-b + disc.sqrt())
        } else {
            (-b - disc.sqrt()) / (2. * a)
        };
        if !(-TOL..=1. + TOL).contains(&u) {
            return None;
        }
        let dy = self.c + self.d * u;
        let v = (q - self.b * u).dot(dy) / dy.length_squared();
        if !(-TOL..=1. + TOL).contains(&v) {
            return None;
        }
        Some(V::new(u, v).clamp(V::ZERO, V::ONE))
    }
}
/// Built once for a proposed edit, then shared by all masks, paint and
/// preview tiles. Invalid folds never replace the last valid proposal.
pub struct MeshWarp {
    grid: MeshGrid,
    lo: V,
    hi: V,
    step: V,
    bin_scale: V,
    bins: Vec<Vec<usize>>,
    side: usize,
    patches: Vec<Patch>,
}
fn boundary_ok(points: &[V]) -> bool {
    let n = points.len();
    for i in 0..n {
        let a = points[i];
        let b = points[(i + 1) % n];
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            let c = points[j];
            let d = points[(j + 1) % n];
            if a.min(b).cmpgt(c.max(d)).any() || c.min(d).cmpgt(a.max(b)).any() {
                continue;
            }
            let side = |x: V, y: V, z: V| (y - x).perp_dot(z - x);
            if side(a, b, c) * side(a, b, d) <= 0. && side(c, d, a) * side(c, d, b) <= 0. {
                return false;
            }
        }
    }
    true
}
impl MeshWarp {
    pub fn grid(&self) -> &MeshGrid {
        &self.grid
    }
    fn new(g: &MeshGrid) -> Option<Self> {
        let [l, t, r, b] = g.bounds.map(|v| v as f64);
        let sub = if g.smooth {
            (((r - l) / (g.cols - 1) as f64)
                .max((b - t) / (g.rows - 1) as f64)
                .sqrt()
                .ceil() as usize)
                .clamp(5, 18)
        } else {
            1
        };
        let nx = (g.cols - 1) * sub;
        let ny = (g.rows - 1) * sub;
        let step = V::new((r - l) / nx as f64, (b - t) / ny as f64);
        let mut p = Vec::with_capacity((nx + 1) * (ny + 1));
        let mut lo = V::splat(f64::INFINITY);
        let mut hi = V::splat(f64::NEG_INFINITY);
        for y in 0..=ny {
            for x in 0..=nx {
                let a = g.eval(x as f64 / sub as f64, y as f64 / sub as f64);
                if !a.is_finite() || a.abs().max_element() > 1e6 {
                    return None;
                }
                lo = lo.min(a);
                hi = hi.max(a);
                p.push(a);
            }
        }
        let at = |x: usize, y: usize| p[y * (nx + 1) + x];
        let mut perimeter = Vec::with_capacity(2 * (nx + ny));
        perimeter.extend((0..nx).map(|x| at(x, 0)));
        perimeter.extend((0..ny).map(|y| at(nx, y)));
        perimeter.extend((1..=nx).rev().map(|x| at(x, ny)));
        perimeter.extend((1..=ny).rev().map(|y| at(0, y)));
        if !boundary_ok(&perimeter) || (hi - lo).min_element() <= 1e-6 {
            return None;
        }
        let side = nx.max(ny).clamp(4, 96);
        let bin_scale = side as f64 / (hi - lo);
        let mut map = Self {
            grid: g.clone(),
            lo,
            hi,
            step,
            bin_scale,
            side,
            bins: vec![vec![]; side * side],
            patches: Vec::with_capacity(nx * ny),
        };
        let mut winding = 0.;
        let mut refs = 0usize;
        for y in 0..ny {
            for x in 0..nx {
                let a = at(x, y);
                let b = at(x + 1, y);
                let c = at(x, y + 1);
                let d = at(x + 1, y + 1);
                let patch = Patch {
                    a,
                    b: b - a,
                    c: c - a,
                    d: d - b - c + a,
                    lo: a.min(b).min(c).min(d),
                    hi: a.max(b).max(c).max(d),
                    origin: V::new(l + x as f64 * step.x, t + y as f64 * step.y),
                };
                for du in [b - a, d - c] {
                    for dv in [c - a, d - b] {
                        let j = du.perp_dot(dv);
                        if winding == 0. {
                            winding = j.signum();
                        }
                        if j * winding <= 1e-7 * step.x * step.y {
                            return None;
                        }
                    }
                }
                let p0 = map.bin(patch.lo);
                let p1 = map.bin(patch.hi);
                refs += (1 + p1[1] - p0[1]) * (1 + p1[0] - p0[0]);
                if refs > 1_000_000 {
                    return None;
                }
                for j in p0[1]..=p1[1] {
                    for i in p0[0]..=p1[0] {
                        map.bins[j * side + i].push(map.patches.len());
                    }
                }
                map.patches.push(patch);
            }
        }
        Some(map)
    }
    fn bin(&self, p: V) -> [usize; 2] {
        ((p - self.lo) * self.bin_scale)
            .to_array()
            .map(|u| (u as usize).min(self.side - 1))
    }
    pub fn inverse(&self, p: [f64; 2]) -> Option<[f64; 2]> {
        let p = V::from(p);
        if !p.is_finite() || p.cmplt(self.lo).any() || p.cmpgt(self.hi).any() {
            return None;
        }
        let [x, y] = self.bin(p);
        for &i in &self.bins[y * self.side + x] {
            let patch = &self.patches[i];
            if let Some(uv) = patch.invert(p) {
                return Some((patch.origin + self.step * uv).to_array());
            }
        }
        None
    }
    pub(super) fn bounds(&self, w: usize, h: usize) -> [usize; 4] {
        [
            self.lo.x.floor() as usize,
            self.lo.y.floor() as usize,
            (self.hi.x.ceil() as usize).min(w),
            (self.hi.y.ceil() as usize).min(h),
        ]
    }
    pub(super) fn signed_bounds(&self) -> [i64; 4] {
        [
            self.lo.x.floor() as i64,
            self.lo.y.floor() as i64,
            self.hi.x.ceil() as i64,
            self.hi.y.ceil() as i64,
        ]
    }
}
