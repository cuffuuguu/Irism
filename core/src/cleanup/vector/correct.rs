//! Line corrections use document-space arc length, independent of input
//! packet spacing and zoom. Geometry stays a pressure-bearing polyline.
use super::*;
use glam::DVec2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VectorRetrace {
    Shape,
    Width,
    ShapeAndWidth,
}

#[derive(Clone, Debug)]
pub enum VectorCorrection {
    Pinch {
        at: VectorHit,
        delta: [f32; 2],
        radius: f32,
        lock_ends: bool,
    },
    Simplify {
        path: usize,
        tolerance: f32,
    },
    Retrace {
        start: VectorHit,
        samples: Vec<VectorNode>,
        mode: VectorRetrace,
        snap: f32,
    },
}

impl VectorCorrection {
    pub fn path(&self) -> usize {
        match self {
            Self::Pinch { at, .. } => at.path,
            Self::Simplify { path, .. } => *path,
            Self::Retrace { start, .. } => start.path,
        }
    }
}

pub(super) struct Measure<'a> {
    pub(super) nodes: &'a [VectorNode],
    pub(super) distance: Vec<f64>,
    pub(super) total: f64,
    pub(super) closed: bool,
}

impl<'a> Measure<'a> {
    pub(super) fn new(nodes: &'a [VectorNode], closed: bool) -> Option<Self> {
        if !(2..=MAX_POINTS).contains(&nodes.len()) || !nodes.iter().all(|v| v.valid()) {
            return None;
        }
        let mut distance = Vec::with_capacity(nodes.len());
        let mut total = 0.;
        distance.push(0.);
        for edge in nodes.windows(2) {
            total += edge[0].pos().as_dvec2().distance(edge[1].pos().as_dvec2());
            distance.push(total);
        }
        (total > 1e-6).then_some(Self {
            nodes,
            distance,
            total,
            closed,
        })
    }

    fn position(&self, hit: VectorHit) -> Option<f64> {
        let i = hit.segment;
        if i >= self.nodes.len() - 1 || !(0.0..=1.).contains(&hit.t) {
            return None;
        }
        Some(self.distance[i] + f64::from(hit.t) * (self.distance[i + 1] - self.distance[i]))
    }

    fn wrap(&self, s: f64) -> f64 {
        if self.closed {
            s.rem_euclid(self.total)
        } else {
            s.clamp(0., self.total)
        }
    }

    pub(super) fn sample(&self, s: f64) -> VectorNode {
        let s = self.wrap(s);
        let j = self
            .distance
            .partition_point(|&x| x < s)
            .min(self.nodes.len() - 1);
        if j == 0 || self.distance[j] == s {
            return self.nodes[j];
        }
        let t = (s - self.distance[j - 1]) / (self.distance[j] - self.distance[j - 1]);
        self.nodes[j - 1].interpolate(self.nodes[j], t as f32)
    }

    /// Insert support samples without dropping original control points or
    /// replacing their pressure values, including coincident input samples.
    pub(super) fn resample(
        &self,
        mut extra: Vec<f64>,
        mut modify: impl FnMut(f64, VectorNode) -> VectorNode,
    ) -> Option<Vec<VectorNode>> {
        extra.retain(|&s| s > 1e-6 && s < self.total - 1e-6);
        extra.sort_unstable_by(f64::total_cmp);
        extra.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        let mut output = Vec::with_capacity((self.nodes.len() + extra.len()).min(MAX_POINTS));
        let mut extra = extra.into_iter().peekable();
        for (i, &node) in self.nodes.iter().enumerate() {
            let at = self.distance[i];
            while let Some(&s) = extra.peek()
                && s <= at + 1e-6
            {
                extra.next();
                if s < at - 1e-6 {
                    output.push(modify(s, self.sample(s)));
                }
            }
            output.push(modify(at, node));
            if output.len() > MAX_POINTS {
                return None;
            }
        }
        if self.closed {
            let first = output[0];
            *output.last_mut()? = first;
        }
        output.iter().all(|n| n.valid()).then_some(output)
    }

    fn pinch(
        &self,
        at: VectorHit,
        delta: [f32; 2],
        radius: f32,
        lock_ends: bool,
    ) -> Option<Vec<VectorNode>> {
        let center = self.position(at)?;
        let shift = Vec2::from(delta);
        if !shift.is_finite() || shift == Vec2::ZERO || !(0.1..=8192.).contains(&radius) {
            return None;
        }
        let radius = f64::from(radius);
        let (left, right) = if self.closed {
            let span = radius.min(self.total * 0.5);
            (span, span)
        } else if lock_ends {
            (radius.min(center), radius.min(self.total - center))
        } else {
            (radius, radius)
        };
        if left < 1e-6 || right < 1e-6 {
            return None;
        }
        let support = (-8..=8)
            .map(|k| {
                let x = center + f64::from(k) / 8. * if k < 0 { left } else { right };
                self.wrap(x)
            })
            .collect();
        self.resample(support, |s, mut node| {
            let mut d = s - center;
            if self.closed {
                d -= self.total * (d / self.total).round();
            }
            let t = d / if d < 0. { left } else { right };
            if t.abs() < 1. {
                node.point = (node.pos() + shift * (1. - t * t).powi(2) as f32).to_array();
            }
            node
        })
    }

    /// Iterative Ramer-Douglas-Peucker with separate error limits for the
    /// centerline and pressure. A straight taper may still have a pressure peak.
    fn simplify(&self, tolerance: f32) -> Option<Vec<VectorNode>> {
        if !(0.01..=512.).contains(&tolerance) {
            return None;
        }
        let last = self.nodes.len() - 1;
        let mut keep = vec![false; self.nodes.len()];
        keep[0] = true;
        keep[last] = true;
        let mut stack = vec![(0, last)];
        while let Some((a, b)) = stack.pop() {
            if b <= a + 1 {
                continue;
            }
            let from = self.nodes[a];
            let to = self.nodes[b];
            let span = self.distance[b] - self.distance[a];
            let mut worst = 1.;
            let mut split = None;
            for i in a + 1..b {
                let t = if span > 1e-8 {
                    ((self.distance[i] - self.distance[a]) / span) as f32
                } else {
                    (i - a) as f32 / (b - a) as f32
                };
                let actual = self.nodes[i];
                let fit = from.interpolate(to, t);
                let geometry = actual.pos().distance(fit.pos()) / tolerance;
                let pressure = (actual.width - fit.width).abs() / (actual.width * 0.025).max(0.025);
                let score = geometry.max(pressure);
                if score > worst {
                    worst = score;
                    split = Some(i);
                }
            }
            if let Some(i) = split {
                keep[i] = true;
                stack.push((a, i));
                stack.push((i, b));
            }
        }
        let out: Vec<_> = self
            .nodes
            .iter()
            .zip(keep)
            .filter_map(|(&n, k)| k.then_some(n))
            .collect();
        if self.closed && out.len() < 4 {
            return None;
        }
        (out.len() < self.nodes.len()).then_some(out)
    }

    fn nearest(&self, p: DVec2, snap: f64) -> Option<f64> {
        let mut best = f64::INFINITY;
        let mut result = None;
        for (i, pair) in self.nodes.windows(2).enumerate() {
            let a = pair[0].pos().as_dvec2();
            let ab = pair[1].pos().as_dvec2() - a;
            let t = ((p - a).dot(ab) / ab.length_squared().max(1e-12)).clamp(0., 1.);
            let gap = (a + ab * t).distance(p);
            let reach = snap + f64::from(pair[0].interpolate(pair[1], t as f32).width) * 0.5;
            if gap <= reach && gap < best {
                best = gap;
                result = Some(self.distance[i] + t * (self.distance[i + 1] - self.distance[i]));
            }
        }
        result
    }

    fn retrace(
        &self,
        start: VectorHit,
        samples: &[VectorNode],
        mode: VectorRetrace,
        snap: f32,
    ) -> Option<Vec<VectorNode>> {
        if !(0.0..=4096.).contains(&snap) {
            return None;
        }
        let drawn = Measure::new(samples, false)?;
        self.position(start)?;
        // Recover the exact projection in the picked segment. Hit fractions
        // are f32 for UI picking, and rounding one can move a pressure knot
        // across the duplicated endpoint of a closed path.
        let i = start.segment;
        let a = self.nodes[i].pos().as_dvec2();
        let ab = self.nodes[i + 1].pos().as_dvec2() - a;
        let raw = samples[0].pos().as_dvec2();
        let u = ((raw - a).dot(ab) / ab.length_squared().max(1e-12)).clamp(0., 1.);
        let from = self.distance[i] + u * (self.distance[i + 1] - self.distance[i]);
        if raw.distance(a + ab * u) > f64::from(snap + self.sample(from).width * 0.5) {
            return None;
        }
        let to = self.nearest(samples.last()?.pos().as_dvec2(), f64::from(snap))?;
        let span = if self.closed {
            // Both directions reach the same endpoint. Compare the actual
            // retrace with both arcs, including long arcs across the seam.
            let mut forward = (to - from).rem_euclid(self.total);
            let mut reverse = forward - self.total;
            if forward.min(-reverse) < 1e-5 {
                if drawn.total < self.total * 0.5 {
                    return None;
                }
                forward = self.total;
                reverse = -self.total;
            }
            let score = |span: f64| {
                let discrepancy: f64 = (1..12)
                    .map(|step| {
                        let t = f64::from(step) / 12.;
                        let a = self.sample(from + span * t).pos().as_dvec2();
                        a.distance(drawn.sample(drawn.total * t).pos().as_dvec2())
                    })
                    .sum();
                discrepancy + (span.abs() - drawn.total).abs()
            };
            if score(forward) <= score(reverse) {
                forward
            } else {
                reverse
            }
        } else {
            to - from
        };
        if span.abs() < 1e-5 {
            return None;
        }
        let adjust_a = self.sample(from).pos() - samples[0].pos();
        let adjust_b = self.sample(to).pos() - samples.last()?.pos();
        let mut extra: Vec<_> = drawn
            .distance
            .iter()
            .map(|s| self.wrap(from + span * s / drawn.total))
            .collect();
        if mode != VectorRetrace::Shape {
            for t in [0.1, 0.5, 0.9] {
                extra.push(self.wrap(from + span * t));
            }
        }
        self.resample(extra, |s, mut node| {
            let mut dist = (s - from) * span.signum();
            if self.closed {
                dist = dist.rem_euclid(self.total);
            }
            let t = dist / span.abs();
            if !(-1e-7..=1.0000001).contains(&t) {
                return node;
            }
            let t = t.clamp(0., 1.);
            let q = drawn.sample(t * drawn.total);
            if mode != VectorRetrace::Width && t > 1e-7 && t < 1. - 1e-7 {
                node.point = (q.pos() + adjust_a.lerp(adjust_b, t as f32)).to_array();
            }
            if mode != VectorRetrace::Shape {
                // Blend pressure at interior anchors without disturbing the
                // adjacent, untouched part of the line.
                let end = |v: f64| !self.closed && (v <= 1e-6 || self.total - v <= 1e-6);
                let a = if end(from) { 1. } else { t * 10. };
                let b = if end(to) { 1. } else { (1. - t) * 10. };
                node.width += (q.width - node.width) * a.min(b).min(1.) as f32;
            }
            node
        })
    }
}

impl VectorDrawing {
    /// Shared by the transient Windows overlay and the final transaction.
    pub fn preview_correction(&self, edit: &VectorCorrection) -> Option<VectorPath> {
        let i = edit.path();
        let path = self.paths.get(i)?;
        if self.curved_paths.contains(&i) {
            return None;
        }
        let line = Measure::new(&path.nodes, self.is_closed(i))?;
        let nodes = match edit {
            VectorCorrection::Pinch {
                at,
                delta,
                radius,
                lock_ends,
            } => line.pinch(*at, *delta, *radius, *lock_ends)?,
            VectorCorrection::Simplify { tolerance, .. } => line.simplify(*tolerance)?,
            VectorCorrection::Retrace {
                start,
                samples,
                mode,
                snap,
            } => line.retrace(*start, samples, *mode, *snap)?,
        };
        Some(VectorPath {
            color: path.color,
            nodes,
        })
    }
}
