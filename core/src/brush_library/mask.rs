use super::*;
use std::hash::{BuildHasher, RandomState};
use std::sync::OnceLock;

// Only the installed CSP migration can populate this, on the in-memory
// source plane. Neither a preview bitmap nor its identifier is persisted.
#[derive(Debug, PartialEq, Eq)]
struct LegacyPreview {
    size: [usize; 2],
    hashes: [u64; 2],
}

impl LegacyPreview {
    fn of(mask: &Mask) -> Self {
        static STATES: OnceLock<[RandomState; 2]> = OnceLock::new();
        let states = STATES.get_or_init(|| [RandomState::new(), RandomState::new()]);
        Self {
            size: mask.size(),
            hashes: std::array::from_fn(|i| states[i].hash_one(mask.bytes())),
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Mask(Arc<Plane>, bool, Option<Arc<Vec<u8>>>);
#[derive(Debug)]
struct Plane {
    w: usize,
    h: usize,
    pixels: Vec<u8>,
    next: OnceLock<Box<Plane>>,
    legacy: OnceLock<LegacyPreview>,
}
impl Plane {
    fn new(w: usize, h: usize, pixels: Vec<u8>) -> Self {
        Self {
            w,
            h,
            pixels,
            next: OnceLock::new(),
            legacy: OnceLock::new(),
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
        self.bilinear(x, y, false)
    }
    #[inline]
    fn sample_tip(&self, u: f32, v: f32, aa: u8) -> f32 {
        let (x, y) = (u * self.w as f32, v * self.h as f32);
        // Nearest texel preserves the material's own alpha. A threshold
        // here would erase transparent dust or turn watercolour opaque.
        if aa < 2 {
            let nearest = self.pixels[(y as usize).min(self.h - 1) * self.w
                + (x as usize).min(self.w - 1)] as f32 / 255.;
            if aa == 0 { return nearest; }
            return (nearest + self.sample(x - 0.5, y - 0.5)) * 0.5;
        }
        self.sample(x - 0.5, y - 0.5)
    }
    #[inline]
    fn bilinear(&self, x: f32, y: f32, repeat: bool) -> f32 {
        let ix = x as usize;
        let iy = y as usize;
        let jx = if ix + 1 < self.w {
            ix + 1
        } else if repeat {
            0
        } else {
            ix
        };
        let jy = if iy + 1 < self.h {
            iy + 1
        } else if repeat {
            0
        } else {
            iy
        };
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
        Ok(Self(Arc::new(Plane::new(w, h, bytes)), false, None))
    }
    pub(super) fn set_legacy_preview(&self, preview: &Mask) {
        self.0.legacy.get_or_init(|| LegacyPreview::of(preview));
    }

    pub(super) fn matches_legacy_preview(&self, old: &Mask) -> bool {
        // The old importer stored only a coverage plane. Never upgrade
        // something with its own colour or secondary ink from a hash match.
        old.inks().is_none() && self.0.legacy.get()
            .is_some_and(|v| v.size == old.size() && *v == LegacyPreview::of(old))
    }

    pub(super) fn inks(&self) -> Option<&[u8]> {
        self.2.as_ref().map(|v| v.as_slice())
    }
    pub(super) fn memory(&self) -> usize {
        self.bytes().len() + self.inks().map_or(0, <[u8]>::len)
    }
    pub(super) fn with_inks(mut self, inks: Vec<u8>) -> Result<Self> {
        let n = self.bytes().len();
        if inks.len() != n && inks.len() != n * 3 {
            return Err(BrushIssue::Invalid);
        }
        self.2 = Some(Arc::new(inks));
        Ok(self)
    }
    #[cfg(feature = "clip-interop")]
    pub(super) fn from_csp_rgba(
        w: usize,
        h: usize,
        rgba: &[u8],
        polarity: Polarity,
        kind: csp_format::offscreen::PixelKind,
    ) -> Result<Self> {
        use csp_format::offscreen::PixelKind;
        Self::check(w, h)?;
        if rgba.len() != w * h * 4 {
            return Err(BrushIssue::Invalid);
        }
        if kind == PixelKind::Alpha {
            let data: Vec<_> = rgba.as_chunks::<4>().0.iter().map(|p| p[3]).collect();
            if data.iter().all(|&v| v == 0) && !matches!(polarity, Polarity::Grain) {
                return Err(BrushIssue::MissingTip);
            }
            return Self::new(w, h, data);
        }
        if !matches!(polarity, Polarity::Auto) || kind == PixelKind::Unknown {
            return Self::from_rgba(w, h, rgba, polarity);
        }
        let pixels = rgba.as_chunks::<4>().0;
        if !pixels.iter().any(|v| v[3] != 0) {
            return Err(BrushIssue::MissingTip);
        }
        let out = Self::new(w, h, pixels.iter().map(|v| v[3]).collect())?;
        if kind == PixelKind::Color {
            out.with_inks(pixels.iter().flat_map(|v| [v[0], v[1], v[2]]).collect())
        } else if pixels.iter().any(|p| p[3] != 0 && p[0] != 0) {
            out.with_inks(pixels.iter().map(|v| v[0]).collect())
        } else {
            Ok(out)
        }
    }
    pub(super) fn lost_colour(&self) -> bool {
        self.1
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
        Self::from_rgba(w as usize, h as usize, rgba.as_raw(), polarity)
    }
    pub(super) fn from_rgba(w: usize, h: usize, rgba: &[u8], polarity: Polarity) -> Result<Self> {
        Self::check(w, h)?;
        if rgba.len() != w * h * 4 {
            return Err(BrushIssue::Invalid);
        }
        let pixels = rgba.as_chunks::<4>().0;
        let grey = |c: &[u8; 4]| -> u8 {
            ((54 * c[0] as u32 + 183 * c[1] as u32 + 19 * c[2] as u32 + 128) >> 8) as u8
        };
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
        let mut result = Self::new(w, h, values)?;
        // A constant RGB tint under an alpha silhouette is a single-ink
        // stamp. Warn only when converting to coverage removes colour detail.
        let mut visible = pixels.iter().filter(|p| p[3] > 0);
        if !matches!(polarity, Polarity::Grain)
            && let Some(first) = visible.next()
        {
            let chroma = |p: &[u8; 4]| p[0].max(p[1]).max(p[2]) - p[0].min(p[1]).min(p[2]) > 8;
            result.1 = visible.any(|p| {
                (chroma(first) || chroma(p)) && (0..3).any(|i| p[i].abs_diff(first[i]) > 8)
            });
        }
        // SUT previews have no source channel declaration. Preserve genuine
        // colour variation, while retaining the approximation warning.
        if result.1 && matches!(polarity, Polarity::Auto) {
            result = result.with_inks(pixels.iter().flat_map(|p| [p[0], p[1], p[2]]).collect())?;
        }
        Ok(result)
    }
    pub(super) fn paper_sample(&self, x: f32, y: f32, scale: f32) -> f32 {
        let tile = self.0.level(self.diameter() * scale);
        let ratio = tile.w.max(tile.h) as f32 / (self.diameter() * scale);
        let u = (x * ratio).rem_euclid(tile.w as f32);
        let v = (y * ratio).rem_euclid(tile.h as f32);
        tile.bilinear(
            if u < tile.w as f32 { u } else { 0. },
            if v < tile.h as f32 { v } else { 0. },
            true,
        )
    }
    pub(super) fn ink_at(
        &self,
        u: f32,
        v: f32,
        main: crate::Rgb,
        sub: crate::Rgb,
    ) -> Option<crate::Rgb> {
        let ink = self.inks()?;
        if !(0.0..1.).contains(&u) || !(0.0..1.).contains(&v) {
            return None;
        }
        let [w, h] = self.size();
        let x = (u * w as f32 - 0.5).clamp(0., (w - 1) as f32);
        let y = (v * h as f32 - 0.5).clamp(0., (h - 1) as f32);
        let (ix, iy) = (x as usize, y as usize);
        let (fx, fy) = (x - ix as f32, y - iy as f32);
        let mut sum = [0.; 3];
        let mut total = 0.;
        for (row, wr) in [(iy, 1. - fy), ((iy + 1).min(h - 1), fy)] {
            for (col, wc) in [(ix, 1. - fx), ((ix + 1).min(w - 1), fx)] {
                let i = row * w + col;
                let weight = wr * wc * self.bytes()[i] as f32;
                if weight <= 0. {
                    continue;
                }
                for k in 0..3 {
                    let c = if ink.len() == w * h {
                        main[k] as f32 + (sub[k] as f32 - main[k] as f32) * ink[i] as f32 / 255.
                    } else {
                        ink[i * 3 + k] as f32
                    };
                    sum[k] += weight * c;
                }
                total += weight;
            }
        }
        (total > 0.).then(|| sum.map(|v| (v / total).round() as u8))
    }
}

pub(crate) struct CustomDab<'a> {
    secondary: Option<Second<'a>>,
    shape: Option<&'a Plane>,
    ink: Option<&'a Mask>,
    scale_x: f32,
    scale_y: f32,
    grain: Option<&'a Plane>,
    grain_c: f32,
    grain_s: f32,
    grain_depth: f32,
    invert: bool,
    pattern: Option<&'a pattern::PatternSettings>,
    paper: Option<pattern::TextureDab>,
    serial: u32,
    exhausted: bool,
}
impl CustomDab<'_> {
    #[inline]
    pub(crate) fn tip_color(
        &self,
        u: f32,
        v: f32,
        main: crate::Rgb,
        sub: crate::Rgb,
    ) -> Option<crate::Rgb> {
        self.ink?
            .ink_at(u * self.scale_x + 0.5, v * self.scale_y + 0.5, main, sub)
    }
    #[inline]
    pub(crate) fn shaped(&self) -> bool {
        self.shape.is_some()
    }
    #[inline]
    pub(crate) fn shape(&self, u: f32, v: f32) -> f32 {
        self.shape_at(u, v, 2)
    }
    #[inline]
    pub(crate) fn shape_at(&self, u: f32, v: f32, aa: u8) -> f32 {
        if self.exhausted {
            return 0.;
        }
        let Some(mask) = self.shape else { return 1. };
        let x = u * self.scale_x + 0.5;
        let y = v * self.scale_y + 0.5;
        if !(0.0..1.).contains(&x) || !(0.0..1.).contains(&y) {
            return 0.;
        }
        let alpha = mask.sample_tip(x, y, aa);
        if let Some(second) = &self.secondary {
            let [a, b, c, d] = second.transform;
            let x = u * a + v * b + 0.5;
            let y = u * c + v * d + 0.5;
            let mask = second.plane;
            let other = if (0.0..1.).contains(&x) && (0.0..1.).contains(&y) {
                mask.sample_tip(x, y, aa)
            } else {
                0.
            };
            alpha * (1. - second.depth * (1. - other))
        } else {
            alpha
        }
    }
    pub(crate) fn stroke_texture(&self) -> bool {
        self.grain.is_some() && self.pattern.is_some_and(|p| p.paper.attenuate_stroke())
    }
    #[inline]
    pub(crate) fn apply_texture(&self, x: usize, y: usize, alpha: f32, pressure: f32) -> f32 {
        let alpha = alpha.clamp(0., 1.);
        if alpha == 0. || self.exhausted {
            return 0.;
        }
        let Some(grain) = self.grain else {
            return alpha;
        };
        let x = x as f32;
        let y = y as f32;
        let u = (x * self.grain_c + y * self.grain_s).rem_euclid(grain.w as f32);
        let v = (y * self.grain_c - x * self.grain_s).rem_euclid(grain.h as f32);
        if let Some(settings) = self.pattern {
            // A filtered paper tile wraps across the last texel, whereas
            // an isolated tip extends the edge value during filtering.
            let val = grain.bilinear(
                if u < grain.w as f32 { u } else { 0. },
                if v < grain.h as f32 { v } else { 0. },
                true,
            );
            let paper = self.paper.unwrap_or_else(|| {
                settings
                    .paper
                    .for_dab(pressure, Default::default(), self.serial, 0)
            });
            paper.apply(
                alpha,
                if self.invert { 1. - val } else { val },
                self.grain_depth,
            )
        } else {
            // Preserve ABR, Procreate and older library behaviour.
            let val = grain.sample(u, v);
            alpha * (1. - self.grain_depth * if self.invert { val } else { 1. - val })
        }
    }
}
struct Second<'a> {
    plane: &'a Plane,
    transform: [f32; 4],
    depth: f32,
}
pub(super) fn curve(points: &[[f32; 2]], pressure: f32) -> f32 {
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
        if self.mapping.csp.is_some() {
            super::csp::pressure_curve(&self.mapping.size_curve, q)
        } else {
            curve(&self.mapping.size_curve, q)
        }
    }
    pub(crate) fn opacity_at(&self, q: f32) -> f32 {
        if self.mapping.csp.is_some() {
            super::csp::pressure_curve(&self.mapping.opacity_curve, q)
        } else {
            curve(&self.mapping.opacity_curve, q)
        }
    }
    pub(crate) fn flow_at(&self, q: f32) -> f32 {
        self.mapping
            .csp
            .as_ref()
            .and_then(|c| c.flow_at(q))
            .unwrap_or_else(|| 1. - (1. - q) * self.mapping.flow_pressure)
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
    fn frame(&self, serial: u32) -> (usize, [bool; 2], bool) {
        let m = self.controls();
        let count = self.shapes.len().max(1);
        let (index, [x, y], exhausted) = if let Some(pattern) = &self.mapping.pattern {
            let (slot, reverse, end) = pattern.frame(serial, count, m.random_tips);
            (slot, pattern.flips(serial, reverse), end)
        } else if m.random_tips {
            (
                (crate::brush::noise(0, 17, serial) * count as f32) as usize % count,
                [false; 2],
                false,
            )
        } else {
            (serial.wrapping_sub(1) as usize % count, [false; 2], false)
        };
        (index, [x ^ m.reverse_x, y ^ m.reverse_y], exhausted)
    }
    pub(crate) fn tip_slot(&self, serial: u32) -> usize {
        self.frame(serial).0
    }
    // The cursor caches one outline per frame. Mirrored instances and
    // a finished one-shot stroke must invalidate it, even on one-tip pens.
    pub(crate) fn tip_cache_key(&self, serial: u32) -> usize {
        let (slot, [x, y], end) = self.frame(serial);
        slot | ((x as usize) << 6) | ((y as usize) << 7) | ((end as usize) << 8)
    }
    pub(crate) fn dab_motion(
        &self,
        diameter: f32,
        serial: u32,
        input: crate::brush::modulation::Input,
        seed: u32,
        pressure: f32,
    ) -> CustomDab<'_> {
        let mut dab = self.dab(diameter, serial);
        if dab.grain.is_some()
            && let Some(pattern) = dab.pattern
        {
            dab.paper = Some(pattern.paper.for_dab(pressure, input, serial, seed));
        }
        dab
    }
    pub(crate) fn dab(&self, diameter: f32, serial: u32) -> CustomDab<'_> {
        let m = self.controls();
        let (slot, [flip_x, flip_y], exhausted) = self.frame(serial);
        let shape = self.shapes.get(slot);
        let pattern = self.mapping.pattern.as_ref();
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
            secondary: self
                .secondary
                .as_ref()
                .zip(self.mapping.secondary)
                .filter(|_| m.dual_depth > 0.)
                .map(|(mask, g)| {
                    let diameter = diameter * m.dual_scale;
                    let [w, h] = mask.size();
                    let (s, c) = m.dual_angle.to_radians().sin_cos();
                    let factor = w.max(h) as f32 / diameter;
                    let x = if g.flip_x { -factor } else { factor } / w as f32;
                    let y = if g.flip_y { -factor } else { factor } / (h as f32 * g.aspect);
                    Second {
                        plane: mask.0.level(diameter),
                        transform: [x * c, x * s, -y * s, y * c],
                        depth: m.dual_depth,
                    }
                }),
            shape: shape.map(|s| s.0.level(diameter)),
            ink: shape.filter(|m| matches!(self.format, BrushFormat::Sut | BrushFormat::Irism | BrushFormat::IrismImport) && m.inks().is_some()),
            scale_x: if flip_x { -scale } else { scale } / w as f32,
            scale_y: if flip_y { -scale } else { scale } / h as f32,
            grain: tile,
            grain_c: c * gscale,
            grain_s: s * gscale,
            grain_depth: m.grain_depth,
            invert: m.invert_grain,
            pattern,
            paper: None,
            serial,
            exhausted,
        }
    }
}
