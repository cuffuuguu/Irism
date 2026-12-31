//! Histogram of the sampled adjustment input. Never count display paper,
//! fully transparent pixels, a layer above the adjustment, or masked-out ink.
use super::*;

impl TonePreview {
    /// Alpha-weighted luma bins at preview resolution. The UI caches these
    /// while dragging an output curve; the source samples do not change.
    pub fn input_histogram(&self) -> [u32; 256] {
        self.input_histograms()[0]
    }
    /// Master luma, red, green and blue, all from the same pre-adjustment sample.
    pub fn input_histograms(&self) -> [[u32; 256]; 4] {
        let mut bins = [[0u32; 256]; 4];
        let page = &self.page;
        let active = page.active();
        let Some(top) = active.checked_sub(1) else {
            return bins;
        };
        let mut parent = page.current().parent;
        // A pass-through folder can feed the correction from outside.
        // A mask, opacity or clipped sibling makes a group isolated.
        if !page.current().clip {
            while let Some(index) = parent.and_then(|id| page.find(id)) {
                let folder = &page.layers[index];
                if !folder.pass_through
                    || folder.opacity != 255
                    || folder.info.mask
                    || page.layers[index + 1..]
                        .iter()
                        .find(|l| l.parent == folder.parent && l.kind != Kind::Cleanup)
                        .is_some_and(|l| l.clip)
                {
                    break;
                }
                parent = folder.parent;
            }
        }
        // A clipped correction receives its own base plus earlier clipped
        // siblings. Other independent layers must not affect its histogram.
        let mut clipped;
        let sampled = if page.current().clip {
            let Some(base) = page.layers[..active]
                .iter()
                .rposition(|l| l.parent == parent && !l.clip && l.kind != Kind::Cleanup)
            else {
                return bins;
            };
            clipped = page.clone();
            for l in &mut clipped.layers[..base] {
                if l.parent == parent {
                    l.hidden = true;
                }
            }
            &clipped
        } else {
            page
        };
        let view = View { helpers: true, top };
        let mut tile = vec![0; BYTES];
        let cols = page.cols();
        for k in 0..page.span() {
            tile.fill(0);
            sampled.group_into(parent, k as u32, &mut tile, view);
            let (x, y) = ((k % cols) * SIDE, (k / cols) * SIDE);
            for j in 0..(page.h - y).min(SIDE) {
                let start = j * SIDE * 4;
                for (i, &[r, g, b, a]) in tile[start..start + (page.w - x).min(SIDE) * 4]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .enumerate()
                {
                    if a != 0 {
                        let weight = u32::from(mul(a, page.mask_at(active, x + i, y + j)));
                        bins[0][GradientMap::luma([r, g, b])] += weight;
                        bins[1][r as usize] += weight;
                        bins[2][g as usize] += weight;
                        bins[3][b as usize] += weight;
                    }
                }
            }
        }
        bins
    }
}
