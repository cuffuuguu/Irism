use super::*;
use std::f32::consts::{SQRT_2, TAU};

/// Sparse coverage for both outlines and fills. Max-union keeps joins clean,
/// including the acute corners of burst balloons and very thin speed lines.
struct Coverage {
    tiles: Matte,
    cols: usize,
    w: usize,
    h: usize,
}
impl Coverage {
    fn new([w, h]: [usize; 2]) -> Self {
        Self {
            tiles: Matte::default(),
            cols: w.div_ceil(SIDE),
            w,
            h,
        }
    }
    fn fill(&mut self, poly: &[Pt]) {
        if poly.len() < 3 {
            return;
        }
        let [l, t, r, b] = poly
            .iter()
            .fold([self.w, self.h, 0, 0], |[l, t, r, b], &[x, y]| {
                [
                    l.min(x as usize),
                    t.min(y as usize),
                    r.max((x.ceil() as usize).min(self.w)),
                    b.max((y.ceil() as usize).min(self.h)),
                ]
            });
        if l >= r || t >= b {
            return;
        }
        let mut row = vec![0f32; r - l];
        let mut hits = vec![];
        let mut edges: Vec<_> = poly
            .iter()
            .zip(poly.iter().cycle().skip(1))
            .filter_map(|(&a, &b)| {
                let (a, b) = if a[1] < b[1] { (a, b) } else { (b, a) };
                (a[1] != b[1]).then_some((a, b))
            })
            .collect();
        edges.sort_by(|a, b| a.0[1].total_cmp(&b.0[1]));
        let mut next = 0;
        let mut active: Vec<(Pt, Pt)> = vec![];
        for y in t..b {
            row.fill(0.);
            for k in 0..4 {
                let v = y as f32 + (k as f32 + 0.5) * 0.25;
                while next < edges.len() && edges[next].0[1] <= v {
                    active.push(edges[next]);
                    next += 1;
                }
                active.retain(|&(_, b)| b[1] > v);
                hits.clear();
                for &(a, b) in &active {
                    hits.push(a[0] + (b[0] - a[0]) * (v - a[1]) / (b[1] - a[1]));
                }
                hits.sort_by(f32::total_cmp);
                for pair in hits.as_chunks::<2>().0 {
                    let a = pair[0].max(l as f32);
                    let b = pair[1].min(r as f32);
                    if b <= a {
                        continue;
                    }
                    let first = a as usize;
                    let last = b.ceil() as usize - 1;
                    if first == last {
                        row[first - l] += b - a;
                    } else {
                        row[first - l] += first as f32 + 1. - a;
                        for c in &mut row[first - l + 1..last - l] {
                            *c += 1.;
                        }
                        row[last - l] += b - last as f32;
                    }
                }
            }
            for tx in l / SIDE..=(r - 1) / SIDE {
                let x0 = l.max(tx * SIDE);
                let x1 = r.min((tx + 1) * SIDE);
                let src = &row[x0 - l..x1 - l];
                if src.iter().all(|&a| a <= 0.) {
                    continue;
                }
                let (key, idx) = at(self.cols, x0, y);
                let dst = &mut self.tiles.edit(key, 0)[idx..idx + src.len()];
                for (out, &a) in dst.iter_mut().zip(src) {
                    *out = (*out).max((a * 63.75).round() as u8);
                }
            }
        }
    }
    fn outline(&mut self, path: &[Pt], width: f32) {
        for (&a, &b) in path.iter().zip(path.iter().cycle().skip(1)) {
            self.stroke(Vec2::from(a), Vec2::from(b), width, width)
        }
    }
    /// Iterate the shorter cross-section along the dominant axis. Work scales with
    /// line area even for long diagonals on a vertical comic strip.
    fn stroke(&mut self, a: Vec2, b: Vec2, first: f32, last: f32) {
        let delta = b - a;
        let length2 = delta.length_squared();
        if length2 < 1e-8 {
            return;
        }
        let flip = delta.y.abs() > delta.x.abs();
        let (u, v, du, dv, w, h) = if flip {
            (a.y, a.x, delta.y, delta.x, self.h, self.w)
        } else {
            (a.x, a.y, delta.x, delta.y, self.w, self.h)
        };
        let extra = first.max(last) * 0.5 + 1.;
        let x0 = (u.min(u + du) - extra).floor() as usize;
        let x1 = ((u.max(u + du) + extra).ceil() as usize).min(w);
        let span = extra * 1.42;
        for x in x0..x1 {
            let y0 = v + dv * ((x as f32 + 0.5 - u) / du).clamp(0., 1.);
            for y in (y0 - span) as usize..((y0 + span).ceil() as usize).min(h) {
                let (xx, yy) = if flip { (y, x) } else { (x, y) };
                let p = Vec2::new(xx as f32 + 0.5, yy as f32 + 0.5) - a;
                let t = (delta.dot(p) / length2).clamp(0., 1.);
                let radius = 0.5 * (first + t * (last - first));
                let dist = (p - delta * t).length();
                let alpha = (0.5 + radius - dist).clamp(0., 1.).min(2. * radius);
                if alpha > 0. {
                    let (key, i) = at(self.cols, xx, yy);
                    let value = &mut self.tiles.edit(key, 0)[i];
                    *value = (*value).max((alpha * 255.).round() as u8);
                }
            }
        }
    }
    fn effects(&mut self, lines: &MotionLines) {
        let start = Vec2::from(lines.from);
        let end = Vec2::from(lines.to);
        let direction = (end - start).normalize();
        let radius = start.distance(end);
        let reach = Vec2::new(self.w as f32, self.h as f32).length() + start.length();
        for k in 0..lines.count {
            // Reproducible, low-discrepancy variation. The drawn direction and span
            // are authoritative and no external generator or resource is used.
            let variation = |f: f32| ((k as f32 + 1.) * f).fract();
            let ratio = (k as f32 + variation(0.618034) * 0.8) / lines.count as f32;
            let length = variation(0.414214);
            let width = lines.weight * (0.32 + 0.68 * variation(0.732051));
            if lines.focus {
                let d = Vec2::from_angle(ratio * TAU).rotate(direction);
                let a = start + d * radius * (1. + 0.42 * length);
                // Keep the outer weight independent of where the page edge falls.
                let range = (radius * 1.5 + 50.).min(reach);
                let b = a + d * range;
                self.stroke(a, b, 0., width);
                self.stroke(b, start + d * (reach + radius * 3. + 100.), width, width);
            } else {
                let off = direction.perp() * (ratio - 0.5) * lines.span;
                let left = start.lerp(end, 0.4 * length) + off;
                let right = start.lerp(end, 1. - 0.34 * variation(0.236068)) + off;
                self.stroke(left, right, width, 0.);
            }
        }
    }
    fn paint(self, ink: &mut Ink, color: Rgb) {
        for (&key, mask) in self.tiles.iter() {
            let dst = ink.edit(key, 0);
            for (p, &v) in dst.as_chunks_mut::<4>().0.iter_mut().zip(mask.iter()) {
                if v > 0 {
                    over(p, color, v as u32);
                }
            }
        }
    }
}

pub(super) fn fill_panels(size: [usize; 2], panels: &[Vec<Pt>]) -> Matte {
    let mut coverage = Coverage::new(size);
    for p in panels {
        coverage.fill(p);
    }
    coverage.tiles
}

// Two linear chamfer passes propagate coverage into the outside stroke, including
// counters. The interior stays opaque and keeps the original antialiased edges.
fn outline_text(mask: &GlyphMask, pad: usize, w: usize, h: usize) -> Vec<f32> {
    let mut dist = vec![f32::INFINITY; w * h];
    for (row, input) in mask.alpha.chunks_exact(mask.size[0]).enumerate() {
        for (col, &alpha) in input.iter().enumerate() {
            if alpha > 0 {
                dist[(row + pad) * w + col + pad] = 1. - alpha as f32 / 255.;
            }
        }
    }
    for _ in 0..2 {
        for i in 0..dist.len() {
            let x = i % w;
            if x != 0 {
                dist[i] = dist[i].min(dist[i - 1] + 1.);
            }
            if i >= w {
                dist[i] = dist[i].min(dist[i - w] + 1.);
                if x != 0 {
                    dist[i] = dist[i].min(dist[i - w - 1] + SQRT_2);
                }
                if x + 1 < w {
                    dist[i] = dist[i].min(dist[i - w + 1] + SQRT_2);
                }
            }
        }
        dist.reverse();
    }
    dist
}

impl Lettering {
    pub(super) fn render(&mut self, glyphs: Option<&GlyphMask>) -> Option<Ink> {
        let mut ink = Ink::default();
        match &self.object {
            ComicObject::Text(text) => {
                let glyphs = glyphs?;
                let [gw, gh] = glyphs.size;
                let pad = text.stroke as usize;
                if gw == 0
                    || gh == 0
                    || gw > MAX_DIM
                    || gh > MAX_DIM
                    || glyphs.alpha.len() != gw * gh
                    || glyphs
                        .origin
                        .iter()
                        .any(|v| v.unsigned_abs() > MAX_DIM as u32)
                {
                    return None;
                }
                let (w, h) = (gw + 2 * pad, gh + 2 * pad);
                if w * h > TEXT_PIXELS {
                    return None;
                }
                let dx = text.at[0].round() as i32 + glyphs.origin[0] - pad as i32;
                let dy = text.at[1].round() as i32 + glyphs.origin[1] - pad as i32;
                let cols = self.source[0].div_ceil(SIDE);
                let dist = (pad > 0).then(|| outline_text(glyphs, pad, w, h));
                let mut bounds = [
                    f32::INFINITY,
                    f32::INFINITY,
                    f32::NEG_INFINITY,
                    f32::NEG_INFINITY,
                ];
                for y in 0..h {
                    let yy = (y as i32 + dy) as usize;
                    if yy >= self.source[1] {
                        continue;
                    }
                    for x in 0..w {
                        let xx = (x as i32 + dx) as usize;
                        if xx >= self.source[0] {
                            continue;
                        }
                        let mut pixel = [0; 4];
                        if let Some(dist) = &dist {
                            let a = (pad as f32 + 1. - dist[y * w + x]).clamp(0., 1.);
                            if a > 0. {
                                over(&mut pixel, text.stroke_color, (255. * a).round() as u32);
                            }
                        }
                        if (pad..gw + pad).contains(&x) && (pad..gh + pad).contains(&y) {
                            let a = glyphs.alpha[(y - pad) * gw + x - pad];
                            if a > 0 {
                                over(&mut pixel, text.color, a as u32);
                            }
                        }
                        if pixel[3] != 0 {
                            ink.set(cols, xx, yy, pixel, 0);
                            bounds[0] = bounds[0].min(xx as f32);
                            bounds[1] = bounds[1].min(yy as f32);
                            bounds[2] = bounds[2].max(xx as f32 + 1.);
                            bounds[3] = bounds[3].max(yy as f32 + 1.);
                        }
                    }
                }
                self.text_bounds = Some(bounds);
            }
            ComicObject::Balloon(balloon) => {
                let path = balloon.contour();
                if let Some(color) = balloon.fill {
                    let mut fill = Coverage::new(self.source);
                    fill.fill(&path);
                    fill.paint(&mut ink, color);
                }
                let mut border = Coverage::new(self.source);
                border.outline(&path, balloon.weight);
                border.paint(&mut ink, balloon.color);
            }
            ComicObject::Frame(frame) => {
                let mut border = Coverage::new(self.source);
                for panel in frame.panels()? {
                    border.outline(&panel, frame.weight);
                }
                border.paint(&mut ink, frame.color);
            }
            ComicObject::Lines(lines) => {
                let mut drawing = Coverage::new(self.source);
                drawing.effects(lines);
                drawing.paint(&mut ink, lines.color);
            }
        }
        ink.retain(|_, t| t.iter().any(|&a| a != 0));
        Some(ink)
    }
}
