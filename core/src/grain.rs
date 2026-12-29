//! Optional visible textures for flattened, straight-alpha 8-bit public copies.
//! These are decorative finishes. They neither prevent training nor prove
//! authorship. The editable document and its colour profile stay untouched.
use crate::{MAX_DIM, MAX_PIXELS, PublicPngError, parallel};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GrainStyle {
    #[default]
    Off,
    Chroma,
    Paper,
    Screen,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GrainOptions {
    pub style: GrainStyle,
    /// Percentage from 0 (identity) through 100.
    pub strength: u8,
    /// Feature size as a percentage, 50 through 300.
    pub scale: u16,
    /// Optional variation, independent of the source document.
    pub seed: u32,
}
impl Default for GrainOptions {
    fn default() -> Self {
        Self {
            style: GrainStyle::Off,
            strength: 45,
            scale: 100,
            seed: 0,
        }
    }
}

/// A repeatable visual variation. For a proof with attribution disabled,
/// XOR this into the proof's seed and pass no author ID to `apply`.
pub fn author_seed(id: &str) -> u32 {
    crc32fast::hash(id.as_bytes())
}

// Integer lattice noise, independent of scan order, thread count, and the
// artwork's private identifiers. Each lattice point supplies two pigments.
fn pigments(x: i32, y: i32, seed: u32) -> [f32; 2] {
    let mut n = (x as u32).wrapping_mul(0x8da6b343) ^ (y as u32).wrapping_mul(0xd8163841) ^ seed;
    n = (n ^ (n >> 16)).wrapping_mul(0x7feb352d);
    n = (n ^ (n >> 15)).wrapping_mul(0x846ca68b);
    n ^= n >> 16;
    [
        (n & 65535) as f32 / 32767.5 - 1.,
        (n >> 16) as f32 / 32767.5 - 1.,
    ]
}

fn noise(x: f32, y: f32, seed: u32) -> [f32; 2] {
    let (i, j) = (x.floor() as i32, y.floor() as i32);
    let smooth = |t: f32| t * t * (3. - 2. * t);
    let (u, v) = (smooth(x - i as f32), smooth(y - j as f32));
    let a = pigments(i, j, seed);
    let b = pigments(i + 1, j, seed);
    let c = pigments(i, j + 1, seed);
    let d = pigments(i + 1, j + 1, seed);
    std::array::from_fn(|k| {
        let top = a[k] + (b[k] - a[k]) * u;
        let bot = c[k] + (d[k] - c[k]) * u;
        top + (bot - top) * v
    })
}

struct Texture {
    style: GrainStyle,
    strength: f32,
    unit: f32,
    seed: u32,
}

impl Texture {
    // Return red/blue chroma offsets and a deliberately narrow luma range.
    fn sample(&self, x: f32, y: f32) -> [f32; 3] {
        let (u, v) = (x / self.unit, y / self.unit);
        let [a, b] = noise(u, v, 0xb915d3f7);
        let [p, q] = noise(u * 0.46, v * 0.46, self.seed ^ 0x62d95259);
        match self.style {
            GrainStyle::Off => [0.; 3],
            GrainStyle::Chroma => {
                // Fine grains and wider clusters have different dye balances.
                // A small amount of single-pixel stipple breaks up the lattice.
                let [r, s] = pigments(x as i32, y as i32, self.seed ^ 0x8fc156ad);
                [
                    27. * a + 10. * p + 6. * r,
                    31. * b + 13. * q + 8. * s,
                    1.3 * r + 0.7 * s,
                ]
            }
            GrainStyle::Paper => {
                // Two oblique fibre directions with irregular lengths and bends.
                let [warp, cross] = noise(u * 0.045, v * 0.042, 0x1a87bad5);
                let [long, _] = noise(u * 0.085, v + u * 0.21 + warp * 2., self.seed ^ 0x536b4ef1);
                let [short, _] = noise(v * 0.19, u - v * 0.37 + cross, 0xd8be7da1);
                let fibre = 0.72 * long + 0.28 * short;
                [
                    17. * fibre + 8. * a + 5. * p,
                    -22. * fibre + 10. * b + 6. * q,
                    2.9 * fibre + 1.1 * a,
                ]
            }
            GrainStyle::Screen => {
                // Offset cyan, magenta and yellow screens. The one-pixel
                // transition at dot edges is measured in output pixels.
                let pitch = 7.5 * self.unit;
                let dot = |c: f32, s: f32, phase: f32| {
                    let i = (x * c + y * s) / pitch + phase;
                    let j = (y * c - x * s) / pitch + phase * 0.67;
                    let (dx, dy) = (i - i.round(), j - j.round());
                    let d = (dx * dx + dy * dy).sqrt();
                    ((0.315 - d) * pitch + 0.5).clamp(0., 1.) - 0.312
                };
                let cyan = dot(0.9659258, 0.25881904, 0.12 + p * 0.044);
                let magenta = dot(0.25881904, 0.9659258, 0.39 + q * 0.044);
                let yellow = dot(
                    std::f32::consts::FRAC_1_SQRT_2,
                    std::f32::consts::FRAC_1_SQRT_2,
                    0.72,
                );
                [
                    32. * (magenta - cyan) + 6. * a,
                    39. * (magenta - yellow) + 7. * b,
                    -1.65 * (cyan + magenta + yellow) + 0.55 * p,
                ]
            }
        }
    }

    fn pixel(&self, x: usize, y: usize, rgba: &mut [u8; 4]) {
        if rgba[3] == 0 {
            return;
        }
        let (r, g, b) = (rgba[0] as f32, rgba[1] as f32, rgba[2] as f32);
        // Guard the darkest inks and brightest highlights. Work in encoded
        // component values, bounding Rec.709 Y' without a profile conversion.
        const R: f32 = 0.2126;
        const G: f32 = 0.7152;
        const B: f32 = 0.0722;
        let luma = r * R + g * G + b * B;
        let gain = self.strength * (luma.min(255. - luma) / 36.).clamp(0., 1.);
        if gain == 0. {
            return;
        }
        let [warm, cool, tone] = self.sample(x as f32, y as f32);
        let dr = ((warm + tone) * gain).clamp(-r, 255. - r);
        let db = ((cool + tone) * gain).clamp(-b, 255. - b);
        let dg = (tone * gain - R * dr - B * db) / G;
        // Constrain the entire displacement if compensation exceeds gamut.
        // Independent channel clipping here would brighten saturated colours.
        let t = if dg > 255. - g {
            (255. - g) / dg
        } else if dg < -g {
            -g / dg
        } else {
            1.
        };
        for (channel, offset) in rgba[..3].iter_mut().zip([dr, dg, db]) {
            *channel = (*channel as f32 + offset * t).round().clamp(0., 255.) as u8;
        }
    }
}

/// Render a decorative finish in-place on an export or proof buffer only.
/// The dimensions are those of the final output, after resizing. Alpha and
/// fully transparent RGB data are preserved exactly. No I/O or image history.
pub fn apply(
    width: usize,
    height: usize,
    rgba: &mut [u8],
    options: &GrainOptions,
    author_id: Option<&str>,
) -> Result<(), PublicPngError> {
    if !(1..=MAX_DIM).contains(&width)
        || !(1..=MAX_DIM).contains(&height)
        || width > MAX_PIXELS / height
        || rgba.len() != width * height * 4
        || options.strength > 100
        || !(50..=300).contains(&options.scale)
    {
        return Err(PublicPngError::Unsupported);
    }
    if options.style == GrainStyle::Off || options.strength == 0 {
        return Ok(());
    }
    let texture = Texture {
        style: options.style,
        strength: options.strength as f32 * 0.01,
        unit: (width.max(height) as f32 / 1280.).clamp(1., 6.) * options.scale as f32 * 0.01,
        seed: options.seed ^ author_id.map_or(0, author_seed),
    };
    let row = |(y, bytes): (usize, &mut [u8])| {
        for (x, pixel) in bytes.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            texture.pixel(x, y, pixel);
        }
    };
    let stride = width * 4;
    if width * height >= 65536
        && let Some(pool) = parallel::workers()
    {
        pool.install(|| rgba.par_chunks_exact_mut(stride).enumerate().for_each(row));
    } else {
        rgba.chunks_exact_mut(stride).enumerate().for_each(row);
    }
    Ok(())
}
