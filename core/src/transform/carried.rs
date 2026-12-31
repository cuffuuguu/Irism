//! Keep a partially clipped selection movable. Subsequent transforms start
//! from the same uncut source so even soft edges crossing the viewport twice
//! are sampled only once. The visible mask remains safe for normal tools.
use super::*;
use crate::model::Outside;

#[derive(Debug)]
struct Planes {
    id: u32,
    pigment: bool,
    ink: Ink,
    outside: Arc<Outside>,
}
impl Planes {
    fn new(layer: &Layer) -> Self {
        Self {
            id: layer.id,
            pigment: layer.extra.has_pigment,
            ink: layer.tint_input().clone(),
            outside: layer.outside.clone(),
        }
    }
    fn matches(&self, layer: &Layer) -> bool {
        // Undo restores the very same COW buffers. A fresh brush edit,
        // different layer set, or changed hidden pixels ends continuation.
        self.id == layer.id
            && self.pigment == layer.extra.has_pigment
            && std::ptr::eq(&*self.ink, &**layer.tint_input())
            && Arc::ptr_eq(&self.outside, &layer.outside)
    }
}

#[derive(Debug)]
pub(crate) struct CarriedSelection {
    pub(super) mask: Selection,
    pub(super) offset: Transform,
    before: Vec<Planes>,
    after: Vec<Planes>,
}

impl CarriedSelection {
    pub(super) fn capture(
        page: &Page,
        rows: &[usize],
        mask: &Selection,
        tr: Transform,
    ) -> Option<Self> {
        let [dx, dy] = off_canvas::integer_shift(tr)?;
        if dx.unsigned_abs() > 2_000_000 || dy.unsigned_abs() > 2_000_000 {
            return None;
        }
        let [l, t, r, b] = mask.bounds().map(|n| n as i64);
        if l + dx >= 0 && t + dy >= 0 && r + dx <= page.w as i64 && b + dy <= page.h as i64 {
            return None;
        }
        let mut mask = mask.clone();
        mask.carried = None;
        Some(Self {
            mask,
            offset: tr,
            before: rows.iter().map(|&i| Planes::new(&page.layers[i])).collect(),
            after: Vec::new(),
        })
    }

    pub(super) fn attach(mut self, page: &Page, rows: &[usize], mask: &mut Selection) {
        self.after = rows.iter().map(|&i| Planes::new(&page.layers[i])).collect();
        mask.carried = Some(Arc::new(self));
    }

    pub(super) fn restore(&self, page: &mut Page, rows: &[usize]) {
        for (source, &i) in self.before.iter().zip(rows) {
            let l = &mut page.layers[i];
            if source.pigment {
                l.pigment = source.ink.clone();
            } else {
                l.tiles = source.ink.clone();
            }
            l.outside = source.outside.clone();
        }
    }
}

impl Engine {
    pub(super) fn carried_selection(&self, rows: &[usize]) -> Option<&Arc<CarriedSelection>> {
        let carried = self.selection()?.carried.as_ref()?;
        let p = self.doc();
        (rows.len() == carried.after.len()
            && rows
                .iter()
                .zip(&carried.after)
                .all(|(&i, expected)| expected.matches(&p.layers[i])))
        .then_some(carried)
    }
}
