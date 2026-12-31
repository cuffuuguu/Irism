//! Edits to an imported vector object's geometry and line weight. Work on
//! the original records, not a new copy of every brush and point.
use super::*;
use std::borrow::Cow;

/// Match from both ends so equal coordinates cannot silently exchange
/// private brush or stamp attributes. Linear even on long repeated runs.
fn aligned<T: PartialEq>(a: &[T], b: &[T]) -> Option<Vec<usize>> {
    let mut keep = Vec::with_capacity(b.len());
    let mut start = 0;
    for wanted in b {
        let found = a[start..].iter().position(|p| p == wanted)? + start;
        keep.push(found);
        start = found + 1;
    }
    let mut end = a.len();
    for (wanted, found) in b.iter().zip(&keep).rev() {
        let latest = a[..end].iter().rposition(|p| p == wanted)?;
        if latest != *found {
            return None;
        }
        end = latest;
    }
    Some(keep)
}

pub(super) fn remove_paths(
    data: &mut VectorData,
    a: &VectorDrawing,
    b: &VectorDrawing,
) -> io::Result<()> {
    let keep = aligned(&a.paths, &b.paths).ok_or_else(unsupported)?;
    let mut indices = keep.into_iter().peekable();
    let mut current = 0;
    data.objects.retain(|_| {
        let retain = indices.peek() == Some(&current);
        current += 1;
        if retain {
            indices.next();
        }
        retain
    });
    Ok(())
}

/// Change only known straight polyline records. Keep all original stamp
/// data where the next segment is unaltered. Curve handles and authored
/// corners must not be invented from two end points.
fn topology<'a>(
    obj: &mut VectorObject,
    offset: (i64, i64),
    old: &'a VectorPath,
    new: &VectorPath,
) -> Option<(Cow<'a, VectorPath>, Vec<bool>)> {
    if old.nodes.len() == new.nodes.len() {
        return Some((Cow::Borrowed(old), vec![]));
    }
    let looping = obj.flags() == 0x111;
    if old.color != new.color
        || obj.header_size() != 92
        || obj.point_size != 88
        || !matches!(obj.flags(), 0x11 | 0x111)
        || (looping && (new.nodes.len() < 4 || new.nodes.first() != new.nodes.last()))
        || (0..obj.points.len()).any(|i| {
            obj.point(i)
                .is_none_or(|pt| pt.flags != u32::from(looping || i + 1 < obj.points.len()))
        })
    {
        return None;
    }
    // The editor repeats the first point at the end. CSP stores it once.
    let a = &old.nodes[..old.nodes.len() - usize::from(looping)];
    let b = &new.nodes[..new.nodes.len() - usize::from(looping)];
    if a.len() != obj.points.len() {
        return None;
    }
    let mut from = vec![None; b.len()];
    if a.len() < b.len() {
        for (i, target) in aligned(b, a)?.into_iter().enumerate() {
            from[target] = Some(i);
        }
        if from[0].is_none() || (!looping && from[b.len() - 1].is_none()) {
            return None;
        }
    } else {
        for (i, source) in aligned(a, b)?.into_iter().enumerate() {
            from[i] = Some(source);
        }
    }
    let mut adjusted = new.clone();
    let mut changed = Vec::with_capacity(b.len());
    let mut points = Vec::with_capacity(b.len());
    let next = |i: usize, n: usize| {
        if i + 1 < n {
            Some(i + 1)
        } else {
            looping.then_some(0)
        }
    };
    let coords = |p: VectorNode| {
        (
            f64::from(p.point[0]) - offset.0 as f64,
            f64::from(p.point[1]) - offset.1 as f64,
            1.,
        )
    };
    for (i, source) in from.iter().enumerate() {
        let successor = next(i, b.len());
        if let Some(j) = *source {
            let mut raw = obj.points[j].clone();
            let same = match (successor, next(j, a.len())) {
                (Some(k), Some(l)) => from[k] == Some(l),
                (None, None) => true,
                _ => false,
            };
            if !same {
                raw[32..36].copy_from_slice(&u32::from(successor.is_some()).to_be_bytes());
            }
            points.push(raw);
            changed.push(!same);
        } else {
            let segment = NewVectorLine {
                points: vec![coords(b[i]), coords(b[successor?])],
                width_px: obj.brush_size()? * 2.,
                closed: false,
            };
            let generated = VectorObject::new_line(&segment, obj.brush_style()?)?;
            points.push(generated.points.into_iter().next()?);
            changed.push(true);
            adjusted.nodes[i].width = segment.width_px as f32;
        }
    }
    obj.points = points;
    obj.header[16..20].copy_from_slice(&(obj.points.len() as u32).to_be_bytes());
    Some((Cow::Owned(adjusted), changed))
}

/// Re-encoding width as pressure is safe only when pressure cannot also
/// drive flow, texture, angle or another brush property. Check the actual
/// source brush row rather than the visual approximation alone.
pub(super) fn supports_pressure_edit(file: &Clip, id: u32) -> bool {
    use csp_format::database::SqlValue;
    let Ok(Some(row)) = file.row("BrushStyle", i64::from(id)) else {
        return false;
    };
    for (key, value) in row.iter() {
        if !key.contains("Effector") {
            continue;
        }
        let flags = match value {
            SqlValue::Null => continue,
            SqlValue::Integer(v) => *v as u32,
            SqlValue::Blob(v) if v.len() >= 4 => u32::from_be_bytes(v[..4].try_into().unwrap()),
            _ => return false,
        };
        if key == "SizeEffector" {
            if !matches!(flags, 0 | 1 | 0x10 | 0x11) {
                return false;
            }
        } else if flags & 0x10 != 0 {
            return false;
        }
    }
    true
}

/// Grow existing spatial boxes rather than replacing a shaped tip's
/// coverage with a narrower round endpoint. Never shrink original extents.
fn expand(data: &mut [u8], pad: i32) -> Option<()> {
    for (i, word) in data.chunks_exact_mut(4).enumerate() {
        let value = i32::from_be_bytes((&*word).try_into().ok()?);
        let result = value.checked_add(if i < 2 { -pad } else { pad })?;
        word.copy_from_slice(&result.to_be_bytes());
    }
    Some(())
}

pub(super) fn edit(
    file: &mut Clip,
    obj: &mut VectorObject,
    offset: (i64, i64),
    old: &VectorPath,
    new: &VectorPath,
) -> io::Result<()> {
    if new.nodes.len() > old.nodes.len()
        && !supports_pressure_edit(file, obj.brush_style().ok_or_else(unsupported)?)
    {
        return Err(unsupported());
    }
    let (old, changed) = topology(obj, offset, old, new).ok_or_else(unsupported)?;
    reposition(obj, offset, &old, new, &changed).ok_or_else(unsupported)?;
    if old
        .nodes
        .iter()
        .zip(&new.nodes)
        .all(|(a, b)| a.width == b.width)
    {
        return Ok(());
    }
    let radius = obj.brush_size().ok_or_else(unsupported)?;
    let ratio = f64::from(new.nodes[0].width) / f64::from(old.nodes[0].width);
    let uniform = old
        .nodes
        .iter()
        .zip(&new.nodes)
        .all(|(a, b)| (f64::from(a.width) * ratio) as f32 == b.width);
    let next = if uniform {
        radius * ratio
    } else {
        let base = obj.brush_style().ok_or_else(unsupported)?;
        if !supports_pressure_edit(file, base) {
            return Err(unsupported());
        }
        let style = file.pressure_brush_style(base).map_err(err)?;
        let at = if obj.header_size() == 88 { 72 } else { 76 };
        obj.header[at..at + 4].copy_from_slice(&style.to_be_bytes());
        let width = new.nodes.iter().map(|n| n.width).fold(0.0_f32, f32::max);
        let diameter = (width.ceil() as u32).next_power_of_two() as f32;
        for (pt, n) in obj.points.iter_mut().zip(&new.nodes) {
            pt[36..40].copy_from_slice(&(n.width / diameter).to_be_bytes());
        }
        f64::from(diameter) * 0.5
    };
    if !(0.005..=2048.0).contains(&next) {
        return Err(unsupported());
    }
    obj.set_brush_size(next);
    let growth = (next - radius).max(0.).ceil() as i32;
    if growth > 0 {
        expand(&mut obj.header[24..40], growth).ok_or_else(unsupported)?;
        for p in &mut obj.points {
            expand(&mut p[16..32], growth).ok_or_else(unsupported)?;
        }
    }
    Ok(())
}
