//! A CSP vector is not the layer's render mipmap. Retain the original
//! per-stamp payload when editing positions and leave unrecognised shapes to
//! the normal appearance-only import path.
use super::*;
use crate::exchange::unsupported;
use csp_format::{
    database::value_as_text,
    stroke,
    vector::{VectorData, VectorObject},
    vector_build::NewVectorLine,
};
use std::sync::Arc;
mod editing;

/// A layer may also reference a ruler, fills, bubbles or several object
/// lists. Never accidentally import the ruler as the artist's ink.
fn records(file: &Clip, src: &csp_format::Layer) -> Option<(String, VectorData)> {
    let index = src.row.int("VectorNormalStrokeIndex");
    if index <= 0
        || src.kind != LayerKind::Vector
        || src.row.int("VectorNormalFillIndex") != 0
        || src.row.int("VectorNormalBalloonIndex") != 0
        || src.row.int("VectorNormalType") != 0
    {
        return None;
    }
    let row = file.row("VectorObjectList", index).ok()??;
    if row.int("LayerId") != src.main_id
        || row.int("CanvasId") != file.canvas.main_id
        || src.offset.0.unsigned_abs() > 1_000_000
        || src.offset.1.unsigned_abs() > 1_000_000
    {
        return None;
    }
    let key = value_as_text(row.get("VectorData")?)?;
    let bytes = file.external(&key)?;
    // Check the counts before VectorData::parse allocates per-point buffers.
    if bytes.len() < 8 || bytes.len() > 16 * 1024 * 1024 {
        return None;
    }
    let word = |b: &[u8]| u32::from_be_bytes(b[..4].try_into().unwrap()) as usize;
    if word(bytes) != 0 || word(&bytes[4..]) != bytes.len() - 8 {
        return None;
    }
    let mut body = &bytes[8..];
    let (mut nodes, mut paths) = (0usize, 0usize);
    while !body.is_empty() {
        if body.len() < 24 {
            return None;
        }
        let (size, stride, n) = (word(body), word(&body[8..]), word(&body[16..]));
        if !matches!(size, 88 | 92) || !matches!(stride, 88 | 104) || !(2..=MAX_POINTS).contains(&n)
        {
            return None;
        }
        nodes += n;
        paths += 1;
        if nodes > 131_072 || paths > 4096 {
            return None;
        }
        body = body.get(size + n * stride..)?;
    }
    if paths == 0 {
        return None;
    }
    Some((key, VectorData::parse(bytes).ok()?))
}

fn closed(obj: &VectorObject) -> bool {
    // 92-byte straight polylines may use 0x100, where a freehand object
    // uses 0x1000. Only a closed polyline has a segment leaving its last
    // vertex.
    obj.is_closed()
        || (obj.header_size() == 92
            && obj.flags() & 0x100 != 0
            && obj
                .point(obj.points.len() - 1)
                .is_some_and(|p| p.flags & 1 != 0))
}
fn path(obj: &VectorObject, offset: (i64, i64), brush: &stroke::Brush) -> Option<VectorPath> {
    let diameter = obj.brush_size()? * 2.;
    let opacity = obj.opacity();
    if !diameter.is_finite()
        || !(0.01..=4096.).contains(&diameter)
        || !(0.0..=1.0).contains(&opacity)
    {
        return None;
    }
    let [r, g, b] = obj.main_color();
    let alpha = (opacity * 255.).round() as u8;
    let mut nodes = Vec::with_capacity(obj.points.len() + 1);
    for i in 0..obj.points.len() {
        let pt = obj.point(i)?;
        let pressure = f64::from(pt.values[0]);
        let velocity = if obj.header_size() == 88 {
            f64::from(pt.values[2])
        } else {
            0.
        };
        if !pressure.is_finite() || !velocity.is_finite() {
            return None;
        }
        let width = diameter * brush.size.factor(pressure, velocity);
        if !width.is_finite() {
            return None;
        }
        nodes.push(VectorNode::new(
            (pt.x + offset.0 as f64) as f32,
            (pt.y + offset.1 as f64) as f32,
            width.max(0.01) as f32,
        ));
    }
    if closed(obj) {
        nodes.push(nodes[0]);
    }
    Some(VectorPath {
        nodes,
        color: [r, g, b, alpha],
    })
}

pub(super) fn read(
    file: &Clip,
    src: &csp_format::Layer,
    dst: &mut Layer,
    w: usize,
    h: usize,
) -> bool {
    let Some((_, data)) = records(file, src) else {
        return false;
    };
    let Ok(brushes) = stroke::brushes(file) else {
        return false;
    };
    let mut drawing = VectorDrawing::default();
    for obj in &data.objects {
        let Some(style) = obj.brush_style().and_then(|id| brushes.get(&i64::from(id))) else {
            return false;
        };
        let Some(line) = path(obj, src.offset, style) else {
            return false;
        };
        if closed(obj) {
            drawing.closed_paths.insert(drawing.paths.len());
        }
        if obj.point_size == 104 {
            drawing.curved_paths.insert(drawing.paths.len());
        }
        drawing.paths.push(Arc::new(line));
    }
    if !drawing.valid() {
        return false;
    }
    if dst.tiles.is_empty() {
        let Some(ink) = drawing.render(w, h, None) else {
            return false;
        };
        dst.tiles = ink;
    }
    dst.kind = Kind::Vector;
    Arc::make_mut(&mut dst.extra).vector = Some(drawing);
    true
}

/// A move must also update the spatial index used for hit testing. Keep a
/// conservative segment box including round endcaps and corner miters.
fn reposition(
    obj: &mut VectorObject,
    offset: (i64, i64),
    old: &VectorPath,
    new: &VectorPath,
    changed_segments: &[bool],
) -> Option<()> {
    let n = obj.points.len();
    let looping = closed(obj);
    if old.nodes.len() != n + usize::from(looping)
        || new.nodes.len() != old.nodes.len()
        || new.color != old.color
        || (looping && new.nodes.first() != new.nodes.last())
    {
        return None;
    }
    // An extra control point at +88 describes a curve whose handles are
    // not represented by VectorNode. Only a whole-object move is lossless.
    let delta = |i: usize| {
        let [a, b] = new.nodes[i].point;
        let [x, y] = old.nodes[i].point;
        (f64::from(a) - f64::from(x), f64::from(b) - f64::from(y))
    };
    let (dx, dy) = delta(0);
    if changed_segments.is_empty() && (1..n).all(|i| delta(i) == (dx, dy)) {
        if (dx, dy) != (0., 0.) {
            obj.transform(1., dx, dy);
        }
        return Some(());
    }
    if obj.point_size != 88 {
        return None;
    }
    let mut coords = obj.coordinates();
    for (i, point) in coords.iter_mut().enumerate() {
        let [x, y] = new.nodes[i].point;
        let old = old.nodes[i].point;
        if x != old[0] {
            point.0 = f64::from(x) - offset.0 as f64;
        }
        if y != old[1] {
            point.1 = f64::from(y) - offset.1 as f64;
        }
    }
    let radius = obj.brush_size()?.max(0.5);
    let mut bounds = [i32::MAX, i32::MAX, i32::MIN, i32::MIN];
    for (i, raw) in obj.points.iter_mut().enumerate() {
        let next = if i + 1 < n {
            i + 1
        } else if looping {
            0
        } else {
            i
        };
        if !changed_segments.get(i).copied().unwrap_or(false)
            && delta(i) == (0., 0.)
            && delta(next) == (0., 0.)
        {
            // Untouched stamps can have asymmetric bounds for a custom
            // brush. Preserve those exact records, including the native box.
            for (k, word) in raw[16..32].chunks_exact(4).enumerate() {
                let value = i32::from_be_bytes(word.try_into().ok()?);
                bounds[k] = if k < 2 {
                    bounds[k].min(value)
                } else {
                    bounds[k].max(value)
                };
            }
            continue;
        }
        let (x, y) = coords[i];
        raw[0..8].copy_from_slice(&x.to_be_bytes());
        raw[8..16].copy_from_slice(&y.to_be_bytes());
        let (u, v) = coords[next];
        let pad = radius + 1.;
        let rect = [
            (x.min(u) - pad).floor() as i32,
            (y.min(v) - pad).floor() as i32,
            (x.max(u) + pad).ceil() as i32,
            (y.max(v) + pad).ceil() as i32,
        ];
        for (k, value) in rect.into_iter().enumerate() {
            bounds[k] = if k < 2 {
                bounds[k].min(value)
            } else {
                bounds[k].max(value)
            };
            raw[16 + k * 4..20 + k * 4].copy_from_slice(&value.to_be_bytes());
        }
    }
    obj.set_bbox(bounds);
    Some(())
}

/// Append new centre lines using a compatible style already owned by the
/// document. Never create dummy brush IDs or repurpose a text/frame object.
fn append_paths(
    file: &mut Clip,
    offset: (i64, i64),
    data: &mut VectorData,
    paths: &[Arc<VectorPath>],
) -> io::Result<()> {
    if paths.is_empty() {
        return Ok(());
    }
    let styles = stroke::brushes(file).map_err(err)?;
    let base = data
        .objects
        .iter()
        .filter_map(VectorObject::brush_style)
        .find(|&id| {
            styles.get(&i64::from(id)).is_some_and(|br| {
                br.tip.thickness == 1.0
                    && br.tip.thickness_effector == stroke::Effector::default()
                    && br.opacity == stroke::Effector::default()
                    && br.size.random.is_none()
                    && br.size.velocity.is_none()
                    && editing::supports_pressure_edit(file, id)
            })
        })
        .ok_or_else(unsupported)?;
    let mut pressure_style = None;
    for p in paths {
        let width = p.nodes.iter().map(|v| v.width).fold(0.0_f32, f32::max);
        let variable = width < 1.
            || p.nodes.iter().any(|v| v.width != width)
            || styles[&i64::from(base)].size.pressure.is_some();
        let (diameter, style) = if variable {
            let id = match pressure_style {
                Some(id) => id,
                None => {
                    let id = file.pressure_brush_style(base).map_err(err)?;
                    if id == base && styles[&i64::from(base)].size.pressure.is_none() {
                        return Err(unsupported());
                    }
                    pressure_style = Some(id);
                    id
                }
            };
            // A power-of-two denominator preserves f32 widths exactly through
            // the pressure field. The shared verifier checks every node again.
            ((width.ceil() as u32).next_power_of_two() as f64, id)
        } else {
            (f64::from(width), base)
        };
        let line = NewVectorLine {
            width_px: diameter,
            closed: false,
            points: p
                .nodes
                .iter()
                .map(|node| {
                    (
                        f64::from(node.point[0]) - offset.0 as f64,
                        f64::from(node.point[1]) - offset.1 as f64,
                        f64::from(node.width) / diameter,
                    )
                })
                .collect(),
        };
        let mut item = VectorObject::new_line(&line, style).ok_or_else(unsupported)?;
        for (j, c) in p.color[..3].iter().enumerate() {
            item.header[40 + j * 4..44 + j * 4].fill(*c);
        }
        item.header[64..72].copy_from_slice(&(f64::from(p.color[3]) / 255.).to_be_bytes());
        data.objects.push(item);
    }
    Ok(())
}

pub(super) fn patch(file: &mut Clip, id: i64, before: &Layer, after: &Layer) -> io::Result<()> {
    let src = file.layers.get(id).ok_or_else(unsupported)?;
    let (key, mut data) = records(file, src).ok_or_else(unsupported)?;
    let a = before.extra.vector.as_ref().ok_or_else(unsupported)?;
    let b = after.extra.vector.as_ref().ok_or_else(unsupported)?;
    if !b.valid() || b.paths.is_empty() || data.objects.len() != a.paths.len() {
        return Err(unsupported());
    }
    if file
        .external_references()
        .map_err(err)?
        .iter()
        .filter(|(_, _, value)| value == &key)
        .count()
        != 1
    {
        return Err(unsupported());
    }
    let offset = src.offset;
    // Some CSP 5.2 files also keep an actual colour mipmap. An untouched
    // cache must never be preferred to the newly moved native vector.
    let refresh_cache = src.render_mipmap != 0
        && file
            .mipmap_base(src.render_mipmap)
            .map_err(err)?
            .is_some_and(|off| off.stored_boxes().into_iter().next().is_some());
    if b.paths.len() < a.paths.len() {
        editing::remove_paths(&mut data, a, b)?;
    } else {
        // Do this while the original brush IDs are still available. A width
        // edit below may select a new, pressure-sensitive variant of a style.
        append_paths(file, offset, &mut data, &b.paths[a.paths.len()..])?;
        for ((item, p), q) in data.objects.iter_mut().zip(&a.paths).zip(&b.paths) {
            if p != q {
                editing::edit(file, item, offset, p, q)?;
            }
        }
    }
    file.set_external(&key, data.to_bytes());
    if refresh_cache {
        super::patch::pixels(file, id, &after.tiles, 0)?;
    }
    Ok(())
}
