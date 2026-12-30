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
    tips: &HashMap<String, Mask>,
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
    b.shapes = tip.into_iter().collect();
    use BrushNotice::*;
    let positive = |x: Option<f64>| x.is_some_and(|v| v > 0.);
    let tool = source.tool_options.as_ref();
    for (condition, notice) in [
        (b.partial, Texture),
        (source.use_color_dynamics, Colour),
        (source.wet_edges, Wet),
        (!(0.25..=2048.).contains(&size), Size),
        (
            positive(source.scatter_amount_pct) || positive(source.count_jitter_pct),
            Scatter,
        ),
        (
            source
                .spacing_pct
                .is_some_and(|x| !(1.0..=100.).contains(&x)),
            Spacing,
        ),
        (
            tool.is_some_and(|t| t.tool == "MixB")
                || positive(source.mix_jitter_pct)
                || positive(source.wetness_jitter_pct),
            Mixer,
        ),
        (positive(source.opacity_jitter_pct), Opacity),
        (positive(source.flow_jitter_pct), Flow),
        (source.use_brush_pose || source.brush_projection, Pose),
        (
            positive(source.roundness_jitter_pct) || source.roundness_control.unwrap_or(0) != 0,
            Roundness,
        ),
        (source.noise, Noise),
        (
            source.flip_x_jitter == Some(true) || source.flip_y_jitter == Some(true),
            Flip,
        ),
        (
            tool.and_then(|t| t.blend_mode.as_deref())
                .is_some_and(|m| !matches!(m, "Nrml" | "normal")),
            Blend,
        ),
        (
            positive(source.texture_depth_jitter_pct)
                || source.texture_depth_control.unwrap_or(0) != 0
                || source.texture_blend_mode.is_some(),
            TextureDynamics,
        ),
        (
            [
                source.flow_control,
                source.pressure_opacity_control,
                source.pressure_size_control,
            ]
            .into_iter()
            .flatten()
            .any(|c| !matches!(c, 0 | 2))
                || !matches!(source.angle_control.unwrap_or(0), 0 | 6),
            Control,
        ),
    ] {
        if condition {
            b.mapping.notices.push(notice);
        }
    }
    if source.use_dual_brush {
        if let Some(dual) = source.dual.as_ref()
            && let Some(mask) = dual
                .uuid
                .as_ref()
                .and_then(|id| tips.get(id))
                .cloned()
                .or_else(|| {
                    dual.computed
                        .as_ref()
                        .and_then(|g| computed_tip(g.hardness_pct))
                })
        {
            if b.shapes.is_empty() {
                b.shapes
                    .push(computed_tip(Some(100.)).expect("fixed dimensions"));
            }
            let geom = dual.computed.as_ref();
            let scale = finite(
                dual.diameter_px
                    .or_else(|| geom.and_then(|g| g.diameter_px)),
                size,
            ) / b.preset.size;
            b.mapping.controls.dual_scale = scale.clamp(0.05, 10.);
            b.mapping.controls.dual_angle = (-finite(
                dual.shape_angle_deg
                    .or_else(|| geom.and_then(|g| g.angle_deg)),
                0.,
            ) - b.preset.dynamics.angle)
                % 360.;
            b.mapping.secondary = Some(dual::Geometry {
                aspect: percent(
                    dual.shape_roundness_pct
                        .or_else(|| geom.and_then(|g| g.roundness_pct)),
                    1.,
                )
                .max(0.05),
                flip_x: dual.tip_flip_x.unwrap_or(false) ^ dual.flip.unwrap_or(false),
                flip_y: dual.tip_flip_y.unwrap_or(false),
            });
            b.secondary = Some(mask);
            b.mapping.notices.push(DualMultiply);
            if dual
                .blend_mode
                .as_deref()
                .is_some_and(|m| !matches!(m, "Mltp" | "multiply"))
                && !b.mapping.notices.contains(&Blend)
            {
                b.mapping.notices.push(Blend);
            }
            if dual.use_scatter {
                b.mapping.notices.push(DualScatter);
            }
        } else {
            b.mapping.notices.push(DualMissing);
        }
    }
    b.partial = !b.mapping.notices.is_empty();
    b
}

fn computed_tip(hardness: Option<f64>) -> Option<Mask> {
    let softness = (1. - percent(hardness, 1.)).max(1. / 128.);
    let data = (0..256 * 256)
        .map(|i| {
            let dx = (i % 256) as f32 - 127.5;
            let dy = (i / 256) as f32 - 127.5;
            let t = ((1. - dx.hypot(dy) / 128.) / softness).clamp(0., 1.);
            (255. * t * t * (3. - 2. * t)).round() as u8
        })
        .collect();
    Mask::new(256, 256, data).ok()
}

pub(super) fn decode(bytes: &[u8], fallback: &str) -> Result<BrushPack> {
    let mut parser =
        parse_abr_all_deferred_without_patterns(bytes).map_err(|_| BrushIssue::Invalid)?;
    if parser.pack.preset_count.max(parser.pack.brushes.len()) > MAX_PRESETS {
        return Err(BrushIssue::TooLarge);
    }
    let mut grains = HashMap::new();
    let mut dual_ids = std::collections::HashSet::new();
    let mut patterns = false;
    for d in parser
        .pack
        .brushes
        .iter()
        .map(|b| &b.descriptor)
        .chain(parser.pack.computed_presets.iter().map(|b| &b.descriptor))
    {
        patterns |= d.texture_pattern_id.is_some();
        if let Some(id) = d.dual.as_ref().and_then(|d| d.uuid.as_ref()) {
            dual_ids.insert(id.clone());
        }
    }
    if patterns || !dual_ids.is_empty() {
        if parser.up_front_decoded_len() > MAX_BITMAPS {
            return Err(BrushIssue::TooLarge);
        }
        parser = if patterns {
            parse_abr_deferred(bytes)
        } else {
            brushkit_abr::parse_abr_deferred_without_patterns(bytes)
        }
        .map_err(|_| BrushIssue::Invalid)?;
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
    let mut tips = HashMap::new();
    for (id, tip) in pack.brushes.iter().map(|b| (&b.uuid, &b.tip)).chain(
        pack.dropped_tip_details
            .iter()
            .map(|d| (&d.uuid, &d.bitmap)),
    ) {
        let Some(id) = id else { continue };
        if !dual_ids.contains(id) || tips.contains_key(id) || tip.data.is_empty() {
            continue;
        }
        let (w, h) = (tip.width as usize, tip.height as usize);
        if Mask::check(w, h).is_err() {
            continue;
        }
        let bytes = match tip.depth {
            8 => tip.data.clone(),
            16 => tip.data.chunks_exact(2).map(|p| p[0]).collect(),
            _ => continue,
        };
        if bytes.iter().any(|&x| x != 0) {
            tips.insert(id.clone(), Mask::new(w, h, bytes)?);
        }
    }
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
        let b = preset(
            &name(&s.name, pos),
            &s.descriptor,
            Some(tip),
            &grains,
            &tips,
        );
        used += b.memory() - w * h;
        if used > MAX_BITMAPS {
            return Err(BrushIssue::TooLarge);
        }
        entries.push((pos, b));
    }
    for c in &pack.computed_presets {
        let pos = c.preset_index.unwrap_or(entries.len());
        let b = preset(&name(&c.name, pos), &c.descriptor, None, &grains, &tips);
        used += b.memory();
        if used > MAX_BITMAPS {
            return Err(BrushIssue::TooLarge);
        }
        entries.push((pos, b));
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

#[test]
fn dual_tip_descriptor_restores_mask_and_reports_missing_features() {
    let source = BrushDescriptor {
        dual: Some(brushkit_abr::DualBrush {
            uuid: Some("bars".into()),
            use_scatter: true,
            diameter_px: Some(24.),
            ..Default::default()
        }),
        use_dual_brush: true,
        wet_edges: true,
        diameter_px: Some(48.),
        ..Default::default()
    };
    let mask = Mask::new(4, 4, vec![255; 16]).unwrap();
    let read = |tips: &HashMap<String, Mask>| {
        preset("Dual", &source, Some(mask.clone()), &HashMap::new(), tips)
    };
    let missing = read(&HashMap::new());
    assert!(!missing.has_secondary());
    assert!(missing.notices().contains(&BrushNotice::DualMissing));
    let valid = read(&HashMap::from([("bars".into(), mask.clone())]));
    assert!(valid.has_secondary() && valid.partial);
    assert_eq!(valid.controls().dual_scale, 0.5);
    for issue in [
        BrushNotice::DualScatter,
        BrushNotice::DualMultiply,
        BrushNotice::Wet,
    ] {
        assert!(valid.notices().contains(&issue));
    }
    assert_ne!(valid.preview(), missing.preview());
}
