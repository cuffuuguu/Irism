/// Android's default codec cannot read TIFF. Decode and apply orientation
/// before showing the bitmap, with a lower budget than the desktop importer.
pub(super) fn decode(path: &std::path::Path, out: &mut [u8]) -> u32 {
    fn checked(path: &std::path::Path) -> Option<(Vec<u8>, [usize; 2])> {
        use image::{ImageDecoder, ImageFormat, ImageReader, Limits};
        let meta = path.metadata().ok()?;
        if !meta.is_file() || meta.len() > 32 * 1024 * 1024 {
            return None;
        }
        let mut reader = ImageReader::open(path).ok()?.with_guessed_format().ok()?;
        if !matches!(
            reader.format(),
            Some(ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Tiff)
        ) {
            return None;
        }
        let mut limits = Limits::default();
        limits.max_image_width = Some(8192);
        limits.max_image_height = Some(8192);
        limits.max_alloc = Some(96 * 1024 * 1024);
        reader.limits(limits);
        let mut decoder = reader.into_decoder().ok()?;
        let (w, h) = decoder.dimensions();
        if w.min(h) < 32
            || w.max(h) > 8192
            || w * h > 16_000_000
            || decoder.total_bytes() > 64 * 1024 * 1024
        {
            return None;
        }
        let orientation = decoder.orientation().ok()?;
        let mut image = image::DynamicImage::from_decoder(decoder).ok()?;
        image.apply_orientation(orientation);
        if w.max(h) > 1440 {
            image = image.resize(1440, 1440, image::imageops::FilterType::Triangle);
        }
        let size = [image.width() as usize, image.height() as usize];
        if size[0].min(size[1]) < 32 {
            return None;
        }
        Some((image.into_rgba8().into_raw(), size))
    }
    let Some((pixels, [w, h])) = checked(path) else {
        return 0;
    };
    if pixels.len() > out.len() {
        return 0;
    }
    for (src, dst) in pixels.chunks_exact(4).zip(out.chunks_exact_mut(4)) {
        for c in 0..3 {
            dst[c] = crate::mix(239, src[c], src[3])
        }
        dst[3] = 255;
    }
    ((w as u32) << 16) | h as u32
}
