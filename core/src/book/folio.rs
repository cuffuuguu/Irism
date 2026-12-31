//! Print-only folios. Position follows the physical spread, never the parity
//! of the displayed number or the order of an export subset.
use crate::{PageThumbnail, Snapshot};
use serde::{Deserialize, Serialize};
use std::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FolioSettings {
    pub enabled: bool,
    pub skip_cover: bool,
    pub start: usize,
}

impl Default for FolioSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            skip_cover: true,
            start: 1,
        }
    }
}

impl FolioSettings {
    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Folio {
    pub number: usize,
    pub right: bool,
    page_height_pt: f64,
}

impl Snapshot {
    pub fn folio(&self, index: usize) -> Option<Folio> {
        let b = self.book();
        let s = b.folio;
        if !s.enabled {
            return None;
        }
        let offset = usize::from(s.skip_cover && b.single_cover);
        let number = s.start.checked_add(index.checked_sub(offset)?)?;
        let spread = self.book_spread(index)?;
        Some(Folio {
            number,
            right: spread.slots[1] == Some(index),
            page_height_pt: self.sheet(index)?.height() as f64 * 72. / self.settings().dpi as f64,
        })
    }

    /// The ordinary thumbnail remains a view of the unmodified artwork.
    pub fn folio_preview(&self, index: usize, size: usize) -> std::io::Result<PageThumbnail> {
        let mut image = self.page_thumbnail(index, size)?;
        if let Some(folio) = self.folio(index) {
            folio.draw_rgba(&mut image.rgba, image.width, image.height);
        }
        Ok(image)
    }
}

// Single-stroke numerals on a 5 × 8 grid. Each byte is 10*x + y, with
// the origin at the bottom left. 99 lifts the pen. The same paths supply
// both the vector PDF and the preview, without a font dependency.
const DIGITS: [&[u8]; 10] = [
    &[1, 7, 18, 38, 47, 41, 30, 10, 1],
    &[6, 28, 20, 99, 0, 40],
    &[7, 18, 38, 47, 45, 0, 40],
    &[8, 48, 24, 34, 43, 41, 30, 10, 1],
    &[30, 38, 3, 43],
    &[48, 8, 4, 14, 34, 43, 41, 30, 10, 1],
    &[47, 38, 28, 16, 4, 1, 10, 30, 41, 43, 34, 14, 3],
    &[8, 48, 10],
    &[14, 5, 7, 18, 38, 47, 45, 34, 14, 3, 1, 10, 30, 41, 43, 34],
    &[1, 10, 20, 32, 44, 47, 38, 18, 7, 5, 14, 34, 45],
];
type Segment = [f64; 4];

impl Folio {
    // All dimensions refer to the trimmed rectangle. Aim for 8 pt high
    // digits set 18 pt from the outside and bottom. Fit tiny custom pages.
    fn paths(self, w: f64, h: f64, points: f64, min_height: f64) -> (f64, Vec<Segment>) {
        let digits = self.number.to_string();
        let span = digits.len() as f64 * 7. - 3.;
        let unit = points
            .max(min_height / 8.)
            .min(h / 16.)
            .min(w / (span + 9.));
        let inset = (18. * points).min(w.min(h) * 0.07).max(2. * unit);
        let origin = if self.right {
            w - inset - span * unit
        } else {
            inset
        };
        let mut lines = Vec::new();
        for (i, digit) in digits.bytes().enumerate() {
            let x = origin + i as f64 * 7. * unit;
            let point = |p: u8| {
                (
                    x + f64::from(p / 10) * unit,
                    inset + f64::from(p % 10) * unit,
                )
            };
            for pair in DIGITS[usize::from(digit - b'0')].windows(2) {
                if pair.contains(&99) {
                    continue;
                }
                let (a, b) = point(pair[0]);
                let (c, d) = point(pair[1]);
                lines.push([a, b, c, d]);
            }
        }
        (unit, lines)
    }

    pub(crate) fn pdf_commands(self, w: f64, h: f64, trim: f64, unit: f64, cmyk: bool) -> String {
        let (scale, lines) = self.paths(w - 2. * trim, h - 2. * trim, 1. / unit, 0.);
        let mut out = format!(
            "q\n% Irism folio {} {}\n1 J\n",
            self.number,
            if self.right { "R" } else { "L" }
        );
        // A narrow white keyline keeps the number legible on dark panels.
        // Use pure K for press output to avoid registration fringing.
        let colours = if cmyk {
            ["0 0 0 0 K", "0 0 0 1 K"]
        } else {
            ["1 G", "0 G"]
        };
        for (colour, width) in colours.into_iter().zip([2.3, 1.05]) {
            writeln!(out, "{colour}\n{:.7} w", scale * width).unwrap();
            for [a, b, c, d] in &lines {
                writeln!(
                    out,
                    "{:.7} {:.7} m {:.7} {:.7} l",
                    a + trim,
                    b + trim,
                    c + trim,
                    d + trim
                )
                .unwrap();
            }
            out.push_str("S\n");
        }
        out.push_str("Q\n");
        out
    }

    /// Composite on an opaque, top-down RGBA or BGRA image of the whole page.
    pub fn draw_rgba(self, pixels: &mut [u8], width: usize, height: usize) {
        if width == 0
            || height == 0
            || width.checked_mul(height).and_then(|n| n.checked_mul(4)) != Some(pixels.len())
        {
            return;
        }
        let h = height as f64;
        let (unit, lines) = self.paths(width as f64, h, h / self.page_height_pt, 8.);
        for (ink, radius) in [(255., 1.15 * unit), (0., 0.525 * unit)] {
            let r = radius + 0.5;
            for &[a, b, c, d] in &lines {
                let (dx, dy) = (c - a, d - b);
                let len = dx * dx + dy * dy;
                for y in (b.min(d) - r) as usize..((b.max(d) + r).ceil() as usize).min(height) {
                    for x in (a.min(c) - r) as usize..((a.max(c) + r).ceil() as usize).min(width) {
                        let (u, v) = (x as f64 + 0.5 - a, y as f64 + 0.5 - b);
                        let t = ((u * dx + v * dy) / len).clamp(0., 1.);
                        let alpha = (r - (u - t * dx).hypot(v - t * dy)).clamp(0., 1.);
                        let i = ((height - 1 - y) * width + x) * 4;
                        for ch in &mut pixels[i..i + 3] {
                            *ch = (f64::from(*ch) * (1. - alpha) + ink * alpha).round() as u8;
                        }
                    }
                }
            }
        }
    }
}
