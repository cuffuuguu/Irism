//! Display-only support for the separate CSP layer border. The source copy
//! retains both the original undecorated pixels and the effect descriptor.
use super::{Clip, ImportReport, Layer, LayerKind, RgbaImage, Warning, paste_plane};
use crate::{Ink, Kind, SIDE, exchange::unsupported, shape_ok};
use csp_format::{
    Layer as Original,
    effect::{Border, LayerEffects, draw_border},
};
use std::io;

fn border(src: &Original) -> Option<(Border, bool)> {
    if !matches!(src.kind, LayerKind::Raster | LayerKind::Text)
        || src.has_mask()
        || src.row.int("LayerEffectAttached") != 1
        || src.row.truthy("DrawColorEnable")
        || src.row.truthy("SpecialRenderType")
    {
        return None;
    }
    let data = src.row.blob("LayerEffectInfo")?;
    if data.len() > 64 * 1024 {
        return None;
    }
    let fx = LayerEffects::parse(data).ok()?;
    if fx.version != 2 || fx.sections.len() > 8 || fx.enabled() != ["EffectEdge"] {
        return None;
    }
    for (i, (name, payload)) in fx.sections.iter().enumerate() {
        if fx.sections[..i].iter().any(|(s, _)| s == name) {
            return None;
        }
        let valid = match name.as_str() {
            "EffectEdge" => payload.len() == 24 && payload[..4] == 1u32.to_be_bytes(),
            "EffectTone" => payload.len() == 76,
            "EffectToneAreaColor" => payload.len() == 16,
            "EffectApplyOpacity" => payload.len() == 8 && matches!(payload[4..], [0, 0, 0, 0 | 1]),
            // Texture mapping has no public on/off accessor. Accept only
            // the inactive descriptor shared by the tested 5.2.2 files.
            "EffectTextureMap" => {
                payload.as_slice() == [0, 0, 0, 16, 0, 0, 0, 0, 0, 0, 0, 30, 128, 128, 128, 128]
            }
            "EffectWaterEdge" | "EffectLine" | "EffectTonePosterize" => {
                payload.len() >= 8 && payload[4..8] == [0; 4]
            }
            _ => false,
        };
        if !valid {
            return None;
        }
    }
    let edge = fx.border()?;
    (0.5..=20.)
        .contains(&edge.width)
        .then_some((edge, fx.apply_opacity()))
}

// Extract only the occupied tile rectangle. A small caption on a poster
// should not need three additional full-canvas buffers for the dilation.
fn image(ink: &Ink, w: usize, h: usize, edge: Border) -> Option<(RgbaImage, usize, usize)> {
    let cols = w.div_ceil(SIDE);
    let origin = |k: u32| (k as usize % cols * SIDE, k as usize / cols * SIDE);
    let (mut left, mut top, mut right, mut bottom) = (w, h, 0, 0);
    for &k in ink.keys() {
        let (x, y) = origin(k);
        left = left.min(x);
        top = top.min(y);
        right = right.max((x + SIDE).min(w));
        bottom = bottom.max((y + SIDE).min(h));
    }
    let (sw, sh) = (right.checked_sub(left)?, bottom.checked_sub(top)?);
    let pad = (edge.width + 1.5).ceil() as usize * 2;
    let (padded_w, padded_h) = (sw + pad, sh + pad);
    if sw == 0 || sh == 0 || !shape_ok(padded_w, padded_h) || padded_w * padded_h > 4 * 1024 * 1024
    {
        return None;
    }
    let mut img = RgbaImage::try_new(sw as u32, sh as u32).ok()?;
    for (&key, tile) in ink.iter() {
        let (x, y) = origin(key);
        let bytes = (right - x).min(SIDE) * 4;
        for row in 0..(bottom - y).min(SIDE) {
            let start = ((y - top + row) * sw + (x - left)) * 4;
            let i = row * SIDE * 4;
            img.pixels[start..start + bytes].copy_from_slice(&tile[i..i + bytes]);
        }
    }
    // A pre-rendered thin outline also occupies the leftmost and rightmost
    // sample of every non-empty row. Do not expand an ambiguous cache again
    // (this deliberately includes same-colour lettering).
    let exposed_ink = img.pixels.chunks_exact(sw * 4).any(|row| {
        let mut visible = row.chunks_exact(4).enumerate().filter(|(_, p)| p[3] != 0);
        // At a cropped canvas edge the contour might be outside the image.
        visible
            .clone()
            .next()
            .is_some_and(|(x, p)| left + x > 0 && p[..3] != edge.color)
            || visible
                .next_back()
                .is_some_and(|(x, p)| left + x + 1 < w && p[..3] != edge.color)
    });
    exposed_ink.then_some((img, left, top))
}

pub(super) fn preview(
    src: &Original,
    dst: &mut Layer,
    w: usize,
    h: usize,
    report: &mut ImportReport,
) -> io::Result<()> {
    if !src.row.truthy("LayerEffectAttached") {
        return Ok(());
    }
    let Some((edge, opacity)) = border(src).filter(|_| dst.kind == Kind::Paint) else {
        report.layer_note(&src.name, Warning::Unsupported);
        return Ok(());
    };
    let Some((raw, x, y)) = image(&dst.tiles, w, h, edge) else {
        report.layer_note(&src.name, Warning::Unsupported);
        return Ok(());
    };
    let (rendered, margin) = draw_border(&raw, &edge, opacity);
    dst.tiles = paste_plane(
        [w, h],
        [x as i32 - margin as i32, y as i32 - margin as i32],
        [rendered.width as usize, rendered.height as usize],
        &rendered.pixels,
        0,
    )?;
    report.layer_note(&src.name, Warning::ClipEffectAppearance);
    Ok(())
}

// Never put a decorated preview back into LayerRenderMipmap: CSP would
// apply the border a second time. stack::erase::plain independently bars
// removal of effect layers and stack::properties leaves effect flags intact.
pub(super) fn guard(file: &Clip, id: i64, old: &Layer, now: &Layer) -> io::Result<()> {
    if (old.tiles != now.tiles
        || !old.same_outer(now, false)
        || !old.same_outer(now, true)
        || old.mask != now.mask
        || old.mask_default != now.mask_default
        || old.info.mask != now.info.mask
        || old.mask_enabled != now.mask_enabled
        || old.clip != now.clip
        || old.parent != now.parent
        || old.adjustment != now.adjustment
        || old.extra.clip_curve_points != now.extra.clip_curve_points
        || old.extra.lettering != now.extra.lettering
        || old.extra.clip_gradient != now.extra.clip_gradient
        || old.extra.vector != now.extra.vector)
        && file
            .layers
            .get(id)
            .ok_or_else(unsupported)?
            .row
            .truthy("LayerEffectAttached")
    {
        return Err(unsupported());
    }
    Ok(())
}
