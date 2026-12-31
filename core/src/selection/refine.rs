//! Selection edits are computed on immutable coverage, so a preview can be
//! discarded without touching the working layer, selection or undo stack.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionEdge {
    Grow,
    Shrink,
    Feather,
    Smooth,
    Border,
}

impl SelectionEdge {
    pub fn command(id: &str) -> Option<Self> {
        Some(match id {
            "sel.grow" => Self::Grow,
            "sel.shrink" => Self::Shrink,
            "sel.feather" => Self::Feather,
            "sel.smooth" => Self::Smooth,
            "sel.border" => Self::Border,
            _ => return None,
        })
    }
}

impl Selection {
    /// A bounded, padded crop around a real point on the contour. Small radii
    /// use the same pixel grid as the final operation, even on a large canvas.
    /// Larger radii use a reduced sample so the transition fits in the proof.
    pub fn edge_proof(&self, size: [usize; 2], mode: SelectionEdge, radius: usize) -> Vec<[u8; 2]> {
        const W: usize = 192;
        const H: usize = 128;
        if !(1..=256).contains(&radius) {
            return vec![];
        }
        let [left, top, right, bottom] = self.bounds();
        let x = (left..right)
            .find(|&x| self.sample(x, top) > 0)
            .unwrap_or(left);
        let step = radius.div_ceil(24);
        let pad = radius.div_ceil(step);
        let w = W + 2 * pad;
        let h = H + 2 * pad;
        let span = |origin: usize, length: usize, n: usize| {
            origin as isize - ((n / 2 - (length / step / 2).min(n / 4)) * step) as isize
        };
        let x0 = span(x, right - x, w);
        let y0 = span(top, bottom - top, h);
        let mut input = vec![0; w * h];
        for (i, v) in input.iter_mut().enumerate() {
            *v = self.sample(
                (x0 + ((i % w) * step) as isize) as usize,
                (y0 + ((i / w) * step) as isize) as usize,
            );
        }
        let mut proof = vec![[0, 0]; W * H];
        let Some(crop) = Self::trim([0, 0, w, h], input) else {
            return proof;
        };
        let result = crop.refined(w, h, mode, pad);
        for (i, v) in proof.iter_mut().enumerate() {
            let (x, y) = (i % W + pad, i / W + pad);
            if (x0 + (x * step) as isize) as usize >= size[0]
                || (y0 + (y * step) as isize) as usize >= size[1]
            {
                continue;
            }
            *v = [
                crop.sample(x, y),
                result.as_ref().map_or(0, |s| s.sample(x, y)),
            ];
        }
        proof
    }

    /// Border is centred on the original outline, with radius on each side.
    pub fn refined(&self, w: usize, h: usize, mode: SelectionEdge, radius: usize) -> Option<Self> {
        if !(1..=256).contains(&radius)
            || self.rect[2] > w
            || self.rect[3] > h
            || w.checked_mul(h)? > MAX_PIXELS
        {
            return None;
        }
        match mode {
            SelectionEdge::Grow | SelectionEdge::Shrink => {
                self.offset(w, h, radius, mode == SelectionEdge::Grow, false)
            }
            SelectionEdge::Border => {
                let outer = self.offset(w, h, radius, true, false)?;
                let Some(inner) = self.offset(w, h, radius, false, false) else {
                    return Some(outer);
                };
                let [l, t, r, b] = outer.rect;
                let mut values = Vec::with_capacity((r - l) * (b - t));
                for y in t..b {
                    for x in l..r {
                        values.push(outer.sample(x, y).saturating_sub(inner.sample(x, y)));
                    }
                }
                Selection::trim(outer.rect, values)
            }
            SelectionEdge::Smooth | SelectionEdge::Feather => {
                let [left, top, right, bottom] = self.rect;
                let l = left.saturating_sub(radius);
                let t = top.saturating_sub(radius);
                let r = (right + radius).min(w);
                let b = (bottom + radius).min(h);
                let (width, height) = (r - l, b - t);
                let mut values = vec![0; width * height];
                let mut line = vec![0; width.max(height)];
                for (y, row) in values.chunks_exact_mut(width).enumerate() {
                    for (x, value) in line[..width].iter_mut().enumerate() {
                        *value = self.sample(l + x, t + y);
                    }
                    tent(&line[..width], radius, |x, value| row[x] = value);
                }
                for x in 0..width {
                    for (v, row) in line.iter_mut().zip(values.chunks_exact(width)) {
                        *v = row[x];
                    }
                    tent(&line[..height], radius, |y, value| {
                        // Return the blurred contour to a one-pixel transition
                        // for smoothing. Feather retains the entire falloff.
                        values[y * width + x] = if mode == SelectionEdge::Smooth {
                            ((value as f32 - 127.5) * (radius + 1) as f32 + 127.5).round() as u8
                        } else {
                            value
                        };
                    });
                }
                Self::trim([l, t, r, b], values)
            }
        }
    }
}

// Two running box sums give a symmetric triangular kernel with support
// [-radius, radius]. Integer accumulation keeps equal edges deterministic.
fn tent(line: &[u8], radius: usize, mut output: impl FnMut(usize, u8)) {
    let get = |x: usize| line.get(x).copied().unwrap_or(0) as i32;
    let side = radius as i32 + 1;
    let norm = side * side;
    let mut sum = (0..=radius)
        .map(|x| get(x) * (side - x as i32))
        .sum::<i32>();
    let mut back = get(0);
    let mut front = (1..=radius + 1).map(get).sum::<i32>();
    for x in 0..line.len() {
        output(x, ((sum + norm / 2) / norm) as u8);
        sum += front - back;
        back += get(x + 1) - get(x.wrapping_sub(radius));
        front += get(x + radius + 2) - get(x + 1);
    }
}

impl Engine {
    pub fn refine_selection(&mut self, mode: SelectionEdge, radius: usize) -> bool {
        if !(1..=256).contains(&radius) || self.is_drawing() {
            return false;
        }
        let Some(sel) = self.selection() else {
            return false;
        };
        let next = sel.refined(self.doc().width(), self.doc().height(), mode, radius);
        self.set_selection(next, Combine::Replace)
    }

    pub fn lasso_fill(&mut self, points: &[[f32; 2]], color: Rgba, erase: bool) -> bool {
        if self.quick_mask()
            || self.is_drawing()
            || self.selected_layers().len() != 1
            || !matches!(self.target(), Target::Pixels | Target::Mask)
        {
            return false;
        }
        // An invalid or empty outline must never fall through to a full fill.
        let Ok(Some(mask)) = self.lasso_mask::<4>(points) else {
            return false;
        };
        if !erase {
            return self.paint_selection(self.selection.clone(), Some(mask), |_, _| color);
        }
        if self.target() == Target::Mask {
            return self.paint_selection(self.selection.clone(), Some(mask), |_, _| [0, 0, 0, 255]);
        }
        if let Some(existing) = self.selection() {
            let [l, t, r, b] = mask.rect;
            let mut values = Vec::with_capacity((r - l) * (b - t));
            for y in t..b {
                for x in l..r {
                    values.push(mul(mask.sample(x, y), existing.sample(x, y)));
                }
            }
            let Some(mask) = Selection::trim(mask.rect, values) else {
                return false;
            };
            self.clear_selection(Some(mask))
        } else {
            self.clear_selection(Some(mask))
        }
    }
}
