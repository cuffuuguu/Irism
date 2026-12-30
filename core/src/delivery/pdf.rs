//! A PDF 1.7 writer for flattened, colour-managed paper pages. One shared ICC
//! stream, five numbered objects per sheet and an exact classic xref. Image
//! lengths are indirect so a complete comic never has to fit in memory.
use super::render::Rows;
use super::*;
use flate2::{Compression, write::ZlibEncoder};
use std::borrow::Cow;

struct Pdf<W> {
    target: W,
    bytes: u64,
    offsets: Vec<u64>,
}
impl<W: Write> Write for Pdf<W> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let n = self.target.write(data)?;
        self.bytes += n as u64;
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.target.flush()
    }
}
impl<W: Write> Pdf<W> {
    fn object(&mut self, id: usize) -> io::Result<()> {
        debug_assert_eq!(id, self.offsets.len() + 1);
        if self.bytes >= 10_000_000_000 {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        self.offsets.push(self.bytes);
        writeln!(self, "{id} 0 obj")
    }
    fn finish(mut self) -> io::Result<()> {
        let pos = self.bytes;
        let n = self.offsets.len() + 1;
        writeln!(self, "xref\n0 {n}\n0000000000 65535 f ")?;
        for offset in std::mem::take(&mut self.offsets) {
            writeln!(self, "{offset:010} 00000 n ")?;
        }
        writeln!(
            self,
            "trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{pos}\n%%EOF"
        )?;
        self.flush()
    }
}

fn page_id(i: usize) -> usize {
    5 + i * 5
}
impl DeliveryPlan {
    pub(super) fn write_pdf(
        &self,
        target: impl Write,
        cmyk: bool,
        check: &mut impl FnMut(usize) -> io::Result<()>,
    ) -> io::Result<()> {
        let profile = if cmyk {
            Cow::Borrowed(self.doc.proof_bytes())
        } else {
            Cow::Owned(self.doc.profile_bytes()?)
        };
        let (n, alternate) = if cmyk {
            (4, "DeviceCMYK")
        } else {
            (3, "DeviceRGB")
        };
        let intent = self.doc.settings().intent;
        let convert = if cmyk {
            Some(Convert::new(
                &self.doc.rgb_profile,
                false,
                &profile,
                true,
                intent,
            )?)
        } else {
            None
        };
        let rendering = match intent {
            Intent::Relative => "RelativeColorimetric",
            Intent::Perceptual => "Perceptual",
            Intent::Absolute => "AbsoluteColorimetric",
            Intent::Saturation => "Saturation",
        };
        let count = self.sheets.len();
        let mut pdf = Pdf {
            target,
            bytes: 0,
            offsets: Vec::with_capacity(4 + count * 5),
        };
        pdf.write_all(b"%PDF-1.7\n%\xd0\xd4\xc5\xd8\n")?;
        pdf.object(1)?;
        writeln!(
            pdf,
            "<< /Type /Catalog /Pages 2 0 R /Outlines 4 0 R >>\nendobj"
        )?;
        pdf.object(2)?;
        write!(pdf, "<< /Type /Pages /Count {count} /Kids [")?;
        for i in 0..count {
            write!(pdf, " {} 0 R", page_id(i))?;
        }
        writeln!(pdf, " ] >>\nendobj")?;
        pdf.object(3)?;
        writeln!(
            pdf,
            "<< /N {n} /Alternate /{alternate} /Length {} >>\nstream",
            profile.len()
        )?;
        pdf.write_all(&profile)?;
        writeln!(pdf, "\nendstream\nendobj")?;
        pdf.object(4)?;
        writeln!(
            pdf,
            "<< /Type /Outlines /First 9 0 R /Last {} 0 R /Count {count} >>\nendobj",
            page_id(count - 1) + 4
        )?;

        let px = 72.0 / self.doc.settings().dpi as f64;
        let outer = self.options.margin_mm * 72.0 / 25.4;
        let bleed = self.options.bleed_mm * 72.0 / 25.4;
        for (i, sheet) in self.sheets.iter().enumerate() {
            let page = page_id(i);
            let (content, image, length, bookmark) = (page + 1, page + 2, page + 3, page + 4);
            let (w, h) = (sheet.width, sheet.height);
            // Keep page coordinates within PDF's 14,400 default-unit limit.
            let unit = ((px * w.max(h) as f64 + 2.0 * outer) / 14_400.0)
                .ceil()
                .max(1.0);
            let margin = outer / unit;
            let trim = (outer + bleed) / unit;
            let (a, b) = (w as f64 * px / unit, h as f64 * px / unit);
            let (mw, mh) = (a + 2.0 * margin, b + 2.0 * margin);
            pdf.object(page)?;
            writeln!(pdf, "<< /Type /Page /Parent 2 0 R /UserUnit {unit:.0}")?;
            writeln!(pdf, "/MediaBox [0 0 {mw:.6} {mh:.6}]")?;
            writeln!(
                pdf,
                "/BleedBox [{margin:.6} {margin:.6} {:.6} {:.6}]",
                mw - margin,
                mh - margin
            )?;
            writeln!(
                pdf,
                "/TrimBox [{trim:.6} {trim:.6} {:.6} {:.6}]",
                mw - trim,
                mh - trim
            )?;
            writeln!(
                pdf,
                "/Resources << /XObject << /Art {image} 0 R >> >> /Contents {content} 0 R >>\nendobj"
            )?;
            let mut commands = format!("q\n{a:.6} 0 0 {b:.6} {margin:.6} {margin:.6} cm\n/Art Do\nQ\n");
            if let Some(folio) = self.doc.folio(sheet.index) {
                commands.push_str(&folio.pdf_commands(mw, mh, trim, unit, cmyk));
            }
            pdf.object(content)?;
            writeln!(
                pdf,
                "<< /Length {} >>\nstream\n{commands}endstream\nendobj",
                commands.len()
            )?;
            pdf.object(image)?;
            writeln!(
                pdf,
                "<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /BitsPerComponent 8"
            )?;
            writeln!(
                pdf,
                "/ColorSpace [/ICCBased 3 0 R] /Intent /{rendering} /Filter /FlateDecode /Length {length} 0 R >>\nstream"
            )?;
            let start = pdf.bytes;
            let mut encoder = ZlibEncoder::new(&mut pdf, Compression::fast());
            let mut rows = Rows::new(self, sheet);
            let mut y = 0;
            while y < h {
                check(i)?;
                let band = rows.band(y);
                for chunk in band.chunks(65_536 * 4) {
                    let rgb = crate::profiles::strip_alpha(chunk);
                    if let Some(op) = &convert {
                        encoder.write_all(&op.run(&rgb)?)?;
                    } else {
                        encoder.write_all(&rgb)?;
                    }
                }
                y += band.len() / (4 * w);
            }
            encoder.finish()?;
            let size = pdf.bytes - start;
            writeln!(pdf, "\nendstream\nendobj")?;
            pdf.object(length)?;
            writeln!(pdf, "{size}\nendobj")?;

            // Hex UTF-16BE keeps names containing parentheses, Japanese or
            // Chinese independent of the PDF reader's default encoding.
            let label = self.doc.sheet(sheet.index).unwrap().label();
            pdf.object(bookmark)?;
            write!(pdf, "<< /Parent 4 0 R /Title <FEFF")?;
            for word in label.encode_utf16() {
                write!(pdf, "{word:04X}")?;
            }
            write!(pdf, "> /Dest [{page} 0 R /Fit]")?;
            if i != 0 {
                write!(pdf, " /Prev {} 0 R", bookmark - 5)?;
            }
            if i + 1 < count {
                write!(pdf, " /Next {} 0 R", bookmark + 5)?;
            }
            writeln!(pdf, " >>\nendobj")?;
        }
        pdf.finish()
    }
}
