//! Union the variable-width segment coverage before applying stroke opacity.
//! Subdivide long diagonals to keep work proportional to the painted strip.
use super::*;

/// The edit affects the old and new centreline footprints, not the entire
/// layer's rendered cache. Allow a small halo for native antialiasing.
fn raster_segment(
    mask: &mut Matte,
    [w, h]: [usize; 2],
    origin: [i32; 2],
    pair: &[VectorNode],
    opacity: Option<u8>,
    (tip, grain): (VectorTip, [i32; 2]),
    budget: &mut usize,
) -> Option<()> {
    let a = pair[0].pos();
    let b = pair[1].pos();
    let ab = b - a;
    let halo = if opacity.is_none() { 2.5 } else { 0.5 };
    let radius = pair[0].width.max(pair[1].width) * 0.5 + halo;
    let denom = ab.length_squared().max(1e-12);
    let nib_dir = tip.metric(ab);
    let nib_denom = nib_dir.length_squared().max(1e-12);
    let count = (ab.abs().max_element() / (radius * 2.).max(12.))
        .ceil()
        .max(1.) as usize;
    *budget = budget.checked_sub(count)?;
    let cols = w.div_ceil(SIDE);
    let offset = Vec2::new(origin[0] as f32, origin[1] as f32);
    for j in 0..count {
        let p = a + ab * (j as f32 / count as f32);
        let q = a + ab * ((j + 1) as f32 / count as f32);
        let lo = p.min(q) - Vec2::splat(radius) - offset;
        let hi = p.max(q) + Vec2::splat(radius) - offset;
        let (x0, x1) = ((lo.x as usize).min(w), (hi.x.ceil() as usize).min(w));
        let (y0, y1) = ((lo.y as usize).min(h), (hi.y.ceil() as usize).min(h));
        *budget = budget.checked_sub((x1 - x0) * (y1 - y0))?;
        for y in y0..y1 {
            for x in x0..x1 {
                let delta = Vec2::new(
                    (x as i32 + origin[0]) as f32 + 0.5,
                    (y as i32 + origin[1]) as f32 + 0.5,
                ) - a;
                let t = (delta.dot(ab) / denom).clamp(0., 1.);
                let width = pair[0].width + t * (pair[1].width - pair[0].width);
                let distance = (delta - ab * t).length();
                let envelope = (width * 0.5 + halo - distance).clamp(0., 1.);
                let coverage = if tip == VectorTip::Round || envelope == 0. {
                    envelope
                } else {
                    let d = tip.metric(delta);
                    let u = (d.dot(nib_dir) / nib_denom).clamp(0., 1.);
                    let radius = (pair[0].width + u * (pair[1].width - pair[0].width)) * 0.5;
                    tip.deposit(
                        d - nib_dir * u, radius,
                        (x as i32 + origin[0]).wrapping_sub(grain[0]),
                        (y as i32 + origin[1]).wrapping_sub(grain[1]),
                    ).min(envelope)
                };
                let alpha = match opacity {
                    Some(v) => (coverage * v as f32).round() as u8,
                    None if coverage > 0. => 255,
                    None => 0,
                };
                if alpha > 0 {
                    let (key, i) = at(cols, x, y);
                    let sample = &mut mask.edit(key, 0)[i];
                    *sample = (*sample).max(alpha);
                }
            }
        }
    }
    Some(())
}

impl VectorDrawing {
    fn mark_change(
        &self,
        old: &Self,
        (index, range): &Replacement,
        mut mark: impl FnMut(&[VectorNode]) -> Option<()>,
    ) -> Option<()> {
        let before = &old.paths.get(*index)?.nodes;
        let replacement = self.paths.get(range.clone())?;
        if let [path] = replacement {
            let after = &path.nodes;
            if path.color != old.paths[*index].color || self.tip(range.start) != old.tip(*index) {
                for edge in after.windows(2) {
                    mark(edge)?;
                }
            } else if before.len() == after.len() {
                for (a, b) in before.windows(2).zip(after.windows(2)) {
                    if a != b {
                        mark(a)?;
                        mark(b)?;
                    }
                }
            } else {
                // Adding/removing a vertex shifts every following index.
                let common = before.len().min(after.len());
                let prefix = before.iter().zip(after).take_while(|(a, b)| a == b).count();
                let suffix = before
                    .iter()
                    .rev()
                    .zip(after.iter().rev())
                    .take(common - prefix)
                    .take_while(|(a, b)| a == b)
                    .count();
                for path in [before, after] {
                    let end = (path.len() + 1 - suffix).min(path.len());
                    for edge in path[prefix.saturating_sub(1)..end].windows(2) {
                        mark(edge)?;
                    }
                }
            }
        } else {
            // Trim may remove the path or replace it with two open pieces.
            for edge in before
                .windows(2)
                .chain(replacement.iter().flat_map(|p| p.nodes.windows(2)))
            {
                mark(edge)?;
            }
        }
        Some(())
    }

    pub(super) fn render_change(
        &self,
        w: usize,
        h: usize,
        old: &Self,
        changes: &[Replacement],
        cache: &Ink,
    ) -> Option<Ink> {
        if changes.is_empty() {
            let mut ink = cache.clone();
            self.paint_paths([w, h], [0, 0], &mut ink, old.paths.len(), None)?;
            return Some(ink);
        }
        if changes.iter().any(|(i, _)| old.curved_paths.contains(i)) {
            return self.render(w, h, None);
        }
        // Union all modified footprints before repainting. A crossing shared
        // by multiple selected strokes must be blended only once.
        let mut dirty = Matte::default();
        let mut budget = 120_000_000usize;
        for change in changes {
            self.mark_change(old, change, |edge| {
                raster_segment(&mut dirty, [w, h], [0, 0], edge, None, (VectorTip::Round, [0; 2]), &mut budget)
            })?;
        }
        let mut ink = cache.clone();
        if dirty.is_empty() {
            return Some(ink);
        }
        // Recompose the complete stack at crossings. Outside the edit use
        // the actual cached bytes, even within the same 64 px tile.
        for (&key, mask) in dirty.iter() {
            if !ink.contains_key(&key) {
                continue;
            }
            let tile = ink.edit(key, 0);
            for (i, px) in tile.chunks_exact_mut(4).enumerate() {
                if mask[i] != 0 {
                    px.fill(0);
                }
            }
        }
        self.paint_paths([w, h], [0, 0], &mut ink, 0, Some(&dirty))?;
        for &key in dirty.keys() {
            ink.compact(key, 0);
        }
        Some(ink)
    }

    pub(crate) fn render(&self, w: usize, h: usize, previous: Option<&Ink>) -> Option<Ink> {
        // New paths append in paint order. Reuse the sparse cache of every
        // earlier stroke; editing an existing node rebuilds the composite.
        let mut ink = previous.cloned().unwrap_or_default();
        let first = if previous.is_some() {
            self.paths.len().saturating_sub(1)
        } else {
            0
        };
        self.paint_paths([w, h], [0, 0], &mut ink, first, None)?;
        Some(ink)
    }

    /// Rasterizing ends the lifetime of the editable paths. Preserve the
    /// cached on-paper bytes and render the hidden ink into signed tiles.
    /// The drawing can span a vast sparse area, so never allocate its bbox.
    pub(crate) fn rasterize_outer(&self, layer: &mut Layer, w: usize, h: usize) -> Option<()> {
        let Some([l, t, r, b]) = self.ink_bounds() else { return Some(()) };
        if l >= 0 && t >= 0 && r <= w as i32 && b <= h as i32 {
            return Some(());
        }
        let size = [(r - l).max(1) as usize, (b - t).max(1) as usize];
        let mut ink = Ink::default();
        self.paint_paths(size, [l, t], &mut ink, 0, None)?;
        let cols = size[0].div_ceil(SIDE);
        for (&key, tile) in ink.iter() {
            let left = l + (key as usize % cols * SIDE) as i32;
            let top = t + (key as usize / cols * SIDE) as i32;
            if left >= 0 && top >= 0 && left + SIDE as i32 <= w as i32 && top + SIDE as i32 <= h as i32 {
                continue;
            }
            for (i, &pixel) in tile.as_chunks::<4>().0.iter().enumerate() {
                if pixel[3] == 0 {
                    continue;
                }
                let x = left + (i % SIDE) as i32;
                let y = top + (i / SIDE) as i32;
                if (x < 0 || y < 0 || x >= w as i32 || y >= h as i32)
                    && !layer.write_outer(x, y, pixel)
                {
                    return None;
                }
            }
        }
        Some(())
    }

    fn paint_paths(
        &self,
        size: [usize; 2],
        origin: [i32; 2],
        ink: &mut Ink,
        first: usize,
        dirty: Option<&Matte>,
    ) -> Option<()> {
        let mut budget = 120_000_000usize;
        for (index, path) in self.paths.iter().enumerate().skip(first) {
            let tip = (self.tip(index), self.grain_origin.unwrap_or_default());
            let mut mask = Matte::default();
            for edge in path.nodes.windows(2) {
                raster_segment(&mut mask, size, origin, edge, Some(path.color[3]), tip, &mut budget)?;
            }
            let [r, g, b, _] = path.color;
            for (&key, coverage) in mask.iter() {
                budget = budget.checked_sub(AREA)?;
                let region = dirty.and_then(|mask| mask.get(&key));
                if dirty.is_some() && region.is_none() {
                    continue;
                }
                let tile = ink.edit(key, 0);
                for (i, (pixel, &a)) in tile.chunks_exact_mut(4).zip(coverage.iter()).enumerate() {
                    if a != 0 && region.is_none_or(|m| m[i] != 0) {
                        over(pixel, [r, g, b], a as u32);
                    }
                }
            }
        }
        Some(())
    }
}
