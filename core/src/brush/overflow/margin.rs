//! Margin changes the final paintable pixels only. A stroke never uses
//! expanded paint as a new route across a reference line.
use super::*;

const HALO: usize = 16;
const HEIGHT: usize = SIDE + HALO * 2;
type Band = [u128; HEIGHT];

impl Fence {
    pub(super) fn margin(&mut self, arm: usize, key: u32) {
        if self.expand == 0 || self.arms[arm].scaled.contains_key(&key) {
            return;
        }
        let radius = self.expand.unsigned_abs() as usize;
        let cols = self.page.cols();
        let (tx, ty) = (key as usize % cols, key as usize / cols);
        let mut blank = [0u128; HEIGHT];
        let mut reached = [0u128; HEIGHT];
        for cy in ty.saturating_sub(1)..=(ty + 1).min(self.page.h.div_ceil(SIDE) - 1) {
            for cx in tx.saturating_sub(1)..=(tx + 1).min(cols - 1) {
                let k = (cy * cols + cx) as u32;
                self.decode(k, None);
                let open = &self.open[&k];
                let paint = self.arms[arm].visited.get(&k);
                let start = (ty * SIDE).saturating_sub(HALO).max(cy * SIDE);
                let stop = ((ty + 1) * SIDE + HALO).min((cy + 1) * SIDE);
                let shift = |v: u64| match cx.cmp(&tx) {
                    std::cmp::Ordering::Less => (v >> 32) as u128,
                    std::cmp::Ordering::Equal => (v as u128) << 32,
                    std::cmp::Ordering::Greater => (v as u128) << 96,
                };
                for y in start..stop {
                    let j = y + HALO - ty * SIDE;
                    blank[j] |= shift(open[y % SIDE]);
                    if let Some(tile) = paint {
                        reached[j] |= shift(tile.reached[y % SIDE]);
                    }
                }
            }
        }
        // The canvas edge is not a stroke. Do not shrink away from the
        // border or use out-of-canvas padding to extend paint around it.
        let left = if tx==0 {u32::MAX as u128} else {0};
        let right = u128::MAX.checked_shl((32 + self.page.w - tx*SIDE) as u32).unwrap_or(0);
        for (row, bits) in blank.iter_mut().enumerate() {
            if (ty*SIDE+row).wrapping_sub(HALO) >= self.page.h {
                *bits=u128::MAX;
            } else {
                *bits|=left|right;
            }
        }
        let grow = self.expand > 0;
        let mut run: Band = if grow { reached } else { blank };
        for step in 0..radius {
            let previous = run;
            for y in HALO - radius + step + 1..HEIGHT - HALO + radius - step - 1 {
                let mid = previous[y];
                run[y] = if grow {
                    // Grow into ink, never through it onto unrelated paper.
                    let adjacent = (mid << 1) | (mid >> 1) | previous[y - 1] | previous[y + 1];
                    mid | (adjacent & !blank[y])
                } else {
                    mid & (mid << 1) & (mid >> 1) & previous[y - 1] & previous[y + 1]
                };
            }
        }
        let out = self.arms[arm]
            .scaled
            .entry(key)
            .or_insert_with(|| Box::new([0; SIDE]));
        for (row, bits) in out.iter_mut().enumerate() {
            let y = row + HALO;
            *bits = ((if grow { run[y] } else { reached[y] & run[y] }) >> 32) as u64;
        }
    }
}

impl Arm {
    // A newly reachable pixel can influence its own tile and the halo of
    // adjacent tiles. Leave the other cached stamp masks untouched.
    pub(super) fn invalidate_margin(&mut self,key:u32,cols:u32) {
        if self.scaled.is_empty(){return;}
        let (tx,ty)=(key%cols,key/cols);
        for y in ty.saturating_sub(1)..=ty+1 {
            for x in tx.saturating_sub(1)..=(tx+1).min(cols-1) {
                self.scaled.remove(&(y*cols+x));
            }
        }
    }
}
