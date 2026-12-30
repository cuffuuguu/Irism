//! Independent dirty tiles have no paint-order dependencies. A stamp still
//! samples its wet colour after the previous stamp finishes. The SIMD and
//! scalar kernels use the same coverage, rounding and straight-alpha rules.
use crate::*;
use rayon::prelude::*;
use std::{
    collections::BTreeSet,
    sync::{Arc, OnceLock},
};

pub(crate) fn workers() -> Option<&'static rayon::ThreadPool> {
    static WORKERS: OnceLock<Option<rayon::ThreadPool>> = OnceLock::new();
    WORKERS
        .get_or_init(|| {
            let count = std::thread::available_parallelism().map_or(1, usize::from);
            if count < 3 {
                return None;
            }
            rayon::ThreadPoolBuilder::new()
                .thread_name(|n| format!("iris-paint-{n}"))
                .num_threads((count - 1).min(8))
                .build()
                .ok()
        })
        .as_ref()
}
pub(crate) fn render_tiles(
    doc: &Snapshot,
    surface: &mut [u8],
    bgra: bool,
    dirty: &BTreeSet<u32>,
) -> bool {
    if dirty.len() < 18 {
        return false;
    }
    let Some(pool) = workers() else { return false };
    let cols = doc.cols();
    let w = doc.w;
    let h = doc.h;
    let keys = dirty.iter().copied().collect::<Vec<_>>();
    pool.install(|| {
        let rows = surface.par_chunks_mut(SIDE * w * 4);
        rows.enumerate().for_each(|(ty, band)| {
            let start = keys.partition_point(|&k| (k as usize) < ty * cols);
            let mut tmp = [0u8; BYTES];
            for &k in &keys[start..] {
                if k as usize >= (ty + 1) * cols {
                    break;
                }
                doc.compose(k, &mut tmp, Some(doc.settings.paper), View::DISPLAY);
                let x = (k as usize % cols) * SIDE;
                let len = (w - x).min(SIDE) * 4;
                for y in 0..(h - ty * SIDE).min(SIDE) {
                    let j = (y * w + x) * 4;
                    let row = &mut band[j..j + len];
                    row.copy_from_slice(&tmp[y * SIDE * 4..y * SIDE * 4 + len]);
                    if bgra {
                        for c in row.as_chunks_mut::<4>().0 {
                            c.swap(0, 2)
                        }
                    }
                }
            }
        })
    });
    true
}
pub(crate) struct RoundDab {
    pub px: f32,
    pub py: f32,
    pub radius: f32,
    pub hardness: f32,
    pub peak: f32,
    pub rgb: Rgb,
    pub bounds: [usize; 4],
    pub cols: usize,
}
impl RoundDab {
    pub fn paint(
        &self,
        ink: &mut Ink,
        keys: &mut BTreeSet<u32>,
        dirty: &mut BTreeSet<u32>,
        active: &mut usize,
    ) -> bool {
        self.paint_tiles(ink, keys, dirty, active, |buf, x, y| self.stamp(buf, x, y))
    }
    pub(crate) fn paint_tiles(
        &self,
        ink: &mut Ink,
        keys: &mut BTreeSet<u32>,
        dirty: &mut BTreeSet<u32>,
        active: &mut usize,
        stamp: impl Fn(&mut [u8], usize, usize) + Sync,
    ) -> bool {
        let [x0, y0, x1, y1] = self.bounds;
        let tx = x0 / SIDE;
        let tx_end = (x1 - 1) / SIDE;
        let ty = y0 / SIDE;
        let ty_end = (y1 - 1) / SIDE;
        for y in ty..=ty_end {
            for x in tx..=tx_end {
                let key = (y * self.cols + x) as u32;
                if let std::collections::btree_map::Entry::Vacant(entry) = ink.entry(key) {
                    if *active >= MAX_TILES {
                        return false;
                    }
                    *active += 1;
                    entry.insert(Arc::new(vec![0; BYTES]));
                }
                keys.insert(key);
                dirty.insert(key);
            }
        }
        let first = (ty * self.cols + tx) as u32;
        let last = (ty_end * self.cols + tx_end) as u32;
        let jobs = ink.range_mut(first..=last).filter_map(|(&k, t)| {
            let (x, y) = (k as usize % self.cols, k as usize / self.cols);
            (tx..=tx_end)
                .contains(&x)
                .then_some((x * SIDE, y * SIDE, t))
        });
        let run = |(left, top, t): (usize, usize, &mut Tile)| {
            let pixels = Arc::make_mut(t);
            stamp(pixels, left, top);
        };
        let count = (tx_end + 1 - tx) * (ty_end + 1 - ty);
        if count >= 20
            && let Some(pool) = workers()
        {
            let list = jobs.collect::<Vec<_>>();
            pool.install(|| list.into_par_iter().for_each(run));
        } else {
            jobs.for_each(run)
        }
        true
    }
    fn stamp(&self, buf: &mut [u8], x: usize, y: usize) {
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("avx2") {
            // SAFETY: CPU detection above. The vectorized function processes only
            // complete eight-pixel groups within a single validated tile row.
            unsafe { self.vector(buf, x, y) }
            return;
        }
        self.scalar(buf, x, y)
    }
    fn scalar(&self, buf: &mut [u8], x: usize, y: usize) {
        let outer = self.radius + 0.5;
        let feather = (self.radius * (1. - self.hardness)).max(0.5);
        let [x0, y0, x1, y1] = self.bounds;
        for v in y.max(y0)..(y + SIDE).min(y1) {
            for u in x.max(x0)..(x + SIDE).min(x1) {
                let dx = u as f32 + 0.5 - self.px;
                let dy = v as f32 + 0.5 - self.py;
                let d2 = dx * dx + dy * dy;
                if d2 >= outer * outer {
                    continue;
                }
                let d = outer - d2.sqrt();
                let mut a = self.peak * d.min(1.);
                if self.hardness < 1. {
                    let f = (d / feather).min(1.);
                    a *= f * f * (3. - 2. * f)
                }
                let j = ((v - y) * SIDE + u - x) * 4;
                over(&mut buf[j..j + 4], self.rgb, a.round() as u32)
            }
        }
    }
    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2")]
    unsafe fn vector(&self, buf: &mut [u8], x: usize, y: usize) {
        use std::arch::x86_64::*;
        assert_eq!(buf.len(), BYTES);
        let outer = _mm256_set1_ps(self.radius + 0.5);
        let feather = _mm256_set1_ps((self.radius * (1. - self.hardness)).max(0.5));
        let peak = _mm256_set1_ps(self.peak);
        let lanes = _mm256_setr_ps(0.5, 1.5, 2.5, 3.5, 4.5, 5.5, 6.5, 7.5);
        let one = _mm256_set1_ps(1.);
        let zero = _mm256_setzero_ps();
        let half = _mm256_set1_ps(0.5);
        let max = _mm256_set1_epi32(255);
        let mut xx = [zero; 8];
        for (i, t) in xx.iter_mut().enumerate() {
            let dx = _mm256_sub_ps(
                _mm256_add_ps(_mm256_set1_ps((x + i * 8) as f32), lanes),
                _mm256_set1_ps(self.px),
            );
            *t = _mm256_mul_ps(dx, dx)
        }
        let [x0, y0, x1, y1] = self.bounds;
        let lo = x.max(x0) - x;
        let hi = (x + SIDE).min(x1) - x;
        for row in y.max(y0)..(y + SIDE).min(y1) {
            let dy = row as f32 + 0.5 - self.py;
            let yy = _mm256_set1_ps(dy * dy);
            let pos = (row - y) * SIDE * 4;
            for (g, &dx2) in xx.iter().enumerate().take(hi.div_ceil(8)).skip(lo / 8) {
                let begin = g * 8;
                if begin < lo || begin + 8 > hi {
                    // Avoid touching the padded part of a partial edge tile.
                    for col in begin.max(lo)..(begin + 8).min(hi) {
                        let idx = pos + col * 4;
                        let dx = (x + col) as f32 + 0.5 - self.px;
                        let d = self.radius + 0.5 - (dx * dx + dy * dy).sqrt();
                        if d <= 0. {
                            continue;
                        }
                        let mut a = self.peak * d.min(1.);
                        if self.hardness < 1. {
                            let f = (d / (self.radius * (1. - self.hardness)).max(0.5)).min(1.);
                            a *= f * f * (3. - 2. * f)
                        }
                        over(&mut buf[idx..idx + 4], self.rgb, a.round() as u32)
                    }
                    continue;
                }
                let d = _mm256_max_ps(
                    zero,
                    _mm256_sub_ps(outer, _mm256_sqrt_ps(_mm256_add_ps(dx2, yy))),
                );
                let mut coverage = _mm256_mul_ps(peak, _mm256_min_ps(one, d));
                if self.hardness < 1. {
                    let f = _mm256_min_ps(one, _mm256_div_ps(d, feather));
                    coverage = _mm256_mul_ps(
                        coverage,
                        _mm256_mul_ps(
                            _mm256_mul_ps(f, f),
                            _mm256_sub_ps(_mm256_set1_ps(3.), _mm256_add_ps(f, f)),
                        ),
                    )
                }
                let rounded = _mm256_floor_ps(coverage);
                let up = _mm256_cmp_ps::<_CMP_GE_OQ>(_mm256_sub_ps(coverage, rounded), half);
                let a = _mm256_sub_epi32(_mm256_cvttps_epi32(rounded), _mm256_castps_si256(up));
                if _mm256_testz_si256(a, a) != 0 {
                    continue;
                }
                let chunk = &mut buf[pos + begin * 4..pos + begin * 4 + 32];
                // SAFETY: chunk has 32 bytes and unaligned loads/stores are supported.
                let old = unsafe { _mm256_loadu_si256(chunk.as_ptr().cast()) };
                let old_a = _mm256_srli_epi32::<24>(old);
                let dst_weight = _mm256_mullo_epi32(old_a, _mm256_sub_epi32(max, a));
                let src_weight = _mm256_mullo_epi32(a, max);
                let alpha = _mm256_add_epi32(dst_weight, src_weight);
                let round = _mm256_srli_epi32::<1>(alpha);
                let denominator = _mm256_cvtepi32_ps(_mm256_max_epi32(alpha, _mm256_set1_epi32(1)));
                // Numerators are < 2^24, so conversion is exact. The minimum
                // distance of a non-integral result to the next integer is 1/65025.
                let channel = |bytes: __m256i, s: u8| {
                    let n = _mm256_add_epi32(
                        round,
                        _mm256_add_epi32(
                            _mm256_mullo_epi32(_mm256_and_si256(bytes, max), dst_weight),
                            _mm256_mullo_epi32(_mm256_set1_epi32(s as i32), src_weight),
                        ),
                    );
                    _mm256_cvttps_epi32(_mm256_div_ps(_mm256_cvtepi32_ps(n), denominator))
                };
                let red = channel(old, self.rgb[0]);
                let green = channel(_mm256_srli_epi32::<8>(old), self.rgb[1]);
                let blue = channel(_mm256_srli_epi32::<16>(old), self.rgb[2]);
                let al = _mm256_add_epi32(alpha, _mm256_set1_epi32(128));
                let opacity =
                    _mm256_srli_epi32::<8>(_mm256_add_epi32(al, _mm256_srli_epi32::<8>(al)));
                let rg = _mm256_or_si256(red, _mm256_slli_epi32::<8>(green));
                let ba = _mm256_or_si256(
                    _mm256_slli_epi32::<16>(blue),
                    _mm256_slli_epi32::<24>(opacity),
                );
                let blend = _mm256_or_si256(rg, ba);
                let write =
                    _mm256_blendv_epi8(blend, old, _mm256_cmpeq_epi32(a, _mm256_setzero_si256()));
                unsafe { _mm256_storeu_si256(chunk.as_mut_ptr().cast(), write) }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parallel_dab_matches_scalar_channel_for_channel() {
        let mut seed = 9713u32;
        let mut rand = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 24) as u8
        };
        for i in 0..256 {
            let mut a = (0..BYTES).map(|_| rand()).collect::<Vec<_>>();
            let mut b = a.clone();
            let dab = RoundDab {
                px: rand() as f32 * 0.33,
                py: rand() as f32 * 0.34,
                radius: 5. + rand() as f32 * 0.33,
                hardness: if i % 4 == 0 { 1. } else { rand() as f32 / 255. },
                peak: rand() as f32 * 0.96,
                rgb: [rand(), rand(), rand()],
                bounds: [i % 5, i % 3, 64 - i % 9, 64 - i % 7],
                cols: 1,
            };
            dab.scalar(&mut a, 0, 0);
            dab.stamp(&mut b, 0, 0);
            if let Some(j) = a.iter().zip(&b).position(|(x, y)| x != y) {
                panic!("stamp {i} byte {j}: {} != {}", a[j], b[j])
            }
        }
    }
}
