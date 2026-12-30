//! Non-destructive spread painting. The preview is a disposable composite.
//! Only the sparse transparent overlay is split back to the original pages.
use crate::*;
use std::{collections::BTreeSet, sync::Arc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpreadError {
    Unpaired,
    Dimensions,
    Limit,
    Busy,
}

pub struct SpreadCanvas {
    source: (u128, u64, usize),
    pages: [usize; 2],
    seam: usize,
    bleed: usize,
    ink: Engine,
}

// Clip a source tile horizontally before translating. Each row intersects
// at most two destination tiles, even when trim is not a multiple of SIDE.
fn transfer(
    dst: &mut Ink,
    cols: usize,
    tile: &[u8],
    origin: [usize; 2],
    range: std::ops::Range<usize>,
    dx: usize,
    height: usize,
) {
    let [x, y] = origin;
    let left = x.max(range.start);
    let right = (x + SIDE).min(range.end);
    if left >= right || y >= height {
        return;
    }
    for row in 0..SIDE.min(height - y) {
        let mut src = left;
        while src < right {
            let target = src - range.start + dx;
            let len = (SIDE - target % SIDE).min(right - src);
            let off = (row * SIDE + src - x) * 4;
            let bytes = &tile[off..off + len * 4];
            if bytes.iter().skip(3).step_by(4).any(|&a| a != 0) {
                let key = (y / SIDE * cols + target / SIDE) as u32;
                let pos = (row * SIDE + target % SIDE) * 4;
                dst.edit(key, 0)[pos..pos + bytes.len()].copy_from_slice(bytes);
            }
            src += len;
        }
    }
}

impl Engine {
    /// Remove the existing inner bleed from each side when joining. Outer
    /// edges are untouched. Ink is extended into BOTH inner bleeds on split.
    pub fn join_spread(&self, bleed: usize) -> Result<SpreadCanvas, SpreadError> {
        if self.is_drawing() || self.quick_mask() {
            return Err(SpreadError::Busy);
        }
        let d = self.doc();
        let [Some(a), Some(b)] = d.book_spread(d.page_index()).unwrap().slots else {
            return Err(SpreadError::Unpaired);
        };
        let left = d.sheet(a).unwrap();
        let right = d.sheet(b).unwrap();
        if left.h != right.h || bleed.saturating_mul(2) >= left.w.min(right.w).min(left.h) {
            return Err(SpreadError::Dimensions);
        }
        if [left, right].iter().any(|p| p.layer_count() >= MAX_LAYERS) {
            return Err(SpreadError::Limit);
        }
        let seam = left.w - bleed;
        let mut page =
            Page::new(seam + right.w - bleed, left.h, 2).ok_or(SpreadError::Dimensions)?;
        page.active = 1;
        let cols = page.cols();
        let base = &mut page.layers[0];
        base.locked = true;
        let mut tile = vec![0; BYTES];
        for (p, range, dx) in [(left, 0..seam, 0), (right, bleed..right.w, seam)] {
            let keys: BTreeSet<_> = p
                .layers
                .iter()
                .filter(|l| !l.hidden && l.role == Role::Artwork)
                .flat_map(|l| l.tiles.keys().copied())
                .collect();
            for k in keys {
                p.compose(k, &mut tile, Some(d.settings.paper), View::EXPORT);
                let origin = [k as usize % p.cols() * SIDE, k as usize / p.cols() * SIDE];
                transfer(&mut base.tiles, cols, &tile, origin, range.clone(), dx, p.h);
            }
        }
        let mut snapshot = Snapshot::fresh(page);
        snapshot.settings = d.settings.clone();
        snapshot.rgb_profile = d.rgb_profile.clone();
        Ok(SpreadCanvas {
            source: (d.id(), d.version(), d.page_index()),
            pages: [a, b],
            seam,
            bleed,
            ink: Engine::from_snapshot(snapshot),
        })
    }

    pub fn split_spread(&mut self, canvas: &SpreadCanvas, name: &str) -> bool {
        let d = self.doc();
        if canvas.source != (d.id(), d.version(), d.page_index())
            || d.book_spread(d.page_index()).map(|pair| pair.slots) != Some(canvas.pages.map(Some))
            || canvas.pages.into_iter().enumerate().any(|(side, i)| {
                let width = if side == 0 {
                    canvas.seam
                } else {
                    canvas.doc().width() - canvas.seam
                };
                d.sheet(i)
                    .is_none_or(|p| p.w != width + canvas.bleed || p.h != canvas.doc().height())
            })
            || canvas.ink.is_drawing()
            || name.trim().is_empty()
            || name.len() > 1024
            || name.contains('\0')
        {
            return false;
        }
        let paint = canvas.ink.doc();
        self.edit(|s| {
            let mut changed = false;
            for (i, offset) in [
                (canvas.pages[0], 0),
                (canvas.pages[1], canvas.seam - canvas.bleed),
            ] {
                let j = s.index;
                let page = if i == j {
                    &mut s.page
                } else {
                    Arc::make_mut(&mut s.others[i - usize::from(i > j)])
                };
                let mut image = Ink::default();
                for (&key, tile) in paint.layers[1].tiles.iter() {
                    let origin = [
                        key as usize % paint.cols() * SIDE,
                        key as usize / paint.cols() * SIDE,
                    ];
                    transfer(
                        &mut image,
                        page.cols(),
                        tile,
                        origin,
                        offset..offset + page.w,
                        0,
                        page.h,
                    );
                }
                if image.is_empty() {
                    continue;
                }
                let mut layer = page.fresh(name);
                layer.tiles = image;
                page.active = page.layers.len();
                page.layers.push(layer);
                if !page.valid() {
                    return false;
                }
                changed = true;
            }
            changed
        })
    }
}
impl SpreadCanvas {
    pub fn pages(&self) -> [usize; 2] {
        self.pages
    }
    pub fn seam(&self) -> usize {
        self.seam
    }
    pub fn doc(&self) -> &Snapshot {
        self.ink.doc()
    }
    pub fn begin(&mut self, b: Brush, d: Dynamics, p: Sample) -> bool {
        self.ink.begin_with(b, d, p)
    }
    pub fn push(&mut self, p: Sample) {
        self.ink.push(p);
    }
    pub fn end(&mut self) -> bool {
        self.ink.end()
    }
    pub fn cancel(&mut self) {
        self.ink.cancel()
    }
    pub fn undo(&mut self) -> bool {
        self.ink.undo()
    }
    pub fn redo(&mut self) -> bool {
        self.ink.redo()
    }
    pub fn can_undo(&self) -> bool {
        self.ink.can_undo()
    }
    pub fn can_redo(&self) -> bool {
        self.ink.can_redo()
    }
    pub fn render(&mut self, bgra: &mut [u8]) {
        self.ink.render(bgra, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn stroke(c: &mut SpreadCanvas) {
        let mid = c.seam() as f32;
        assert!(c.begin(
            Brush::default(),
            Dynamics::default(),
            Sample::new(mid - 20., 22., 1.)
        ));
        for i in 1..=40 {
            c.push(Sample::new(mid - 20. + i as f32, 22., 1.));
        }
        assert!(c.end());
    }
    #[test]
    fn spread_split_roundtrip_preserves_text_no_gap_and_single_undo() {
        for right_bound in [false, true] {
            for bleed in [0, 3] {
                let mut e = Engine::new(69, 67, 1).unwrap();
                assert!(e.set_book(BookSettings {
                    right_bound,
                    single_cover: false,
                    ..Default::default()
                }));
                let text = ComicObject::Text(TextBlock {
                    content: "空".into(),
                    at: [4., 5.],
                    ..Default::default()
                });
                let glyph = GlyphMask {
                    origin: [0, 0],
                    size: [5, 6],
                    alpha: vec![255; 30],
                };
                assert!(e.put_lettering(None, "Caption", text.clone(), Some(&glyph)));
                assert!(e.add_sized_page(80, 67));
                let mut c = e.join_spread(bleed).unwrap();
                assert_eq!(c.pages(), if right_bound { [1, 0] } else { [0, 1] });
                assert_eq!(c.doc().width(), 149 - 2 * bleed);
                assert!(!e.split_spread(&c, "Spread"));
                stroke(&mut c);
                let mut original = vec![0; 4 * c.doc().width() * c.doc().height()];
                c.render(&mut original);
                assert!(e.split_spread(&c, "Spread"));
                assert!(!e.split_spread(&c, "Spread"));
                assert_eq!(e.doc().page_index(), 1);
                for (i, offset) in [(c.pages()[0], 0), (c.pages()[1], c.seam() - bleed)] {
                    let p = e.doc().sheet(i).unwrap();
                    for x in 0..p.width() {
                        assert_eq!(p.pixel(p.active(), x, 22), c.doc().pixel(1, offset + x, 22));
                    }
                }
                for x in c.seam() - 3..=c.seam() + 3 {
                    assert_ne!(c.doc().pixel(1, x, 22)[3], 0);
                }
                let mut reopened = Engine::decode(&e.doc().encode()).unwrap();
                let mut again = reopened.join_spread(bleed).unwrap();
                let mut restored = vec![0; original.len()];
                again.render(&mut restored);
                assert_eq!(original, restored);
                assert!(reopened.switch_page(0));
                assert_eq!(reopened.doc().lettering(1).unwrap().object(), &text);
                assert!(reopened.select(1));
                let id = reopened.doc().current().id;
                let replacement = ComicObject::Text(TextBlock {
                    content: "光".into(),
                    at: [7., 8.],
                    ..Default::default()
                });
                assert!(reopened.put_lettering(Some(id), "Caption", replacement, Some(&glyph)));
                assert!(e.undo());
                assert_eq!(e.doc().layer_count(), 1);
                assert_eq!(e.doc().sheet(0).unwrap().layer_count(), 2);
                assert_eq!(e.doc().sheet(0).unwrap().label(), "1");
                assert_eq!(e.doc().label(), "2");
                assert!(e.redo());
                assert_eq!(e.doc().layer_count(), 2);
            }
        }
    }
    #[test]
    fn spread_rejects_single_cover_unpaired_tail_invalid_bleed_and_changed_source() {
        let mut e = Engine::new(32, 40, 1).unwrap();
        assert!(matches!(e.join_spread(0), Err(SpreadError::Unpaired)));
        assert!(e.add_page(false));
        assert!(matches!(e.join_spread(0), Err(SpreadError::Unpaired)));
        assert!(e.add_page(false));
        assert!(matches!(e.join_spread(16), Err(SpreadError::Dimensions)));
        let mut c = e.join_spread(0).unwrap();
        stroke(&mut c);
        assert!(e.rename_page("new"));
        assert!(!e.split_spread(&c, "Spread"));
        assert!(e.add_sized_page(30, 22));
        assert!(e.add_sized_page(30, 45));
        assert!(matches!(e.join_spread(0), Err(SpreadError::Dimensions)));
    }
}
