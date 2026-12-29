//! Masks use 8-bit coverage throughout, including storage as guide-layer alpha.
use crate::*;
use std::sync::Arc;

impl Selection {
    /// Exact disk dilation, or erosion by taking the maximum of inverted coverage.
    /// A row of power-of-two maxima answers each horizontal disk span in two reads.
    /// Scratch space is proportional to the width, even for large radii.
    fn radial(&self, w: usize, h: usize, radius: usize, grow: bool) -> Option<Self> {
        let [left, top, right, bottom] = self.rect;
        let [l, t, r, b] = if grow {
            [
                left.saturating_sub(radius),
                top.saturating_sub(radius),
                (right + radius).min(w),
                (bottom + radius).min(h),
            ]
        } else {
            if right - left <= radius * 2 || bottom - top <= radius * 2 {
                return None;
            }
            [left + radius, top + radius, right - radius, bottom - radius]
        };
        let width = r - l;
        if self.is_rectangle() {
            if !grow || self.rect == [l, t, r, b] {
                return Self::rect([l, t, r, b]);
            }
            let mut mask = vec![0; width * (b - t)];
            for (y, row) in (t..b).zip(mask.chunks_exact_mut(width)) {
                let dy = y.abs_diff(y.clamp(top, bottom - 1));
                let dx = (radius * radius - dy * dy).isqrt();
                let start = left.saturating_sub(dx).max(l) - l;
                let end = (right + dx).min(r) - l;
                row[start..end].fill(255);
            }
            return Self::trim([l, t, r, b], mask);
        }
        let mut out = vec![0u8; width * (b - t)];
        let mut row = vec![0u8; width + 2 * radius];
        let mut tmp = row.clone();
        let invert = if grow { 0 } else { 255 };
        let offsets: Vec<_> = (0..=radius)
            .rev()
            .map(|dy| {
                let dx = (radius * radius - dy * dy).isqrt();
                (dy, dx)
            })
            .collect();
        for y in top..bottom {
            for (x, v) in (left..right).zip(&mut row[left + radius - l..]) {
                *v = self.sample(x, y) ^ invert;
            }
            // Clear padding not overwritten by samples after swapping row buffers.
            row[..left + radius - l].fill(0);
            row[right + radius - l..].fill(0);
            if row.iter().all(|&v| v == 0) {
                continue;
            }
            let mut block = 1;
            for &(dy, dx) in &offsets {
                let span = 2 * dx + 1;
                while block * 2 <= span {
                    for ((v, &a), &b) in tmp.iter_mut().zip(&row).zip(&row[block..]) {
                        *v = a.max(b);
                    }
                    std::mem::swap(&mut row, &mut tmp);
                    block *= 2;
                }
                let start = radius - dx;
                let end = start + span - block;
                let mut apply = |yy: usize| {
                    if !(t..b).contains(&yy) {
                        return;
                    }
                    let pos = (yy - t) * width;
                    for ((d, &a), &b) in out[pos..pos + width]
                        .iter_mut()
                        .zip(&row[start..])
                        .zip(&row[end..])
                    {
                        *d = (*d).max(a).max(b);
                    }
                };
                apply(y + dy);
                if dy != 0 {
                    apply(y.wrapping_sub(dy));
                }
            }
        }
        if !grow {
            out.iter_mut().for_each(|v| *v = 255 - *v);
        }
        Self::trim([l, t, r, b], out)
    }

    pub(crate) fn selection_ink(&self, cols: usize) -> Ink {
        let mut ink = Ink::default();
        let [l, t, r, b] = self.rect;
        let solid = Arc::new([255, 0, 0, 255].repeat(AREA));
        for ty in t / SIDE..b.div_ceil(SIDE) {
            for tx in l / SIDE..r.div_ceil(SIDE) {
                let key = (ty * cols + tx) as u32;
                if self.is_rectangle()
                    && tx * SIDE >= l
                    && ty * SIDE >= t
                    && (tx + 1) * SIDE <= r
                    && (ty + 1) * SIDE <= b
                {
                    ink.insert(key, solid.clone());
                    continue;
                }
                let tile = ink.edit(key, 0);
                for y in t.max(ty * SIDE)..b.min((ty + 1) * SIDE) {
                    for x in l.max(tx * SIDE)..r.min((tx + 1) * SIDE) {
                        let a = self.sample(x, y);
                        if a != 0 {
                            let j = (y % SIDE * SIDE + x % SIDE) * 4;
                            tile[j..j + 4].copy_from_slice(&[255, 0, 0, a]);
                        }
                    }
                }
                ink.compact(key, 0);
            }
        }
        ink
    }
}

impl Page {
    pub fn is_selection_layer(&self, i: usize) -> bool {
        self.layers.get(i).is_some_and(|l| {
            l.extra.selection_layer && l.role == Role::Guide && l.kind == Kind::Paint
        })
    }
    /// An explicitly selected selection layer takes precedence over the newest one.
    pub fn saved_selection_id(&self) -> Option<u32> {
        if self.is_selection_layer(self.active) {
            return Some(self.current().id);
        }
        (0..self.layer_count())
            .filter(|&i| self.is_selection_layer(i))
            .map(|i| self.layers[i].id)
            .max()
    }
}

impl Engine {
    /// A temporary document provides normal brush dynamics and a separate undo
    /// stack. The original selection is retained for cancellation. No temporary
    /// pixels enter snapshots, exports, project recovery or the artwork history.
    pub fn quick_mask(&self) -> bool {
        self.quick.is_some()
    }
    pub fn start_quick_mask(&mut self) -> bool {
        if self.quick.is_some() || self.is_drawing() {
            return false;
        }
        let Some(mut q) = Self::new(self.state.w, self.state.h, 1) else {
            return false;
        };
        if let Some(s) = &self.selection {
            q.state.page.layers[0].tiles = s.selection_ink(self.state.cols());
            q.active_tiles = q.state.total_tiles();
            self.dirty.extend(q.state.layers[0].tiles.keys());
        }
        q.dirty.clear();
        self.quick = Some(Box::new(q));
        true
    }
    pub fn finish_quick_mask(&mut self, apply: bool) -> bool {
        if self.is_drawing() {
            return false;
        }
        let Some(mut q) = self.quick.take() else {
            return false;
        };
        self.dirty.extend(q.state.layers[0].tiles.keys());
        if apply {
            q.select_opacity(Combine::Replace);
            self.set_selection(q.selection.take(), Combine::Replace);
        }
        self.limit_hit = false;
        true
    }
    pub(crate) fn edit_quick<T>(&mut self, f: impl FnOnce(&mut Engine) -> T) -> T {
        let q = self.quick.as_mut().expect("quick mask active");
        let result = f(q);
        self.dirty.append(&mut q.dirty);
        self.limit_hit = q.limit_hit;
        result
    }
    pub(crate) fn quick_overlay_keys(&self, full_redraw: bool) -> Vec<u32> {
        let Some(q) = &self.quick else {
            return vec![];
        };
        if full_redraw {
            return q.state.layers[0].tiles.keys().copied().collect();
        }
        self.dirty
            .iter()
            .copied()
            .filter(|key| q.state.layers[0].tiles.contains_key(key))
            .collect()
    }
    pub(crate) fn draw_quick_overlay(&self, pixels: &mut [u8], bgra: bool, keys: Vec<u32>) {
        let Some(q) = &self.quick else {
            return;
        };
        let p = &q.state.page;
        let red = if bgra { [0, 0, 255] } else { [255, 0, 0] };
        for key in keys {
            let tile = &p.layers[0].tiles[&key];
            let left = key as usize % p.cols() * SIDE;
            let top = key as usize / p.cols() * SIDE;
            for y in top..(top + SIDE).min(p.h) {
                for x in left..(left + SIDE).min(p.w) {
                    let a = mul(128, tile[4 * ((y - top) * SIDE + x - left) + 3]);
                    let i = (y * p.w + x) * 4;
                    for j in 0..3 {
                        pixels[i + j] = mix(pixels[i + j], red[j], a);
                    }
                }
            }
        }
    }
    pub fn can_reselect(&self) -> bool {
        self.quick.is_none() && self.selection.is_none() && self.last_selection.is_some()
    }
    pub fn reselect(&mut self) -> bool {
        if self.is_drawing() || !self.can_reselect() {
            return false;
        }
        self.selection = self.last_selection.take();
        true
    }
    pub fn resize_selection(&mut self, radius: usize, grow: bool) -> bool {
        let Some(s) = self.selection() else {
            return false;
        };
        if self.is_drawing() || !(1..=256).contains(&radius) {
            return false;
        }
        let next = s.radial(self.state.w, self.state.h, radius, grow);
        self.set_selection(next, Combine::Replace)
    }

    /// Disconnected colour matches are included, preserving source transparency.
    pub fn select_color_range(
        &mut self,
        color: Rgb,
        tolerance: u8,
        merged: bool,
        mode: Combine,
    ) -> bool {
        if self.is_drawing() {
            return false;
        }
        let p = &self.state.page;
        let active = &p.layers[p.active];
        let mut mask = vec![0; p.w * p.h];
        let mut composite = vec![0; BYTES];
        for k in 0..p.span() as u32 {
            let src = if merged {
                p.compose(k, &mut composite, None, View::EXPORT);
                &composite
            } else if let Some(tile) = active.tiles.get(&k) {
                tile.as_ref()
            } else {
                continue;
            };
            let left = k as usize % p.cols() * SIDE;
            let top = k as usize / p.cols() * SIDE;
            for y in top..(top + SIDE).min(p.h) {
                for x in left..(left + SIDE).min(p.w) {
                    let j = ((y - top) * SIDE + x - left) * 4;
                    let c = &src[j..j + 4];
                    if c[3] != 0 && (0..3).all(|i| c[i].abs_diff(color[i]) <= tolerance) {
                        mask[y * p.w + x] = if merged {
                            c[3]
                        } else {
                            mul(c[3], p.mask_at(p.active, x, y))
                        };
                    }
                }
            }
        }
        let matches = Selection::from_mask(p.w, p.h, mask);
        self.set_selection(matches, mode)
    }
    pub fn save_selection(&mut self, name: &str) -> bool {
        let Some(sel) = self.selection.clone() else {
            return false;
        };
        if name.trim().is_empty()
            || name.len() > 1024
            || name.contains('\0')
            || self.state.layer_count() >= MAX_LAYERS
        {
            return false;
        }
        self.edit(|d| {
            let p = &mut d.page;
            let mut layer = p.fresh(name.trim());
            layer.role = Role::Guide;
            layer.hidden = true;
            layer.opacity = 128;
            Arc::make_mut(&mut layer.extra).selection_layer = true;
            layer.tiles = sel.selection_ink(p.cols());
            // Keep both clipping chains and the current editing target intact.
            p.layers.push(layer);
            true
        })
    }
    pub fn restore_selection(&mut self, id: u32) -> bool {
        let Some(i) = self
            .state
            .find(id)
            .filter(|&i| self.state.is_selection_layer(i))
        else {
            return false;
        };
        self.select_layer_opacity(i, Combine::Replace)
    }

    fn outside_selection(&self) -> Option<Selection> {
        if self.is_drawing() || !matches!(self.target, Target::Pixels | Target::Mask) {
            return None;
        }
        let selection = self.selection()?;
        if selection.is_rectangle() && selection.bounds() == [0, 0, self.state.w, self.state.h] {
            return None;
        }
        let full = Selection::rect([0, 0, self.state.w, self.state.h]);
        Selection::combine(full.as_ref(), Some(selection.clone()), Combine::Subtract)
    }
    pub fn clear_outside(&mut self) -> bool {
        let Some(mask) = self.outside_selection() else {
            return false;
        };
        self.clear_selection(Some(mask))
    }
    pub fn fill_outside(&mut self, color: Rgba) -> bool {
        let Some(mask) = self.outside_selection() else {
            return false;
        };
        self.paint_selection(Some(mask), None, |_, _| color)
    }
    /// Stroke inward so the command never paints beyond the selection.
    pub fn stroke_selection(&mut self, width: usize, color: Rgba) -> bool {
        let Some(s) = self.selection() else {
            return false;
        };
        if self.is_drawing()
            || !(1..=256).contains(&width)
            || !matches!(self.target, Target::Pixels | Target::Mask)
        {
            return false;
        }
        let inner = s.radial(self.state.w, self.state.h, width, false);
        let [l, t, r, b] = s.bounds();
        let mut a = Vec::with_capacity((r - l) * (b - t));
        for y in t..b {
            for x in l..r {
                a.push(
                    s.sample(x, y)
                        .saturating_sub(inner.as_ref().map_or(0, |v| v.sample(x, y))),
                );
            }
        }
        let Some(mask) = Selection::trim([l, t, r, b], a) else {
            return false;
        };
        self.paint_selection(Some(mask), None, |_, _| color)
    }
    pub fn line_to_foreground(&mut self, rgb: Rgb) -> bool {
        self.change_line_pixels(Some(rgb))
    }
    pub fn luminance_to_opacity(&mut self) -> bool {
        self.change_line_pixels(None)
    }
    fn change_line_pixels(&mut self, color: Option<Rgb>) -> bool {
        if self.target != Target::Pixels {
            return false;
        }
        let sel = self.selection.clone();
        self.edit(|d| {
            let p = &mut d.page;
            if !p.editable(p.active)
                || p.current().kind != Kind::Paint
                || (p.current().alpha_lock && color.is_none())
            {
                return false;
            }
            let cols = p.cols();
            let layer = &mut p.layers[p.active];
            let mut changed = false;
            for (&key, tile) in layer.tiles.iter_mut() {
                let l = key as usize % cols * SIDE;
                let t = key as usize / cols * SIDE;
                if let Some(s) = &sel {
                    let [x0, y0, x1, y1] = s.bounds();
                    if l >= x1 || t >= y1 || l + SIDE <= x0 || t + SIDE <= y0 {
                        continue;
                    }
                }
                for (i, c) in Arc::make_mut(tile)
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .enumerate()
                {
                    if c[3] == 0 {
                        continue;
                    }
                    let f = sel
                        .as_ref()
                        .map_or(255, |s| s.sample(l + i % SIDE, t + i / SIDE));
                    if f == 0 {
                        continue;
                    }
                    let before = *c;
                    if let Some(rgb) = color {
                        for j in 0..3 {
                            c[j] = mix(c[j], rgb[j], f);
                        }
                    } else {
                        // Premultiplied interpolation toward black ink. Preserve the
                        // original alpha at f=0 and never turn transparent ink opaque.
                        let opacity = 255 - grey([c[0], c[1], c[2]]);
                        let weight = (255 - f) as u32 * 255;
                        let sum = weight + f as u32 * opacity as u32;
                        c[3] = ((before[3] as u32 * sum + 32512) / 65025) as u8;
                        if c[3] == 0 {
                            *c = [0; 4];
                        } else {
                            for v in &mut c[..3] {
                                *v = ((*v as u32 * weight + sum / 2) / sum) as u8;
                            }
                        }
                    }
                    changed |= *c != before;
                }
            }
            if changed {
                layer.tiles.retain(|_, t| t.iter().any(|&v| v != 0));
                Arc::make_mut(&mut layer.extra).traces.clear();
            }
            changed
        })
    }
}
