use super::*;
use std::f32::consts::TAU;

pub(super) fn coord(pt: Pt) -> bool {
    pt.iter().all(|x| x.abs() <= 1_000_000.)
}
pub(super) fn rect_valid(a: Pt, b: Pt) -> bool {
    coord(a) && coord(b) && (a[0] - b[0]).abs() >= 2. && (a[1] - b[1]).abs() >= 2.
}
fn edges(poly: &[Pt]) -> impl Iterator<Item = (Vec2, Vec2)> + '_ {
    poly.iter()
        .zip(poly.iter().cycle().skip(1))
        .map(|(&a, &b)| (Vec2::from(a), Vec2::from(b)))
}
pub(super) fn inside(poly: &[Pt], [x, y]: Pt) -> bool {
    let mut on = false;
    for (a, b) in edges(poly) {
        if (a.y > y) != (b.y > y) && x < a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y) {
            on = !on;
        }
    }
    on
}
/// Intersect a finite stroke with a perimeter edge. Parameters run from zero to one.
fn intersect(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> Option<(f32, f32)> {
    let u = b - a;
    let v = d - c;
    let den = u.perp_dot(v);
    if den.abs() < 1e-6 {
        return None;
    }
    let t = (c - a).perp_dot(v) / den;
    let s = (c - a).perp_dot(u) / den;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&s)).then_some((t, s))
}
impl Balloon {
    fn body(&self) -> Vec<Pt> {
        let a = Vec2::from(self.a);
        let b = Vec2::from(self.b);
        let origin = (a + b) * 0.5;
        let radius = (a - b).abs() * 0.5;
        let n = if self.shape == BalloonShape::Burst {
            48
        } else {
            ((radius.max_element().sqrt() * 9.).ceil() as usize).clamp(80, 1024)
        };
        (0..n)
            .map(|i| {
                let mut radial = Vec2::from_angle(i as f32 * (TAU / n as f32));
                match self.shape {
                    BalloonShape::Rounded => {
                        let s = radial * radial;
                        radial /= (s.x.powi(3) + s.y.powi(3)).powf(1. / 6.);
                    }
                    BalloonShape::Burst if i % 2 != 0 => radial *= 0.77,
                    _ => (),
                }
                (origin + radius * radial).to_array()
            })
            .collect()
    }

    pub fn set_tail(&mut self, start: Pt, tip: Pt) -> bool {
        if !coord(start) || !coord(tip) || !rect_valid(self.a, self.b) {
            return false;
        }
        let body = self.body();
        if !inside(&body, start) || inside(&body, tip) {
            return false;
        }
        self.tail = Some([start, tip]);
        true
    }

    /// Replace part of the actual perimeter with a taper. The fill and stroke share
    /// a single closed path, so no separator appears at the root of the tail.
    pub fn contour(&self) -> Vec<Pt> {
        let body = self.body();
        let Some([start, tip]) = self.tail else {
            return body;
        };
        let (s, t) = (Vec2::from(start), Vec2::from(tip));
        let mut cross = None;
        let mut offset = 0.;
        for (a, b) in edges(&body) {
            let length = a.distance(b);
            if let Some((_, f)) = intersect(s, t, a, b) {
                cross = Some(offset + length * f);
            }
            offset += length;
        }
        let Some(cross) = cross else {
            return body;
        };
        let half = (self.tail_width * 0.5).min(offset * 0.1);
        let mut outline = vec![tip];
        let low = (cross + half).rem_euclid(offset);
        let high = low + offset - half * 2.;
        let mut at = 0.;
        for (a, b) in edges(&body).chain(edges(&body)) {
            let len = a.distance(b);
            if len > 0. && at + len > low && at < high {
                let p = a.lerp(b, ((low - at) / len).max(0.));
                outline.push(p.to_array());
                if at + len >= high {
                    outline.push(a.lerp(b, (high - at) / len).to_array());
                    break;
                }
            }
            at += len;
        }
        outline
    }
}
fn clip(poly: &[Pt], start: Vec2, normal: Vec2, half_gap: f32) -> Option<Vec<Pt>> {
    let mut out = Vec::new();
    for (a, b) in edges(poly) {
        let x = (a - start).dot(normal) - half_gap;
        let y = (b - start).dot(normal) - half_gap;
        if x >= 0. {
            out.push(a.to_array());
        }
        if (x > 0. && y < 0.) || (x < 0. && y > 0.) {
            out.push(a.lerp(b, x / (x - y)).to_array());
        }
    }
    if out.len() < 3 {
        return None;
    }
    // Compute signed area relative to a local origin to avoid large-page cancellation.
    let origin = Vec2::from(out[0]);
    let area = edges(&out)
        .map(|(a, b)| (a - origin).perp_dot(b - origin))
        .sum::<f32>()
        .abs()
        * 0.5;
    (area >= 4.).then_some(out)
}
impl ComicFrame {
    pub fn new(a: Pt, b: Pt, color: Rgb, weight: f32, gutter: f32) -> Self {
        Self {
            a,
            b,
            color,
            weight,
            gutter,
            cuts: vec![],
        }
    }
    pub fn panel_count(&self) -> usize {
        self.cuts.len() + 1
    }
    pub fn split_guides(&self) -> impl Iterator<Item = [Pt; 2]> + '_ {
        self.cuts.iter().map(|cut| [cut.from, cut.to])
    }
    pub fn adjust_split(&mut self, index: usize, from: Pt, to: Pt) -> bool {
        let Some(cut) = self.cuts.get_mut(index) else {
            return false;
        };
        let old = cut.clone();
        cut.from = from;
        cut.to = to;
        if self.panels().is_none() {
            self.cuts[index] = old;
            return false;
        }
        true
    }
    pub fn resize(&mut self, a: Pt, b: Pt) -> bool {
        if !rect_valid(self.a, self.b) || !rect_valid(a, b) {
            return false;
        }
        let mut changed = self.clone();
        let at = Vec2::from(self.a);
        let scale = (Vec2::from(b) - Vec2::from(a)) / (Vec2::from(self.b) - at);
        let map = |v: Pt| (Vec2::from(a) + (Vec2::from(v) - at) * scale).to_array();
        for cut in &mut changed.cuts {
            cut.from = map(cut.from);
            cut.to = map(cut.to);
        }
        changed.a = a;
        changed.b = b;
        if changed.panels().is_none() {
            return false;
        }
        *self = changed;
        true
    }

    /// Replay each cut against its original panel. Changing the gutter therefore
    /// remains reversible without storing polygons or a duplicate mask in the file.
    pub fn panels(&self) -> Option<Vec<Vec<Pt>>> {
        if !rect_valid(self.a, self.b)
            || self.cuts.len() > 127
            || !(0.0..=4096.).contains(&self.gutter)
            || !(0.25..=256.).contains(&self.weight)
        {
            return None;
        }
        let [x, y] = self.a;
        let [u, v] = self.b;
        let mut panels = vec![vec![[x, y], [u, y], [u, v], [x, v]]];
        let gap = (self.gutter + self.weight) * 0.5;
        for cut in &self.cuts {
            let old = panels.get(cut.panel)?;
            if !coord(cut.from) || !coord(cut.to) {
                return None;
            }
            let s = Vec2::from(cut.from);
            let n = (Vec2::from(cut.to) - s).perp().try_normalize()?;
            let left = clip(old, s, n, gap)?;
            let right = clip(old, s, -n, gap)?;
            panels[cut.panel] = left;
            panels.push(right);
        }
        Some(panels)
    }
    pub fn split(&mut self, from: Pt, to: Pt) -> bool {
        if !coord(from) || !coord(to) || Vec2::from(from).distance(Vec2::from(to)) < 2. {
            return false;
        }
        let Some(panels) = self.panels() else {
            return false;
        };
        let s = Vec2::from(from);
        let t = Vec2::from(to);
        // Prefer the cell where the stylus landed. A gesture starting in the margin
        // uses the first crossed cell rather than cutting through unrelated panels.
        let candidates = panels.iter().enumerate().filter_map(|(index, poly)| {
            if inside(poly, from) {
                Some((index, 0.))
            } else {
                edges(poly)
                    .filter_map(|(a, b)| intersect(s, t, a, b).map(|(f, _)| f))
                    .min_by(f32::total_cmp)
                    .map(|f| (index, f))
            }
        });
        let Some((panel, _)) = candidates.min_by(|a, b| a.1.total_cmp(&b.1)) else {
            return false;
        };
        self.cuts.push(Cut { panel, from, to });
        if self.panels().is_none() {
            self.cuts.pop();
            return false;
        }
        true
    }
    pub fn remove_last_split(&mut self) -> bool {
        self.cuts.pop().is_some()
    }
}
