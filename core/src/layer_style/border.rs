use super::*;

impl Page {
    /// Circular grayscale dilation. A constant-alpha run contributes one
    /// interval to each affected scanline. Work is local to the requested
    /// tile plus at most 32 source pixels per side, with no persistent cache.
    pub(super) fn border_tile(&self, ink: &Ink, key: u32, style: LayerStyle) -> Option<Vec<u8>> {
        let radius = style.width as usize;
        let cols = self.cols();
        let (tx, ty) = (key as usize % cols, key as usize / cols);
        let (x, y) = (tx * SIDE, ty * SIDE);
        if x >= self.w || y >= self.h {
            return None;
        }
        let (w, h) = (SIDE.min(self.w - x), SIDE.min(self.h - y));
        let (left, top) = (x.saturating_sub(radius), y.saturating_sub(radius));
        let (right, bottom) = ((x + w + radius).min(self.w), (y + h + radius).min(self.h));
        let mut coverage = [0u8; AREA];
        let mut any = false;
        let offsets: [usize; LayerStyle::MAX_WIDTH as usize + 1] =
            std::array::from_fn(|d| (radius * radius).saturating_sub(d * d).isqrt());
        for row in top / SIDE..bottom.div_ceil(SIDE) {
            for col in left / SIDE..right.div_ceil(SIDE) {
                let Some(tile) = ink.get(&((row * cols + col) as u32)) else {
                    continue;
                };
                let pixels = tile.as_chunks::<4>().0;
                let (ox, oy) = (col * SIDE, row * SIDE);
                let limit = right.min(ox + SIDE);
                for sy in oy.max(top)..bottom.min(oy + SIDE) {
                    let line = &pixels[(sy - oy) * SIDE..][..SIDE];
                    let mut sx = ox.max(left);
                    while sx < limit {
                        let first = sx;
                        let alpha = line[sx - ox][3];
                        sx += 1;
                        while sx < limit && line[sx - ox][3] == alpha {
                            sx += 1;
                        }
                        if alpha == 0 {
                            continue;
                        }
                        for dst_y in y.max(sy.saturating_sub(radius))..(sy + radius + 1).min(y + h)
                        {
                            let dx = offsets[dst_y.abs_diff(sy)];
                            let start = first.saturating_sub(dx).max(x);
                            let end = (sx + dx).min(x + w);
                            if start >= end {
                                continue;
                            }
                            any = true;
                            let base = (dst_y - y) * SIDE;
                            let span = &mut coverage[base + start - x..base + end - x];
                            if alpha == 255 {
                                span.fill(255)
                            } else {
                                for v in span {
                                    *v = (*v).max(alpha);
                                }
                            }
                        }
                    }
                }
            }
        }
        if !any {
            return None;
        }
        let mut result = ink
            .get(&key)
            .map_or_else(|| vec![0; BYTES], |p| p.as_slice().to_vec());
        for (p, a) in result.as_chunks_mut::<4>().0.iter_mut().zip(coverage) {
            if a == 0 {
                continue;
            }
            style.colour(p);
            let inner = p[3] as u32;
            let outer = (a as u32).saturating_sub(inner);
            if outer == 0 {
                continue;
            }
            for (channel, c) in p[..3].iter_mut().zip(style.edge) {
                *channel =
                    ((*channel as u32 * inner + c as u32 * outer + a as u32 / 2) / a as u32) as u8;
            }
            p[3] = a;
        }
        Some(result)
    }
}
