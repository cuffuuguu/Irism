//! PSD layer rectangles and user masks use signed document coordinates.
//! Only the merged preview is clipped to the canvas.
use super::*;

/// The decoder owns a copy of the encoded data alongside the caller's input.
/// Reserve working space for a single layer or the merged image separately
/// from the persistent sparse tiles. A compressed file's size alone does not
/// bound either allocation.
#[derive(Clone, Copy)]
pub(super) struct ReadBudget {
    pub(super) tiles: usize,
    pub(super) scratch: usize,
}

impl ReadBudget {
    pub(super) fn new(encoded: usize) -> Self {
        let free = crate::memory::budget_bytes().saturating_sub(encoded.saturating_mul(2));
        Self {
            tiles: crate::memory::tile_limit().min(crate::memory::tiles_for(free)),
            scratch: free / 3,
        }
    }

    pub(super) fn check(&self, pixels: usize, bytes_per_pixel: usize) -> io::Result<()> {
        if pixels.checked_mul(bytes_per_pixel).is_none_or(|n| n > self.scratch) {
            return Err(too_large());
        }
        Ok(())
    }

    pub(super) fn check_merged(&self, file: &PsdFile) -> io::Result<()> {
        let h = &file.header;
        let bytes = h.depth.div_ceil(8) as usize;
        // Planar samples, conversion and the RGBA result. Auxiliary channels
        // also take space even though Irism does not display them.
        self.check(h.width as usize * h.height as usize, h.channels as usize * bytes + 8)
    }
}

pub(super) fn receive<const N: usize>(
    page: &Page,
    layer: &mut Layer,
    rect: Rect,
    bytes: &[u8],
    default: u8,
    budget: &mut ReadBudget,
    report: &mut ImportReport,
) -> io::Result<Plane<N>> {
    let (w, h) = rect.size().map_err(io::Error::other)?;
    let mut data = Plane::<N>::default();
    if rect.is_empty() {
        return Ok(data);
    }
    if bytes.len() != w * h * N {
        return Err(invalid_art());
    }
    // Widen before subtracting potentially extreme origins (including i32::MIN).
    let offset = |x: usize| (x as i64 - i64::from(rect.left)).clamp(0, w as i64) as usize;
    let (left, right) = (offset(0), offset(page.w));
    let initial = layer.count();
    let mut complete = true;
    for (y, row) in (rect.top..rect.bottom).zip(bytes.chunks_exact(w * N)) {
        let strips = if (0..page.h as i32).contains(&y) {
            let mut i = left;
            while i < right {
                let x = (rect.left + i as i32) as usize;
                let (key, j) = at(page.cols(), x, y as usize);
                let n = (right - i).min(SIDE - x % SIDE);
                let run = &row[i * N..(i + n) * N];
                if run.iter().any(|&v| v != default) {
                    data.edit(key, default)[j * N..(j + n) * N].copy_from_slice(run);
                    if data.len() + layer.count() - initial > budget.tiles {
                        return Err(too_large());
                    }
                }
                i += n;
            }
            [0..left, right..w]
        } else {
            [0..w, w..w]
        };
        for strip in strips {
            let mut start = rect.left + strip.start as i32;
            for samples in row[strip.start * N..strip.end * N].chunks(SIDE * N) {
                if !layer.write_outer_row(N == 1, start, y, samples) {
                    // A run straddling the coordinate limit can still contain
                    // representable pixels. Only report actual content loss.
                    for (i, px) in samples.chunks_exact(N).enumerate() {
                        if px != [default; N] {
                            let x = start + i as i32;
                            complete &= if N == 1 {
                                layer.write_outer_mask(x, y, px[0])
                            } else {
                                layer.write_outer_row(false, x, y, px)
                            };
                        }
                    }
                }
                if data.len() + layer.count() - initial > budget.tiles {
                    return Err(too_large());
                }
                start += (samples.len() / N) as i32;
            }
        }
    }
    budget.tiles -= data.len() + layer.count() - initial;
    if !complete {
        report.layer_note(&layer.name, Warning::Cropped);
    }
    Ok(data)
}

/// Include the original rectangle when patching a source. An empty page
/// intersection must not extend an entirely off-page layer to the origin.
pub(super) fn extent<const N: usize>(
    page: &Page,
    layer: &Layer,
    data: &Plane<N>,
    default: u8,
    mut area: Rect,
) -> io::Result<Rect> {
    let mut include = |[left, top, right, bottom]: [i32; 4]| {
        if area.is_empty() {
            area = Rect {
                left,
                top,
                right,
                bottom,
            };
        } else {
            area.left = area.left.min(left);
            area.top = area.top.min(top);
            area.right = area.right.max(right);
            area.bottom = area.bottom.max(bottom);
        }
    };
    if let Some(bounds) = layer.outer_bounds(N == 1) {
        include(bounds);
    }
    for (&key, tile) in data.iter() {
        let x = key as usize % page.cols() * SIDE;
        let y = key as usize / page.cols() * SIDE;
        for sy in 0..(page.h - y).min(SIDE) {
            let row = &tile[sy * SIDE * N..(sy * SIDE + (page.w - x).min(SIDE)) * N];
            let samples = row.as_chunks::<N>().0;
            // Transparent pixels can carry RGB data worth keeping.
            let ink = |c: &[u8; N]| *c != [default; N];
            if let Some(first) = samples.iter().position(ink) {
                let last = samples.iter().rposition(ink).unwrap();
                include([
                    (x + first) as i32,
                    (y + sy) as i32,
                    (x + last + 1) as i32,
                    (y + sy + 1) as i32,
                ]);
            }
        }
    }
    if area.is_empty() {
        area = Rect::from_xywh(0, 0, 1, 1);
    }
    // Two small, distant tiles can imply an enormous dense PSD rectangle.
    if !rect_ok(area) {
        return Err(too_large());
    }
    Ok(area)
}

/// Offsets passed to the sink count pixels in the dense destination.
pub(super) fn rows<const N: usize>(
    page: &Page,
    layer: &Layer,
    data: &Plane<N>,
    area: Rect,
    mut write: impl FnMut(usize, &[u8]),
) -> io::Result<()> {
    let width = area.width() as usize;
    let index = |x: i32, y: i32| (y - area.top) as usize * width + (x - area.left) as usize;
    // Iterate occupied tiles, not the gaps between distant strokes.
    for (&key, tile) in data.iter() {
        let x = (key as usize % page.cols() * SIDE) as i32;
        let y = (key as usize / page.cols() * SIDE) as i32;
        let left = x.max(area.left);
        let right = (x + SIDE as i32).min(area.right).min(page.w as i32);
        if left >= right {
            continue;
        }
        let end = (y + SIDE as i32).min(area.bottom).min(page.h as i32);
        for row in y.max(area.top)..end {
            let j = ((row - y) as usize * SIDE + (left - x) as usize) * N;
            write(index(left, row), &tile[j..j + (right - left) as usize * N]);
        }
    }
    let mut valid = true;
    layer.for_each_outer(N == 1, |x, y, row| {
        if x < area.left
            || x >= area.right
            || y < area.top
            || y >= area.bottom
            || row.len() > (area.right - x) as usize * N
            || !row.len().is_multiple_of(N)
        {
            valid = false;
            return;
        }
        write(index(x, y), row);
    });
    if !valid {
        return Err(invalid_art());
    }
    Ok(())
}

/// The library's general RLE encoder launches a worker group for each
/// nonempty channel, even one pixel. For small layers, use its same PackBits
/// encoder inline. PSD and PSB differ in the size of the per-row counts.
pub(super) fn encode_channel(
    id: i16,
    compression: Compression,
    samples: &[u8],
    w: usize,
    h: usize,
    version: Version,
) -> io::Result<ChannelData> {
    if compression != Compression::Rle || samples.len() > 256 * 1024 || w == 0 {
        return ChannelData::encode(id, compression, samples, w, h, 8, version)
            .map_err(io::Error::other);
    }
    if w.checked_mul(h) != Some(samples.len()) {
        return Err(invalid_art());
    }
    let count = if version == Version::Psd { 2 } else { 4 };
    let mut data = vec![0; h * count];
    for (y, row) in samples.chunks_exact(w).enumerate() {
        let offset = data.len();
        rust_motion_psd::compression::packbits::encode(row, &mut data);
        let n = data.len() - offset;
        let dst = &mut data[y * count..(y + 1) * count];
        if count == 2 {
            dst.copy_from_slice(&u16::try_from(n).map_err(|_| too_large())?.to_be_bytes());
        } else {
            dst.copy_from_slice(&(n as u32).to_be_bytes());
        }
    }
    Ok(ChannelData { id, compression: Some(compression), data })
}

/// Reconstruct one channel at a time, including any moved off-canvas
/// samples. Unchanged channels keep their source encoding.
pub(super) fn write_channel<const N: usize>(
    ch: &mut ChannelData,
    version: Version,
    page: &Page,
    layer: &Layer,
    data: &Plane<N>,
    area: Rect,
    default: u8,
) -> io::Result<()> {
    let component = match ch.id {
        0..=2 if N == 4 => ch.id as usize,
        -1 if N == 4 => 3,
        -2 if N == 1 => 0,
        _ => return Err(crate::exchange::unsupported()),
    };
    let (w, h) = area.size().map_err(io::Error::other)?;
    if w * h > crate::memory::exchange_limit() {
        return Err(too_large());
    }
    let mut samples = Vec::new();
    samples.try_reserve_exact(w * h).map_err(|_| too_large())?;
    samples.resize(w * h, default);
    rows(page, layer, data, area, |offset, row| {
        for (v, px) in samples[offset..].iter_mut().zip(row.chunks_exact(N)) {
            *v = px[component];
        }
    })?;
    let compression = ch.compression.unwrap_or(Compression::Rle);
    *ch = encode_channel(ch.id, compression, &samples, w, h, version)?;
    Ok(())
}

pub(super) fn raster<const N: usize>(
    page: &Page,
    layer: &Layer,
    data: &Plane<N>,
    default: u8,
    available: usize,
) -> io::Result<(Rect, Vec<u8>)> {
    let area = extent(page, layer, data, default, Rect::default())?;
    let (w, h) = area.size().map_err(io::Error::other)?;
    if w * h * N > available {
        return Err(too_large());
    }
    let mut out = vec![default; w * h * N];
    rows(page, layer, data, area, |offset, row| {
        out[offset * N..offset * N + row.len()].copy_from_slice(row);
    })?;
    Ok((area, out))
}
