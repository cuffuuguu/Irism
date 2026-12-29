use super::*;
use brushkit_abr::{BrushDescriptor, parse_abr_all_deferred_without_patterns, parse_abr_deferred};
use std::collections::HashMap;

fn finite(v: Option<f64>, default: f32) -> f32 {
    v.map(|n| n as f32)
        .filter(|v| v.is_finite())
        .unwrap_or(default)
}
fn percent(v: Option<f64>, default: f32) -> f32 {
    (finite(v, default * 100.) * 0.01).clamp(0., 1.)
}
fn preset(
    name: &str,
    source: &BrushDescriptor,
    tip: Option<Mask>,
    grains: &HashMap<String, Mask>,
) -> ImportedBrush {
    let mut b = ImportedBrush::new(name, BrushFormat::Abr);
    let geom = source.computed.as_ref();
    let size = finite(
        source
            .diameter_px
            .or_else(|| geom.and_then(|g| g.diameter_px)),
        tip.as_ref().map_or(64., Mask::diameter),
    );
    b.preset.size = size.clamp(0.25, 2048.);
    let d = &mut b.preset.dynamics;
    d.spacing = percent(source.spacing_pct, 0.13).max(0.01);
    d.aspect = percent(
        source
            .shape_roundness_pct
            .or_else(|| geom.and_then(|g| g.roundness_pct)),
        1.,
    )
    .max(0.05);
    d.angle = -finite(
        source
            .shape_angle_deg
            .or_else(|| geom.and_then(|g| g.angle_deg)),
        0.,
    ) % 360.;
    d.hardness = percent(geom.and_then(|g| g.hardness_pct), 1.);
    if let Some(control) = source.pressure_size_control {
        d.min_size = if control == 2 {
            percent(source.minimum_diameter_pct, 0.)
        } else {
            1.
        };
    }
    if source.pressure_opacity_control == Some(2) {
        d.opacity_pressure = 1. - percent(source.minimum_opacity_pct, 0.)
    }
    if source.flow_control == Some(2) {
        b.mapping.flow_pressure = 1. - percent(source.minimum_flow_pct, 0.)
    }
    d.tilt = source.angle_control == Some(3) || source.brush_projection;
    d.build_up = source.buildup;
    if let Some(tool) = &source.tool_options {
        b.preset.opacity = (255. * percent(tool.opacity_pct.map(f64::from), 1.))
            .round()
            .max(1.) as u8;
        d.flow = percent(tool.flow_pct.map(f64::from), 1.).max(0.01);
        if tool.smoothing == Some(true) {
            d.stabilizer = percent(tool.smoothing_pct, 0.)
        }
        if tool.tool == "MixB" {
            d.nib = Nib::Water;
            b.preset.tool = Tool::Water
        }
    }
    let m = &mut b.mapping;
    m.size_jitter = percent(source.size_jitter_pct, 0.);
    m.angle_jitter = percent(source.angle_jitter_pct, 0.);
    let m = &mut m.controls;
    m.follow = source.angle_control == Some(6);
    m.reverse_x = source.tip_flip_x.unwrap_or(false);
    m.reverse_y = source.tip_flip_y.unwrap_or(false);
    m.grain_depth = percent(source.texture_depth_pct, 1.);
    m.grain_scale = (finite(source.texture_scale_pct, 100.) * 0.01).clamp(0.01, 100.);
    m.invert_grain = source.texture_invert.unwrap_or(false);
    if let Some(id) = &source.texture_pattern_id {
        b.grain = grains.get(id).cloned();
        b.partial = b.grain.is_none();
    }
    b.partial |= source.use_dual_brush
        || source.use_color_dynamics
        || source.wet_edges
        || size > 2048.
        || source.scatter_amount_pct.is_some_and(|x| x > 0.)
        || source.spacing_pct.is_some_and(|x| x > 100.);
    b.shapes = tip.into_iter().collect();
    b
}

pub(super) fn decode(bytes: &[u8], fallback: &str) -> Result<BrushPack> {
    let mut parser =
        parse_abr_all_deferred_without_patterns(bytes).map_err(|_| BrushIssue::Invalid)?;
    if parser.pack.preset_count.max(parser.pack.brushes.len()) > MAX_PRESETS {
        return Err(BrushIssue::TooLarge);
    }
    let mut grains = HashMap::new();
    if parser
        .pack
        .brushes
        .iter()
        .map(|b| &b.descriptor)
        .chain(parser.pack.computed_presets.iter().map(|b| &b.descriptor))
        .any(|d| d.texture_pattern_id.is_some())
    {
        if parser.up_front_decoded_len() > MAX_BITMAPS {
            return Err(BrushIssue::TooLarge);
        }
        parser = parse_abr_deferred(bytes).map_err(|_| BrushIssue::Invalid)?;
        let mut used = 0;
        for p in parser.pack.patterns.drain(..) {
            used += p.gray.len();
            if used > MAX_BITMAPS {
                return Err(BrushIssue::TooLarge);
            }
            if let Ok(m) = Mask::new(p.width as usize, p.height as usize, p.gray) {
                grains.insert(p.id, m);
            }
        }
    }
    let pack = &parser.pack;
    let name = |s: &str, i: usize| {
        if s.trim().is_empty() {
            format!("{fallback} · {}", i + 1)
        } else {
            s.to_owned()
        }
    };
    let mut entries = vec![];
    let mut used = 0;
    for (i, s) in pack.brushes.iter().enumerate() {
        let w = s.tip.width as usize;
        let h = s.tip.height as usize;
        Mask::check(w, h)?;
        used += w * h;
        if used > MAX_BITMAPS {
            return Err(BrushIssue::TooLarge);
        }
        let Ok(t) = parser.decode_tip(i) else {
            continue;
        };
        let pixels = match t.depth {
            8 => t.data,
            16 => t.data.as_chunks::<2>().0.iter().map(|p| p[0]).collect(),
            _ => continue,
        };
        if pixels.iter().all(|p| *p == 0) {
            continue;
        }
        let tip = Mask::new(w, h, pixels)?;
        let pos = s.preset_index.unwrap_or(i);
        let b = preset(&name(&s.name, pos), &s.descriptor, Some(tip), &grains);
        entries.push((pos, b));
    }
    for c in &pack.computed_presets {
        let pos = c.preset_index.unwrap_or(entries.len());
        entries.push((
            pos,
            preset(&name(&c.name, pos), &c.descriptor, None, &grains),
        ));
    }
    entries.sort_by_key(|(order, _)| *order);
    let skipped = pack
        .preset_count
        .max(pack.sampled_brushes.len())
        .saturating_sub(entries.len());
    let mut out = BrushPack {
        skipped,
        ..Default::default()
    };
    for (_, b) in entries {
        out.push(b)?
    }
    Ok(out)
}
