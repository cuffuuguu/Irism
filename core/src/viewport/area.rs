//! Separable area filter for the final fractional zoom between two mip
//! levels. Pixel footprints are based on the whole projection, even during
//! incremental repaint. The viewport never needs a full document-sized copy.
use super::*;

#[derive(Copy, Clone)]
struct Span {
    first: usize,
    last: usize,
    left: u32,
    right: u32,
}

impl Span {
    fn at(index: usize, from: usize, to: usize) -> Self {
        // Integer coordinates in 1/to source pixels. Between successive
        // reductions the interval can intersect at most three source pixels.
        let a = index * from;
        let b = a + from;
        let first = a / to;
        let last = (b - 1) / to;
        let left = ((to - a % to) * 256 + from / 2) / from;
        let right = if last > first + 1 {
            ((b - last * to) * 256 + from / 2) / from
        } else {
            0
        };
        Self {
            first,
            last,
            left: left as u32,
            right: right as u32,
        }
    }
    #[inline]
    fn weighted(self, a: u32, b: u32, c: u32) -> u32 {
        if self.left == 256 {
            return a;
        }
        if self.right == 0 {
            return mix(b, a, self.left);
        }
        let lane = |p: u32, q: u32, r: u32| {
            const BOTH: u32 = 0x00ff00ff;
            (((p & BOTH) * self.left
                + (q & BOTH) * (256 - self.left - self.right)
                + (r & BOTH) * self.right
                + 0x00800080)
                >> 8)
                & BOTH
        };
        lane(a, b, c) | (lane(a >> 8, b >> 8, c >> 8) << 8)
    }
    #[inline]
    fn horizontal(self, row: &[[u8; 4]]) -> u32 {
        let a = u32::from_le_bytes(row[self.first]);
        if self.first == self.last {
            return a;
        }
        let b = u32::from_le_bytes(row[self.first + 1]);
        if self.right == 0 {
            return mix(b, a, self.left);
        }
        self.weighted(a, b, u32::from_le_bytes(row[self.last]))
    }
}

impl DisplayPyramid {
    /// Downsample a BGRA display surface by a factor in [1,2] per axis.
    /// The bounds are half-open device pixels relative to the projected paper.
    /// None leaves the caller free to use its original low-memory fallback.
    pub fn scale_area(
        pixels: &[u8],
        [w, h]: [usize; 2],
        [width, height]: [usize; 2],
        [l, t, r, b]: [usize; 4],
        max_bytes: usize,
    ) -> Option<Vec<u32>> {
        if l >= r
            || t >= b
            || r > width
            || b > height
            || width > w
            || height > h
            || w > width.saturating_mul(2)
            || h > height.saturating_mul(2)
            || w.checked_mul(h)?.checked_mul(4)? != pixels.len()
            || w.checked_mul(width).is_none()
            || h.checked_mul(height).is_none()
            || w.max(h) > crate::MAX_DIM
        {
            return None;
        }
        let count = (r - l).checked_mul(b - t)?;
        let axis = (r - l).checked_mul(std::mem::size_of::<Span>())?;
        if count.checked_mul(4)?.checked_add(axis)? > max_bytes {
            return None;
        }
        let mut columns = Vec::new();
        columns.try_reserve_exact(r - l).ok()?;
        columns.extend((l..r).map(|x| Span::at(x, w, width)));
        let mut out = Vec::new();
        out.try_reserve_exact(count).ok()?;
        out.resize(count, 0);
        let input = pixels.as_chunks::<4>().0;
        let work = |(i, line): (usize, &mut [u32])| {
            let y = Span::at(i + t, h, height);
            let row = |j: usize| &input[j * w..(j + 1) * w];
            let p = row(y.first);
            let q = row((y.first + 1).min(y.last));
            let z = row(y.last);
            for (&x, d) in columns.iter().zip(line) {
                let a = x.horizontal(p);
                let b = x.horizontal(q);
                let c = if y.right > 0 { x.horizontal(z) } else { 0 };
                *d = y.weighted(a, b, c)
            }
        };
        if count >= 128 * 1024
            && let Some(pool) = parallel::workers()
        {
            pool.install(|| out.par_chunks_mut(r - l).enumerate().for_each(work))
        } else {
            out.chunks_mut(r - l).enumerate().for_each(work)
        }
        Some(out)
    }
}
