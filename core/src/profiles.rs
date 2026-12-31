//! The artist works in RGB. The display proof is an RGB → CMYK → sRGB
//! transform on a disposable composite. It never modifies a paint layer.
use crate::*;
use moxcms::{
    ColorProfile, DataColorSpace, Layout, RenderingIntent, Transform8BitExecutor, TransformOptions,
};
use std::{io, sync::Arc};
mod proofing;
pub(crate) use proofing::GamutCheck;
pub use proofing::{GamutBasis, ProofSwatch, PROOF_DELTA_LIMIT};

pub const JAPAN_COLOR: &[u8] = include_bytes!("../resources/JapanColor2011Coated.icc");
pub const PRINT_NAME: &str = "Japan Color 2011 Coated";
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RgbSpace {
    #[default]
    Srgb,
    P3,
    Adobe,
}
impl RgbSpace {
    pub fn name(self) -> &'static str {
        match self {
            Self::Srgb => "sRGB",
            Self::P3 => "Display P3",
            Self::Adobe => "Adobe RGB (1998)",
        }
    }
    pub fn icc(self) -> io::Result<Vec<u8>> {
        match self {
            Self::Srgb => ColorProfile::new_srgb(),
            Self::P3 => ColorProfile::new_display_p3(),
            Self::Adobe => ColorProfile::new_adobe_rgb(),
        }
        .encode()
        .map_err(io::Error::other)
    }
}
fn bad() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Unsupported or malformed colour profile",
    )
}
fn profile(data: &[u8], cmyk: bool) -> io::Result<ColorProfile> {
    if data.is_empty() {
        return if cmyk {
            profile(JAPAN_COLOR, true)
        } else {
            Ok(ColorProfile::new_srgb())
        };
    }
    if data.len() > PROFILE_LIMIT || data.len() < 128 || &data[36..40] != b"acsp" {
        return Err(bad());
    }
    let p = ColorProfile::new_from_slice(data).map_err(io::Error::other)?;
    if p.color_space
        != if cmyk {
            DataColorSpace::Cmyk
        } else {
            DataColorSpace::Rgb
        }
    {
        return Err(bad());
    }
    Ok(p)
}
pub(crate) fn check_icc(data: &[u8], cmyk: bool) -> io::Result<()> {
    if !data.is_empty() {
        profile(data, cmyk)?;
    }
    Ok(())
}
fn opts(intent: Intent) -> TransformOptions {
    TransformOptions {
        rendering_intent: match intent {
            Intent::Relative => RenderingIntent::RelativeColorimetric,
            Intent::Perceptual => RenderingIntent::Perceptual,
            Intent::Saturation => RenderingIntent::Saturation,
            Intent::Absolute => RenderingIntent::AbsoluteColorimetric,
        },
        ..Default::default()
    }
}
pub(crate) struct Convert {
    op: Arc<Transform8BitExecutor>,
    input: usize,
    output: usize,
}
impl Convert {
    pub(crate) fn new(
        src: &[u8],
        src_cmyk: bool,
        dst: &[u8],
        dst_cmyk: bool,
        intent: Intent,
    ) -> io::Result<Self> {
        let source = profile(src, src_cmyk)?;
        let target = profile(dst, dst_cmyk)?;
        // moxcms names the four-channel storage layout Rgba. For a CMYK
        // profile all four bytes are colour channels, including K.
        let layout = |cmyk| if cmyk { Layout::Rgba } else { Layout::Rgb };
        let op = source
            .create_transform_8bit(layout(src_cmyk), &target, layout(dst_cmyk), opts(intent))
            .map_err(io::Error::other)?;
        Ok(Self {
            op,
            input: if src_cmyk { 4 } else { 3 },
            output: if dst_cmyk { 4 } else { 3 },
        })
    }
    pub(crate) fn rgb(&self, src: Rgb) -> Option<Rgb> {
        if self.input != 3 || self.output != 3 {
            return None;
        }
        let mut out = [0; 3];
        self.op.transform(&src, &mut out).ok()?;
        Some(out)
    }
    pub(crate) fn run(&self, src: &[u8]) -> io::Result<Vec<u8>> {
        if !src.len().is_multiple_of(self.input) {
            return Err(bad());
        }
        let mut out = vec![0; (src.len() / self.input) * self.output];
        for (source, target) in src
            .chunks(self.input * 16384)
            .zip(out.chunks_mut(self.output * 16384))
        {
            self.op
                .transform(source, target)
                .map_err(io::Error::other)?
        }
        Ok(out)
    }
    pub(crate) fn rgba(&self, pixels: &mut [u8]) -> io::Result<()> {
        if self.input != 3 || self.output != 3 || !pixels.len().is_multiple_of(4) {
            return Err(bad());
        }
        for part in pixels.chunks_mut(AREA * 4) {
            let src = strip_alpha(part);
            let dst = self.run(&src)?;
            for (p, c) in part
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(dst.as_chunks::<3>().0)
            {
                if p[3] != 0 {
                    p[..3].copy_from_slice(c)
                }
            }
        }
        Ok(())
    }
}
pub(crate) fn strip_alpha(pixels: &[u8]) -> Vec<u8> {
    let mut rgb = Vec::with_capacity(pixels.len() / 4 * 3);
    for c in pixels.as_chunks::<4>().0 {
        rgb.extend_from_slice(&c[..3])
    }
    rgb
}
pub(crate) fn opaque(rgb: &[u8]) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(rgb.len() / 3 * 4);
    for c in rgb.as_chunks::<3>().0 {
        rgba.extend_from_slice(c);
        rgba.push(255)
    }
    rgba
}
pub struct DisplayTransform {
    first: Convert,
    back: Option<Convert>,
}
impl DisplayTransform {
    pub fn paint(&self, rgba: &mut [u8]) -> io::Result<()> {
        if let Some(back) = &self.back {
            for part in rgba.chunks_mut(BYTES) {
                let ink = self.first.run(&strip_alpha(part))?;
                let rgb = back.run(&ink)?;
                for (p, c) in part
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(rgb.as_chunks::<3>().0)
                {
                    p[..3].copy_from_slice(c)
                }
            }
        } else {
            self.first.rgba(rgba)?
        }
        Ok(())
    }
}
impl Snapshot {
    pub fn profile_bytes(&self) -> io::Result<Vec<u8>> {
        if self.rgb_profile.is_empty() {
            RgbSpace::Srgb.icc()
        } else {
            Ok((*self.rgb_profile).clone())
        }
    }
    pub fn proof_bytes(&self) -> &[u8] {
        if self.proof_profile.is_empty() {
            JAPAN_COLOR
        } else {
            &self.proof_profile
        }
    }
    pub fn proof_name(&self) -> &str {
        if self.proof_profile.is_empty() {
            PRINT_NAME
        } else {
            &self.settings.proof_name
        }
    }
    pub fn display_transform(&self, proof: bool) -> io::Result<Option<DisplayTransform>> {
        let intent = self.settings.intent;
        if proof {
            Ok(Some(DisplayTransform {
                first: Convert::new(&self.rgb_profile, false, self.proof_bytes(), true, intent)?,
                back: Some(Convert::new(self.proof_bytes(), true, &[], false, intent)?),
            }))
        } else if self.rgb_profile.is_empty() {
            Ok(None)
        } else {
            Ok(Some(DisplayTransform {
                first: Convert::new(&self.rgb_profile, false, &[], false, intent)?,
                back: None,
            }))
        }
    }
    pub fn soft_proof(&self) -> io::Result<Vec<u8>> {
        let mut rendered = self.rgba(true);
        if let Some(t) = self.display_transform(true)? {
            t.paint(&mut rendered)?
        }
        Ok(rendered)
    }
    pub fn print_pixels(&self) -> io::Result<Vec<u8>> {
        let pixels = self.rgba(true);
        self.to_cmyk(&pixels)
    }
    pub(crate) fn to_cmyk(&self, rgba: &[u8]) -> io::Result<Vec<u8>> {
        let op = Convert::new(
            &self.rgb_profile,
            false,
            self.proof_bytes(),
            true,
            self.settings.intent,
        )?;
        let mut out = Vec::with_capacity(rgba.len());
        for part in rgba.chunks(16384 * 4) {
            out.extend_from_slice(&op.run(&strip_alpha(part))?)
        }
        Ok(out)
    }
}
impl Engine {
    pub fn set_intent(&mut self, intent: Intent) -> bool {
        self.edit(|s| {
            if s.settings.intent == intent {
                return false;
            }
            s.settings.intent = intent;
            true
        })
    }
    pub fn set_proof(&mut self, name: &str, data: &[u8]) -> io::Result<bool> {
        if name.len() > 1024 || name.contains('\0') {
            return Err(bad());
        }
        let d = self.doc();
        let _ = Convert::new(&d.rgb_profile, false, data, true, d.settings.intent)?;
        let _ = Convert::new(data, true, &[], false, d.settings.intent)?;
        Ok(self.edit(|s| {
            s.settings.proof_name = name.into();
            s.proof_profile = Arc::new(data.to_vec());
            true
        }))
    }
    pub fn working_space(&mut self, space: RgbSpace, convert: bool) -> io::Result<bool> {
        let data = if space == RgbSpace::Srgb {
            vec![]
        } else {
            space.icc()?
        };
        self.set_rgb(space.name(), &data, convert)
    }
    pub fn set_rgb(&mut self, name: &str, data: &[u8], convert: bool) -> io::Result<bool> {
        if name.len() > 1024 || name.contains('\0') {
            return Err(bad());
        }
        let d = self.doc();
        if d.rgb_profile.as_slice() == data {
            return Ok(false);
        }
        let _ = Convert::new(data, false, &[], false, d.settings.intent)?;
        let op = Convert::new(&d.rgb_profile, false, data, false, d.settings.intent)?;
        let mut error = None;
        let ok = self.edit(|s| {
            if convert {
                for page in
                    std::iter::once(&mut s.page).chain(s.others.iter_mut().map(Arc::make_mut))
                {
                    for layer in &mut page.layers {
                        let Some(regenerated) = layer.convert_fill(&op, page.w, page.h) else {
                            error = Some(bad());
                            return false;
                        };
                        if let Some(flats) = &mut Arc::make_mut(&mut layer.extra).flats
                            && let Err(e) = flats.convert(&op)
                        {
                            error = Some(e);
                            return false;
                        }
                        if let Some(o) = &mut Arc::make_mut(&mut layer.extra).lettering
                            && let Err(e) = o.convert(&op)
                        {
                            error = Some(e);
                            return false;
                        }
                        if let Some(drawing) = &mut Arc::make_mut(&mut layer.extra).vector {
                            for path in &mut drawing.paths {
                                let color = &mut Arc::make_mut(path).color;
                                let Some(rgb) = op.rgb([color[0], color[1], color[2]]) else {
                                    error = Some(bad());
                                    return false;
                                };
                                color[..3].copy_from_slice(&rgb);
                            }
                        }
                        let outside = Arc::make_mut(&mut layer.outside);
                        for tile in layer.tiles.values_mut().filter(|_| !regenerated)
                            .chain(layer.pigment.values_mut())
                            .chain(outside.tiles.values_mut())
                            .chain(outside.pigment.values_mut())
                        {
                            if let Err(e) = op.rgba(Arc::make_mut(tile).as_mut_slice()) {
                                error = Some(e);
                                return false;
                            }
                        }
                    }
                }
            }
            s.rgb_profile = Arc::new(data.to_vec());
            s.settings.profile_name = if data.is_empty() {
                "sRGB".into()
            } else {
                name.into()
            };
            true
        });
        if let Some(e) = error { Err(e) } else { Ok(ok) }
    }
}
