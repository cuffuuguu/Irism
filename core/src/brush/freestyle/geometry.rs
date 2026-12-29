//! Recognition works in document coordinates and is independent of tablet
//! packet rate. Only the analysis path is decimated. The replay path keeps
//! the original pressure/tilt samples and adds points at geometric corners.
use super::FitKind;
use crate::{MAX_POINTS, Sample};
use glam::DVec2 as V;
use std::f64::consts::{PI, TAU};

const N: usize = 128;
fn coord(p: Sample) -> V {
    V::new(p.x as f64, p.y as f64)
}

struct Path {
    points: Vec<V>,
    distances: Vec<f64>,
    length: f64,
}
impl Path {
    fn new(points: Vec<V>) -> Self {
        let mut length = 0.;
        let mut distances = vec![0.];
        for seg in points.windows(2) {
            length += seg[1].distance(seg[0]);
            distances.push(length);
        }
        Self {
            points,
            distances,
            length,
        }
    }
    fn at(&self, t: f64) -> V {
        let d = t * self.length;
        let i = self
            .distances
            .partition_point(|&v| v < d)
            .clamp(1, self.distances.len() - 1);
        let f =
            (d - self.distances[i - 1]) / (self.distances[i] - self.distances[i - 1]).max(1e-10);
        self.points[i - 1].lerp(self.points[i], f.clamp(0., 1.))
    }
}

pub(super) struct Fit {
    source: Path,
    shape: Primitive,
}
enum Primitive {
    Segment,
    Ellipse {
        center: V,
        axis: V,
        radii: V,
        sign: f64,
    },
    Polygon(Vec<V>),
}

impl Fit {
    pub(super) fn recognize(path: &[Sample]) -> Option<Self> {
        if path.len() < 6 || path.len() > MAX_POINTS || path.iter().any(|s| !s.valid()) {
            return None;
        }
        let source = Path::new(path.iter().copied().map(coord).collect());
        // Do not replay very long trails synchronously on the input thread.
        if !(12.0..=60000.).contains(&source.length) {
            return None;
        }
        let a = source.points[0];
        let b = *source.points.last()?;
        let delta = b - a;
        let chord = delta.length();
        let mut lo = a;
        let mut hi = a;
        let mut distinct = 0;
        let mut prev = a;
        for &p in &source.points {
            lo = lo.min(p);
            hi = hi.max(p);
            if prev.distance(p) > 0.4 {
                distinct += 1;
                prev = p;
            }
        }
        let span = hi.distance(lo);
        if distinct < 5 || span < 12. {
            return None;
        }
        if chord >= source.length * 0.9 {
            let axis = delta / chord;
            let mut sum = 0.;
            for i in 0..=N {
                let d = (source.at(i as f64 / N as f64) - a).perp_dot(axis).abs();
                if d > chord * 0.070 + 0.45 {
                    return None;
                }
                sum += d * d;
            }
            if (sum / N as f64).sqrt() > chord * 0.033 + 0.25 {
                return None;
            }
            return Some(Self {
                source,
                shape: Primitive::Segment,
            });
        }
        if distinct < 10
            || chord > span * 0.19
            || !((1.95..=3.85).contains(&((source.length + chord) / span)))
        {
            return None;
        }
        let mut closed = source.points.clone();
        closed.push(a);
        let ring = Path::new(closed);
        let samples: [V; N] = std::array::from_fn(|i| ring.at(i as f64 / N as f64));
        let center = samples.iter().sum::<V>() / N as f64;
        let mut area = 0.;
        let mut absolute = 0.;
        for i in 0..N {
            let turn = (samples[i] - center).perp_dot(samples[(i + 1) % N] - center);
            area += turn;
            absolute += turn.abs();
        }
        // Exclude slashes, loops with reversals and self intersections.
        if area.abs() < 0.145 * span * span || area.abs() < 0.955 * absolute {
            return None;
        }
        let shape = polygon(&samples, span).or_else(|| ellipse(&samples, center, area.signum()))?;
        Some(Self { source, shape })
    }

    fn contour(&self, regular: bool) -> (FitKind, Path) {
        let a = self.source.points[0];
        match &self.shape {
            Primitive::Segment => {
                let mut d = *self.source.points.last().unwrap() - a;
                if regular {
                    let step = PI / 12.;
                    d = V::from_angle((d.to_angle() / step).round() * step) * d.length();
                }
                (FitKind::Line, Path::new(vec![a, a + d]))
            }
            Primitive::Ellipse {
                center,
                axis,
                radii,
                sign,
            } => {
                let circle = regular || radii.min_element() / radii.max_element() > 0.962;
                let uv = V::new(axis.x, -axis.y).rotate(a - *center) / *radii;
                let r = if circle {
                    V::splat((radii.x + radii.y) * 0.5)
                } else {
                    *radii
                };
                // Bound the maximum sagitta on normal-sized canvases.
                let count = (6. * r.max_element().sqrt()).ceil().clamp(36., 512.) as usize;
                let mut points = (0..count)
                    .map(|i| {
                        let angle = uv.to_angle() + sign * TAU * i as f64 / count as f64;
                        *center + axis.rotate(V::from_angle(angle) * r)
                    })
                    .collect::<Vec<_>>();
                points.push(points[0]);
                (
                    if circle {
                        FitKind::Circle
                    } else {
                        FitKind::Ellipse
                    },
                    Path::new(points),
                )
            }
            Primitive::Polygon(points) => {
                let mut vertices = points.clone();
                let n = vertices.len();
                let mut kind = if n == 3 {
                    FitKind::Triangle
                } else {
                    FitKind::Quad
                };
                let center = points.iter().sum::<V>() / n as f64;
                let u = points[1] - points[0];
                let v = points[n - 1] - points[0];
                let sign = u.perp_dot(v).signum();
                if regular && n == 3 {
                    let radius = points.iter().map(|p| p.distance(center)).sum::<f64>() / 3.;
                    let phase = (points[0] - center).to_angle();
                    for (i, p) in vertices.iter_mut().enumerate() {
                        *p = center + V::from_angle(phase + sign * TAU * i as f64 / 3.) * radius;
                    }
                    kind = FitKind::Equilateral;
                } else if n == 4 {
                    let orthogonal = (0..4).all(|i| {
                        let p = points[i];
                        let a = (points[(i + 1) % 4] - p).normalize();
                        let b = (points[(i + 3) % 4] - p).normalize();
                        a.dot(b).abs() < 0.13
                    });
                    if regular || orthogonal {
                        let x = (u + points[2] - points[3]) * 0.25;
                        let y = (v + points[2] - points[1]) * 0.25;
                        let axis = (x - y.perp() * sign).normalize();
                        let (w, h) = (x.length(), y.length());
                        let square = regular || (w - h).abs() < 0.035 * w.max(h);
                        let (w, h) = if square {
                            ((w + h) / 2., (w + h) / 2.)
                        } else {
                            (w, h)
                        };
                        let (x, y) = (axis * w, axis.perp() * sign * h);
                        vertices = vec![
                            center - x - y,
                            center + x - y,
                            center + x + y,
                            center - x + y,
                        ];
                        kind = if square {
                            FitKind::Square
                        } else {
                            FitKind::Rectangle
                        };
                    }
                }
                // The pen can start midway along a side. Keep the seam and
                // winding at the corresponding location after regularizing.
                let (i, t) = (0..n)
                    .map(|i| (i, projection(a, points[i], points[(i + 1) % n])))
                    .min_by(|&(i, t), &(j, s)| {
                        let cost =
                            |i: usize, t: f64| a.distance(points[i].lerp(points[(i + 1) % n], t));
                        cost(i, t).total_cmp(&cost(j, s))
                    })
                    .unwrap();
                let first = vertices[i].lerp(vertices[(i + 1) % n], t);
                vertices.rotate_left((i + 1) % n);
                vertices.insert(0, first);
                vertices.push(first);
                vertices.dedup_by(|a, b| a.distance(*b) < 1e-7);
                (kind, Path::new(vertices))
            }
        }
    }

    pub(super) fn replay(&self, raw: &[Sample], regular: bool) -> (FitKind, Vec<Sample>) {
        let (kind, curve) = self.contour(regular);
        let mut result = Vec::with_capacity(raw.len() + curve.points.len());
        let mut corner = 1;
        for (i, (&p, &d)) in raw.iter().zip(&self.source.distances).enumerate() {
            let u = d / self.source.length;
            while corner + 1 < curve.points.len() && curve.distances[corner] < u * curve.length {
                let v = curve.distances[corner] / curve.length;
                let prev = self.source.distances[i - 1];
                let f =
                    ((v * self.source.length - prev) / (d - prev).max(1e-9)).clamp(0., 1.) as f32;
                if f > 1e-5 {
                    let last = raw[i - 1];
                    let mut extra = last.interp(p, f);
                    extra.ms = last.ms + ((p.ms.saturating_sub(last.ms) as f64 * f as f64) as u32);
                    result.push(position(extra, curve.points[corner]));
                }
                corner += 1;
            }
            let pt = if i + 1 == raw.len() {
                *curve.points.last().unwrap()
            } else {
                curve.at(u)
            };
            result.push(position(p, pt));
        }
        (kind, result)
    }
}

fn position(mut p: Sample, at: V) -> Sample {
    p.x = at.x as f32;
    p.y = at.y as f32;
    p
}

fn projection(p: V, a: V, b: V) -> f64 {
    ((p - a).dot(b - a) / (b - a).length_squared().max(1e-10)).clamp(0., 1.)
}

fn principal(points: impl Iterator<Item = V>) -> V {
    let mut xy = 0.;
    let mut diff = 0.;
    for v in points {
        xy += 2. * v.x * v.y;
        diff += v.x * v.x - v.y * v.y;
    }
    V::from_angle(0.5 * xy.atan2(diff))
}

fn ellipse(points: &[V; N], center: V, sign: f64) -> Option<Primitive> {
    let axis = principal(points.iter().map(|&p| p - center));
    let local = points.map(|p| V::new(axis.x, -axis.y).rotate(p - center));
    // Solve a*x²+b*y²=1 in the principal axes, then test the entire contour.
    let (mut xx, mut xy, mut yy, mut x, mut y) = (0., 0., 0., 0., 0.);
    for v in local {
        let q = v * v;
        xx += q.x * q.x;
        yy += q.y * q.y;
        xy += q.x * q.y;
        x += q.x;
        y += q.y;
    }
    let det = xx * yy - xy * xy;
    let radii = V::new(
        (det / (x * yy - y * xy)).sqrt(),
        (det / (y * xx - x * xy)).sqrt(),
    );
    if !radii.is_finite() || radii.min_element() < radii.max_element() * 0.15 {
        return None;
    }
    let mut residual = 0.;
    for v in local {
        let e = ((v / radii).length() - 1.).abs();
        if e > 0.16 {
            return None;
        }
        residual += e * e;
    }
    if (residual / N as f64).sqrt() > 0.066 {
        return None;
    }
    Some(Primitive::Ellipse {
        center,
        axis,
        radii,
        sign,
    })
}

fn polygon(points: &[V; N], span: f64) -> Option<Primitive> {
    // Split the loop along its longest chord, then at the largest remaining
    // deviation. Fit each side away from the hand-rounded corner itself.
    let mut pair = [0, 1];
    let mut best = 0.;
    for i in 0..N {
        for j in i + 1..N {
            let d = points[i].distance_squared(points[j]);
            if d > best {
                pair = [i, j];
                best = d;
            }
        }
    }
    let mut knots = pair.to_vec();
    for _ in 3..=4 {
        let mut next = 0;
        let mut worst = 0.;
        for i in 0..knots.len() {
            let lo = knots[i];
            let hi = *knots.get(i + 1).unwrap_or(&(knots[0] + N));
            let (a, b) = (points[lo], points[hi % N]);
            for k in lo + 1..hi {
                let p = points[k % N];
                let d = p.distance(a.lerp(b, projection(p, a, b)));
                if d > worst {
                    next = k % N;
                    worst = d;
                }
            }
        }
        if worst < 0.045 * span {
            break;
        }
        knots.push(next);
        knots.sort_unstable();
        if let Some(result) = fit_edges(points, &knots, span) {
            return Some(Primitive::Polygon(result));
        }
    }
    None
}

fn fit_edges(points: &[V; N], knots: &[usize], span: f64) -> Option<Vec<V>> {
    let n = knots.len();
    let mut lines = Vec::new();
    let end = |i: usize| knots.get(i + 1).copied().unwrap_or(knots[0] + N);
    for (i, &a) in knots.iter().enumerate() {
        let b = end(i);
        if b - a < 7 {
            return None;
        }
        let trim = (b - a) / 7;
        let samples = || (a + trim..=b - trim).map(|j| points[j % N]);
        let center = samples().sum::<V>() / samples().count() as f64;
        let axis = principal(samples().map(|p| p - center));
        lines.push((center, axis));
    }
    let mut vertices = Vec::new();
    for (i, &(p, u)) in lines.iter().enumerate() {
        let (q, v) = lines[(i + n - 1) % n];
        let det = u.perp_dot(v);
        if det.abs() < 0.22 {
            return None;
        }
        let corner = p + u * ((q - p).perp_dot(v) / det);
        if corner.distance(points[knots[i]]) > 0.115 * span {
            return None;
        }
        vertices.push(corner);
    }
    let mut residual = 0.;
    let mut turn = 0.;
    for (i, &a) in vertices.iter().enumerate() {
        let b = vertices[(i + 1) % n];
        let c = vertices[(i + 2) % n];
        let cross = (b - a).perp_dot(c - b);
        if turn * cross < 0. || a.distance(b) < span * 0.12 {
            return None;
        }
        turn = cross;
        for j in knots[i]..end(i) {
            let p = points[j % N];
            let e = p.distance(a.lerp(b, projection(p, a, b)));
            if e > 0.064 * span {
                return None;
            }
            residual += e * e;
        }
    }
    ((residual / N as f64).sqrt() < 0.023 * span).then_some(vertices)
}
