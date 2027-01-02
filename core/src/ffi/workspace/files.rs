//! Import an external copy into the experimental Android workspace.
//! Compressed file limits do not apply to the app's own streamed draft.
use super::limits::{Mobile, mobile};
use crate::{Engine, RgbSpace, check_icc, native_header};
use image::{DynamicImage, ImageDecoder, codecs::png::PngDecoder};
use serde::{Deserialize, de::IgnoredAny};
use std::{
    fs::File,
    io::{Cursor, Read},
    path::Path,
    sync::Arc,
};

const PNG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

pub(super) fn word(data: &[u8], offset: usize) -> Option<[u8; 4]> {
    data.get(offset..offset.checked_add(4)?)?.try_into().ok()
}

pub(super) fn open(path: &Path) -> Option<Engine> {
    open_with(path, mobile())
}

pub(super) fn open_with(path: &Path, budget: Mobile) -> Option<Engine> {
    read_source(path, budget, true)
}

pub(super) fn picture(path: &Path) -> Option<Engine> {
    let budget = if cfg!(target_os = "android") {
        mobile()
    } else {
        Mobile::new(1024)
    };
    read_source(path, budget, false)
}

fn read_source(path: &Path, budget: Mobile, accept_book: bool) -> Option<Engine> {
    let mut file = File::open(path).ok()?;
    let info = file.metadata().ok()?;
    let len = usize::try_from(info.len()).ok()?;
    if !info.is_file() || !(24..=budget.bytes).contains(&len) {
        return None;
    }
    let mut header = [0; 24];
    file.read_exact(&mut header).ok()?;
    let png = header.starts_with(PNG);
    if png {
        let be = |i| Some(u32::from_be_bytes(word(&header, i)?) as usize);
        if be(8)? != 13 || &header[12..16] != b"IHDR" || !budget.fits(be(16)?, be(20)?, 1) {
            return None;
        }
    } else if header.starts_with(b"IRSP") {
        let le = |i| Some(u32::from_le_bytes(word(&header, i)?) as usize);
        if !accept_book
            || !native_header(&header)
            || !budget.fits(le(8)?, le(12)?, le(16)?)
            || le(20)? >= le(16)?
        {
            return None;
        }
    } else if !matches!(
        image::guess_format(&header),
        Ok(image::ImageFormat::Jpeg | image::ImageFormat::WebP | image::ImageFormat::Tiff)
    ) {
        return None;
    }
    // Preflight and decode exactly the same bytes, even if the file changes.
    let mut data = Vec::new();
    data.try_reserve_exact(len).ok()?;
    data.extend_from_slice(&header);
    data.resize(len, 0);
    file.read_exact(&mut data[header.len()..]).ok()?;
    if file.read(&mut [0]).ok()? != 0 {
        return None;
    }
    if png {
        decode_png(&data, budget)
    } else if data.starts_with(b"IRSP") {
        decode_irsp(&data, budget)
    } else {
        decode_picture(&data, budget)
    }
}

// Reject multi-image inputs instead of importing just the first frame. Decode
// with the desktop colour and orientation path only after bounded preflight.
fn decode_picture(data: &[u8], budget: Mobile) -> Option<Engine> {
    use image::ImageFormat;
    let format = image::guess_format(data).ok()?;
    match format {
        ImageFormat::Jpeg if data.ends_with(&[0xff, 0xd9]) => {}
        ImageFormat::WebP => {
            if u32::from_le_bytes(word(data, 4)?) as usize != data.len() - 8
                || (data.get(12..16)? == b"VP8X" && *data.get(20)? & 2 != 0)
            {
                return None;
            }
        }
        ImageFormat::Tiff => {
            let reader = tiff::decoder::Decoder::new(Cursor::new(data)).ok()?;
            if reader.more_images() {
                return None;
            }
        }
        _ => return None,
    }
    let mut reader = image::ImageReader::with_format(Cursor::new(data), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(budget.side as u32);
    limits.max_image_height = Some(budget.side as u32);
    limits.max_alloc = Some((budget.area * 8) as u64);
    reader.limits(limits);
    let decoder = reader.into_decoder().ok()?;
    let (w, h) = decoder.dimensions();
    if !budget.fits(w as usize, h as usize, 1) || decoder.total_bytes() > (budget.area * 8) as u64 {
        return None;
    }
    drop(decoder);
    let e = Engine::decode_raster(data).ok()?;
    budget.fits_book(e.doc()).then_some(e)
}

// The fixed header only describes the active page. Inspect the page list
// without materializing layers or allocating grids for hidden pages.
#[derive(Deserialize)]
struct Metadata {
    index: usize,
    pages: Vec<Page>,
}
#[derive(Deserialize)]
struct Page {
    w: usize,
    h: usize,
    active: usize,
    layers: Vec<IgnoredAny>,
}

fn decode_irsp(data: &[u8], budget: Mobile) -> Option<Engine> {
    let le = |i| Some(u32::from_le_bytes(word(data, i)?) as usize);
    let raw_len = le(48)?;
    let stored_len = le(52)?;
    if !(1..=budget.bytes / 8).contains(&raw_len) || !(1..=raw_len).contains(&stored_len) {
        return None;
    }
    let stored = data.get(56..56 + stored_len)?;
    let inflated;
    let json = if stored_len == raw_len {
        stored
    } else {
        inflated = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(stored, raw_len).ok()?;
        if inflated.len() != raw_len {
            return None;
        }
        &inflated[..]
    };
    let Metadata { index, pages } = serde_json::from_slice(json).ok()?;
    if pages.len() > budget.pages()
        || !pages
            .iter()
            .all(|p| budget.fits(p.w, p.h, p.layers.len()) && p.active < p.layers.len())
    {
        return None;
    }
    let page = pages.get(index)?;
    if (page.w, page.h, page.layers.len(), page.active) != (le(8)?, le(12)?, le(16)?, le(20)?) {
        return None;
    }
    // All grids share one tile budget, including masks and off-canvas ink.
    Engine::decode_native(data, data.len() as u64, budget.tiles).ok()
}

fn decode_png(data: &[u8], budget: Mobile) -> Option<Engine> {
    // A first-frame decoder can silently accept a truncated tail, a broken
    // ancillary colour profile, or an animation. Check the container too.
    let mut chunks = data.get(8..)?;
    let mut icc = false;
    let mut dpi = None;
    loop {
        let len = u32::from_be_bytes(word(chunks, 0)?) as usize;
        let end = len.checked_add(8)?;
        if crc32fast::hash(chunks.get(4..end)?) != u32::from_be_bytes(word(chunks, end)?) {
            return None;
        }
        match chunks.get(4..8)? {
            b"IEND" if len == 0 && chunks.len() == 12 => break,
            b"IEND" | b"acTL" | b"fcTL" | b"fdAT" => return None,
            b"iCCP" if icc => return None,
            b"iCCP" => icc = true,
            b"pHYs" if len == 9 && chunks[16] == 1 => {
                let x = u32::from_be_bytes(word(chunks, 8)?);
                if x == u32::from_be_bytes(word(chunks, 12)?) {
                    dpi = Some((f64::from(x) * 0.0254).round() as u16);
                }
            }
            _ => {}
        }
        chunks = chunks.get(end.checked_add(4)?..)?;
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(budget.side as u32);
    limits.max_image_height = Some(budget.side as u32);
    limits.max_alloc = Some((budget.area * 8) as u64);
    let mut decoder = PngDecoder::with_limits(Cursor::new(data), limits).ok()?;
    let (w, h) = decoder.dimensions();
    if !budget.fits(w as usize, h as usize, 1) || decoder.total_bytes() > (budget.area * 8) as u64 {
        return None;
    }
    let profile = decoder.icc_profile().ok()?.unwrap_or_default();
    if icc && profile.is_empty() {
        return None;
    }
    check_icc(&profile, false).ok()?;
    let orientation = decoder.orientation().ok()?;
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    image.apply_orientation(orientation);
    let rgba = image.into_rgba8();
    let mut e = Engine::from_rgba(rgba.width() as usize, rgba.height() as usize, &rgba)?;
    if !profile.is_empty() && profile != RgbSpace::Srgb.icc().ok()? {
        e.state.rgb_profile = Arc::new(profile);
        e.state.settings.profile_name = "Embedded RGB".into();
        e.state.display_transform(false).ok()?;
    }
    if let Some(value @ 1..=9600) = dpi {
        e.state.settings.dpi = value;
    }
    Some(e)
}
