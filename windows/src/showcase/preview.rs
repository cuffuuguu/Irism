use super::*;

/// Rasterise once per text/style change using the existing native text engine.
/// Trim layout margins so width percentages refer to visible ink.
pub(super) fn signature(l: Lang, content: &str, style: usize) -> Option<ShowcaseStamp> {
    let family = if style == 3 && content.is_ascii() {
        "Segoe Script"
    } else {
        l.text("Microsoft JhengHei UI", "Yu Gothic UI", "Segoe UI")
    };
    let text = TextBlock {
        content: content.to_owned(),
        family: family.to_owned(),
        bold: style != 3,
        italic: style == 3 && !content.is_ascii(),
        size: (6600 / content.encode_utf16().count().max(1)).clamp(64, 228) as u16,
        ..Default::default()
    };
    let mask = lettering::fonts::mask(&text)?;
    let [w, h] = mask.size;
    let (mut left, mut top, mut right, mut bottom) = (w, h, 0, 0);
    for (i, &a) in mask.alpha.iter().enumerate() {
        if a > 0 {
            left = left.min(i % w);
            top = top.min(i / w);
            right = right.max(i % w + 1);
            bottom = bottom.max(i / w + 1);
        }
    }
    if left >= right || top >= bottom {
        return None;
    }
    let shadow = if matches!(style, 0 | 3) {
        text.size as usize / 22
    } else {
        0
    };
    let nw = right - left + shadow;
    let nh = bottom - top + shadow;
    if nw > 8192 || nh > 8192 {
        return None;
    }
    let mut rgba = Vec::with_capacity(nw * nh * 4);
    for y in 0..nh {
        for x in 0..nw {
            let coverage = |x: usize, y: usize| {
                if left + x < right && top + y < bottom {
                    mask.alpha[(top + y) * w + left + x] as u32
                } else {
                    0
                }
            };
            let ink = coverage(x, y);
            let shade = if shadow != 0 && x >= shadow && y >= shadow {
                coverage(x - shadow, y - shadow) * 3 / 4
            } else {
                0
            };
            let a = ink + (shade * (255 - ink) + 127) / 255;
            let channel = if style == 1 {
                24
            } else {
                ((ink * 255 + (a - ink) * 19) / a.max(1)) as u8
            };
            rgba.extend_from_slice(&[channel, channel, channel, a as u8]);
        }
    }
    ShowcaseStamp::from_rgba(nw, nh, rgba).ok()
}

pub(super) struct Frame {
    w: usize,
    h: usize,
    bgra: Vec<u8>,
    detail: bool,
}
impl Frame {
    pub(super) fn from_copy(
        copy: &ShowcaseCopy,
        transform: Option<&DisplayTransform>,
        detail: bool,
        viewport: [usize; 2],
        focus: [f32; 2],
    ) -> Result<Self, String> {
        let (ow, oh) = (copy.width(), copy.height());
        let (w, h) = if detail {
            (ow.min(viewport[0]), oh.min(viewport[1]))
        } else {
            (ow, oh)
        };
        let origin = |n: usize, span: usize, t: f32| {
            ((n as f32 * t).round() as usize)
                .saturating_sub(span / 2)
                .min(n - span)
        };
        let (x0, y0) = (origin(ow, w, focus[0]), origin(oh, h, focus[1]));
        let mut bgra = Vec::with_capacity(w * h * 4);
        for y in y0..y0 + h {
            let start = (y * ow + x0) * 4;
            bgra.extend_from_slice(&copy.rgba()[start..start + w * 4]);
        }
        if let Some(t) = transform {
            t.paint(&mut bgra).map_err(|e| e.to_string())?;
        }
        let square = if detail { 10 } else { (w.max(h) / 44).max(2) };
        for (i, p) in bgra.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let bg = if ((i % w) / square + (i / w) / square) % 2 == 0 {
                207
            } else {
                239
            };
            let a = p[3] as u32;
            for v in &mut p[..3] {
                *v = ((*v as u32 * a + bg * (255 - a) + 127) / 255) as u8;
            }
            p.swap(0, 2);
            p[3] = 255;
        }
        Ok(Self { w, h, bgra, detail })
    }

    fn bounds(&self, area: RECT) -> RECT {
        let (aw, ah) = (area.right - area.left, area.bottom - area.top);
        let k = if self.detail {
            1.
        } else {
            (aw as f32 / self.w as f32).min(ah as f32 / self.h as f32)
        };
        let w = ((self.w as f32 * k).round() as i32).max(1);
        let h = ((self.h as f32 * k).round() as i32).max(1);
        rect(area.left + (aw - w) / 2, area.top + (ah - h) / 2, w, h)
    }

    pub(super) unsafe fn hit(&self, control: HWND) -> Option<[f32; 2]> {
        let mut p = POINT::default();
        let mut r = RECT::default();
        if GetCursorPos(&mut p) == 0
            || ScreenToClient(control, &mut p) == 0
            || GetClientRect(control, &mut r) == 0
        {
            return None;
        }
        let frame = self.bounds(r);
        hit(frame, p.x, p.y).then(|| {
            [
                (p.x - frame.left) as f32 / (frame.right - frame.left) as f32,
                (p.y - frame.top) as f32 / (frame.bottom - frame.top) as f32,
            ]
        })
    }

    pub(super) unsafe fn draw(&self, item: &DRAWITEMSTRUCT) {
        let area = self.bounds(item.rcItem);
        paint::dib(
            item.hDC,
            area,
            self.w as i32,
            self.h as i32,
            self.bgra.as_ptr().cast(),
            area.right - area.left < self.w as i32,
        );
    }
}
