//! A detached layer mask moves in the same document space as the paint.
//! Defer every write until an edit transaction can own the complete change.
use super::off_canvas::Channel;
use super::*;
impl Layer {
    pub(super) fn mesh_outside(&self, mask: bool) -> bool {
        if mask {
            return self.mask.is_empty() && !self.outside.mask.is_empty();
        }
        let hidden = if self.extra.has_pigment {
            &self.outside.pigment
        } else {
            &self.outside.tiles
        };
        self.vector_outside || self.tint_input().is_empty() && !hidden.is_empty()
    }
}

impl Engine {
    pub(crate) fn mask_bounds(&self) -> Option<[usize; 4]> {
        if !self.independent_mask() {
            return None;
        }
        let p = self.doc();
        let l = &p.layers[p.active];
        let [x, y, r, b] = retained::extent(&l.mask, [p.w, p.h], l.mask_default)
            .unwrap_or([0, 0, p.w as i64, p.h as i64]);
        Some([x as usize, y as usize, r as usize, b as usize])
    }
}
fn rejoin_mask(original: u8, default: u8, cut: u8, value: u8, coverage: u8) -> u8 {
    let remain = 255 - cut.max(coverage);
    let cleared = cut.saturating_sub(coverage);
    ((u32::from(original) * u32::from(remain)
        + u32::from(default) * u32::from(cleared)
        + u32::from(value) * u32::from(coverage)
        + 127)
        / 255) as u8
}
impl Map<'_> {
    pub(super) fn sample_mask(
        self,
        source: &Layer,
        selection: &Selection,
        pos: [i64; 2],
    ) -> (u8, u8) {
        let [x, y] = pos;
        let d = source.mask_default;
        let cols = self.src[0].div_ceil(SIDE);
        let (original, cut) =
            if x >= 0 && y >= 0 && x < self.src[0] as i64 && y < self.src[1] as i64 {
                (
                    source.mask.read(cols, x as usize, y as usize, d)[0],
                    selection.sample(x as usize, y as usize),
                )
            } else {
                (off_canvas::read::<1>(source, Channel::Mask, pos, d)[0], 0)
            };
        let ([v], a) = self.sample_signed(&source.mask, pos, d, Some(selection), None);
        (rejoin_mask(original, d, cut, v, a), a)
    }
    pub(super) fn mask_selection(
        self,
        l: &mut Layer,
        sel: &Selection,
    ) -> Option<Option<Selection>> {
        let original = l.clone();
        let bounds = self.destination(sel.bounds().map(|v| v as i64))?;
        let default = l.mask_default;
        if !self.visit_outside(bounds, |pos| {
            let (value, a) = self.sample_mask(&original, sel, pos);
            a == 0 || off_canvas::write(l, Channel::Mask, pos, [value], default)
        }) {
            return None;
        }
        let [w, h] = self.src;
        let cols = w.div_ceil(SIDE);
        for (x, y, cut) in sel.pixels(w, h) {
            let old = l.mask.read(cols, x, y, default)[0];
            l.mask
                .set(cols, x, y, [rejoin_mask(old, default, cut, 0, 0)], default);
        }
        let [x0, y0, r, b] = self.output_bounds(sel.bounds());
        let (x0, y0) = (x0.min(r), y0.min(b));
        let mut moved = vec![0; (r - x0) * (b - y0)];
        for y in y0..b {
            for x in x0..r {
                let (v, a) = self.sample_mask(&original, sel, [x as i64, y as i64]);
                if a != 0 {
                    l.mask.set(cols, x, y, [v], default);
                }
                moved[(y - y0) * (r - x0) + x - x0] = a;
            }
        }
        l.mask.retain(|_, t| t.iter().any(|&v| v != default));
        Arc::make_mut(&mut l.outside)
            .mask
            .retain(|_, t| t.iter().any(|&v| v != default));
        Some(Selection::trim([x0, y0, r, b], moved))
    }
    pub(super) fn mask_layer(self, l: &mut Layer) -> bool {
        let mut temp = Layer::new(l.id, "");
        temp.info.mask = true;
        temp.mask_default = l.mask_default;
        temp.mask = l.mask.clone();
        Arc::make_mut(&mut temp.outside).mask = l.outside.mask.clone();
        if self.retained_channels(&mut temp).is_none() {
            return false;
        }
        l.mask = temp.mask;
        Arc::make_mut(&mut l.outside).mask = temp.outside.mask.clone();
        true
    }
    pub(super) fn art_only(self, l: &mut Layer) -> bool {
        if !l.info.mask || !l.mask_unlinked {
            return self.layer(l);
        }
        let mask = std::mem::take(&mut l.mask);
        let outside = std::mem::take(&mut Arc::make_mut(&mut l.outside).mask);
        let ok = self.layer(l);
        l.mask = mask;
        Arc::make_mut(&mut l.outside).mask = outside;
        ok
    }
}
