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

/// Keep combining marks, variation selectors and joined emoji in their base's cell.
/// Horizontal runs are handed to Windows intact, even when the script is mixed.
fn clusters(s: &str) -> Vec<&str> {
    let mut out = vec![];
    let mut start = 0;
    let mut joined = false;
    for (i, c) in s.char_indices() {
        let continuation = joined
            || matches!(c,
            '\u{0300}'..='\u{036f}'|'\u{3099}'|'\u{309a}'|'\u{200d}'|'\u{fe00}'..='\u{fe0f}'|
            '\u{1f3fb}'..='\u{1f3ff}'|'\u{e0100}'..='\u{e01ef}');
        if i != 0 && !continuation {
            out.push(&s[start..i]);
            start = i;
        }
        joined = c == '\u{200d}';
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

fn breaks_after(a: &str, b: &str) -> bool {
    let ca = a.chars().next().unwrap_or(' ');
    let cb = b.chars().next().unwrap_or(' ');
    !("（「『【〈《([“‘".contains(ca)
        || "、。；，：？！）」』】〉》…‥ーぁぃぅぇぉっゃゅょァィゥェォッャュョ,.!?)]”’"
            .contains(cb)
        || ca.is_ascii_alphanumeric() && cb.is_ascii_alphanumeric())
}

unsafe fn wrap<'a>(ctx: &Context, t: &TextBlock, input: &'a str) -> Option<Vec<Vec<&'a str>>> {
    let mut lines = vec![];
    for para in input.split('\n') {
        let chars = clusters(para);
        if t.wrap == 0 || chars.len() <= 1 {
            lines.push(chars);
            continue;
        }
        let cumulative = if t.vertical {
            (0..=chars.len())
                .map(|i| i as i32 * t.size as i32)
                .collect::<Vec<_>>()
        } else {
            let units: Vec<u16> = para.encode_utf16().collect();
            let mut advances = vec![0; units.len() + 1];
            let mut s = SIZE::default();
            let mut count = 0;
            if GetTextExtentExPointW(
                ctx.dc,
                units.as_ptr(),
                units.len() as i32,
                i32::MAX,
                &mut count,
                advances[1..].as_mut_ptr(),
                &mut s,
            ) == 0
            {
                return None;
            }
            let mut at = 0;
            let mut values = vec![0];
            for c in &chars {
                at += c.encode_utf16().count();
                values.push(advances[at]);
            }
            values
        };
        let mut start = 0;
        while start < chars.len() {
            let mut end = start + 1;
            let mut last_break = None;
            while end < chars.len() {
                if breaks_after(chars[end - 1], chars[end]) {
                    last_break = Some(end);
                }
                if cumulative[end + 1] - cumulative[start] > t.wrap as i32 {
                    end = last_break.unwrap_or(end);
                    break;
                }
                end += 1;
            }
            lines.push(chars[start..end].to_vec());
            start = end;
            while start < chars.len() && chars[start] == " " {
                start += 1;
            }
        }
    }
    Some(lines)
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
        let em = t.size as i32;
        let line_step = ((em * t.leading as i32 + 50) / 100).max(1);
        let text = t
            .content
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .replace('\t', "    ");
        let lines = wrap(&ctx, t, &text)?;
        let mut runs = vec![];
        let mut longest = t.wrap as i32;
        for line in &lines {
            let (units, width) = if t.vertical {
                (vec![], line.len() as i32 * em)
            } else {
                let text: Vec<_> = line.concat().encode_utf16().collect();
                let width = ctx.width(&text)?;
                (text, width)
            };
            longest = longest.max(width);
            runs.push((units, width));
        }
        let cross_size = (lines.len() as i32 - 1)
            .checked_mul(line_step)?
            .checked_add(if t.vertical { em } else { metric.tmHeight })?;
        let margin = (em / 2).max(4);
        let (across, down) = if t.vertical {
            (cross_size, longest)
        } else {
            (longest, cross_size)
        };
        let (w, h) = (
            across.checked_add(margin * 2)?,
            down.checked_add(margin * 2)?,
        );
        let outline = t.stroke as i32 * 2;
        if !(1..=32766).contains(&w)
            || !(1..=32766).contains(&h)
            || ((w + outline) as usize) * ((h + outline) as usize) > TEXT_PIXELS
        {
            return None;
        }
        let bits = ctx.surface(w, h)?;
        for (i, (units, length)) in runs.into_iter().enumerate() {
            let offset = match t.align {
                TextAlign::Start => 0,
                TextAlign::Center => (longest - length) / 2,
                TextAlign::End => longest - length,
            };
            if t.vertical {
                let x = margin + (lines.len() - 1 - i) as i32 * line_step;
                for (j, c) in lines[i].iter().enumerate() {
                    let unit = ctx.vertical_form(c);
                    let dx = (em - ctx.width(&unit)?) / 2;
                    let y = margin + offset + j as i32 * em + (em - metric.tmHeight) / 2;
                    if TextOutW(ctx.dc, x + dx, y, unit.as_ptr(), unit.len() as i32) == 0 {
                        return None;
                    }
                }
            } else if !units.is_empty()
                && TextOutW(
                    ctx.dc,
                    margin + offset,
                    margin + i as i32 * line_step,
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_text_coverage_and_wrap() {
        let available = families();
        assert!(!available.is_empty());
        assert!(installed("Segoe UI"));
        assert!(!installed("Missing Irism Face 0123"));
        let mut t = TextBlock {
            content: "Irism & 漢字\n「日本語」".into(),
            size: 36,
            ..TextBlock::default()
        };
        let horizontal = mask(&t).unwrap();
        assert!(horizontal.alpha.iter().any(|a| *a > 0));
        t.vertical = true;
        let vertical = mask(&t).unwrap();
        assert!(vertical.alpha.iter().any(|a| *a > 0));
        assert!(vertical.size[1] > horizontal.size[1]);
        t.wrap = 72;
        let wrapped = mask(&t).unwrap();
        assert!(wrapped.size[0] > vertical.size[0] && wrapped.size[1] < vertical.size[1]);
        t.vertical = false;
        t.bold = true;
        t.italic = true;
        t.align = TextAlign::Center;
        assert!(mask(&t).unwrap().size[1] > horizontal.size[1]);
        t.content = "W".repeat(8192);
        t.size = 1024;
        assert!(mask(&t).is_none());
    }
    #[test]
    fn joined_and_combining_characters_share_a_cell() {
        assert_eq!(
            clusters("か\u{3099}🐕\u{200d}🦺"),
            vec!["か\u{3099}", "🐕\u{200d}🦺"]
        );
    }
}
