//! Optional public artist ID on a flattened RGB copy. A relative grid lets
//! the reader find the same regions after a full-frame resize. Each region
//! carries the parity of a quantized low-frequency luma coefficient.
//! Cropping, strong compression, editing or deliberate replacement can defeat
//! this mark. It neither authenticates authorship nor restricts image use.
use crate::{MAX_DIM, PublicPngError, model::shape_ok, valid_author_id};
use image::{ImageDecoder, ImageFormat};
use std::{
    f64::consts::{PI, TAU},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

pub const MIN_SIDE: usize = 512;
const GRID: usize = 32;
const CELLS: usize = GRID * GRID;
const STEP: f64 = 3.;
const LIMIT: usize = 5;
const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
const TAG: usize = 0x1492;
// 13 format bits + 5 length bits + 32 six-bit characters + 32 checksum bits.
const WORDS: usize = 22;
const BITS: usize = WORDS * 15;

fn encode(id: &str) -> [bool; BITS] {
    let mut data = [false; WORDS * 11];
    let mut dest = data.iter_mut();
    let mut put = |v: usize, n: usize| {
        for i in 0..n {
            *dest.next().unwrap() = (v >> i) & 1 != 0;
        }
    };
    put(TAG, 13);
    put(id.len() - 1, 5);
    for i in 0..32 {
        let symbol = id
            .as_bytes()
            .get(i)
            .and_then(|ch| ALPHABET.iter().position(|b| b == ch))
            .unwrap_or(0);
        put(symbol, 6);
    }
    put(crc32fast::hash(id.as_bytes()) as usize, 32);
    // Hamming (15,11), parity at the four powers of two.
    let mut bits = [false; BITS];
    for (dst, src) in bits
        .as_chunks_mut::<15>()
        .0
        .iter_mut()
        .zip(data.as_chunks::<11>().0)
    {
        let mut source = src.iter();
        let mut parity = 0;
        for i in 1_usize..=15 {
            if !i.is_power_of_two() && *source.next().unwrap() {
                dst[i - 1] = true;
                parity ^= i;
            }
        }
        for p in [1, 2, 4, 8] {
            dst[p - 1] = parity & p != 0;
        }
    }
    bits
}

fn decode(scores: &[f64; BITS]) -> Option<String> {
    let mut data = [false; WORDS * 11];
    for (src, dst) in scores
        .as_chunks::<15>()
        .0
        .iter()
        .zip(data.as_chunks_mut::<11>().0)
    {
        let mut syndrome = 0;
        for (i, v) in src.iter().enumerate() {
            if *v < 0. {
                syndrome ^= i + 1;
            }
        }
        let mut out = dst.iter_mut();
        for i in 1_usize..=15 {
            if !i.is_power_of_two() {
                *out.next()? = (src[i - 1] < 0.) ^ (syndrome == i);
            }
        }
    }
    let mut src = data.into_iter();
    let mut take =
        |n: usize| (0..n).fold(0_usize, |v, i| v | (usize::from(src.next().unwrap()) << i));
    if take(13) != TAG {
        return None;
    }
    let len = take(5) + 1;
    let mut id = String::with_capacity(len);
    for i in 0..32 {
        let symbol = take(6);
        if i < len {
            id.push(ALPHABET[symbol] as char);
        } else if symbol != 0 {
            return None;
        }
    }
    (take(32) as u32 == crc32fast::hash(id.as_bytes()) && valid_author_id(&id)).then_some(id)
}

// Interleave three copies. The odd stride visits distinct cells modulo 1024.
fn cell(index: usize) -> usize {
    (index * 139 + 67) % CELLS
}

struct Grid {
    w: usize,
    h: usize,
    x: Vec<f64>,
    y: Vec<f64>,
}
impl Grid {
    fn new(w: usize, h: usize) -> Self {
        let axis = |n: usize| {
            (0..n)
                .map(|i| (TAU * GRID as f64 * (i as f64 + 0.5) / n as f64).sin())
                .collect()
        };
        Self {
            w,
            h,
            x: axis(w),
            y: axis(h),
        }
    }
    // Split by pixel centre, in normalized coordinates. The continuous
    // coefficient tapers to zero at all four edges and at the midlines.
    fn visit(&self, cell: usize, mut f: impl FnMut(usize, f64)) {
        let bound = |i: usize, n: usize| (i * n + GRID / 2) / GRID;
        let (cx, cy) = (cell % GRID, cell / GRID);
        let xs = bound(cx, self.w)..bound(cx + 1, self.w);
        for y in bound(cy, self.h)..bound(cy + 1, self.h) {
            for x in xs.clone() {
                f((y * self.w + x) * 4, self.x[x] * self.y[y]);
            }
        }
    }
    fn measure(&self, cell: usize, rgba: &[u8], plan: bool) -> Option<Measure> {
        let mut m = Measure::default();
        let mut total = 0.;
        self.visit(cell, |p, k| {
            total += k.abs();
            if rgba[p + 3] != 255 {
                return;
            }
            m.weight += k.abs();
            // Use JPEG luma weights. Count channel headroom to account for
            // clipped whites, blacks and saturated colours before writing.
            for (j, coeff) in [0.299, 0.587, 0.114].into_iter().enumerate() {
                let v = rgba[p + j] as usize;
                m.sum += v as f64 * k * coeff;
                if plan {
                    let sign = usize::from(k >= 0.);
                    if v < LIMIT {
                        m.loss[sign][v] += k.abs() * coeff;
                    }
                    if 255 - v < LIMIT {
                        m.loss[1 - sign][255 - v] += k.abs() * coeff;
                    }
                }
            }
        });
        (m.weight >= total * 0.8 && m.weight > 0.).then_some(m)
    }
}

#[derive(Default)]
struct Measure {
    weight: f64,
    sum: f64,
    loss: [[f64; LIMIT]; 2],
}
impl Measure {
    fn score(&self, cell: usize, shift: i16) -> f64 {
        let n = shift.unsigned_abs() as usize;
        let clipped: f64 = self.loss[usize::from(shift < 0)][..n]
            .iter()
            .enumerate()
            .map(|(i, weight)| (n - i) as f64 * weight)
            .sum();
        let value =
            (self.sum - f64::from(shift.signum()) * clipped) / self.weight + f64::from(shift);
        // Fixed public phase offsets keep flat regions from sharing a
        // regular pattern. A positive vote represents zero.
        let phase = ((cell * 317 + cell * cell * 18) % 1024) as f64 / 512.;
        ((value / STEP + phase) * PI).cos()
    }
}

/// Apply only to a disposable, final-size RGBA copy before PNG/JPEG encoding.
/// Requires enough opaque area. All validation happens before the first write.
/// RGB changes by at most five code values per channel. Alpha is untouched.
pub fn embed(w: usize, h: usize, rgba: &mut [u8], author_id: &str) -> Result<(), PublicPngError> {
    if !valid_author_id(author_id) {
        return Err(PublicPngError::InvalidId);
    }
    if !shape_ok(w, h) || rgba.len() != w * h * 4 {
        return Err(PublicPngError::Unsupported);
    }
    let capacity = || PublicPngError::Capacity(MIN_SIDE * MIN_SIDE);
    if w.min(h) < MIN_SIDE {
        return Err(capacity());
    }
    let grid = Grid::new(w, h);
    let bits = encode(author_id);
    let mut votes = [0.; BITS];
    let mut shifts = [0_i16; CELLS];
    for i in 0..BITS * 3 {
        let c = cell(i);
        let Some(m) = grid.measure(c, rgba, true) else {
            continue;
        };
        let b = i % BITS;
        let sign = if bits[b] { -1. } else { 1. };
        let mut best = sign * m.score(c, 0);
        for amount in 1..=LIMIT as i16 {
            if best >= 0.85 {
                break;
            }
            for shift in [-amount, amount] {
                let quality = sign * m.score(c, shift);
                if quality > best {
                    best = quality;
                    shifts[c] = shift;
                }
            }
        }
        votes[b] += sign * best;
    }
    if votes.iter().filter(|v| v.abs() >= 1.5).count() < BITS * 3 / 4
        || decode(&votes).as_deref() != Some(author_id)
    {
        return Err(capacity());
    }
    for (c, &shift) in shifts.iter().enumerate() {
        if shift == 0 {
            continue;
        }
        grid.visit(c, |p, k| {
            if rgba[p + 3] != 255 {
                return;
            }
            let delta = if k >= 0. { shift } else { -shift };
            for channel in &mut rgba[p..p + 3] {
                *channel = (i16::from(*channel) + delta).clamp(0, 255) as u8;
            }
        });
    }
    Ok(())
}

/// Read raw display-encoded RGBA samples, without colour conversion.
pub fn read(w: usize, h: usize, rgba: &[u8]) -> Option<String> {
    inspect(w, h, rgba, &AtomicBool::new(false))
}
fn inspect(w: usize, h: usize, rgba: &[u8], cancel: &AtomicBool) -> Option<String> {
    if !shape_ok(w, h) || w.min(h) < GRID * 8 || rgba.len() != w * h * 4 {
        return None;
    }
    let grid = Grid::new(w, h);
    let mut votes = [0.; BITS];
    for i in 0..BITS * 3 {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let c = cell(i);
        if let Some(m) = grid.measure(c, rgba, false) {
            votes[i % BITS] += m.score(c, 0);
        }
    }
    decode(&votes)
}

/// PNG/JPEG only. Inspect the encoded samples without applying ICC or
/// orientation changes. No source file or metadata is modified.
pub fn read_file(path: &Path) -> Result<Option<String>, PublicPngError> {
    read_file_cancellable(path, &AtomicBool::new(false))
}

/// Cancellation is checked around the codec call and between regions.
/// Callers should discard the result if the flag was raised.
pub fn read_file_cancellable(
    path: &Path,
    cancel: &AtomicBool,
) -> Result<Option<String>, PublicPngError> {
    use PublicPngError::Unsupported;
    if cancel.load(Ordering::Relaxed) {
        return Ok(None);
    }
    let mut reader = image::ImageReader::open(path)?.with_guessed_format()?;
    if !matches!(reader.format(), Some(ImageFormat::Jpeg | ImageFormat::Png)) {
        return Err(Unsupported);
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_DIM as u32);
    limits.max_image_height = Some(MAX_DIM as u32);
    reader.limits(limits);
    let decoder = reader.into_decoder().map_err(|_| Unsupported)?;
    let (w, h) = decoder.dimensions();
    let (w, h) = (w as usize, h as usize);
    if !shape_ok(w, h) {
        return Err(Unsupported);
    }
    let rgba = image::DynamicImage::from_decoder(decoder)
        .map_err(|_| Unsupported)?
        .into_rgba8();
    Ok(inspect(w, h, rgba.as_raw(), cancel))
}
