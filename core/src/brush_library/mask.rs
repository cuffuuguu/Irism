use super::*;
use std::sync::OnceLock;

#[derive(Clone, Debug)]
pub(super) struct Mask(Arc<Plane>);
#[derive(Debug)]
struct Plane {
    w: usize,
    h: usize,
    pixels: Vec<u8>,
    next: OnceLock<Box<Plane>>,
}
impl Plane {
    fn new(w: usize, h: usize, pixels: Vec<u8>) -> Self {
        Self {
            w,
            h,
            pixels,
            next: OnceLock::new(),
        }
    }
    // Build only the levels a stroke needs. Area averaging preserves fine hatching
    // and translucent grain when the pen is much smaller than its source bitmap.
    fn level(&self, diameter: f32) -> &Self {
        let mut m = self;
        while m.w.max(m.h) > 1 && m.w.max(m.h) as f32 > diameter.max(1.) * 1.65 {
            m = m.next.get_or_init(|| {
                let w = m.w.div_ceil(2);
                let h = m.h.div_ceil(2);
                let mut pixels = Vec::with_capacity(w * h);
                for y in 0..h {
                    let top = y * 2 * m.w;
                    let bottom = (y * 2 + 1).min(m.h - 1) * m.w;
                    for x in 0..w {
                        let l = x * 2;
                        let r = (l + 1).min(m.w - 1);
                        let sum = m.pixels[top + l] as u32
                            + m.pixels[top + r] as u32
                            + m.pixels[bottom + l] as u32
                            + m.pixels[bottom + r] as u32;
                        pixels.push(((sum + 2) / 4) as u8);
                    }
                }
                Box::new(Self::new(w, h, pixels))
            })
        }
        m
    }
    #[inline]
    fn sample(&self, x: f32, y: f32) -> f32 {
        let x = x.clamp(0., (self.w - 1) as f32);
        let y = y.clamp(0., (self.h - 1) as f32);
        let ix = x as usize;
        let iy = y as usize;
        let jx = (ix + 1).min(self.w - 1);
        let jy = (iy + 1).min(self.h - 1);
        let fx = x - ix as f32;
        let fy = y - iy as f32;
        let row = |y| {
            self.pixels[y * self.w + ix] as f32 * (1. - fx)
                + self.pixels[y * self.w + jx] as f32 * fx
        };
        (row(iy) * (1. - fy) + row(jy) * fy) / 255.
    }
}

#[derive(Clone, Copy)]
pub(super) enum Polarity {
    Auto,
    Light,
    Grain,
}
impl Mask {
    pub(super) fn check(w: usize, h: usize) -> Result<()> {
        if w == 0 || h == 0 {
            return Err(BrushIssue::Invalid);
        }
        if w > 8192 || h > 8192 || w * h > MAX_MASK {
            return Err(BrushIssue::TooLarge);
        }
        Ok(())
    }
    pub(super) fn new(w: usize, h: usize, bytes: Vec<u8>) -> Result<Self> {
        Self::check(w, h)?;
        if bytes.len() != w * h {
            return Err(BrushIssue::Invalid);
        }
        Ok(Self(Arc::new(Plane::new(w, h, bytes))))
    }
    pub(super) fn bytes(&self) -> &[u8] {
        &self.0.pixels
    }
    pub(super) fn size(&self) -> [usize; 2] {
        [self.0.w, self.0.h]
    }
    pub(super) fn diameter(&self) -> f32 {
        self.0.w.max(self.0.h) as f32
    }
    pub(super) fn decode(bytes: &[u8], polarity: Polarity) -> Result<Self> {
        let format = image::guess_format(bytes).map_err(|_| BrushIssue::Invalid)?;
        if !matches!(format, image::ImageFormat::Png | image::ImageFormat::Jpeg) {
            return Err(BrushIssue::Unsupported);
        }
        let reader = || image::ImageReader::with_format(Cursor::new(bytes), format);
        let (w, h) = reader()
            .into_dimensions()
            .map_err(|_| BrushIssue::Invalid)?;
        Self::check(w as usize, h as usize)?;
        let mut source = reader();
        let mut limits = image::Limits::default();
        limits.max_alloc = Some((MAX_MASK * 8) as u64);
        source.limits(limits);
        let rgba = source
            .decode()
            .map_err(|_| BrushIssue::Invalid)?
            .into_rgba8();
        let pixels = rgba.as_raw().as_chunks::<4>().0;
        let grey = |c: &[u8; 4]| -> u8 {
            ((54 * c[0] as u32 + 183 * c[1] as u32 + 19 * c[2] as u32 + 128) >> 8) as u8
        };
        let w = w as usize;
        let h = h as usize;
        let alpha = pixels.iter().any(|p| p[3] != 255);
        // Standalone transparent art uses its actual alpha, regardless of ink
        // colour. Opaque PNGs may be either dark-on-paper or light-on-black.
        let dark_on_light = if matches!(polarity, Polarity::Auto) && !alpha {
            let mut edge = 0u64;
            for x in 0..w {
                edge += grey(&pixels[x]) as u64 + grey(&pixels[(h - 1) * w + x]) as u64
            }
            for y in 0..h {
                edge += grey(&pixels[y * w]) as u64 + grey(&pixels[y * w + w - 1]) as u64
            }
            edge > 255 * (h + w) as u64
        } else {
            false
        };
        let has_luma = pixels.iter().any(|c| c[3] != 0 && grey(c) > 0);
        let values: Vec<_> = pixels
            .iter()
            .map(|p| {
                if alpha && (matches!(polarity, Polarity::Auto) || !has_luma) {
                    p[3]
                } else {
                    crate::mul(
                        if dark_on_light {
                            255 - grey(p)
                        } else {
                            grey(p)
                        },
                        p[3],
                    )
                }
            })
            .collect();
        if !matches!(polarity, Polarity::Grain) && values.iter().all(|v| *v == 0) {
            return Err(BrushIssue::MissingTip);
        }
        Self::new(w, h, values)
    }
}

pub(crate) struct CustomDab<'a> {
    shape: Option<&'a Plane>,
    scale_x: f32,
    scale_y: f32,
    grain: Option<&'a Plane>,
    grain_c: f32,
    grain_s: f32,
    grain_depth: f32,
    invert: bool,
}
impl CustomDab<'_> {
    #[inline]
    pub(crate) fn shaped(&self) -> bool {
        self.shape.is_some()
    }
    #[inline]
    pub(crate) fn shape(&self, u: f32, v: f32) -> f32 {
        let Some(mask) = self.shape else { return 1. };
        let x = u * self.scale_x + 0.5;
        let y = v * self.scale_y + 0.5;
        if !(0.0..1.).contains(&x) || !(0.0..1.).contains(&y) {
            return 0.;
        }
        mask.sample(x * mask.w as f32 - 0.5, y * mask.h as f32 - 0.5)
    }
    #[inline]
    pub(crate) fn texture(&self, x: usize, y: usize) -> f32 {
        let Some(grain) = self.grain else { return 1. };
        let x = x as f32;
        let y = y as f32;
        let u = (x * self.grain_c + y * self.grain_s).rem_euclid(grain.w as f32);
        let v = (y * self.grain_c - x * self.grain_s).rem_euclid(grain.h as f32);
        let val = grain.sample(u, v);
        1. - self.grain_depth * if self.invert { val } else { 1. - val }
    }
}
fn curve(points: &[[f32; 2]], pressure: f32) -> f32 {
    if points.is_empty() {
        return pressure;
    }
    let mut lo = [0., 0.];
    for &[x, y] in points {
        if pressure <= x {
            if x == lo[0] {
                return y;
            }
            return lo[1] + (y - lo[1]) * (pressure - lo[0]) / (x - lo[0]);
        }
        lo = [x, y];
    }
    lo[1]
}
impl ImportedBrush {
    pub(crate) fn size_at(&self, q: f32) -> f32 {
        curve(&self.mapping.size_curve, q)
    }
    pub(crate) fn opacity_at(&self, q: f32) -> f32 {
        curve(&self.mapping.opacity_curve, q)
    }
    pub(crate) fn flow_at(&self, q: f32) -> f32 {
        1. - (1. - q) * self.mapping.flow_pressure
    }
    pub(crate) fn scale(&self, seed: u32) -> f32 {
        1. - self.mapping.size_jitter * crate::brush::noise(0, 31, seed)
    }
    pub(crate) fn rotation(&self, seed: u32, heading: f32) -> f32 {
        let follow = if self.controls().follow { heading } else { 0. };
        follow
            + self.mapping.angle_jitter
                * (crate::brush::noise(0, 61, seed) - 0.5)
                * std::f32::consts::TAU
    }
    pub(crate) fn tip_slot(&self, serial: u32) -> usize {
        let m = self.controls();
        let count = self.shapes.len().max(1);
        if m.random_tips {
            (crate::brush::noise(0, 17, serial) * count as f32) as usize % count
        } else {
            serial.wrapping_sub(1) as usize % count
        }
    }
    pub(crate) fn dab(&self, diameter: f32, serial: u32) -> CustomDab<'_> {
        let m = self.controls();
        let shape = self.shapes.get(self.tip_slot(serial));
        let [w, h] = shape.map_or([1, 1], Mask::size);
        let scale = w.max(h) as f32 / diameter;
        let (s, c) = m.grain_angle.to_radians().sin_cos();
        let grain = self.grain.as_ref().filter(|_| m.grain_depth > 0.);
        let tile = grain.map(|g| g.0.level(g.diameter() * m.grain_scale));
        let gscale = match (grain, tile) {
            (Some(a), Some(b)) => b.w.max(b.h) as f32 / (a.diameter() * m.grain_scale),
            _ => 1.,
        };
        CustomDab {
            shape: shape.map(|s| s.0.level(diameter)),
            scale_x: if m.reverse_x { -scale } else { scale } / w as f32,
            scale_y: if m.reverse_y { -scale } else { scale } / h as f32,
            grain: tile,
            grain_c: c * gscale,
            grain_s: s * gscale,
            grain_depth: m.grain_depth,
            invert: m.invert_grain,
        }
    }
}
