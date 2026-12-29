//! Explicit Copy/Paste only. Never examine the clipboard at launch, on a
//! timer or on focus changes. Publish a colour-tagged PNG and Windows DIBs.
use super::*;
use std::{io, sync::Arc};
use windows_sys::Win32::System::{DataExchange::*, Memory::*};
const DIB: u32 = 8;
const DIB_V5: u32 = 17;
/// CF_UNICODETEXT only. No document metadata or bitmap reaches the clipboard.
pub(super) unsafe fn publish_plain_text(h: HWND, text: &str) -> bool {
    let words = wide(text);
    let bytes: Vec<u8> = words.iter().flat_map(|v| v.to_le_bytes()).collect();
    let Ok(lock) = Open::acquire(h) else {
        return false;
    };
    EmptyClipboard() != 0 && lock.publish(13, &bytes)
}
struct Open;
impl Open {
    unsafe fn acquire(window: HWND) -> io::Result<Self> {
        if OpenClipboard(window) == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(Self)
        }
    }
    unsafe fn publish(&self, id: u32, bytes: &[u8]) -> bool {
        let ptr = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
        if ptr.is_null() {
            return false;
        }
        let dst = GlobalLock(ptr);
        if dst.is_null() {
            GlobalFree(ptr);
            return false;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), dst.cast(), bytes.len());
        GlobalUnlock(ptr);
        if SetClipboardData(id, ptr).is_null() {
            GlobalFree(ptr);
            false
        } else {
            true
        }
    }
    unsafe fn receive(&self, id: u32) -> Option<Vec<u8>> {
        if id == 0 || IsClipboardFormatAvailable(id) == 0 {
            return None;
        }
        let handle = GetClipboardData(id);
        if handle.is_null() {
            return None;
        }
        let length = GlobalSize(handle);
        if length == 0 || length > MAX_PIXELS * 4 + PROFILE_LIMIT + 4096 {
            return None;
        }
        let src = GlobalLock(handle);
        if src.is_null() {
            return None;
        }
        let data = std::slice::from_raw_parts(src.cast::<u8>(), length).to_vec();
        GlobalUnlock(handle);
        Some(data)
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            CloseClipboard();
        }
    }
}
fn get(data: &[u8], n: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(n..n + 4)?.try_into().ok()?))
}
fn set(data: &mut [u8], n: usize, x: u32) {
    data[n..n + 4].copy_from_slice(&x.to_le_bytes())
}
fn image_dib(clip: &Clipboard, alpha: bool) -> Vec<u8> {
    let header = if alpha { 124 } else { 40 };
    let channels = if alpha { 4 } else { 3 };
    let stride = (clip.w * channels).next_multiple_of(4);
    let mut bytes = vec![0; header + stride * clip.h];
    set(&mut bytes, 0, header as u32);
    set(&mut bytes, 4, clip.w as u32);
    set(&mut bytes, 8, clip.h as u32);
    set(&mut bytes, 12, 1 | (((channels * 8) as u32) << 16));
    set(&mut bytes, 20, (stride * clip.h) as u32);
    if alpha {
        set(&mut bytes, 16, BI_BITFIELDS);
        set(&mut bytes, 40, 0x00ff0000);
        set(&mut bytes, 44, 0x0000ff00);
        set(&mut bytes, 48, 0x000000ff);
        set(&mut bytes, 52, 0xff000000);
        set(&mut bytes, 56, 0x73524742);
        set(&mut bytes, 108, 4)
    }
    for (y, row) in clip.rgba.chunks_exact(clip.w * 4).enumerate() {
        let start = header + (clip.h - 1 - y) * stride;
        for (x, c) in row.as_chunks::<4>().0.iter().enumerate() {
            let pos = start + channels * x;
            if alpha {
                bytes[pos..pos + 4].copy_from_slice(&[c[2], c[1], c[0], c[3]])
            } else {
                for i in 0..3 {
                    bytes[pos + i] =
                        255 - (((255 - c[2 - i]) as u32 * c[3] as u32 + 127) / 255) as u8
                }
            }
        }
    }
    bytes
}
fn parse_dib(data: &[u8]) -> Option<Clipboard> {
    let size = get(data, 0)? as usize;
    let w = get(data, 4)? as usize;
    let signed_h = get(data, 8)? as i32;
    let h = signed_h.unsigned_abs() as usize;
    let pix = get(data, 12)?;
    let bpp = (pix >> 16) as usize;
    let mode = get(data, 16)?;
    if !(40..=124).contains(&size)
        || w == 0
        || h == 0
        || w > MAX_DIM
        || h > MAX_DIM
        || w * h > MAX_PIXELS
        || pix & 65535 != 1
        || !matches!(bpp, 24 | 32)
        || !matches!(mode, BI_RGB | BI_BITFIELDS)
    {
        return None;
    }
    let extra = if mode == BI_BITFIELDS && size == 40 {
        12
    } else {
        0
    };
    if mode == BI_BITFIELDS
        && (get(data, 40)? != 0xff0000 || get(data, 44)? != 0xff00 || get(data, 48)? != 255)
    {
        return None;
    }
    let mut first = size + extra + get(data, 32)? as usize * 4;
    if size == 124 && get(data, 112)? as usize == first {
        first = first.checked_add(get(data, 116)? as usize)?
    }
    let pitch = (w * bpp / 8).next_multiple_of(4);
    let samples = data.get(first..first + pitch * h)?;
    let alpha = bpp == 32
        && ((size >= 56 && get(data, 52)? == 0xff000000)
            || samples.as_chunks::<4>().0.iter().any(|c| c[3] > 0));
    let mut rgba = vec![0; w * h * 4];
    for (y, row) in samples.chunks_exact(pitch).enumerate() {
        let top = if signed_h > 0 { h - 1 - y } else { y };
        for x in 0..w {
            let j = x * (bpp / 8);
            let i = (top * w + x) * 4;
            rgba[i..i + 4].copy_from_slice(&[
                row[j + 2],
                row[j + 1],
                row[j],
                if alpha { row[j + 3] } else { 255 },
            ])
        }
    }
    Some(Clipboard {
        x: 0,
        y: 0,
        w,
        h,
        rgba: Arc::new(rgba),
    })
}
impl App {
    pub(super) unsafe fn publish_clipboard(&mut self) -> bool {
        if self.hwnd.is_null() || cfg!(test) {
            return false;
        }
        let Some(clip) = self.work.clip.as_ref() else {
            return false;
        };
        let Some(mut image) = Engine::from_rgba(clip.w, clip.h, &clip.rgba) else {
            return false;
        };
        let doc = self.work.doc();
        if let Ok(icc) = doc.profile_bytes() {
            let _ = image.set_rgb(&doc.settings().profile_name, &icc, false);
        }
        let png = image.doc().raster_bytes(Raster::Png, false).ok();
        drop(image);
        let v5 = image_dib(clip, true);
        let classic = image_dib(clip, false);
        let Ok(clipboard) = Open::acquire(self.hwnd) else {
            return false;
        };
        let png_id = RegisterClipboardFormatW(wide("PNG").as_ptr());
        if EmptyClipboard() == 0 {
            return false;
        }
        let mut ok = png_id != 0 && png.is_some_and(|b| clipboard.publish(png_id, &b));
        ok |= clipboard.publish(DIB_V5, &v5);
        ok |= clipboard.publish(DIB, &classic);
        drop(clipboard);
        if ok {
            self.clipboard_version = GetClipboardSequenceNumber()
        }
        ok
    }
    pub(super) unsafe fn import_clipboard(&mut self) -> bool {
        if self.hwnd.is_null() || cfg!(test) {
            return self.work.clip.is_some();
        }
        let current = GetClipboardSequenceNumber();
        if current != 0 && current == self.clipboard_version && self.work.clip.is_some() {
            return true;
        }
        let Ok(sys) = Open::acquire(self.hwnd) else {
            return false;
        };
        let png_id = RegisterClipboardFormatW(wide("PNG").as_ptr());
        let mut clip = if let Some(raw) = sys.receive(png_id)
            && let Ok(mut e) = Engine::decode_raster(&raw)
        {
            let d = self.work.doc();
            if let Ok(icc) = d.profile_bytes() {
                let _ = e.set_rgb(&d.settings().profile_name, &icc, true);
            }
            e.copy(false)
        } else {
            None
        };
        if clip.is_none() {
            for id in [DIB_V5, DIB] {
                if let Some(raw) = sys.receive(id)
                    && let Some(value) = parse_dib(&raw)
                {
                    clip = Some(value);
                    break;
                }
            }
        }
        drop(sys);
        if let Some(mut c) = clip {
            let d = self.work.doc();
            c.x = d.width().saturating_sub(c.w) / 2;
            c.y = d.height().saturating_sub(c.h) / 2;
            self.clipboard_version = current;
            self.work.clip = Some(c);
            true
        } else {
            false
        }
    }
    pub(super) fn paste_at_view(&mut self) -> bool {
        let Some(mut clip) = self.work.clip.clone() else {
            return false;
        };
        let (x, y) = self.center();
        let p = self.point(x as f32, y as f32, 1.);
        clip.x = (p.x - clip.w as f32 * 0.5).round() as usize;
        clip.y = (p.y - clip.h as f32 * 0.5).round() as usize;
        self.work.e.paste(&clip)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_channels_padding_and_orientation() {
        let clip = Clipboard {
            x: 1,
            y: 1,
            w: 3,
            h: 2,
            rgba: Arc::new(vec![
                1, 2, 3, 4, 44, 51, 62, 255, 10, 20, 30, 0, 100, 120, 130, 44, 76, 86, 96, 255,
                200, 202, 203, 254,
            ]),
        };
        let b = image_dib(&clip, true);
        let roundtrip = parse_dib(&b).unwrap();
        assert_eq!(clip.rgba, roundtrip.rgba);
        let opaque = parse_dib(&image_dib(&clip, false)).unwrap();
        assert_eq!(&opaque.rgba[8..12], &[255; 4]);
        assert_eq!(&opaque.rgba[4..8], &[44, 51, 62, 255]);
        for i in 0..b.len() {
            assert!(parse_dib(&b[..i]).is_none())
        }
    }
}
