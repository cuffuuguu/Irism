//! Empty cells must be closed in the sampled art AND fully covered by
//! the gesture. Neither the selection nor the gesture creates new walls.
use super::*;
use crate::paint_ops::{flood, grow_to_ink, recover_narrow};

impl Selection {
    /// An inward edge filter: only soften staircase corners. Never move a
    /// selected pixel to the far side of a one-pixel barrier.
    pub(crate) fn sample_edges(self, enabled: bool) -> Self {
        if !enabled || self.is_rectangle() {
            return self;
        }
        let [l, t, r, b] = self.bounds();
        let mut data = Vec::with_capacity((r - l) * (b - t));
        for y in t..b {
            for x in l..r {
                let mut a = self.sample(x, y);
                if a != 0 {
                    let left = self.sample(x.wrapping_sub(1), y);
                    let right = self.sample(x + 1, y);
                    let top = self.sample(x, y.wrapping_sub(1));
                    let bottom = self.sample(x, y + 1);
                    if (left == 0) != (right == 0) && (top == 0) != (bottom == 0) {
                        a = mul(a, 192);
                    }
                }
                data.push(a);
            }
        }
        Self::trim([l, t, r, b], data).unwrap_or(self)
    }
}

fn brush_coverage(path: &[[f32; 2]], diameter: f32, w: usize, h: usize) -> Option<Selection> {
    if !crate::flats::path_valid(path)
        || !diameter.is_finite()
        || !(0.01..=4096.).contains(&diameter)
    {
        return None;
    }
    let radius = (diameter * 0.5).max(0.5);
    let mut coverage = vec![0; w * h];
    let mut budget = 256_000_000usize;
    let mut exhausted = false;
    let r = radius.floor() as usize;
    // Sample coalesced packets at one pixel intervals. Each disk stamps
    // spans rather than testing the full canvas for each move.
    if !crate::flats::sample_drag(w, h, path, |i| {
        if exhausted {
            return;
        }
        let (x, y) = (i % w, i / w);
        for j in y.saturating_sub(r)..=(y + r).min(h - 1) {
            let dy = y.abs_diff(j) as f32;
            let dx = (radius * radius - dy * dy).sqrt() as usize;
            let l = x.saturating_sub(dx);
            let right = (x + dx + 1).min(w);
            if right - l > budget {
                exhausted = true;
                return;
            }
            budget -= right - l;
            coverage[j * w + l..j * w + right].fill(255);
        }
    }) || exhausted
    {
        return None;
    }
    Selection::from_mask(w, h, coverage)
}

impl Engine {
    pub fn bucket_enclose_from(
        &mut self,
        path: &[[f32; 2]],
        tolerance: u8,
        source: impl Into<SampleOptions>,
        gap: u8,
        expand: i8,
        color: Rgba,
    ) -> bool {
        if self.is_drawing() || self.quick_mask() {
            return false;
        }
        // Reuse the same binary winding rule as the lasso. Neither the
        // active selection nor its reselect history belongs to this gesture.
        let selection = self.selection.take();
        let prior = self.last_selection.take();
        let valid = self.select_lasso(path, Combine::Replace);
        let polygon = std::mem::replace(&mut self.selection, selection);
        self.last_selection = prior;
        valid
            && polygon.is_some_and(|area| {
                self.closed_cells(area, tolerance, source.into(), gap, expand, color)
            })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn bucket_unfilled_from(
        &mut self,
        path: &[[f32; 2]],
        diameter: f32,
        tolerance: u8,
        source: impl Into<SampleOptions>,
        gap: u8,
        expand: i8,
        color: Rgba,
    ) -> bool {
        if self.is_drawing() || self.quick_mask() {
            return false;
        }
        brush_coverage(path, diameter, self.state.w, self.state.h).is_some_and(|area| {
            self.closed_cells(area, tolerance, source.into(), gap, expand, color)
        })
    }

    fn closed_cells(
        &mut self,
        area: Selection,
        tolerance: u8,
        options: SampleOptions,
        gap: u8,
        expand: i8,
        color: Rgba,
    ) -> bool {
        let p = &self.state.page;
        let (w, h) = (p.w, p.h);
        if self.target() != Target::Pixels
            || p.current().kind != Kind::Paint
            || !p.editable(p.active)
            || color[3] == 0
            || gap > 32
            || expand.unsigned_abs() > 32
            || w < 3
            || h < 3
        {
            return false;
        }
        let Some(mut view) = self.sample_view(options) else {
            return false;
        };
        let centers = if options.vector_path {
            let Some(points) = view.use_centerlines() else {
                return false;
            };
            points
        } else {
            Vec::new()
        };
        let target = options.closed_target;
        let Some(mut mask) = view.mask(|c| {
            let skip = c[3] != 0 && options.skip_color == Some([c[0], c[1], c[2]]);
            u8::from(!skip && target.matches(c, tolerance))
        }) else {
            return false;
        };
        for &i in &centers {
            mask[i as usize] = 0;
        }
        // Existing colour on the destination is a boundary even when the
        // chosen source is a separate ink layer.
        let destination = &p.layers[p.active];
        let Some(chain) = p.chain(p.active) else {
            return false;
        };
        let masked: Vec<_> = chain
            .into_iter()
            .filter(|&j| {
                let layer = &p.layers[j];
                layer.info.mask && layer.mask_enabled
            })
            .collect();
        for (&key, tile) in destination.tiles.iter() {
            let left = key as usize % p.cols() * SIDE;
            let top = key as usize / p.cols() * SIDE;
            for (j, &c) in tile.as_chunks::<4>().0.iter().enumerate() {
                let (x, y) = (left + j % SIDE, top + j / SIDE);
                if x < w
                    && y < h
                    && !target.writable(c, tolerance)
                    && masked.iter().all(|&j| p.mask_at(j, x, y) != 0)
                {
                    mask[y * w + x] = 0;
                }
            }
        }
        if gap > 0 {
            mask = super::seal_sample_gaps(mask, w, h, gap as usize, options.fill_narrow);
            if options.fill_narrow {
                recover_narrow(&mut mask, w, h);
            }
        }
        // Discard every component that has even a single pixel outside
        // the gesture or touches the canvas edge. Do this before clipping.
        for i in 0..mask.len() {
            if mask[i] != 1 {
                continue;
            }
            let (x, y) = (i % w, i / w);
            if x == 0 || y == 0 || x + 1 == w || y + 1 == h || area.sample(x, y) == 0 {
                flood(&mut mask, w, h, x, y, 1, 0);
            }
        }
        if !mask.contains(&1) {
            return false;
        }
        if options.include_path {
            for i in centers {
                let i = i as usize;
                let (x, y) = (i % w, i / w);
                if x > 0
                    && y > 0
                    && x + 1 < w
                    && y + 1 < h
                    && [i - 1, i + 1, i - w, i + w]
                        .into_iter()
                        .any(|j| mask[j] == 1)
                {
                    mask[i] = 2;
                }
            }
        }
        for v in &mut mask {
            if *v != 0 {
                *v = 255;
            }
        }
        if expand > 0 {
            // Only underpaint up to a rising ink edge. A free geometric
            // expansion can pass through a thin contour to the outer paper.
            let Some(density) = view.mask(|[r, g, b, a]| mul(a, 255 - grey([r, g, b]))) else {
                return false;
            };
            grow_to_ink(&mut mask, &density, w, expand as usize);
        }
        for (i, v) in mask.iter_mut().enumerate() {
            if *v == 0 {
                continue;
            }
            let (x, y) = (i % w, i / w);
            if area.sample(x, y) == 0
                || !target.writable(p.pixel(p.active, x, y), tolerance)
                || masked.iter().any(|&j| p.mask_at(j, x, y) == 0)
            {
                *v = 0;
            }
        }
        let Some(mut region) = Selection::from_mask(w, h, mask) else {
            return false;
        };
        if expand < 0 {
            let Some(shrunk) = region.offset(
                w,
                h,
                expand.unsigned_abs() as usize,
                false,
                options.expansion == SampleExpansion::Square,
            ) else {
                return false;
            };
            region = shrunk;
        }
        self.paint_selection(
            self.selection.clone(),
            Some(region.sample_edges(options.anti_alias)),
            |_, _| color,
        )
    }
}
