//! Live correction layers in an existing CLIP file. The source carries
//! unexposed channel settings and unused slots, so patch fields in place.
use super::*;
use crate::exchange::unsupported;
use csp_format::correction::Correction;
use std::sync::Arc;

type Channels = Option<Arc<Vec<[f32; 3]>>>;
type Hidden = Option<Arc<Vec<[u16; 2]>>>;

fn channels(filter: Correction) -> Channels {
    let table = filter.filter();
    Some(Arc::new(
        (0..256).map(|i| table.apply([i as f32; 3])).collect(),
    ))
}

fn decode(data: &[u8]) -> Option<(ToneAdjustment, Channels, Hidden)> {
    use ToneAdjustment::*;
    let size = u32::from_be_bytes(data.get(4..8)?.try_into().ok()?) as usize;
    if size != data.len() - 8 || size > 4160 {
        return None;
    }
    let code = u32::from_be_bytes(data[..4].try_into().ok()?);
    if !matches!(
        (code, size),
        (1, 8) | (2, 320) | (3, 4160) | (4, 12) | (5, 40) | (6, 0) | (7 | 8, 4)
    ) {
        return None;
    }
    let u16_at = |at: usize| u16::from_be_bytes([data[at], data[at + 1]]);
    let mut rgb = None;
    let mut hidden = None;
    let op = match Correction::parse(data).ok()? {
        Correction::BrightnessContrast {
            brightness,
            contrast,
        } => ClipBrightness(brightness.try_into().ok()?, contrast.try_into().ok()?),
        Correction::HueSaturationValue {
            hue,
            saturation,
            value,
        } => ClipHsv(
            hue.try_into().ok()?,
            saturation.try_into().ok()?,
            value.try_into().ok()?,
        ),
        Correction::Levels(mut levels) => {
            if levels.len() != 4 || levels.iter().any(|&[l, g, h, _, _]| !(l < g && g < h)) {
                return None;
            }
            let points = std::array::from_fn(|i| u16_at(8 + 2 * i));
            levels[0] = [0., 0.5, 1., 0., 1.];
            rgb = channels(Correction::Levels(levels));
            ClipLevels(points)
        }
        Correction::ToneCurve(mut curves) => {
            if curves.len() != 4
                || curves.iter().enumerate().any(|(i, p)| {
                    p.len() != usize::from(u16_at(8 + 130 * i))
                        || p.windows(2).any(|a| a[1].0 <= a[0].0)
                })
            {
                return None;
            }
            let count = curves[0].len();
            if !(1..=32).contains(&count) {
                return None;
            }
            let nodes = (0..count)
                .map(|i| [u16_at(10 + 4 * i), u16_at(12 + 4 * i)])
                .collect::<Vec<_>>();
            let (master, remaining) = ToneAdjustment::split_clip_nodes(&nodes)?;
            hidden = remaining;
            curves[0].clear();
            rgb = channels(Correction::ToneCurve(curves));
            master
        }
        Correction::ColorBalance {
            preserve_luminosity,
            shadows,
            midtones,
            highlights,
        } => {
            if !matches!(u32::from_be_bytes(data[8..12].try_into().ok()?), 0 | 1) {
                return None;
            }
            let mut shifts = [[0; 3]; 3];
            for (row, values) in shifts.iter_mut().zip([shadows, midtones, highlights]) {
                for (entry, v) in row.iter_mut().zip(values) {
                    *entry = v.try_into().ok()?;
                }
            }
            ClipBalance(shifts, preserve_luminosity)
        }
        Correction::Invert => Invert,
        Correction::Posterize(n) => ClipPosterize(n.try_into().ok()?),
        Correction::Threshold(t) => ClipThreshold(t.try_into().ok()?),
        _ => return None,
    };
    (op.valid() && op.valid_clip_points(hidden.as_deref().map(Vec::as_slice)))
        .then_some((op, rgb, hidden))
}

// Admit straight-sRGB maps with literal stop colours. Detect unknown
// modes before parser fallback and reject oversized splines before the
// external decoder allocates its 256 samples per span.
fn gradient_map(raw: &[u8]) -> Option<ClipMap> {
    let word = |offset: usize| -> Option<u32> {
        Some(u32::from_be_bytes(
            raw.get(offset..offset + 4)?.try_into().ok()?,
        ))
    };
    if word(0)? != 9 || raw.len() > 128 * 1024 || word(4)? as usize != raw.len().checked_sub(8)? {
        return None;
    }
    let header = word(12)? as usize;
    let stride = word(16)? as usize;
    let count = word(20)? as usize;
    if !(12..=256).contains(&header)
        || !(28..=256).contains(&stride)
        || !(1..=256).contains(&count)
        || (header >= 24 && word(28)? != 0)
        || 12 + header + count * stride > raw.len()
    {
        return None;
    }
    let mut total_points = 0;
    for idx in 0..count {
        let at = 12 + header + stride * idx;
        let flags = word(at + 16)?;
        let points = word(at + 24)? as usize;
        if flags & !0x10 != 0
            || word(at + 20)? > 32768
            || points > 64
            || (flags == 0 && points != 0)
        {
            return None;
        }
        total_points += points;
    }
    if total_points > 0
        && (total_points > ClipMap::MAX_CURVE_POINTS
            || !matches!(header, 16 | 24)
            || stride != 28
            || 12 + header + count * stride + total_points * 16 != raw.len()
            || ![raw.len() - 8, raw.len() - 12].contains(&(word(8)? as usize)))
    {
        return None;
    }
    let Correction::GradientMap(ramp) = Correction::parse(raw).ok()? else {
        return None;
    };
    if !matches!(ramp.mixing, csp_format::gradient::Mixing::Normal) {
        return None;
    }
    let curves = if total_points == 0 {
        Vec::new()
    } else {
        ramp.stops
            .iter()
            .map(|s| {
                s.curve
                    .iter()
                    .map(|&(x, y)| [x.to_bits(), y.to_bits()])
                    .collect()
            })
            .collect()
    };
    let stops = ramp
        .stops
        .into_iter()
        .map(|stop| {
            (
                (stop.position * 32768.).round() as u16,
                stop.color.map(|c| (c * 65535.).round() as u16),
                stop.flags == 0x10,
            )
        })
        .collect();
    let map = ClipMap { stops, curves };
    map.valid().then_some(map)
}

pub(super) fn attach(src: &csp_format::model::Layer, dst: &mut Layer) -> bool {
    if src.blend != 0 || src.kind != LayerKind::Correction {
        return false;
    }
    let Some(data) = src.row.blob("FilterLayerInfo") else {
        return false;
    };
    if let Some(map) = gradient_map(data) {
        dst.kind = Kind::Adjustment;
        dst.adjustment = Some(ToneAdjustment::ClipGradientMap);
        Arc::make_mut(&mut dst.extra).clip_gradient_map = Some(Arc::new(map));
        return true;
    }
    let Some((op, rgb, hidden)) = decode(data) else {
        return false;
    };
    dst.kind = Kind::Adjustment;
    dst.adjustment = Some(op);
    let extra = Arc::make_mut(&mut dst.extra);
    extra.clip_curve_channels = rgb;
    extra.clip_curve_points = hidden;
    true
}

pub(super) fn replace(file: &mut Clip, id: i64, old: &Layer, next: &Layer) -> io::Result<()> {
    use ToneAdjustment::*;
    let src = file.layers.get(id).ok_or_else(unsupported)?;
    if src.kind != LayerKind::Correction
        || old.kind != Kind::Adjustment
        || next.kind != Kind::Adjustment
        || old.extra.clip_curve_channels != next.extra.clip_curve_channels
        || next.blend != Blend::Normal
        || next.pass_through
    {
        return Err(unsupported());
    }
    let raw = src.row.blob("FilterLayerInfo").ok_or_else(unsupported)?;
    let (op, rgb, hidden) = decode(raw).ok_or_else(unsupported)?;
    if Some(op) != old.adjustment
        || rgb != old.extra.clip_curve_channels
        || hidden != old.extra.clip_curve_points
    {
        return Err(unsupported());
    }
    let mut bytes = raw.to_vec();
    let mut write = |values: &[i32]| {
        for (i, v) in values.iter().enumerate() {
            bytes[8 + 4 * i..12 + 4 * i].copy_from_slice(&v.to_be_bytes());
        }
    };
    match (op, next.adjustment.ok_or_else(unsupported)?) {
        (ClipBrightness(..), ClipBrightness(b, c)) => write(&[b.into(), c.into()]),
        (ClipHsv(..), ClipHsv(h, s, v)) => write(&[h.into(), s.into(), v.into()]),
        (ClipPosterize(_), ClipPosterize(n)) | (ClipThreshold(_), ClipThreshold(n)) => {
            write(&[n.into()])
        }
        (ClipBalance(_, _), ClipBalance(shifts, keep)) => {
            let mut values = [0; 10];
            values[0] = i32::from(keep);
            for (dst, value) in values[1..].iter_mut().zip(shifts.into_iter().flatten()) {
                *dst = i32::from(value);
            }
            write(&values);
        }
        (ClipLevels(_), ClipLevels(points)) => {
            for (i, p) in points.iter().enumerate() {
                bytes[8 + 2 * i..10 + 2 * i].copy_from_slice(&p.to_be_bytes())
            }
        }
        (ClipCurves(..), adjusted @ ClipCurves(..)) => {
            let from = op.clip_nodes(&hidden).ok_or_else(unsupported)?;
            let to = adjusted
                .clip_nodes(&next.extra.clip_curve_points)
                .ok_or_else(unsupported)?;
            if from.len() != to.len() {
                return Err(unsupported());
            }
            // Patch the active pairs only, leaving the original count,
            // unused slots and all three channel records byte-for-byte.
            for (i, (a, b)) in from.into_iter().zip(to).enumerate() {
                for axis in 0..2 {
                    if a[axis] != b[axis] {
                        let at = 10 + 4 * i + 2 * axis;
                        bytes[at..at + 2].copy_from_slice(&b[axis].to_be_bytes());
                    }
                }
            }
        }
        _ => return Err(unsupported()),
    }
    if decode(&bytes)
        != next.adjustment.map(|a| {
            (
                a,
                next.extra.clip_curve_channels.clone(),
                next.extra.clip_curve_points.clone(),
            )
        })
    {
        return Err(unsupported());
    }
    file.set_layer_value(id, "FilterLayerInfo", rusqlite::types::Value::Blob(bytes))
        .map_err(err)
}
