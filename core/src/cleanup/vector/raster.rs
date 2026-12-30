//! Union the variable-width segment coverage before applying stroke opacity.
//! Subdivide long diagonals to keep work proportional to the painted strip.
use super::*;

impl VectorDrawing {
    pub(super) fn render(&self, w: usize, h: usize, previous: Option<&Ink>) -> Option<Ink> {
        // New paths append in paint order. Reuse the sparse cache of every
        // earlier stroke; editing an existing node rebuilds the composite.
        let mut ink = previous.cloned().unwrap_or_default();
        let first = if previous.is_some() {
            self.paths.len().saturating_sub(1)
        } else {
            0
        };
        let cols = w.div_ceil(SIDE);
        let mut budget = 120_000_000usize;
        for path in &self.paths[first..] {
            let mut mask = Matte::default();
            for edge in path.nodes.windows(2) {
                let a = edge[0].pos();
                let b = edge[1].pos();
                let ab = b - a;
                let denom = ab.length_squared().max(1e-12);
                let radius = edge[0].width.max(edge[1].width) * 0.5 + 0.5;
                let count = (ab.abs().max_element() / (radius * 2.).max(12.))
                    .ceil()
                    .max(1.) as usize;
                budget = budget.checked_sub(count)?;
                for j in 0..count {
                    let p = a + ab * (j as f32 / count as f32);
                    let q = a + ab * ((j + 1) as f32 / count as f32);
                    let lo = p.min(q) - Vec2::splat(radius);
                    let hi = p.max(q) + Vec2::splat(radius);
                    let x0 = (lo.x as usize).min(w);
                    let x1 = (hi.x.ceil() as usize).min(w);
                    let y0 = (lo.y as usize).min(h);
                    let y1 = (hi.y.ceil() as usize).min(h);
                    budget = budget.checked_sub((x1 - x0) * (y1 - y0))?;
                    for y in y0..y1 {
                        for x in x0..x1 {
                            let delta = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - a;
                            let t = (delta.dot(ab) / denom).clamp(0., 1.);
                            let width = edge[0].width + t * (edge[1].width - edge[0].width);
                            let coverage =
                                (width * 0.5 + 0.5 - (delta - ab * t).length()).clamp(0., 1.);
                            let alpha = (coverage * path.color[3] as f32).round() as u8;
                            if alpha != 0 {
                                let (key, i) = at(cols, x, y);
                                let sample = &mut mask.edit(key, 0)[i];
                                *sample = (*sample).max(alpha);
                            }
                        }
                    }
                }
            }
            let [r, g, b, _] = path.color;
            for (&key, coverage) in mask.iter() {
                budget = budget.checked_sub(AREA)?;
                let tile = ink.edit(key, 0);
                for (pixel, &a) in tile.chunks_exact_mut(4).zip(coverage.iter()) {
                    if a != 0 {
                        over(pixel, [r, g, b], a as u32);
                    }
                }
            }
        }
        Some(ink)
    }
}
