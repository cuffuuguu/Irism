//! Distinguish near-white, opaque paper from transparent ink. Sample the
//! actual rendition, not the page composite (which includes earlier fills).
use super::*;

#[derive(Clone, Copy)]
pub(super) struct Paper {
    white: u8,
}

#[inline]
fn lightness(rgb: &[u8]) -> u8 {
    ((54 * u32::from(rgb[0]) + 183 * u32::from(rgb[1]) + 19 * u32::from(rgb[2]) + 128) >> 8) as u8
}

impl Paper {
    pub fn detect(page: &Page, source: usize) -> Option<Self> {
        let ink = page.visible_ink(source);
        // Quickly reject sparse drawings. Opaque tile padding outside the
        // canvas and missing transparent tiles must never count as paper.
        if ink.len() * AREA * 100 < page.w * page.h * 95 {
            return None;
        }
        let cols = page.cols();
        let nx = page.w.min(128);
        let ny = page.h.min(128);
        let total = nx * ny;
        let mut opaque = 0;
        let mut pale = 0;
        let mut toned = 0;
        let mut hist = [0usize; 256];
        for row in 0..ny {
            let y = (2 * row + 1) * page.h / (2 * ny);
            for col in 0..nx {
                let x = (2 * col + 1) * page.w / (2 * nx);
                let rgba = ink.read(cols, x, y, 0);
                if rgba[3] < 250 {
                    continue;
                }
                opaque += 1;
                let [r, g, b, _] = rgba;
                let chroma = r.max(g).max(b) - r.min(g).min(b);
                let level = lightness(&rgba);
                if chroma <= 42 && level >= 205 {
                    hist[level as usize] += 1;
                    pale += 1;
                } else if chroma > 56 {
                    toned += 1;
                }
            }
        }
        // Allow a few erased pinholes and coloured construction lines, but
        // do not reinterpret a transparent or full-colour painting as paper.
        if opaque * 100 < total * 95 || pale * 3 < total || toned * 8 > total {
            return None;
        }
        let mut count = 0;
        for (level, &n) in hist.iter().enumerate() {
            count += n;
            if count * 2 >= pale {
                return Some(Self { white: level as u8 });
            }
        }
        None
    }

    #[inline]
    pub fn is_ink(self, rgb: &[u8], coverage: u8) -> bool {
        // A yellow contour can be almost as luminous as the paper while its
        // blue channel is distinctly darker. Discount the same chroma range
        // accepted as pale paper in detect(). Masks attenuate both signals.
        let [r, g, b] = [rgb[0], rgb[1], rgb[2]];
        let chroma = r.max(g).max(b) - r.min(g).min(b);
        let contrast = self.white.saturating_sub(lightness(rgb));
        mul(contrast.max(chroma.saturating_sub(42)), coverage) >= 40
    }
}
