//! Font enumeration, native shaping and grayscale coverage in a memory DC.
//! No window handles, installed font files or external font resources enter the document.
use super::*;
use std::collections::BTreeSet;

unsafe extern "system" fn family_callback(
    font: *const LOGFONTW,
    _metric: *const TEXTMETRICW,
    _kind: u32,
    data: LPARAM,
) -> i32 {
    let names = &mut *(data as *mut BTreeSet<String>);
    let units = &(*font).lfFaceName;
    let n = units.iter().position(|&c| c == 0).unwrap_or(units.len());
    let name = String::from_utf16_lossy(&units[..n]);
    if !name.is_empty() && !name.starts_with('@') {
        names.insert(name);
    }
    1
}
pub(super) fn families() -> Vec<String> {
    enumerate("")
}
/// Query the name through GDI as well as the combo box. This accepts localized
/// aliases such as Microsoft JhengHei on a system displaying 微軟正黑體.
pub(super) fn installed(name: &str) -> bool {
    !name.is_empty() && name.encode_utf16().count() < 32 && !enumerate(name).is_empty()
}
fn enumerate(name: &str) -> Vec<String> {
    let mut names = BTreeSet::<String>::new();
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        if !dc.is_null() {
            let mut query = LOGFONTW {
                lfCharSet: DEFAULT_CHARSET,
                ..Default::default()
            };
            for (dst, unit) in query.lfFaceName.iter_mut().zip(name.encode_utf16()) {
                *dst = unit;
            }
            EnumFontFamiliesExW(
                dc,
                &query,
                Some(family_callback),
                (&raw mut names) as LPARAM,
                0,
            );
            DeleteDC(dc);
        }
    }
    names.into_iter().collect()
}

struct Context {
    dc: HDC,
    font: HFONT,
    bitmap: HBITMAP,
}
impl Drop for Context {
    fn drop(&mut self) {
        unsafe {
            // Destroying a memory DC first releases any selected objects.
            if !self.dc.is_null() {
                DeleteDC(self.dc);
            }
            if !self.font.is_null() {
                DeleteObject(self.font);
            }
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
        }
    }
}
impl Context {
    unsafe fn new(t: &TextBlock) -> Option<Self> {
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return None;
        }
        let font = CreateFontW(
            -(t.size as i32),
            0,
            0,
            0,
            if t.bold { 700 } else { 400 },
            t.italic as u32,
            0,
            0,
            DEFAULT_CHARSET as _,
            OUT_TT_PRECIS as _,
            CLIP_DEFAULT_PRECIS as _,
            ANTIALIASED_QUALITY as _,
            DEFAULT_PITCH as _,
            wide(&t.family).as_ptr(),
        );
        let result = Self {
            dc,
            font,
            bitmap: null_mut(),
        };
        if font.is_null() || SelectObject(dc, font).is_null() {
            return None;
        }
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, 0x00ffffff);
        Some(result)
    }
    unsafe fn surface(&mut self, w: i32, h: i32) -> Option<*mut u32> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        self.bitmap = CreateDIBSection(self.dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if self.bitmap.is_null() || bits.is_null() || SelectObject(self.dc, self.bitmap).is_null() {
            return None;
        }
        std::ptr::write_bytes(bits.cast::<u32>(), 0, (w * h) as usize);
        Some(bits.cast())
    }
    unsafe fn width(&self, text: &[u16]) -> Option<i32> {
        if text.is_empty() {
            return Some(0);
        }
        let mut s = SIZE::default();
        (GetTextExtentPoint32W(self.dc, text.as_ptr(), text.len() as i32, &mut s) != 0)
            .then_some(s.cx.max(0))
    }
    unsafe fn vertical_form(&self, s: &str) -> Vec<u16> {
        let original = || s.encode_utf16().collect();
        let value = match s {
            "、" => '︑',
            "。" => '︒',
            "，" => '︐',
            "：" => '︓',
            "；" => '︔',
            "…" => '︙',
            "‥" => '︰',
            "「" => '﹁',
            "」" => '﹂',
            "『" => '﹃',
            "』" => '﹄',
            "（" | "(" => '︵',
            "）" | ")" => '︶',
            "【" => '︻',
            "】" => '︼',
            "〈" => '︿',
            "〉" => '﹀',
            "《" => '︽',
            "》" => '︾',
            "—" | "ー" => '│',
            "～" => '︴',
            _ => return original(),
        } as u16;
        let mut glyph = 0;
        if GetGlyphIndicesW(self.dc, &value, 1, &mut glyph, GGI_MARK_NONEXISTING_GLYPHS) != 1
            || glyph == 0xffff
        {
            original()
        } else {
            vec![value]
        }
    }
}

pub(crate) fn mask(t: &TextBlock) -> Option<GlyphMask> {
    if !t.valid() {
        return None;
    }
    unsafe {
        let mut ctx = Context::new(t)?;
        let mut metric = TEXTMETRICW::default();
        if GetTextMetricsW(ctx.dc, &mut metric) == 0 {
            return None;
        }
        use irism_core::workbench::typography::{Limits, Metrics, plan};
        let layout = plan(
            t,
            Metrics {
                height: metric.tmHeight,
                ascent: metric.tmAscent,
            },
            Limits::DESKTOP,
            |units, advances| {
                if let Some(advances) = advances {
                    let mut size = SIZE::default();
                    let mut count = 0;
                    (GetTextExtentExPointW(
                        ctx.dc,
                        units.as_ptr(),
                        units.len() as i32,
                        i32::MAX,
                        &mut count,
                        advances.as_mut_ptr(),
                        &mut size,
                    ) != 0)
                        .then_some(size.cx.max(0))
                } else {
                    ctx.width(units)
                }
            },
        )?;
        let (w, h, margin) = (layout.width, layout.height, layout.margin);
        let bits = ctx.surface(w, h)?;
        for run in layout.runs {
            let (units, x) = if t.vertical {
                let unit = ctx.vertical_form(&run.text);
                let dx = (i32::from(t.size) - ctx.width(&unit)?) / 2;
                (unit, run.x + dx)
            } else {
                (run.text.encode_utf16().collect(), run.x)
            };
            if TextOutW(
                ctx.dc,
                x,
                run.baseline - metric.tmAscent,
                units.as_ptr(),
                units.len() as i32,
            ) == 0
            {
                return None;
            }
        }
        if GdiFlush() == 0 {
            return None;
        }
        let pixels = std::slice::from_raw_parts(bits, (w * h) as usize);
        let alpha = pixels
            .iter()
            .map(|&c| (((c & 255) + ((c >> 8) & 255) + ((c >> 16) & 255) + 1) / 3) as u8)
            .collect();
        Some(GlyphMask {
            origin: [-margin, -margin],
            size: [w as usize, h as usize],
            alpha,
        })
    }
}
