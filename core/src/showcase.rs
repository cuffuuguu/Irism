//! Public copies are flattened once. No editor state, filename, logo metadata,
//! or private document identifiers are passed to the PNG writer.
use crate::{
    Blend, Convert, Engine, Intent, MAX_DIM, NO_TRAINING_NOTICE, PublicPngError, RgbSpace, Rgba,
    Snapshot, composite_pixel, mul,
    protection::{check_public_path, embed_public_id, write_public_copy},
    raster::png_bytes_with_notice,
    valid_author_id,
};
use std::{path::Path, sync::Arc};

type Result<T> = std::result::Result<T, PublicPngError>;
use PublicPngError::Unsupported;

#[derive(Clone)]
pub struct ShowcaseStamp {
    width: usize,
    height: usize,
    rgba: Arc<Vec<u8>>,
    profile: Arc<Vec<u8>>,
}

impl ShowcaseStamp {
    fn valid_size(w: usize, h: usize) -> bool {
        (1..=8192).contains(&w) && (1..=8192).contains(&h) && w * h <= 16_777_216
    }

    /// Straight-alpha sRGB, e.g. a signature rendered by the host's text engine.
    pub fn from_rgba(w: usize, h: usize, rgba: Vec<u8>) -> Result<Self> {
        if !Self::valid_size(w, h)
            || rgba.len() != w * h * 4
            || !rgba.as_chunks::<4>().0.iter().any(|p| p[3] != 0)
        {
            return Err(Unsupported);
        }
        Ok(Self {
            width: w,
            height: h,
            rgba: Arc::new(rgba),
            profile: Arc::default(),
        })
    }

    /// Accept only a static PNG. Check dimensions before allocating the raster.
    pub fn from_png(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > 64 * 1024 * 1024 {
            return Err(Unsupported);
        }
        let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
        let info = decoder.read_header_info().map_err(|_| Unsupported)?;
        if !Self::valid_size(info.width as usize, info.height as usize) {
            return Err(Unsupported);
        }
        if decoder
            .read_info()
            .map_err(|_| Unsupported)?
            .info()
            .animation_control
            .is_some()
        {
            return Err(Unsupported);
        }
        let logo = Engine::decode_raster(bytes).map_err(|_| Unsupported)?;
        let p = logo.doc();
        let mut stamp = Self::from_rgba(p.width(), p.height(), p.rgba(false))?;
        stamp.profile = p.rgb_profile.clone();
        Ok(stamp)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StampPlacement {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Center,
    Tiled,
}

#[derive(Clone)]
pub struct ShowcaseOptions {
    pub stamp: Option<ShowcaseStamp>,
    pub placement: StampPlacement,
    /// Fraction of the output width, limited by the available height.
    pub width_percent: u8,
    pub opacity: u8,
    /// Clip the visible signature to existing coverage instead of painting over empty space.
    pub preserve_alpha: bool,
    pub grain: crate::grain::GrainOptions,
    /// Clockwise rotation of the repeated grid and all its stamps.
    pub angle_degrees: f32,
    pub max_edge: Option<usize>,
    pub author_id: Option<String>,
    pub resilient: bool,
    pub no_training_notice: bool,
}

impl Default for ShowcaseOptions {
    fn default() -> Self {
        Self {
            stamp: None,
            placement: StampPlacement::BottomRight,
            width_percent: 20,
            opacity: 160,
            angle_degrees: -30.,
            max_edge: None,
            author_id: None,
            resilient: false,
            no_training_notice: false,
            preserve_alpha: false,
            grain: Default::default(),
        }
    }
}

impl ShowcaseOptions {
    fn validate(&self) -> Result<()> {
        if self
            .author_id
            .as_deref()
            .is_some_and(|id| !valid_author_id(id))
            || self.resilient && self.author_id.is_none()
        {
            return Err(PublicPngError::InvalidId);
        }
        if self.max_edge.is_some_and(|n| !(1..=MAX_DIM).contains(&n))
            || !(1..=100).contains(&self.width_percent)
            || !self.angle_degrees.is_finite()
        {
            return Err(Unsupported);
        }
        Ok(())
    }
}

/// Immutable proof, in the artwork's RGB space. The same pixels go to PNG.
#[derive(Clone)]
pub struct ShowcaseCopy {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
    profile: Arc<Vec<u8>>,
    dpi: u16,
    notice: bool,
}

impl Snapshot {
    pub fn showcase(&self, options: &ShowcaseOptions) -> Result<ShowcaseCopy> {
        options.validate()?;
        ShowcaseCopy {
            width: self.width(),
            height: self.height(),
            pixels: self.rgba(false),
            profile: self.rgb_profile.clone(),
            dpi: self.settings().dpi,
            notice: false,
        }
        .apply(options, true)
    }
}

impl ShowcaseCopy {
    pub fn width(&self) -> usize {
        self.width
    }
    pub fn height(&self) -> usize {
        self.height
    }
    pub fn rgba(&self) -> &[u8] {
        &self.pixels
    }

    /// For interactive proofs, cache an unmarked reduced copy as the base.
    /// This overlays the supplied pixels and cannot remove an earlier stamp.
    pub fn restamp(&self, options: &ShowcaseOptions) -> Result<Self> {
        options.validate()?;
        self.clone().apply(options, true)
    }

    /// A scaled UI proof may be too small for the optional embedded payload.
    /// Keep the ID as a texture seed, but do not write either pixel payload.
    /// For the actual output always use Snapshot::showcase.
    pub fn preview(&self, options: &ShowcaseOptions) -> Result<Self> {
        options.validate()?;
        self.clone().apply(options, false)
    }

    fn apply(mut self, options: &ShowcaseOptions, embed: bool) -> Result<Self> {
        let edge = self.width.max(self.height);
        if let Some(limit) = options.max_edge.filter(|&n| n < edge) {
            let dim = |n| (n as f64 * limit as f64 / edge as f64).round().max(1.) as usize;
            let (w, h) = (dim(self.width), dim(self.height));
            self.pixels = reduce(&self.pixels, self.width, self.height, w, h);
            self.width = w;
            self.height = h;
        }
        crate::grain::apply(
            self.width,
            self.height,
            &mut self.pixels,
            &options.grain,
            options.author_id.as_deref(),
        )?;
        if let Some(stamp) = &options.stamp
            && options.opacity != 0
        {
            self.paint(stamp, options)?;
        }
        if embed && let Some(id) = options.author_id.as_deref() {
            if options.resilient {
                crate::attribution::embed(self.width, self.height, &mut self.pixels, id)?;
            }
            embed_public_id(&mut self.pixels, id)?;
        }
        self.notice = options.no_training_notice;
        Ok(self)
    }

    pub fn png_bytes(&self) -> Result<Vec<u8>> {
        let srgb;
        let profile = if self.profile.is_empty() {
            srgb = RgbSpace::Srgb.icc()?;
            &srgb
        } else {
            self.profile.as_ref()
        };
        Ok(png_bytes_with_notice(
            self.width,
            self.height,
            &self.pixels,
            profile,
            self.dpi,
            self.notice.then_some(NO_TRAINING_NOTICE),
        )?)
    }

    pub fn save_png(&self, path: &Path) -> Result<()> {
        check_public_path(path)?;
        write_public_copy(path, &self.png_bytes()?)
    }
    fn paint(&mut self, stamp: &ShowcaseStamp, options: &ShowcaseOptions) -> Result<()> {
        use StampPlacement::*;
        let (w, h) = (self.width, self.height);
        let (sw, sh) = (stamp.width, stamp.height);
        let scale = (w as f64 * options.width_percent as f64 / (100. * sw as f64))
            .min(h as f64 / sh as f64);
        let dw = (scale * sw as f64).round().max(1.) as usize;
        let dh = (scale * sh as f64).round().max(1.) as usize;
        // Filter tiny signatures before sampling the rotated grid. Large signatures
        // use direct sampling to avoid allocating an output-sized second plane.
        let (mut ink, iw, ih) = if scale < 1. {
            (Arc::new(reduce(&stamp.rgba, sw, sh, dw, dh)), dw, dh)
        } else {
            (stamp.rgba.clone(), sw, sh)
        };
        if stamp.profile != self.profile {
            Convert::new(
                &stamp.profile,
                false,
                &self.profile,
                false,
                Intent::Relative,
            )?
            .rgba(Arc::make_mut(&mut ink).as_mut_slice())?;
        }
        let margin = w.min(h) / 40;
        let (mx, my) = (margin.min(w - dw), margin.min(h - dh));
        let (left, top) = match options.placement {
            TopLeft => (mx, my),
            TopRight => (w - dw - mx, my),
            BottomLeft => (mx, h - dh - my),
            BottomRight => (w - dw - mx, h - dh - my),
            Center => ((w - dw) / 2, (h - dh) / 2),
            Tiled => (0, 0),
        };
        let tiled = options.placement == Tiled;
        let (right, bottom) = if tiled { (w, h) } else { (left + dw, top + dh) };
        let (sin, cos) = (options.angle_degrees as f64).to_radians().sin_cos();
        let (tw, th) = (dw as f64, dh as f64);
        let (step_x, step_y) = (tw * 1.55, th + tw * 0.45);
        for y in top..bottom {
            for x in left..right {
                let (u, v) = if tiled {
                    // Anchor a tile at centre, then map every pixel back through
                    // the rotation. A single pass also bounds work on tiny logos.
                    let dx = x as f64 + 0.5 - w as f64 * 0.5;
                    let dy = y as f64 + 0.5 - h as f64 * 0.5;
                    let u = (cos * dx + sin * dy + tw * 0.5).rem_euclid(step_x);
                    let v = (-sin * dx + cos * dy + th * 0.5).rem_euclid(step_y);
                    if u >= tw || v >= th {
                        continue;
                    }
                    (u, v)
                } else {
                    ((x - left) as f64 + 0.5, (y - top) as f64 + 0.5)
                };
                let c = sample(
                    &ink,
                    iw,
                    ih,
                    u * iw as f64 / tw - 0.5,
                    v * ih as f64 / th - 0.5,
                );
                let i = (y * w + x) * 4;
                composite_pixel(
                    &mut self.pixels[i..i + 4],
                    &c,
                    mul(c[3], options.opacity),
                    Blend::Normal,
                    options.preserve_alpha,
                );
            }
        }
        Ok(())
    }
}

// Accumulate colour in premultiplied space to keep transparent edges clean,
// even for logos containing arbitrary RGB values under zero alpha.
#[derive(Default)]
struct Sum {
    rgb: [f64; 3],
    alpha: f64,
}

impl Sum {
    fn add(&mut self, p: &[u8], weight: f64) {
        let a = p[3] as f64 * weight;
        self.alpha += a;
        for (channel, &v) in self.rgb.iter_mut().zip(p) {
            *channel += a * v as f64;
        }
    }
    fn finish(self, area: f64) -> Rgba {
        let a = (self.alpha / area).round() as u8;
        if a == 0 {
            return [0; 4];
        }
        let [r, g, b] = self.rgb.map(|v| (v / self.alpha).round() as u8);
        [r, g, b, a]
    }
}

fn sample(src: &[u8], w: usize, h: usize, x: f64, y: f64) -> Rgba {
    let (x, y) = (x.max(0.), y.max(0.));
    let (ix, iy) = (x as usize, y as usize);
    let (fx, fy) = (x.fract(), y.fract());
    let mut sum = Sum::default();
    for (row, wy) in [(iy, 1. - fy), ((iy + 1).min(h - 1), fy)] {
        for (col, wx) in [(ix, 1. - fx), ((ix + 1).min(w - 1), fx)] {
            sum.add(&src[4 * (row * w + col)..], wx * wy);
        }
    }
    sum.finish(1.)
}

/// Integrate exact area coverage instead of dropping lines on large reductions.
/// Coordinates are integer multiples of 1/dw and 1/dh in the source image.
pub(crate) fn reduce(src: &[u8], w: usize, h: usize, dw: usize, dh: usize) -> Vec<u8> {
    let mut dst = Vec::with_capacity(dw * dh * 4);
    for y in 0..dh {
        let (t, b) = (y as u64 * h as u64, (y + 1) as u64 * h as u64);
        let dy = dh as u64;
        for x in 0..dw {
            let (l, r) = (x as u64 * w as u64, (x + 1) as u64 * w as u64);
            let dx = dw as u64;
            let mut sum = Sum::default();
            for row in t / dy..b.div_ceil(dy) {
                let wy = b.min((row + 1) * dy) - t.max(row * dy);
                for col in l / dx..r.div_ceil(dx) {
                    let wx = r.min((col + 1) * dx) - l.max(col * dx);
                    let i = 4 * (row as usize * w + col as usize);
                    sum.add(&src[i..], (wx * wy) as f64);
                }
            }
            dst.extend(sum.finish((w * h) as f64));
        }
    }
    dst
}
