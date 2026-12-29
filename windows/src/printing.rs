//! Printing is entered only through an explicit native Print dialog.
//! The RGB artwork is converted to sRGB before passing it to the print driver.
use super::*;
use windows_sys::Win32::Storage::Xps::{AbortDoc, DOCINFOW, EndDoc, EndPage, StartDocW, StartPage};

pub struct PrintSettings {
    mode: HGLOBAL,
    names: HGLOBAL,
    margin: RECT,
    pub actual: bool,
}
impl Default for PrintSettings {
    fn default() -> Self {
        Self {
            mode: null_mut(),
            names: null_mut(),
            margin: RECT {
                left: 1000,
                right: 1000,
                top: 1000,
                bottom: 1000,
            },
            actual: false,
        }
    }
}
impl Drop for PrintSettings {
    fn drop(&mut self) {
        unsafe {
            if !self.mode.is_null() {
                GlobalFree(self.mode);
            }
            if !self.names.is_null() {
                GlobalFree(self.names);
            }
        }
    }
}
#[derive(Clone, Copy)]
struct Paper {
    pixels: [i32; 2],
    printable: [i32; 2],
    offset: [i32; 2],
    dpi: [i32; 2],
    margin: RECT,
}
impl Paper {
    fn target(&self, art: [usize; 2], dpi: u16, actual: bool) -> Option<RECT> {
        if art.contains(&0) || dpi == 0 || self.dpi.iter().any(|&x| x <= 0) {
            return None;
        }
        let mm = |v: i32, axis: usize| ((v as f64 / 2540.) * self.dpi[axis] as f64).round() as i32;
        let l = (mm(self.margin.left, 0) - self.offset[0]).max(0);
        let t = (mm(self.margin.top, 1) - self.offset[1]).max(0);
        let right =
            (self.pixels[0] - mm(self.margin.right, 0) - self.offset[0]).min(self.printable[0]);
        let bottom =
            (self.pixels[1] - mm(self.margin.bottom, 1) - self.offset[1]).min(self.printable[1]);
        let (w, h) = (right - l, bottom - t);
        if w <= 0 || h <= 0 {
            return None;
        }
        let sw = art[0] as f64 / dpi as f64 * self.dpi[0] as f64;
        let sh = art[1] as f64 / dpi as f64 * self.dpi[1] as f64;
        let scale = if actual {
            1.
        } else {
            (w as f64 / sw).min(h as f64 / sh)
        };
        let (iw, ih) = (
            (sw * scale).round().max(1.) as i32,
            (sh * scale).round().max(1.) as i32,
        );
        if iw > w || ih > h {
            return None;
        }
        Some(rect(l + (w - iw) / 2, t + (h - ih) / 2, iw, ih))
    }
}
impl App {
    pub(super) unsafe fn page_setup(&mut self, h: HWND) {
        let p = &mut self.printer;
        let mut options = PAGESETUPDLGW {
            lStructSize: size_of::<PAGESETUPDLGW>() as u32,
            hwndOwner: h,
            hDevMode: p.mode,
            hDevNames: p.names,
            Flags: PSD_MARGINS | PSD_INHUNDREDTHSOFMILLIMETERS,
            rtMargin: p.margin,
            ..Default::default()
        };
        if PageSetupDlgW(&mut options) != 0 {
            p.margin = options.rtMargin;
        }
        p.mode = options.hDevMode;
        p.names = options.hDevNames;
    }
    pub(super) unsafe fn print_page(&mut self, h: HWND) -> Result<(), String> {
        let l = self.work.lang();
        let p = &mut self.printer;
        let mut options = PRINTDLGW {
            lStructSize: size_of::<PRINTDLGW>() as u32,
            hwndOwner: h,
            hDevMode: p.mode,
            hDevNames: p.names,
            Flags: PD_USEDEVMODECOPIESANDCOLLATE
                | PD_RETURNDC
                | PD_NOPAGENUMS
                | PD_NOSELECTION
                | PD_DISABLEPRINTTOFILE,
            nCopies: 1,
            nMinPage: 1,
            nMaxPage: 1,
            nFromPage: 1,
            nToPage: 1,
            ..Default::default()
        };
        let accepted = PrintDlgW(&mut options) != 0;
        p.mode = options.hDevMode;
        p.names = options.hDevNames;
        if !accepted {
            return Ok(());
        }
        let dc = options.hDC;
        let fail = || {
            l.text(
                "未完成列印，請檢查印表機設定。",
                "印刷できませんでした。設定を確認してください。",
                "Print job failed. Check the printer settings.",
            )
            .to_owned()
        };
        if dc.is_null() {
            return Err(fail());
        }
        let caps = |index: u32| GetDeviceCaps(dc, index as i32);
        let paper = Paper {
            pixels: [caps(PHYSICALWIDTH), caps(PHYSICALHEIGHT)],
            offset: [caps(PHYSICALOFFSETX), caps(PHYSICALOFFSETY)],
            printable: [caps(HORZRES), caps(VERTRES)],
            dpi: [caps(LOGPIXELSX), caps(LOGPIXELSY)],
            margin: p.margin,
        };
        let art = self.work.doc();
        let (w, ht) = (art.width(), art.height());
        let Some(r) = paper.target([w, ht], art.settings().dpi, p.actual) else {
            DeleteDC(dc);
            return Err(l
                .text(
                    "內容超出可列印範圍。請調整邊距或使用符合紙張。",
                    "印刷可能範囲を超えました。余白か用紙に合わせる設定を確認してください。",
                    "Image does not fit. Adjust margins or use Fit to page.",
                )
                .into());
        };
        let mut pixels = art.rgba(true);
        match art.display_transform(false).and_then(|v| {
            if let Some(t) = v {
                t.paint(&mut pixels)
            } else {
                Ok(())
            }
        }) {
            Ok(()) => (),
            Err(e) => {
                DeleteDC(dc);
                return Err(e.to_string());
            }
        }
        for c in pixels.as_chunks_mut::<4>().0 {
            c.swap(0, 2)
        }
        let title = wide(&format!("Irism · {}  {}", self.title, art.page_index() + 1));
        let info = DOCINFOW {
            cbSize: size_of::<DOCINFOW>() as i32,
            lpszDocName: title.as_ptr(),
            ..Default::default()
        };
        if StartDocW(dc, &info) <= 0 {
            DeleteDC(dc);
            return Err(fail());
        }
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biWidth = w as i32;
        bmi.bmiHeader.biHeight = -(ht as i32);
        let result = if StartPage(dc) > 0 {
            SetStretchBltMode(dc, HALFTONE);
            SetBrushOrgEx(dc, 0, 0, null_mut());
            let n = StretchDIBits(
                dc,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                0,
                0,
                w as i32,
                ht as i32,
                pixels.as_ptr().cast(),
                &bmi,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
            n != 0 && n != -1 && EndPage(dc) > 0
        } else {
            false
        };
        let ok = if result {
            EndDoc(dc) > 0
        } else {
            AbortDoc(dc);
            false
        };
        DeleteDC(dc);
        if ok {
            self.status = l
                .text(
                    "已傳送至列印佇列",
                    "印刷キューに送りました",
                    "Sent to print queue",
                )
                .into();
            Ok(())
        } else {
            Err(fail())
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn print_geometry_respects_dpi_margins_and_nonprintable_edges() {
        let p = Paper {
            pixels: [2550, 3300],
            printable: [2400, 3100],
            offset: [75, 100],
            dpi: [300, 300],
            margin: RECT {
                left: 254,
                right: 254,
                top: 254,
                bottom: 254,
            },
        };
        let r = p.target([1200, 600], 300, true).unwrap();
        assert_eq!((r.right - r.left, r.bottom - r.top), (1200, 600));
        assert_eq!((r.left, r.top), (600, 1250));
        let r = p.target([2000, 1000], 300, false).unwrap();
        assert_eq!((r.right - r.left, r.bottom - r.top), (2400, 1200));
        assert!(p.target([2000, 9000], 300, true).is_none());
    }
}
