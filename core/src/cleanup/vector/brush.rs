//! A correction gesture is a swept disc, including single clicks and long
//! steps between tablet packets. Each affected span is visited only once.
use super::correct::Measure;
use super::*;
use glam::DVec2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VectorBrush {
    Thicken,
    Thin,
    Smooth,
    Sharpen,
    Erase,
}

const EPS: f64 = 1e-7;
type Interval = (f64, f64);

struct Run<'a> {
    lo: DVec2,
    hi: DVec2,
    points: &'a [[f32; 2]],
}

struct Stroke<'a> {
    runs: Vec<Run<'a>>,
    radius: f64,
    budget: usize,
}

fn xy(p: [f32; 2]) -> DVec2 {
    Vec2::from(p).as_dvec2()
}

// Find intervals where |offset + t * direction| <= r + t * dr. The cap
// compensation dr matters when a pressure taper meets a sparse eraser sweep.
fn solve(
    offset: DVec2,
    direction: DVec2,
    r: f64,
    dr: f64,
    (lo, hi): Interval,
    out: &mut impl FnMut(f64, f64),
) {
    let a = direction.length_squared() - dr * dr;
    let b = 2. * (offset.dot(direction) - r * dr);
    let c = offset.length_squared() - r * r;
    let mut bounds = [lo, hi, hi, hi];
    if a.abs() < 1e-12 {
        if b.abs() > 1e-12 {
            bounds[2] = (-c / b).clamp(lo, hi);
        }
    } else {
        let disc = b * b - 4. * a * c;
        if disc >= 0. {
            let q = -0.5 * (b + disc.sqrt().copysign(b));
            if q != 0. {
                bounds[2] = (q / a).clamp(lo, hi);
                bounds[3] = (c / q).clamp(lo, hi);
            }
        }
    }
    bounds.sort_unstable_by(f64::total_cmp);
    for section in bounds.windows(2) {
        let t = (section[0] + section[1]) * 0.5;
        if section[1] - section[0] > EPS && (a * t + b) * t + c <= 0. {
            out(section[0], section[1]);
        }
    }
}

fn intervals(
    edge: &[VectorNode],
    pen: &[[f32; 2]],
    radius: f64,
    caps: bool,
    mut out: impl FnMut(f64, f64),
) {
    let a = edge[0].pos().as_dvec2();
    let ab = edge[1].pos().as_dvec2() - a;
    let p = xy(pen[0]);
    let pq = xy(pen[1]) - p;
    let denom = pq.length_squared();
    let r = radius
        + if caps {
            f64::from(edge[0].width) * 0.5
        } else {
            0.
        };
    let dr = if caps {
        f64::from(edge[1].width - edge[0].width) * 0.5
    } else {
        0.
    };
    if denom < 1e-12 {
        solve(a - p, ab, r, dr, (0., 1.), &mut out);
        return;
    }
    // The closest point moves linearly on each of the three regions:
    // first cap, interior projection onto the pen segment, last cap.
    let u = (a - p).dot(pq) / denom;
    let du = ab.dot(pq) / denom;
    let mut limits = [0., 1., 1., 1.];
    if du.abs() > 1e-12 {
        limits[2] = (-u / du).clamp(0., 1.);
        limits[3] = ((1. - u) / du).clamp(0., 1.);
    }
    limits.sort_unstable_by(f64::total_cmp);
    for pair in limits.windows(2) {
        if pair[1] - pair[0] <= EPS {
            continue;
        }
        let v = u + du * (pair[0] + pair[1]) * 0.5;
        let (start, direction) = if v <= 0. {
            (a - p, ab)
        } else if v >= 1. {
            (a - p - pq, ab)
        } else {
            (a - p - pq * u, ab - pq * du)
        };
        solve(start, direction, r, dr, (pair[0], pair[1]), &mut out);
    }
}

impl<'a> Stroke<'a> {
    fn new(trace: &'a [[f32; 2]], radius: f32) -> Self {
        let mut runs = Vec::new();
        for i in (0..trace.len() - 1).step_by(16) {
            let points = &trace[i..(i + 17).min(trace.len())];
            let mut lo = xy(points[0]);
            let mut hi = lo;
            for &p in &points[1..] {
                lo = lo.min(xy(p));
                hi = hi.max(xy(p));
            }
            runs.push(Run { lo, hi, points });
        }
        Self {
            runs,
            radius: f64::from(radius),
            budget: 48_000_000,
        }
    }

    fn touched(&mut self, path: &VectorPath, erase: bool) -> Option<Vec<Interval>> {
        let mut ranges = Vec::new();
        for (i, edge) in path.nodes.windows(2).enumerate() {
            let a = edge[0].pos().as_dvec2();
            let b = edge[1].pos().as_dvec2();
            let cap = if erase {
                f64::from(edge[0].width.max(edge[1].width)) * 0.5
            } else {
                0.
            };
            let reach = DVec2::splat(self.radius + cap);
            let lo = a.min(b) - reach;
            let hi = a.max(b) + reach;
            self.budget = self.budget.checked_sub(self.runs.len())?;
            for run in &self.runs {
                if run.lo.cmpgt(hi).any() || run.hi.cmplt(lo).any() {
                    continue;
                }
                self.budget = self.budget.checked_sub(run.points.len())?;
                for pen in run.points.windows(2) {
                    intervals(edge, pen, self.radius, erase, |u, v| {
                        ranges.push((i as f64 + u, i as f64 + v));
                    });
                    if ranges.len() > 262_144 {
                        return None;
                    }
                }
            }
        }
        ranges.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let mut merged: Vec<Interval> = Vec::new();
        for (a, b) in ranges {
            if let Some(last) = merged.last_mut()
                && a <= last.1 + EPS
            {
                last.1 = last.1.max(b);
            } else {
                merged.push((a, b));
            }
        }
        Some(merged)
    }

    fn strength(&mut self, p: DVec2) -> f64 {
        let mut best = self.radius * self.radius;
        self.budget = self.budget.saturating_sub(self.runs.len());
        for run in &self.runs {
            if p.distance_squared(p.clamp(run.lo, run.hi)) >= best {
                continue;
            }
            self.budget = self.budget.saturating_sub(run.points.len());
            if self.budget == 0 {
                return 0.;
            }
            for pen in run.points.windows(2) {
                let a = xy(pen[0]);
                let ab = xy(pen[1]) - a;
                let t = ((p - a).dot(ab) / ab.length_squared().max(1e-12)).clamp(0., 1.);
                best = best.min(p.distance_squared(a + ab * t));
            }
        }
        (1. - best / (self.radius * self.radius)).powi(2)
    }

    fn adjust(
        &mut self,
        line: &Measure<'_>,
        affected: &[Interval],
        mode: VectorBrush,
    ) -> Option<Option<Vec<VectorNode>>> {
        let radius = self.radius;
        let coord = |v: f64| {
            let i = (v.floor() as usize).min(line.nodes.len() - 2);
            line.distance[i] + (line.distance[i + 1] - line.distance[i]) * (v - i as f64)
        };
        let mut extra = Vec::new();
        for &(a, b) in affected {
            let (l, r) = (coord(a), coord(b));
            let n = ((r - l) / (radius * 0.25)).ceil().max(2.) as usize;
            if n > MAX_POINTS {
                return None;
            }
            for k in 0..=n {
                let t = l + (r - l) * k as f64 / n as f64;
                let close = line.distance.partition_point(|&s| s < t - radius * 0.025);
                if line
                    .distance
                    .get(close)
                    .is_none_or(|s| *s > t + radius * 0.025)
                {
                    extra.push(t);
                }
            }
            if extra.len() > MAX_POINTS {
                return None;
            }
        }
        let mut changed = false;
        let out = line.resample(extra, |s, mut node| {
            let weight = self.strength(node.pos().as_dvec2());
            if weight < 1e-8 {
                return node;
            }
            let before = node;
            match mode {
                VectorBrush::Thicken | VectorBrush::Thin => {
                    let mut factor = 1. + weight as f32 * 0.5;
                    if mode == VectorBrush::Thin {
                        factor = 1. / factor;
                    }
                    node.width = (node.width * factor).clamp(0.01, 4096.);
                }
                VectorBrush::Smooth | VectorBrush::Sharpen => {
                    let reach = if line.closed {
                        (radius * 0.5).min(line.total * 0.125)
                    } else {
                        (radius * 0.5).min(s).min(line.total - s)
                    };
                    let a = line.sample(s - reach).pos();
                    let b = line.sample(s + reach).pos();
                    let delta = (a + b) * 0.5 - node.pos();
                    if delta.length_squared() > 1e-8 {
                        let amount = if mode == VectorBrush::Smooth {
                            0.65
                        } else {
                            -0.35
                        };
                        node.point = (node.pos() + delta * (amount * weight as f32)).to_array();
                    }
                }
                VectorBrush::Erase => unreachable!(),
            }
            changed |= node != before;
            node
        })?;
        if self.budget == 0 {
            return None;
        }
        Some(changed.then_some(out))
    }
}

fn fragments(path: &VectorPath, intervals: &[Interval], closed: bool) -> Vec<Vec<VectorNode>> {
    let mut pieces = Vec::new();
    let end = (path.nodes.len() - 1) as f64;
    let mut start = 0.;
    for &(a, b) in intervals {
        if a - start > EPS {
            pieces.push(sweep::section(path, start, a));
        }
        start = b;
    }
    if end - start > EPS {
        let mut last = sweep::section(path, start, end);
        if closed && intervals[0].0 > EPS && !pieces.is_empty() {
            last.extend(pieces[0].iter().skip(1));
            pieces[0] = last;
        } else {
            pieces.push(last);
        }
    }
    pieces
}

impl VectorDrawing {
    pub(super) fn brush(
        &mut self,
        mode: VectorBrush,
        mut trace: Vec<[f32; 2]>,
        radius: f32,
    ) -> Option<Vec<Replacement>> {
        if !(1..=MAX_POINTS).contains(&trace.len())
            || !(0.1..=4096.).contains(&radius)
            || !trace.iter().flatten().all(|x| x.abs() <= 1_000_000.)
        {
            return None;
        }
        if trace.len() == 1 {
            trace.push(trace[0]);
        }
        let mut stroke = Stroke::new(&trace, radius);
        let mut next = Self { grain_origin: self.grain_origin, ..Self::default() };
        let mut changes = Vec::new();
        for (i, p) in self.paths.iter().enumerate() {
            let start = next.paths.len();
            let hits = stroke.touched(p, mode == VectorBrush::Erase)?;
            if !hits.is_empty() && self.curved_paths.contains(&i) {
                // Chords are not the original imported Bezier handles.
                return None;
            }
            if !hits.is_empty() && mode == VectorBrush::Erase {
                let pieces = fragments(p, &hits, self.is_closed(i));
                if start + pieces.len() > 4096 {
                    return None;
                }
                for nodes in pieces {
                    next.set_tip(next.paths.len(), self.tip(i));
                    next.paths.push(Arc::new(VectorPath {
                        nodes,
                        color: p.color,
                    }));
                }
                changes.push((i, start..next.paths.len()));
                continue;
            }
            next.set_tip(start, self.tip(i));
            if self.is_closed(i) {
                next.closed_paths.insert(start);
            }
            if self.curved_paths.contains(&i) {
                next.curved_paths.insert(start);
            }
            if !hits.is_empty()
                && let Some(line) = Measure::new(&p.nodes, self.is_closed(i))
                && let Some(nodes) = stroke.adjust(&line, &hits, mode)?
            {
                next.paths.push(Arc::new(VectorPath {
                    nodes,
                    color: p.color,
                }));
                changes.push((i, start..start + 1));
            } else {
                next.paths.push(p.clone());
            }
        }
        if changes.is_empty() || !next.valid() {
            return None;
        }
        *self = next;
        Some(changes)
    }
}
