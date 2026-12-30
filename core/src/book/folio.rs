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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BookSettings, DeliveryMode, DeliveryOptions, Engine};

    fn sample(right_bound: bool) -> Engine {
        let mut e = Engine::new(240, 320, 1).unwrap();
        assert!(e.add_page(false));
        assert!(e.add_page(false));
        assert!(e.set_book(BookSettings {
            right_bound,
            first_number: 101,
            folio: FolioSettings {
                enabled: true,
                start: 7,
                skip_cover: true
            },
            ..Default::default()
        }));
        e
    }

    #[test]
    fn folio_defaults_storage_and_cover_counting() {
        let old: BookSettings =
            serde_json::from_str(r#"{"title":"Old","first_number":32}"#).unwrap();
        assert!(!old.folio.enabled);
        assert!(!serde_json::to_string(&old).unwrap().contains("folio"));
        let mut e = sample(false);
        let original = e.doc().encode();
        let loaded = Engine::decode(&original).unwrap();
        assert_eq!(loaded.doc().book(), e.doc().book());
        let mut book = e.doc().book().clone();
        book.folio.start = 0;
        assert!(!e.set_book(book.clone()));
        book.folio.start = 1_000_000;
        assert!(!e.set_book(book.clone()));
        book.folio.start = 7;
        book.folio.skip_cover = false;
        assert!(e.set_book(book.clone()));
        assert_eq!(e.doc().folio(0).unwrap().number, 7);
        assert_eq!(e.doc().folio(1).unwrap().number, 8);
        book.single_cover = false;
        book.folio.skip_cover = true;
        assert!(e.set_book(book));
        assert_eq!(e.doc().folio(0).unwrap().number, 7);
        assert!(e.undo() && e.undo());
        assert_eq!(e.doc().book(), loaded.doc().book());
        assert!(e.undo());
        assert_eq!(e.doc().folio(1), None);
    }

    #[test]
    fn folio_physical_side_insertion_preview_and_undo() {
        for rtl in [true, false] {
            let mut e = sample(rtl);
            assert!(e.insert_blank_before());
            let d = e.doc();
            let original = d.encode();
            assert_eq!(d.folio(0), None);
            assert_eq!(d.folio(4), None);
            assert_eq!(d.book_number(1), Some(102));
            assert_eq!(d.sheet(3).unwrap().label(), "3");
            assert_eq!(
                d.folio_preview(0, 320).unwrap().rgba,
                d.page_thumbnail(0, 320).unwrap().rgba
            );
            for (index, right) in [(1, rtl), (2, !rtl), (3, rtl)] {
                let f = d.folio(index).unwrap();
                assert_eq!((f.number, f.right), (index + 6, right));
                let p = d.folio_preview(index, 320).unwrap();
                let mut ink = 0;
                for (i, pixel) in p.rgba.chunks_exact(4).enumerate() {
                    if pixel[0] == 255 {
                        continue;
                    }
                    ink += 1;
                    assert_eq!(i % p.width >= p.width / 2, right);
                    assert!(i / p.width > p.height / 2);
                }
                assert!(ink > 0);
            }
            assert_eq!(original, d.encode());
            assert!(e.undo());
            assert_eq!(e.doc().folio(2).unwrap().number, 8);
            assert_eq!(e.doc().sheet(2).unwrap().label(), "3");
        }
    }

    #[test]
    fn folio_does_not_renumber_batch_filenames_or_clip_long_numbers() {
        let mut e = sample(true);
        let mut b = e.doc().book().clone();
        b.folio.start = 999999;
        assert!(e.set_book(b));
        let f = e.doc().folio(2).unwrap();
        assert_eq!(f.number, 1000000);
        for right in [true, false] {
            let (scale, lines) = Folio { right, ..f }.paths(12., 80., 1., 0.);
            for [x, y, u, v] in lines {
                for a in [x, u] {
                    assert!(a > 1.15 * scale && a < 12. - 1.15 * scale);
                }
                for a in [y, v] {
                    assert!(a > 1.15 * scale && a < 80. - 1.15 * scale);
                }
            }
        }
        let mut opts = DeliveryOptions::new(
            DeliveryMode::Images {
                format: crate::Raster::Png,
                transparent: false,
            },
            vec![2, 0],
        );
        opts.first = 23;
        let plan = e.doc().plan_delivery(opts).unwrap();
        let files = plan.output_paths(std::path::Path::new("work.png")).unwrap();
        assert_eq!(files[0], std::path::Path::new("work_023.png"));
        assert_eq!(files[1], std::path::Path::new("work_024.png"));
    }

    #[test]
    fn folio_pdf_export_uses_source_index_and_trim_without_changing_art() {
        let mut e = sample(true);
        assert!(e.insert_blank_before());
        let d = e.doc();
        let original = d.encode();
        for cmyk in [false, true] {
            let mut opts = DeliveryOptions::new(DeliveryMode::Pdf { cmyk }, vec![3, 0, 2, 1]);
            opts.first = 50;
            opts.bleed_mm = 1.;
            opts.margin_mm = 2.;
            let plan = d.plan_delivery(opts).unwrap();
            let path =
                std::env::temp_dir().join(format!("irism-folio-{}-{cmyk}.pdf", std::process::id()));
            assert_eq!(plan.output_paths(&path).unwrap(), vec![path.clone()]);
            plan.publish(&path, |_, _| true).unwrap();
            let pdf = std::fs::read(&path).unwrap();
            std::fs::remove_file(&path).unwrap();
            let text = String::from_utf8_lossy(&pdf);
            let marks: Vec<_> = text
                .lines()
                .filter(|s| s.starts_with("% Irism folio "))
                .collect();
            assert_eq!(
                marks,
                [
                    "% Irism folio 9 R",
                    "% Irism folio 8 L",
                    "% Irism folio 7 R"
                ]
            );
            let pt = 72. / f64::from(d.settings().dpi);
            let margin = 2. * 72. / 25.4;
            for index in [1, 2, 3] {
                let f = d.folio(index).unwrap();
                let expected = f.pdf_commands(
                    240. * pt + 2. * margin,
                    320. * pt + 2. * margin,
                    margin + 72. / 25.4,
                    1.,
                    cmyk,
                );
                assert!(text.contains(&expected));
                assert!(expected.contains(if cmyk { "0 0 0 1 K" } else { "0 G" }));
            }
            assert_eq!(original, d.encode());
        }
    }
}
