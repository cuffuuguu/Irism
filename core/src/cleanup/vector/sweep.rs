//! Resolve eraser contact and every intersection on the original paths.
//! Splitting during the drag could make a second pass erase a newly exposed
//! interval, or remove a crossing needed to trim the next stroke.
use super::*;
use glam::DVec2;

const EPS: f64 = 1e-6;
const BLOCK: usize = 32;

struct Run<'a> {
    lo: Vec2,
    hi: Vec2,
    path: usize,
    start: usize,
    nodes: &'a [VectorNode],
}

fn crossing(a: DVec2, r: DVec2, b: DVec2, s: DVec2) -> Option<f64> {
    let det = r.perp_dot(s);
    if det.abs() < 1e-10 {
        return None;
    }
    let t = (b - a).perp_dot(s) / det;
    let u = (b - a).perp_dot(r) / det;
    ((0.0..=1.).contains(&u) && (0.0..=1.).contains(&t)).then_some(t)
}

// A long pointer step is a segment, not two isolated dabs. For a near
// miss, the shortest gap is from an endpoint to the opposite segment.
fn contact(edge: &[VectorNode], from: Vec2, to: Vec2, radius: f32) -> Option<f64> {
    let a = edge[0].pos().as_dvec2();
    let b = from.as_dvec2();
    let r = edge[1].pos().as_dvec2() - a;
    let s = to.as_dvec2() - b;
    if let Some(t) = crossing(a, r, b, s) {
        return Some(t);
    }
    let project = |point: DVec2, dir: DVec2| {
        (point.dot(dir) / dir.length_squared().max(1e-12)).clamp(0., 1.)
    };
    let mut nearest = None;
    let mut best = f64::INFINITY;
    for t in [project(b - a, r), project(b + s - a, r), 0., 1.] {
        let delta = a + t * r - b;
        let gap = (delta - s * project(delta, s)).length_squared();
        let width = edge[0].width + (edge[1].width - edge[0].width) * t as f32;
        if gap <= f64::from(radius + width * 0.5).powi(2) && gap < best {
            nearest = Some(t);
            best = gap;
        }
    }
    nearest
}

fn sweep_hits(
    path: &VectorPath,
    trace: &[[f32; 2]],
    radius: f32,
    budget: &mut usize,
) -> Option<Vec<f64>> {
    let mut hits = Vec::new();
    for start in (0..path.nodes.len() - 1).step_by(BLOCK) {
        let run = &path.nodes[start..(start + BLOCK + 1).min(path.nodes.len())];
        let mut lo = Vec2::splat(f32::INFINITY);
        let mut hi = Vec2::splat(f32::NEG_INFINITY);
        for n in run {
            let reach = Vec2::splat(radius + n.width * 0.5);
            lo = lo.min(n.pos() - reach);
            hi = hi.max(n.pos() + reach);
        }
        *budget = budget.checked_sub(trace.len())?;
        for step in trace.windows(2) {
            let (a, b) = (Vec2::from(step[0]), Vec2::from(step[1]));
            if a == b || a.min(b).cmpgt(hi).any() || a.max(b).cmplt(lo).any() {
                continue;
            }
            *budget = budget.checked_sub(run.len() - 1)?;
            for (j, edge) in run.windows(2).enumerate() {
                if let Some(t) = contact(edge, a, b, radius) {
                    if hits.len() >= 262_144 {
                        return None;
                    }
                    hits.push((start + j) as f64 + t);
                }
            }
        }
    }
    Some(hits)
}

fn crossings(
    index: usize,
    path: &VectorPath,
    closed: bool,
    runs: &[Run<'_>],
    budget: &mut usize,
) -> Option<Vec<f64>> {
    let end = path.nodes.len() - 1;
    let mut cuts = Vec::new();
    for (i, edge) in path.nodes.windows(2).enumerate() {
        let lo = edge[0].pos().min(edge[1].pos());
        let hi = edge[0].pos().max(edge[1].pos());
        let a = edge[0].pos().as_dvec2();
        let r = edge[1].pos().as_dvec2() - a;
        *budget = budget.checked_sub(runs.len())?;
        for run in runs {
            if lo.cmpgt(run.hi).any() || hi.cmplt(run.lo).any() {
                continue;
            }
            *budget = budget.checked_sub(run.nodes.len() - 1)?;
            for (j, other) in run.nodes.windows(2).enumerate() {
                let gap = i.abs_diff(run.start + j);
                if index == run.path && (gap <= 1 || closed && gap == end - 1) {
                    continue;
                }
                let b = other[0].pos().as_dvec2();
                if let Some(t) = crossing(a, r, b, other[1].pos().as_dvec2() - b) {
                    if cuts.len() >= 262_144 {
                        return None;
                    }
                    cuts.push(i as f64 + t);
                }
            }
        }
    }
    cuts.sort_unstable_by(f64::total_cmp);
    cuts.dedup_by(|a, b| (*a - *b).abs() < EPS);
    Some(cuts)
}

pub(super) fn section(path: &VectorPath, lo: f64, hi: f64) -> Vec<VectorNode> {
    let sample = |v: f64| {
        let i = v.floor() as usize;
        let a = path.nodes[i];
        if v.fract() == 0. {
            return a;
        }
        // Keep the crossing in double precision until the final coordinate.
        // Rounding t first can move a cut to the next pixel on a long line.
        let b = path.nodes[i + 1];
        let t = v.fract();
        VectorNode {
            point: a.pos().as_dvec2().lerp(b.pos().as_dvec2(), t).as_vec2().to_array(),
            width: (f64::from(a.width) + (f64::from(b.width) - f64::from(a.width)) * t) as f32,
        }
    };
    let mut nodes = vec![sample(lo)];
    for i in lo.floor() as usize + 1..hi.ceil() as usize {
        nodes.push(path.nodes[i]);
    }
    nodes.push(sample(hi));
    nodes
}

fn keep_arcs(
    path: &VectorPath,
    closed: bool,
    mut cuts: Vec<f64>,
    hits: Vec<f64>,
) -> Option<Vec<Vec<VectorNode>>> {
    let end = (path.nodes.len() - 1) as f64;
    let seam_cut = closed && cuts.iter().any(|&x| x < EPS || end - x < EPS);
    cuts.retain(|&x| x >= EPS && end - x >= EPS);
    cuts.insert(0, 0.);
    cuts.push(end);
    let mut erased = vec![false; cuts.len() - 1];
    for hit in hits {
        let i = cuts.partition_point(|&x| x < hit).saturating_sub(1);
        // A hit exactly at a crossing is ambiguous. Leave both sides alone.
        if (hit - cuts[i] < EPS && (i != 0 || seam_cut))
            || (cuts[i + 1] - hit < EPS && (i + 1 != erased.len() || seam_cut))
        {
            continue;
        }
        erased[i] = true;
    }
    if !erased.contains(&true) {
        return None;
    }
    let last = erased.len() - 1;
    if closed && !seam_cut && (erased[0] || erased[last]) {
        erased[0] = true;
        erased[last] = true;
    }
    let mut arcs = Vec::new();
    let mut i = 0;
    while i < erased.len() {
        if erased[i] {
            i += 1;
            continue;
        }
        let start = i;
        while i < erased.len() && !erased[i] {
            i += 1;
        }
        arcs.push(section(path, cuts[start], cuts[i]));
    }
    if closed && !erased[0] && !erased[last] && arcs.len() > 1 {
        let mut tail = arcs.pop()?;
        tail.extend(arcs[0].iter().skip(1));
        arcs[0] = tail;
    }
    Some(arcs)
}

impl VectorDrawing {
    pub(super) fn trim_paths(
        &mut self,
        click: Option<VectorHit>,
        trace: &[[f32; 2]],
        radius: f32,
    ) -> Option<Vec<Replacement>> {
        if let Some(hit) = click {
            if hit.segment >= self.paths.get(hit.path)?.nodes.len() - 1
                || !(0.0..=1.).contains(&hit.t)
            {
                return None;
            }
        } else if !(2..=MAX_POINTS).contains(&trace.len())
            || !(0.0..=2048.).contains(&radius)
            || !trace.iter().flatten().all(|x| x.abs() <= 1_000_000.)
        {
            return None;
        }
        let mut runs = Vec::new();
        for (i, p) in self.paths.iter().enumerate() {
            for start in (0..p.nodes.len() - 1).step_by(BLOCK) {
                let nodes = &p.nodes[start..(start + BLOCK + 1).min(p.nodes.len())];
                let mut lo = nodes[0].pos();
                let mut hi = lo;
                for n in &nodes[1..] {
                    lo = lo.min(n.pos());
                    hi = hi.max(n.pos());
                }
                runs.push(Run { lo, hi, path: i, start, nodes });
            }
        }
        let mut budget = 64_000_000usize;
        let mut next = Self { grain_origin: self.grain_origin, ..Self::default() };
        let mut changes = Vec::new();
        for (i, path) in self.paths.iter().enumerate() {
            let hits = match click {
                Some(h) if h.path == i => vec![h.segment as f64 + f64::from(h.t)],
                Some(_) => Vec::new(),
                None => sweep_hits(path, trace, radius, &mut budget)?,
            };
            let start = next.paths.len();
            let closed = self.is_closed(i);
            if !hits.is_empty() {
                let cuts = crossings(i, path, closed, &runs, &mut budget)?;
                if let Some(arcs) = keep_arcs(path, closed, cuts, hits) {
                    if start + arcs.len() > 4096 {
                        return None;
                    }
                    for nodes in arcs {
                        next.set_tip(next.paths.len(), self.tip(i));
                        next.paths.push(Arc::new(VectorPath { color: path.color, nodes }));
                    }
                    changes.push((i, start..next.paths.len()));
                    continue;
                }
            }
            if closed { next.closed_paths.insert(start); }
            if self.curved_paths.contains(&i) { next.curved_paths.insert(start); }
            next.set_tip(start, self.tip(i));
            next.paths.push(path.clone());
        }
        if changes.is_empty() || !next.valid() {
            return None;
        }
        *self = next;
        Some(changes)
    }
}
