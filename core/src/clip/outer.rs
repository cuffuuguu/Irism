//! CSP uses independently positioned offscreens for ink and mask coverage.
//! The page bounds only determine which pixels participate in the preview.
use super::*;
use csp_format::offscreen::Offscreen;

/// Import only blocks crossing the page. Most CSP offscreens have a much
/// larger nominal extent than their actual ink. Never allocate that extent
/// just to read a few detached marks. A failed import leaves no partial copy.
pub(super) fn read(
    layer: &mut Layer,
    off: &Offscreen,
    (ox, oy): (i64, i64),
    page: &Page,
    gray: Option<&GrayImage>,
    supported: bool,
    budget: usize,
) -> io::Result<bool> {
    let p = off.parameter;
    let (w, h) = (page.w as i64, page.h as i64);
    let inside = |l: i64, t: i64, r: i64, b: i64| l >= 0 && t >= 0 && r <= w && b <= h;
    if inside(ox, oy, ox + i64::from(p.width), oy + i64::from(p.height)) {
        return Ok(true);
    }
    // Initialized colour blocks carry visible pixels even without payloads.
    // In an alpha image the same value is already the mask's default.
    let filled = off.attribute.init_color().is_some_and(|c|
        c.alpha as u8 != 0 && c.do_initialize == gray.is_none());
    let mut next = layer.clone();
    let mut copy = |(l, t, r, b): (u32, u32, u32, u32)| -> io::Result<bool> {
        let (x, y) = (ox + i64::from(l), oy + i64::from(t));
        if inside(x, y, ox + i64::from(r), oy + i64::from(b)) {
            return Ok(true);
        }
        let rgba = if gray.is_some() {
            None
        } else {
            match off.to_rgba_region((l.into(), t.into(), r.into(), b.into())) {
                Ok(image) => Some(image),
                Err(_) if !supported => return Ok(false),
                Err(error) => return Err(err(error)),
            }
        };
        let width = (r - l) as usize;
        let left = (-x).clamp(0, width as i64) as usize;
        let right = (w - x).clamp(0, width as i64) as usize;
        let (channels, default) = if gray.is_some() { (1, next.mask_default) } else { (4, 0) };
        for j in t..b {
            let cy = oy + i64::from(j);
            let spans = if (0..h).contains(&cy) {
                [(0, left), (right, width)]
            } else {
                [(0, width), (0, 0)]
            };
            let line = if let Some(gray) = gray {
                let at = j as usize * gray.width as usize + l as usize;
                &gray.pixels[at..at + width]
            } else {
                let at = (j - t) as usize * width * 4;
                &rgba.as_ref().unwrap().pixels[at..at + width * 4]
            };
            for (start, end) in spans {
                let row = &line[start * channels..end * channels];
                let Some(first) = row.iter().position(|&v| v != default) else { continue };
                let last = row.iter().rposition(|&v| v != default).unwrap();
                let begin = first / channels;
                let cx = x + (start + begin) as i64;
                let run = &row[begin * channels..(last / channels + 1) * channels];
                let (Ok(x), Ok(y)) = (i32::try_from(cx), i32::try_from(cy)) else {
                    return Ok(false);
                };
                if !supported || !next.write_outer_row(gray.is_some(), x, y, run) {
                    return Ok(false);
                }
            }
            if next.count() > budget {
                return Ok(false);
            }
        }
        Ok(true)
    };
    if filled {
        if !shape_ok(p.width as usize, p.height as usize) {
            return Ok(false);
        }
        for i in 0..p.block_count() {
            let (x, y) = p.block_origin(i);
            let side = csp_format::offscreen::BLOCK_SIZE;
            if !copy((x, y, (x + side).min(p.width), (y + side).min(p.height)))? {
                return Ok(false);
            }
        }
    } else {
        for rect in off.stored_boxes() {
            if !copy(rect)? {
                return Ok(false);
            }
        }
    }
    *layer = next;
    Ok(true)
}

/// A source patch starts with the complete original plane. Remove only
/// pixels that the editor actually imported, retaining unrepresented RGB.
pub(super) struct Edit<'a> {
    pub before: Option<&'a Layer>,
    pub after: &'a Layer,
    pub mask: bool,
}

impl Edit<'_> {
    pub fn expand(&self, rect: &mut [i64; 4]) {
        if let Some([left, top, right, bottom]) = self.after.outer_bounds(self.mask) {
            rect[0] = rect[0].min(i64::from(left));
            rect[1] = rect[1].min(i64::from(top));
            rect[2] = rect[2].max(i64::from(right));
            rect[3] = rect[3].max(i64::from(bottom));
        }
    }

    pub fn apply(
        &self,
        image: &mut RgbaImage,
        (ox, oy): (i64, i64),
        w: usize,
        h: usize,
        original: [i64; 4],
    ) -> io::Result<()> {
        let default = self.after.mask_default;
        if let Some(old) = self.before {
            if self.mask && old.mask_default != default {
                // Inversion also changes implicit mask pixels outside the
                // page, including those without a stored tile in Irism.
                for y in 0..image.height {
                    for (x, p) in image.row_mut(y).chunks_exact_mut(4).enumerate() {
                        let (x, y) = (ox + x as i64, oy + i64::from(y));
                        if !(0..w as i64).contains(&x) || !(0..h as i64).contains(&y) {
                            // Do not erase an out-of-range source mask that
                            // the editable grid could not represent.
                            if (original[0]..original[2]).contains(&x)
                                && (original[1]..original[3]).contains(&y)
                                && old.read_outer_mask(
                                    i32::try_from(x).map_err(err)?,
                                    i32::try_from(y).map_err(err)?,
                                ) != p[3]
                            {
                                return Err(crate::exchange::unsupported());
                            }
                            p[3] = default;
                        }
                    }
                }
            } else {
                old.for_each_outer(self.mask, |x, y, run| {
                    let (x, y) = (i64::from(x) - ox, i64::from(y) - oy);
                    if !(0..i64::from(image.height)).contains(&y) {
                        return;
                    }
                    let width = run.len() / if self.mask { 1 } else { 4 };
                    let end = (x + width as i64).min(i64::from(image.width));
                    if x.max(0) < end {
                        let row = image.row_mut(y as u32);
                        let dst = &mut row[x.max(0) as usize * 4..end as usize * 4];
                        if self.mask {
                            for p in dst.chunks_exact_mut(4) {
                                p[3] = default;
                            }
                        } else {
                            dst.fill(0);
                        }
                    }
                });
            }
        }
        self.after.for_each_outer(self.mask, |x, y, value| {
            let x = (i64::from(x) - ox) as usize;
            let y = (i64::from(y) - oy) as u32;
            let row = &mut image.row_mut(y)[x * 4..];
            if self.mask {
                for (p, &v) in row.chunks_exact_mut(4).zip(value) {
                    p[3] = v;
                }
            } else {
                row[..value.len()].copy_from_slice(value);
            }
        });
        Ok(())
    }
}
