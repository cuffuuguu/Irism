//! An existing CLIP layer can contain several independent captions. Expose
//! only a disjoint, verified first frame. The other blocks remain opaque to
//! our editor: neither their records nor their glyph caches are rewritten.
use super::*;
use csp_format::{
    RgbaImage,
    offscreen::{Parameter, PixelKind, encode},
};

fn array(mut data: &[u8]) -> Option<Vec<&[u8]>> {
    if data.len() > 2 * 1024 * 1024 {
        return None;
    }
    let mut parts = Vec::new();
    while !data.is_empty() {
        if parts.len() >= 64 {
            return None;
        }
        let len = integer(data.get(..4)?)? as usize;
        if !(1..=128 * 1024).contains(&len) {
            return None;
        }
        parts.push(data[4..].get(..len)?);
        data = &data[4 + len..];
    }
    Some(parts)
}

fn exclusive(file: &Clip, key: i64, layer: i64) -> bool {
    file.database()
        .query_row(
            "SELECT COUNT(*)=1 FROM Offscreen o WHERE o.MainId=?1 AND o.LayerId=?2
        AND NOT EXISTS (SELECT 1 FROM MipmapInfo WHERE Offscreen=?1)
        AND NOT EXISTS (SELECT 1 FROM LayerThumbnail WHERE ThumbnailOffscreen=?1)
        AND length(o.BlockData)>0
        AND NOT EXISTS (SELECT 1 FROM Offscreen b WHERE b.MainId<>?1
            AND CAST(b.BlockData AS BLOB)=CAST(o.BlockData AS BLOB))",
            rusqlite::params![key, layer],
            |r| r.get::<_, bool>(0),
        )
        .unwrap_or(false)
}

pub(super) fn checked(
    file: &Clip,
    src: &Original,
    layer: &Layer,
    [w, h]: [usize; 2],
    dpi: u16,
) -> Option<(Lettering, usize)> {
    let row = &src.row;
    let strings = array(row.blob("TextLayerStringArray")?)?;
    let attrs = array(row.blob("TextLayerAttributesArray")?)?;
    let auxiliaries = array(row.blob("TextLayerAddAttributesV01")?)?;
    if strings.is_empty()
        || strings.len() != attrs.len()
        || attrs.len() + 1 != auxiliaries.len()
        || strings.iter().any(|s| std::str::from_utf8(s).is_err())
    {
        return None;
    }
    let data = row.blob("TextLayerString")?;
    std::str::from_utf8(data).ok()?;
    let mut selected = None;
    let mut frames: Vec<[u32; 4]> = Vec::new();
    let mut boxes: Vec<[u32; 4]> = Vec::new();
    let mut seen = BTreeSet::new();
    let mut remaining = crate::TEXT_PIXELS;
    let mut observed = 0usize;
    let mut bounds = [w, h, 0, 0];
    for (i, raw) in std::iter::once(row.blob("TextLayerAttributes")?)
        .chain(attrs)
        .enumerate()
    {
        let a = Attributes::parse(raw).ok()?;
        let aux = Attributes::parse(auxiliaries[i]).ok()?;
        for part in [&a, &aux] {
            let mut records = BTreeSet::new();
            if part.records.iter().any(|r| !records.insert(r.id)) || part.balloon().is_some() {
                return None;
            }
        }
        for id in [
            ids::BBOX,
            ids::QUAD,
            ids::BLOCK_SIZE,
            ids::RENDER_OFFSCREEN,
            72,
            73,
        ] {
            if a.get(id) != aux.get(id) {
                return None;
            }
        }
        let key = i64::from(a.render_offscreen()?);
        if key <= 0 || !seen.insert(key) || !exclusive(file, key, src.main_id) {
            return None;
        }
        let glyph = file.offscreen(key).ok()??;
        let p = glyph.parameter;
        if glyph.data.is_none()
            || !crate::shape_ok(p.width as usize, p.height as usize)
            || p != Parameter::new(PixelKind::Color, p.width, p.height)
            || glyph
                .attribute
                .init_color()
                .is_some_and(|c| c.do_initialize && c.alpha as u8 != 0)
        {
            return None;
        }
        remaining = remaining.checked_sub(p.width as usize * p.height as usize)?;
        let [l, t, r, b] = a.bbox()?;
        let [dx, dy] = cache_shift(&a, [p.width, p.height])?;
        let x = u32::try_from(src.offset.0.checked_add(i64::from(l) + dx)?).ok()?;
        let y = u32::try_from(src.offset.1.checked_add(i64::from(t) + dy)?).ok()?;
        let right = x.checked_add(p.width)?;
        let bottom = y.checked_add(p.height)?;
        if right as usize > w
            || bottom as usize > h
            || boxes
                .iter()
                .any(|&[u, v, a, b]| x < a && y < b && u < right && v < bottom)
        {
            return None;
        }
        let rect = [x, y, right, bottom];
        boxes.push(rect);
        let candidate = if selected.is_none() && dx == 0 && dy == 0 && a.get(34) == aux.get(34) {
            let word = if i == 0 { data } else { strings[i - 1] };
            source(src, dpi, Some((word, raw, auxiliaries[i]))).filter(|(text, _, _, matrix)| {
                *matrix == glam::DMat3::IDENTITY && !text.content.contains(['\r', '\n', '\t'])
            })
        } else {
            None
        };
        let eligible = candidate.is_some();
        if let Some((text, _, _, _)) = candidate {
            let bw = u32::try_from(r.checked_sub(l)?).ok()?;
            let bh = u32::try_from(b.checked_sub(t)?).ok()?;
            if bw > p.width || bh > p.height {
                return None;
            }
            selected = Some((i, text));
            frames.push([x, y, x + bw, y + bh]);
        } else {
            frames.push(rect);
        }
        let rgba = glyph.to_rgba().ok()?;
        let start = observed;
        for (j, px) in rgba.pixels.chunks_exact(4).enumerate() {
            let xx = x as usize + j % p.width as usize;
            let yy = y as usize + j / p.width as usize;
            let actual = layer.tiles.read(w.div_ceil(SIDE), xx, yy, 0);
            if px[3] == 0 {
                if actual != [0; 4] {
                    return None;
                }
                continue;
            }
            if actual.as_slice() != px {
                return None;
            }
            observed += 1;
            if eligible {
                bounds[0] = bounds[0].min(xx);
                bounds[1] = bounds[1].min(yy);
                bounds[2] = bounds[2].max(xx + 1);
                bounds[3] = bounds[3].max(yy + 1);
            }
        }
        if observed == start {
            return None;
        }
    }
    let visible = layer
        .tiles
        .values()
        .map(|tile| tile.chunks_exact(4).filter(|p| p[3] > 0).count())
        .sum::<usize>();
    if observed != visible {
        return None;
    }
    let (index, text) = selected?;
    frames.swap(index, 0);
    Some((
        Lettering::from_psd_text(text, [w, h], bounds.map(|v| v as f32))?
            .with_clip_frames(frames)?,
        index,
    ))
}

pub(super) fn verify_edit(
    file: &Clip,
    src: &Original,
    old: &Layer,
    next: &Layer,
    dpi: u16,
) -> Option<usize> {
    let w = file.canvas.width_px as usize;
    let h = file.canvas.height_px as usize;
    let (current, index) = checked(file, src, old, [w, h], dpi)?;
    let edited = next.extra.lettering.as_ref()?;
    if old.extra.lettering.as_ref() != Some(&current)
        || current.partial_text_frame() != edited.partial_text_frame()
    {
        return None;
    }
    let [x, y, r, b] = current.partial_text_frame()?.map(|v| v as usize);
    // Even if a caller bypasses the UI, a sibling cannot be painted over.
    let mut expected = old.tiles.clone();
    let cols = w.div_ceil(SIDE);
    for j in y..b {
        for i in x..r {
            expected.set(cols, i, j, next.tiles.read(cols, i, j, 0), 0);
        }
    }
    expected.retain(|_, tile| tile.iter().any(|&x| x != 0));
    if expected != next.tiles {
        return None;
    }
    Some(index)
}

// Preserve the original ordering. The first two arrays start at block 1,
// whereas the auxiliary array starts at block 0.
pub(super) fn block(src: &Original, i: usize) -> Option<(&[u8], &[u8], &[u8])> {
    let get = |key: &str, arr: &str| {
        if i == 0 {
            src.row.blob(key)
        } else {
            array(src.row.blob(arr)?)?.get(i - 1).copied()
        }
    };
    Some((
        get("TextLayerString", "TextLayerStringArray")?,
        get("TextLayerAttributes", "TextLayerAttributesArray")?,
        array(src.row.blob("TextLayerAddAttributesV01")?)?
            .get(i)
            .copied()?,
    ))
}

pub(super) fn merge_records(
    src: &Original,
    index: usize,
    edits: &mut [(&str, Value)],
) -> Option<()> {
    for (name, value) in edits {
        let (key, slot) = match *name {
            "TextLayerString" if index > 0 => ("TextLayerStringArray", index - 1),
            "TextLayerAttributes" if index > 0 => ("TextLayerAttributesArray", index - 1),
            "TextLayerAddAttributesV01" => ("TextLayerAddAttributesV01", index),
            _ if index == 0 => continue,
            _ => return None,
        };
        let Value::Blob(bytes) = value else {
            return None;
        };
        let mut fields = array(src.row.blob(key)?)?;
        *fields.get_mut(slot)? = if key == "TextLayerAddAttributesV01" {
            let part = array(bytes)?;
            if part.len() != 1 {
                return None;
            }
            part[0]
        } else {
            bytes.as_slice()
        };
        *name = key;
        *value = Value::Blob(join_array(&fields));
    }
    Some(())
}

pub(super) fn write_glyph(
    file: &mut Clip,
    layer_id: i64,
    attrs: &Attributes,
    layer: &Layer,
) -> io::Result<()> {
    let key = i64::from(attrs.render_offscreen().ok_or_else(unsupported)?);
    if !exclusive(file, key, layer_id) {
        return Err(unsupported());
    }
    let off = file.offscreen(key).map_err(err)?.ok_or_else(unsupported)?;
    let p = off.parameter;
    let [x, y, _, _] = layer
        .extra
        .lettering
        .as_ref()
        .and_then(Lettering::partial_text_frame)
        .ok_or_else(unsupported)?;
    let cols = (file.canvas.width_px as usize).div_ceil(SIDE);
    let mut image = RgbaImage::try_new(p.width, p.height).map_err(err)?;
    for (j, px) in image.pixels.chunks_exact_mut(4).enumerate() {
        let tx = x as usize + j % p.width as usize;
        let ty = y as usize + j / p.width as usize;
        px.copy_from_slice(&layer.tiles.read(cols, tx, ty, 0));
    }
    let data = encode(&p, Some(&image), None).map_err(err)?;
    let mut attribute = off.attribute;
    attribute.set_block_sizes(&data.record_sizes());
    file.set_offscreen(key, &attribute, Some(&data))
        .map_err(err)?;
    let saved = file.offscreen(key).map_err(err)?.ok_or_else(unsupported)?;
    if saved.to_rgba().map_err(err)?.pixels != image.pixels {
        return Err(unsupported());
    }
    Ok(())
}
