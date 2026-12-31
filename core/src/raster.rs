//! Colour-tagged raster interchange. Internal paint stays RGBA even for a
//! CMYK delivery job. The opaque background is composited before separation.
use crate::*;
use image::{ImageDecoder, ImageEncoder};
use std::{
    borrow::Cow,
    io::{self, Cursor},
    path::{Path, PathBuf},
    sync::Arc,
};
use tiff::{
    encoder::{Rational, TiffEncoder, TiffValue, colortype},
    tags::{ResolutionUnit, Tag, Type},
};

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Raster {
    Png,
    Jpeg,
    Tiff,
    WebP,
    CmykTiff,
    CmykJpeg,
}
impl Raster {
    pub fn ext(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg | Self::CmykJpeg => "jpg",
            Self::Tiff | Self::CmykTiff => "tif",
            Self::WebP => "webp",
        }
    }
    pub fn print(self) -> bool {
        matches!(self, Self::CmykTiff | Self::CmykJpeg)
    }
    pub fn max_edge(self) -> usize {
        match self {
            Self::Jpeg | Self::CmykJpeg => 65535,
            Self::WebP => 16383,
            _ => MAX_DIM,
        }
    }
}

/// Settings for one flattened delivery copy. No document or preview state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RasterCopyOptions {
    pub long_edge: Option<usize>,
    pub jpeg_quality: u8,
    pub to_srgb: bool,
}
impl Default for RasterCopyOptions {
    fn default() -> Self {
        Self {
            long_edge: None,
            jpeg_quality: 96,
            to_srgb: false,
        }
    }
}
impl RasterCopyOptions {
    pub fn dimensions(self, kind: Raster, w: usize, h: usize) -> Option<(usize, usize)> {
        let edge = w.max(h);
        let size = self.long_edge.unwrap_or(edge);
        if !shape_ok(w, h)
            || !(1..=edge.min(kind.max_edge())).contains(&size)
            || !(1..=100).contains(&self.jpeg_quality)
            || (kind.print() && self.to_srgb)
        {
            return None;
        }
        let scale = |v| ((v as f64 * size as f64 / edge as f64).round() as usize).max(1);
        Some((scale(w), scale(h)))
    }
}
pub(crate) fn invalid_art() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Unsupported or malformed artwork",
    )
}
pub(crate) fn too_large() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        "Image exceeds the size limit for this format",
    )
}
struct Icc<'a>(&'a [u8]);
impl TiffValue for Icc<'_> {
    const BYTE_LEN: u8 = 1;
    const FIELD_TYPE: Type = Type::UNDEFINED;
    fn count(&self) -> usize {
        self.0.len()
    }
    fn data(&self) -> Cow<'_, [u8]> {
        Cow::Borrowed(self.0)
    }
}
pub(crate) fn png_bytes(
    w: usize,
    h: usize,
    rgba: &[u8],
    profile: &[u8],
    dpi: u16,
) -> io::Result<Vec<u8>> {
    png_bytes_with_notice(w, h, rgba, profile, dpi, None)
}
pub(crate) fn png_bytes_with_notice(
    w: usize,
    h: usize,
    rgba: &[u8],
    profile: &[u8],
    dpi: u16,
    notice: Option<&str>,
) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    let ppm = (dpi as f32 / 0.0254).round() as u32;
    let mut info = png::Info::with_size(w as u32, h as u32);
    info.color_type = png::ColorType::Rgba;
    info.bit_depth = png::BitDepth::Eight;
    info.pixel_dims = Some(png::PixelDimensions {
        xppu: ppm,
        yppu: ppm,
        unit: png::Unit::Meter,
    });
    info.icc_profile = Some(Cow::Borrowed(profile));
    let mut enc = png::Encoder::with_info(&mut out, info).map_err(io::Error::other)?;
    if let Some(text) = notice {
        enc.add_text_chunk("Copyright".into(), text.into())
            .map_err(io::Error::other)?;
        // Only the explicit public-copy opt-in supplies this exact notice.
        // Ordinary raster/print output and other copyright text stay untouched.
        if text == crate::NO_TRAINING_NOTICE {
            enc.add_itxt_chunk(
                crate::protection::xmp::KEY.into(),
                crate::protection::xmp::PACKET.into(),
            )
            .map_err(io::Error::other)?;
        }
    }
    let mut wr = enc.write_header().map_err(io::Error::other)?;
    wr.write_image_data(rgba).map_err(io::Error::other)?;
    wr.finish().map_err(io::Error::other)?;
    Ok(out)
}
impl Snapshot {
    pub fn raster_bytes(&self, kind: Raster, white: bool) -> io::Result<Vec<u8>> {
        self.raster_page(self.page_index(), kind, white)
    }
    pub fn raster_page(&self, i: usize, kind: Raster, white: bool) -> io::Result<Vec<u8>> {
        let page = self.sheet(i).ok_or_else(invalid_art)?;
        let (w, h) = (page.w, page.h);
        if w.max(h) > kind.max_edge() {
            return Err(too_large());
        }
        let pixels = page.rgba(white || kind.print() || kind == Raster::Jpeg);
        self.raster_pixels(w, h, pixels, kind)
    }
    pub fn raster_copy_bytes(
        &self,
        kind: Raster,
        white: bool,
        options: RasterCopyOptions,
    ) -> io::Result<Vec<u8>> {
        let (w, h) = (self.width(), self.height());
        let (dw, dh) = options
            .dimensions(kind, w, h)
            .ok_or(io::ErrorKind::InvalidInput)?;
        let mut pixels = self.rgba(white || kind.print() || kind == Raster::Jpeg);
        if (dw, dh) != (w, h) {
            pixels = crate::showcase::reduce(&pixels, w, h, dw, dh);
        }
        self.encode_raster(dw, dh, pixels, kind, options)
    }
    pub fn save_raster_copy(
        &self,
        path: &Path,
        kind: Raster,
        white: bool,
        options: RasterCopyOptions,
    ) -> io::Result<PathBuf> {
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case(kind.ext()))
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let bytes = self.raster_copy_bytes(kind, white, options)?;
        crate::storage::write_new_raster(path, &bytes)
    }
    pub(crate) fn raster_pixels(
        &self,
        w: usize,
        h: usize,
        pixels: Vec<u8>,
        kind: Raster,
    ) -> io::Result<Vec<u8>> {
        self.encode_raster(w, h, pixels, kind, RasterCopyOptions::default())
    }
    fn encode_raster(
        &self,
        w: usize,
        h: usize,
        mut pixels: Vec<u8>,
        kind: Raster,
        options: RasterCopyOptions,
    ) -> io::Result<Vec<u8>> {
        debug_assert_eq!(pixels.len(), w * h * 4);
        let profile = if kind.print() {
            pixels = self.to_cmyk(&pixels)?;
            Cow::Borrowed(self.proof_bytes())
        } else if options.to_srgb {
            if let Some(transform) = self.display_transform(false)? {
                transform.paint(&mut pixels)?;
            }
            Cow::Owned(RgbSpace::Srgb.icc()?)
        } else {
            Cow::Owned(self.profile_bytes()?)
        };
        let dpi = self.settings.dpi;
        let mut out = Vec::new();
        match kind {
            Raster::Png => return png_bytes(w, h, &pixels, &profile, dpi),
            Raster::Jpeg | Raster::CmykJpeg => {
                let mut enc = jpeg_encoder::Encoder::new(&mut out, options.jpeg_quality);
                enc.set_density(jpeg_encoder::PixelDensity::dpi(dpi));
                enc.set_sampling_factor(jpeg_encoder::SamplingFactor::F_1_1);
                enc.add_icc_profile(&profile).map_err(io::Error::other)?;
                let format = if kind.print() {
                    jpeg_encoder::ColorType::Cmyk
                } else {
                    jpeg_encoder::ColorType::Rgba
                };
                enc.encode(&pixels, w as u16, h as u16, format)
                    .map_err(io::Error::other)?;
            }
            Raster::Tiff | Raster::CmykTiff => {
                let mut enc = TiffEncoder::new(Cursor::new(&mut out)).map_err(io::Error::other)?;
                macro_rules! emit {
                    ($ty:ty,$alpha:expr) => {{
                        let mut frame = enc
                            .new_image::<$ty>(w as u32, h as u32)
                            .map_err(io::Error::other)?;
                        frame.resolution(
                            ResolutionUnit::Inch,
                            Rational {
                                n: dpi as u32,
                                d: 1,
                            },
                        );
                        if $alpha {
                            frame
                                .encoder()
                                .write_tag(Tag::ExtraSamples, &[2u16][..])
                                .map_err(io::Error::other)?
                        }
                        frame
                            .encoder()
                            .write_tag(Tag::IccProfile, Icc(&profile))
                            .map_err(io::Error::other)?;
                        frame
                            .encoder()
                            .write_tag(Tag::Software, "Irism")
                            .map_err(io::Error::other)?;
                        frame.write_data(&pixels).map_err(io::Error::other)?;
                    }};
                }
                if kind.print() {
                    emit!(colortype::CMYK8, false)
                } else {
                    emit!(colortype::RGBA8, true)
                }
            }
            Raster::WebP => {
                let mut enc = image::codecs::webp::WebPEncoder::new_lossless(&mut out);
                enc.set_icc_profile(profile.into_owned())
                    .map_err(io::Error::other)?;
                enc.write_image(&pixels, w as u32, h as u32, image::ExtendedColorType::Rgba8)
                    .map_err(io::Error::other)?
            }
        }
        Ok(out)
    }
    pub fn save_raster(&self, path: &Path, kind: Raster, white: bool) -> io::Result<()> {
        atomic(path, &self.raster_bytes(kind, white)?, false)
    }
}
fn from_ink(w: usize, h: usize, raw: &[u8], profile: &[u8]) -> io::Result<Engine> {
    if !shape_ok(w, h) || raw.len() != w * h * 4 || profile.is_empty() {
        return Err(invalid_art());
    }
    let op = Convert::new(profile, true, &[], false, Intent::Relative)?;
    let rgb = op.run(raw)?;
    let mut e = Engine::from_rgba(w, h, &opaque(&rgb)).ok_or_else(invalid_art)?;
    e.state.proof_profile = Arc::new(profile.to_vec());
    e.state.settings.proof_name = "Embedded CMYK".into();
    Ok(e)
}
fn cmyk_jpeg(data: &[u8], w: usize, h: usize, profile: &[u8]) -> io::Result<Engine> {
    use zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions};
    let opt = DecoderOptions::default()
        .jpeg_set_out_colorspace(ColorSpace::CMYK)
        .set_max_width(w)
        .set_max_height(h);
    let mut decoder = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(data), opt);
    let mut ink = decoder.decode().map_err(io::Error::other)?;
    if !matches!(
        decoder.input_colorspace(),
        Some(ColorSpace::CMYK | ColorSpace::YCCK)
    ) {
        return Err(invalid_art());
    }
    // Adobe APP14 four-channel JPEG uses inverted ink density.
    if data.windows(5).take(65536).any(|s| s == b"Adobe")
        || decoder.input_colorspace() == Some(ColorSpace::YCCK)
    {
        for c in &mut ink {
            *c = 255 - *c
        }
    }
    from_ink(w, h, &ink, profile)
}
impl Engine {
    pub fn decode_raster(data: &[u8]) -> io::Result<Self> {
        if data.len() > LIMIT {
            return Err(too_large());
        }
        let mut reader = image::ImageReader::new(Cursor::new(data)).with_guessed_format()?;
        let fmt = reader.format().ok_or_else(invalid_art)?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(MAX_DIM as u32);
        limits.max_image_height = Some(MAX_DIM as u32);
        reader.limits(limits);
        let mut decoder = reader.into_decoder().map_err(io::Error::other)?;
        let (w, h) = decoder.dimensions();
        let (w, h) = (w as usize, h as usize);
        if !shape_ok(w, h) {
            return Err(too_large());
        }
        let profile = if fmt == image::ImageFormat::Tiff {
            // The generic decoder drops ICC tags larger than its 1 MiB IFD
            // limit. Pull just this tag into a bounded byte buffer.
            let mut limits = tiff::decoder::Limits::default();
            limits.ifd_value_size = PROFILE_LIMIT;
            let mut input = tiff::decoder::Decoder::new(Cursor::new(data))
                .map_err(io::Error::other)?
                .with_limits(limits);
            let mut ifd = input.image_ifd();
            let len = ifd
                .find_entry(Tag::IccProfile)
                .map_or(0, |entry| entry.count());
            if len > PROFILE_LIMIT as u64 {
                return Err(too_large());
            }
            let mut raw = vec![0; len as usize];
            if len != 0
                && ifd
                    .find_tag_bytes(Tag::IccProfile, &mut raw, 0)
                    .map_err(io::Error::other)?
                    != Some(len as usize)
            {
                return Err(invalid_art());
            }
            raw
        } else {
            decoder
                .icc_profile()
                .map_err(io::Error::other)?
                .unwrap_or_default()
        };
        if profile.len() > PROFILE_LIMIT {
            return Err(too_large());
        }
        if profile.get(16..20) == Some(b"CMYK") {
            if fmt == image::ImageFormat::Jpeg {
                return cmyk_jpeg(data, w, h, &profile);
            }
            if fmt == image::ImageFormat::Tiff {
                let mut limits = tiff::decoder::Limits::default();
                limits.decoding_buffer_size = MAX_PIXELS * 4;
                let mut t = tiff::decoder::Decoder::new(Cursor::new(data))
                    .map_err(io::Error::other)?
                    .with_limits(limits);
                if t.colortype().map_err(io::Error::other)? != tiff::ColorType::CMYK(8) {
                    return Err(invalid_art());
                }
                let tiff::decoder::DecodingResult::U8(ink) =
                    t.read_image().map_err(io::Error::other)?
                else {
                    return Err(invalid_art());
                };
                return from_ink(w, h, &ink, &profile);
            }
            return Err(invalid_art());
        }
        let orientation = decoder.orientation().map_err(io::Error::other)?;
        let mut decoded = image::DynamicImage::from_decoder(decoder).map_err(io::Error::other)?;
        decoded.apply_orientation(orientation);
        let rgba = decoded.into_rgba8();
        let mut e = Self::from_rgba(rgba.width() as usize, rgba.height() as usize, &rgba)
            .ok_or_else(invalid_art)?;
        if !profile.is_empty() && profile.get(16..20) != Some(b"GRAY") {
            check_icc(&profile, false)?;
            if profile != RgbSpace::Srgb.icc()? {
                e.state.rgb_profile = Arc::new(profile);
                e.state.settings.profile_name = "Embedded RGB".into();
                e.state.display_transform(false)?;
            }
        }
        Ok(e)
    }
}
