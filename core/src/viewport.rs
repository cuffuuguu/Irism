//! Device-space canvas resampling. All reads are from the display surface.
//! Neither transforms nor filtered colours are written to the document.
use crate::{TransformPreview, parallel};
use rayon::prelude::*;

pub struct DisplayView<'a> {
    pub pixels: &'a [u8],
    pub preview: Option<&'a TransformPreview>,
    pub size: [usize; 2],
    /// Source position at the first destination pixel centre. A source
    /// pixel spans [i,i+1], so its centre is i+0.5.
    pub origin: [f32; 2],
    pub step_x: [f32; 2],
    pub step_y: [f32; 2],
    pub desk: u32,
}

#[inline]
fn mix(a: u32, b: u32, t: u32) -> u32 {
    const BOTH: u32 = 0x00ff00ff;
    // Four 8-bit fixed-point channels. The sums including rounding fit u32.
    let lane =
        |x: u32, y: u32| (((x & BOTH) * (256 - t) + (y & BOTH) * t + 0x00800080) >> 8) & BOTH;
    lane(a, b) | (lane(a >> 8, b >> 8) << 8)
}

impl DisplayView<'_> {
    #[inline]
    fn pixel(&self, x: i32, y: i32) -> u32 {
        let [w, h] = self.size;
        if x < 0 || y < 0 || x as usize >= w || y as usize >= h {
            return self.desk;
        }
        let (x, y) = (x as usize, y as usize);
        if let Some(p) = self.preview.and_then(|p| p.bgra(x, y)) {
            return p;
        }
        let off = 4 * (y * w + x);
        u32::from_le_bytes(self.pixels[off..off + 4].try_into().unwrap())
    }
    #[inline]
    fn bilinear(&self, x: f32, y: f32) -> u32 {
        let (sx, sy) = (x - 0.5, y - 0.5);
        let (u, v) = (sx.floor() as i32, sy.floor() as i32);
        let (fx, fy) = (
            ((sx - u as f32) * 256. + 0.5) as u32,
            ((sy - v as f32) * 256. + 0.5) as u32,
        );
        let a = self.pixel(u, v);
        if fx | fy == 0 {
            return a;
        }
        mix(
            mix(a, self.pixel(u + 1, v), fx),
            mix(self.pixel(u, v + 1), self.pixel(u + 1, v + 1), fx),
            fy,
        )
    }

    /// Smooth rotation close to 1:1, use a bounded box filter for reduction,
    /// and preserve individual texels when inspecting a highly enlarged image.
    pub fn rasterize(&self, dest: &mut [u32], stride: usize) {
        let [w, h] = self.size;
        if stride == 0 || w.saturating_mul(h).saturating_mul(4) > self.pixels.len() {
            dest.fill(self.desk);
            return;
        }
        let [dx, dy] = self.step_x;
        let [ex, ey] = self.step_y;
        let diameter = dx.hypot(dy).max(ex.hypot(ey));
        let samples = if diameter > 3.2 {
            4
        } else if diameter > 1.42 {
            2
        } else {
            1
        };
        let margin = diameter.max(1.) + 0.5;
        let row = |(line, v): (usize, &mut [u32])| {
            let x = self.origin[0] + line as f32 * ex;
            let y = self.origin[1] + line as f32 * ey;
            for (col, out) in v.iter_mut().enumerate() {
                let xx = x + dx * col as f32;
                let yy = y + dy * col as f32;
                if xx < -margin || yy < -margin || xx > w as f32 + margin || yy > h as f32 + margin
                {
                    *out = self.desk;
                } else if diameter < 0.20
                    && xx >= 0.5
                    && yy >= 0.5
                    && xx < w as f32 - 0.5
                    && yy < h as f32 - 0.5
                {
                    *out = self.pixel(xx as i32, yy as i32);
                } else if samples == 1 {
                    *out = self.bilinear(xx, yy);
                } else {
                    let mut sum = [0u32; 4];
                    for j in 0..samples {
                        let b = (j as f32 + 0.5) / samples as f32 - 0.5;
                        for i in 0..samples {
                            let a = (i as f32 + 0.5) / samples as f32 - 0.5;
                            let c = self.bilinear(xx + a * dx + b * ex, yy + a * dy + b * ey);
                            for (total, val) in sum.iter_mut().zip(c.to_le_bytes()) {
                                *total += val as u32;
                            }
                        }
                    }
                    let n = samples * samples;
                    *out = u32::from_le_bytes(sum.map(|v| ((v + n / 2) / n) as u8));
                }
            }
        };
        if dest.len() >= 256 * 1024
            && let Some(pool) = parallel::workers()
        {
            pool.install(|| dest.par_chunks_mut(stride).enumerate().for_each(row));
        } else {
            dest.chunks_mut(stride).enumerate().for_each(row);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const BLACK: u32 = 0xff000000;
    const WHITE: u32 = 0xffffffff;
    #[test]
    fn rotated_exact_pixels_are_preserved_and_fractional_edges_are_smoothed() {
        let src = [BLACK, WHITE, WHITE, BLACK].map(u32::to_le_bytes).concat();
        let mut view = DisplayView {
            pixels: &src,
            preview: None,
            size: [2, 2],
            origin: [0.5, 1.5],
            step_x: [0., -1.],
            step_y: [1., 0.],
            desk: BLACK,
        };
        let mut out = [0; 4];
        view.rasterize(&mut out, 2);
        assert_eq!(out, [WHITE, BLACK, BLACK, WHITE]);
        view.origin = [0., 1.5];
        view.rasterize(&mut out, 2);
        assert_eq!(out[0], 0xff808080);
        assert_eq!(out[2], 0xff808080);
        view.origin = [1., 1.];
        view.step_x = [2., 0.];
        view.step_y = [0., 2.];
        view.rasterize(&mut out, 2);
        assert_eq!(out[0], 0xff808080);
        assert_eq!(out[3], BLACK);
    }
    #[test]
    fn packed_filter_does_not_leak_between_channels() {
        for a in [0, 0xff00ff00, 0x98fef04e, 0x7b00aaff, WHITE] {
            for b in [BLACK, 0x308cff00, 0x44ff8049, WHITE] {
                for t in 0..=256 {
                    let p = mix(a, b, t).to_be_bytes();
                    for (k, byte) in p.into_iter().enumerate() {
                        assert_eq!(
                            byte as u32,
                            (a.to_be_bytes()[k] as u32 * (256 - t)
                                + b.to_be_bytes()[k] as u32 * t
                                + 128)
                                / 256
                        );
                    }
                }
            }
        }
    }
}
