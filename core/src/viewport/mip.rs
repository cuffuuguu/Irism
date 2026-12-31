//! Display-only, linear cost in the changed area. Never used for sampling
//! from a layer, compositing, saving, printing or texturing a brush.
use crate::parallel;
use rayon::prelude::*;
#[derive(Default)]
struct Level {
    size: [usize; 2],
    pixels: Vec<u8>,
}

#[derive(Default)]
pub struct DisplayPyramid {
    levels: Vec<Level>,
    source: [usize; 2],
    key: Option<(u128, usize)>,
}
impl DisplayPyramid {
    pub fn clear(&mut self) {
        self.levels.clear();
        self.key = None;
    }
    pub fn bytes(&self) -> usize {
        self.levels.iter().map(|l| l.pixels.len()).sum()
    }

    /// None means no source changed. A new, resized or invalidated image
    /// is always sampled in full even if the client passes an empty rect.
    pub fn update(
        &mut self,
        key: (u128, usize),
        size: [usize; 2],
        pixels: &[u8],
        changed: Option<[usize; 4]>,
        limit: usize,
    ) {
        let [w, h] = size;
        if w < 2 || h < 2 || w.checked_mul(h).and_then(|n| n.checked_mul(4)) != Some(pixels.len()) {
            self.clear();
            return;
        }
        let mut dirty = changed;
        if self.source != size || self.key != Some(key) || self.bytes() > limit {
            self.clear();
            self.source = size;
            self.key = Some(key);
            dirty = Some([0, 0, w, h]);
        }
        if dirty.is_none() && !self.levels.is_empty() {
            return;
        }
        let mut used = 0;
        let mut dims = size;
        for index in 0..9 {
            let [pw, ph] = dims;
            if pw.min(ph) <= 1 || pw.max(ph) <= 192 {
                break;
            }
            dims = [pw.div_ceil(2), ph.div_ceil(2)];
            let n = dims[0] * dims[1] * 4;
            if used + n > limit {
                break;
            }
            used += n;
            if index == self.levels.len() {
                let mut buffer = Vec::new();
                if buffer.try_reserve_exact(n).is_err() {
                    break;
                }
                buffer.resize(n, 0);
                self.levels.push(Level {
                    size: dims,
                    pixels: buffer,
                });
                dirty = Some([0, 0, pw, ph]);
            }
            let Some([x, y, r, b]) = dirty else { break };
            let next = [
                x.min(pw) / 2,
                y.min(ph) / 2,
                r.min(pw).div_ceil(2),
                b.min(ph).div_ceil(2),
            ];
            let (earlier, later) = self.levels.split_at_mut(index);
            let input = earlier
                .last()
                .map(|l| l.pixels.as_slice())
                .unwrap_or(pixels);
            later[0].refresh(input, pw, ph, next);
            dirty = Some(next)
        }
    }

    pub fn best(
        &self,
        source: [usize; 2],
        source_pixels_per_dest: f32,
    ) -> Option<(&[u8], [usize; 2], f32)> {
        if source != self.source || source_pixels_per_dest < 2.0 {
            return None;
        }
        let index = (source_pixels_per_dest.log2().floor() as usize)
            .min(self.levels.len())
            .checked_sub(1)?;
        let layer = &self.levels[index];
        Some((&layer.pixels, layer.size, (2usize << index) as f32))
    }
}
impl Level {
    fn refresh(&mut self, src: &[u8], w: usize, h: usize, [x, y, r, b]: [usize; 4]) {
        if x >= r || y >= b {
            return;
        }
        let stride = self.size[0] * 4;
        let output = &mut self.pixels[y * stride..b * stride];
        let row = |(local, out): (usize, &mut [u8])| {
            let start = 2 * (local + y) * w * 4;
            let second = ((local + y) * 2 + 1).min(h - 1) * w * 4;
            let a = &src[start..start + 4 * w];
            let c = &src[second..second + 4 * w];
            let end = r.min(w / 2);
            if x < end {
                let words = out[4 * x..4 * end].as_chunks_mut::<4>().0;
                let top = a[8 * x..8 * end].as_chunks::<8>().0;
                let bottom = c[8 * x..8 * end].as_chunks::<8>().0;
                for ((d, u), v) in words.iter_mut().zip(top).zip(bottom) {
                    for k in 0..4 {
                        d[k] = ((u[k] as u16 + u[k + 4] as u16 + v[k] as u16 + v[k + 4] as u16 + 2)
                            >> 2) as u8;
                    }
                }
            }
            if r > w / 2 {
                for k in 0..4 {
                    let i = (w - 1) * 4 + k;
                    out[(r - 1) * 4 + k] = ((a[i] as u16 + c[i] as u16 + 1) >> 1) as u8
                }
            }
        };
        if (r - x) * (b - y) > 128 * 1024
            && let Some(pool) = parallel::workers()
        {
            pool.install(|| output.par_chunks_mut(stride).enumerate().for_each(row))
        } else {
            output.chunks_mut(stride).enumerate().for_each(row)
        }
    }
}
