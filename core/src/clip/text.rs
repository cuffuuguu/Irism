//! CLIP captions retain their CSP raster cache up to the first edit. Only
//! accept a uniform horizontal block, optionally the isolated first one.
//! Unsupported blocks and their auxiliary records stay entirely source-owned.
use super::{Clip, err, patch};
use crate::{
    ComicObject, Kind, Layer, Lettering, SIDE, TEXT_UNITS, TextBlock, exchange::unsupported,
};
use csp_format::{
    Layer as Original, LayerKind, story,
    text::{Attributes, ids, join_array},
};
use rusqlite::types::Value;
use std::{collections::BTreeSet, io, sync::Arc};

const CHAR_RUNS: [u32; 5] = [ids::RUN_FONT_SIZE, 12, 13, 18, 26];
const SELECTION: u32 = 39;

fn integer(raw: &[u8]) -> Option<i32> {
    Some(i32::from_le_bytes(raw.try_into().ok()?))
}

fn attributes(data: &[u8]) -> Option<Attributes> {
    if data.len() > 128 * 1024 {
        return None;
    }
    let attrs = Attributes::parse(data).ok()?;
    let mut seen = BTreeSet::new();
    for r in &attrs.records {
        if !seen.insert(r.id)
            || ((11..=28).contains(&r.id) && !CHAR_RUNS.contains(&r.id) && !r.data.is_empty())
        {
            return None;
        }
    }
    Some(attrs)
}

fn extra(src: &Original) -> Option<Option<Attributes>> {
    let Some(data) = src
        .row
        .blob("TextLayerAddAttributesV01")
        .filter(|a| !a.is_empty())
    else {
        return Some(None);
    };
    // One length-prefixed auxiliary block, with independent, uncounted
    // run records. Never treat it as a second copy of the counted run list.
    let n = integer(data.get(..4)?)? as usize;
    if n != data.len() - 4 {
        return None;
    }
    Some(Some(attributes(data[4..].get(..n)?)?))
}

// With the v5.2 layout flag set, the cached bitmap and the new text
// box may have different sizes. Read the explicit origin in that case.
fn top_inset(attrs: &Attributes, w: i32, h: i32, bw: i32, bh: i32) -> Option<i32> {
    let top = match attrs.get(73).map(integer).unwrap_or(Some(0))? {
        0 if w == bw => bh.checked_sub(h)?,
        1 => {
            let pos = attrs.get(72)?;
            if pos.len() != 8 {
                return None;
            }
            let x = integer(&pos[..4])?;
            let top = integer(&pos[4..])?.checked_neg()?;
            // After native 5.2.2 reflow of a rotated block, origin X can
            // be nonzero. It is NOT another cache offset: bbox + the quad's
            // centred diagonal already place the complete glyph bitmap.
            if x != 0
                && (!(0..=bw).contains(&x)
                    || w != bw
                    || h.checked_add(top)? != bh
                    || rotation::fixed(attrs, [0.; 2], w, h, top).is_none())
            {
                return None;
            }
            top
        }
        _ => return None,
    };
    if !(1..=1_000_000).contains(&bw) || !(1..=1_000_000).contains(&bh) || !(0..bh).contains(&top) {
        return None;
    }
    Some(top)
}

// Reflow requires an unrotated, unscaled text block.
fn inset(attrs: &Attributes, w: i32, h: i32, bw: i32, bh: i32) -> Option<i32> {
    let top = top_inset(attrs, w, h, bw, bh)?;
    let y = top * 100;
    (attrs.quad()? == [0, y, bw * 100, y, bw * 100, bh * 100, 0, bh * 100]).then_some(top)
}

mod multi;
mod rotation;

fn source(
    src: &Original,
    dpi: u16,
    block: Option<(&[u8], &[u8], &[u8])>,
) -> Option<(TextBlock, Attributes, Option<Attributes>, glam::DMat3)> {
    let row = &src.row;
    if src.kind != LayerKind::Text
        || row.truthy("TextLayerStringArray") != block.is_some()
        || row.truthy("TextLayerAttributesArray") != block.is_some()
        || row.truthy("LayerEffectAttached")
        || row.int("TextLayerType") != 0
        || row.int("TextLayerAttributesVersion") > 1
    {
        return None;
    }
    let (raw, body, secondary) = if let Some((s, a, b)) = block {
        (s, a, Some(attributes(b)?))
    } else {
        (
            row.blob("TextLayerString")?,
            row.blob("TextLayerAttributes")?,
            extra(src)?,
        )
    };
    if raw.len() > TEXT_UNITS * 4 {
        return None;
    }
    let content = std::str::from_utf8(raw).ok()?;
    let units = content.encode_utf16().count();
    let attrs = attributes(body)?;
    for &key in &CHAR_RUNS {
        let run = attrs.get(key)?;
        // In the font lane CSP includes its two range fields in the stored
        // span size. The other lanes count only the style payload.
        let header = if key == ids::RUN_FONT_SIZE { 8 } else { 16 };
        if run.len() < 16
            || integer(&run[..4])? != 1
            || integer(&run[4..8])? != 0
            || integer(&run[8..12])? as usize != units
            || integer(&run[12..16])? as usize != run.len() - header
        {
            return None;
        }
        if let Some(add) = &secondary {
            let variant = add.get(key)?;
            if integer(variant.get(..4)?)? != 1
                || integer(variant.get(4..8)?)? as usize != variant.len() - 8
            {
                return None;
            }
        }
    }
    // Basic font, alignment, leading and width runs. A non-empty embedded
    // font, different alignment or additional character style is not ours
    // to rewrite. Keep original subpixel size and horizontal metrics on disk.
    let font_run = attrs.get(ids::RUN_FONT_SIZE)?;
    let align = attrs.get(12)?;
    let spacing = attrs.get(13)?;
    let scale = attrs.get(26)?;
    if font_run.len() != 34
        || font_run[16..18] != [1, 2]
        || font_run[18..24] != [0; 6]
        || font_run[32..] != [0, 0]
        || f64::from_le_bytes(font_run[24..32].try_into().ok()?) != 100.
        || align[16..] != [0, 0]
        || attrs.get(18)?[16..] != [0, 0]
        || spacing.len() != 34
        || spacing[16..18] != [1, 0]
        || scale.len() != 32
        || !(95.0..=105.0).contains(&f64::from_le_bytes(scale[16..24].try_into().ok()?))
        || f64::from_le_bytes(scale[24..32].try_into().ok()?) != 100.
    {
        return None;
    }
    let leading = f64::from_le_bytes(spacing[26..34].try_into().ok()?);
    if !(50.0..=400.0).contains(&leading) {
        return None;
    }
    if attrs.balloon().is_some()
        || attrs.get(ids::FONT_SIZE)?.len() != 4
        || attrs.get(ids::BBOX)?.len() != 16
        || attrs.get(ids::BLOCK_SIZE)?.len() != 8
        || attrs.get(ids::QUAD)?.len() != 32
        || integer(attrs.get(33)?)? != 1
        || integer(attrs.get(35)?)? != 0
        || integer(attrs.get(37)?)? != 0
    {
        return None;
    }
    let [l, t, r, b] = attrs.bbox()?;
    let w = r.checked_sub(l)?;
    let h = b.checked_sub(t)?;
    let [bw, bh] = attrs.block_size()?;
    if !(1..=1_000_000).contains(&w) || !(1..=1_000_000).contains(&h) {
        return None;
    }
    let top = top_inset(&attrs, w, h, bw, bh)?;
    let at = [
        src.offset.0.checked_add(i64::from(l))? as f32,
        src.offset.1.checked_add(i64::from(t))? as f32,
    ];
    let matrix = if inset(&attrs, w, h, bw, bh).is_some() {
        glam::DMat3::IDENTITY
    } else {
        if content.contains(['\r', '\n', '\t']) || w != bw || top + h != bh {
            return None;
        }
        rotation::fixed(&attrs, at, w, h, top)?
    };
    if let Some(v) = &secondary {
        if v.bbox() != attrs.bbox()
            || v.quad() != attrs.quad()
            || v.block_size() != attrs.block_size()
            || top_inset(v, w, h, bw, bh)? != top
            || matrix != glam::DMat3::IDENTITY
                && (v.get(72) != attrs.get(72) || v.get(73) != attrs.get(73))
        {
            return None;
        }
    }
    for entry in std::iter::once(&attrs).chain(secondary.iter()) {
        if entry
            .get(ids::RENDER_OFFSCREEN)
            .is_some_and(|bytes| bytes.len() != 4)
            || entry.get(SELECTION).is_some_and(|bytes| bytes.len() != 8)
        {
            return None;
        }
    }
    let font = attrs.font()?;
    let family = std::str::from_utf8(attrs.get(story::ATTR_FONT_LABEL)?).ok()?;
    if font.lead != 1 || font.name != family {
        return None;
    }
    let sample = attrs.get(story::ATTR_COLOR)?;
    if sample.len() != 12 {
        return None;
    }
    let mut rgb = [0; 3];
    for (dst, channel) in rgb.iter_mut().zip(sample.chunks_exact(4)) {
        if channel[..2] != channel[2..] {
            return None;
        }
        *dst = channel[1];
    }
    let size = story::em_px(&attrs, f64::from(dpi));
    if !(4.0..=1024.0).contains(&size) {
        return None;
    }
    let block = TextBlock {
        content: content.replace("\r\n", "\n").replace('\r', "\n"),
        at,
        family: family.to_string(),
        size: size.round() as u16,
        color: rgb,
        leading: leading.round() as u16,
        ..TextBlock::default()
    };
    block.valid().then_some((block, attrs, secondary, matrix))
}

// A rotated or sheared glyph cache is already resampled. Attribute 42
// anchors the logical (untransformed) text rectangle; 64 stores its four
// transformed corners in hundredths of a pixel. Re-centre the logical
// diagonal and include the cache's negative pixel bounds. The upper edge
// of the entire block, including the top inset, starts at (0,0).
fn cache_shift(attrs: &Attributes, pixels: [u32; 2]) -> Option<[i64; 2]> {
    if attrs.get(ids::QUAD).is_none() {
        return Some([0; 2]);
    }
    let q = attrs.quad()?.map(i64::from);
    if q[0] == q[6] && q[1] == q[3] && q[2] == q[4] && q[5] == q[7] && q[2] >= q[0] && q[7] >= q[1]
    {
        return Some([0; 2]);
    }
    let [l, t, r, b] = attrs.bbox()?;
    let (w, h) = (r.checked_sub(l)?, b.checked_sub(t)?);
    let [bw, bh] = attrs.block_size()?;
    if w != bw || h <= 0 || h > bh {
        return None;
    }
    let top = i64::from(top_inset(attrs, w, h, bw, bh)?);
    if top + i64::from(h) != i64::from(bh) {
        return None;
    }
    let mut result = [0; 2];
    for axis in 0..2 {
        let (a, b, c, d) = (q[axis], q[axis + 2], q[axis + 4], q[axis + 6]);
        // Accept affine quads only. Each coordinate is quantized to 0.01 px.
        if (a + c - b - d).abs() > 2 || (a * i64::from(h) - top * (d - a)).abs() > 2 * i64::from(bh)
        {
            return None;
        }
        let span = b - a;
        let lo = 0.min(span).min(c).min(d).div_euclid(100);
        let hi = 0.max(span).max(c).max(d).div_euclid(100);
        if hi - lo + 1 != i64::from(pixels[axis]) {
            return None;
        }
        let logical = i64::from([w, h][axis]) * 100;
        let delta = (logical - (c - a)) as f64 / 200.;
        result[axis] = lo + delta.round() as i64;
    }
    Some(result)
}

// CSP 5.2 can save a new mipmap hierarchy with no pixel payload at any
// level, while each text block still owns a rendered glyph offscreen.
// Use it only when the layer-wide image is missing, never composite twice.
pub(super) fn restore_cache(
    file: &Clip,
    src: &Original,
    dst: &mut Layer,
    [w, h]: [usize; 2],
) -> bool {
    if !dst.tiles.is_empty() {
        return false;
    }
    let row = &src.row;
    let mut remaining = 2 * 1024 * 1024;
    for field in [
        "TextLayerString",
        "TextLayerAttributes",
        "TextLayerStringArray",
        "TextLayerAttributesArray",
    ] {
        let len = row.blob(field).map_or(0, <[u8]>::len);
        if len > remaining {
            return false;
        }
        remaining -= len;
    }
    let Ok(blocks) = csp_format::text::read_blocks(row) else {
        return false;
    };
    if blocks.is_empty() || blocks.len() > 256 {
        return false;
    }
    let mut seen = BTreeSet::new();
    let mut budget = crate::MAX_PIXELS;
    let mut ink = crate::Ink::default();
    let mut positioned = true;
    for block in blocks {
        let attrs = block.attributes;
        let (Some(id), Some([l, t, _, _])) = (attrs.render_offscreen(), attrs.bbox()) else {
            return false;
        };
        if id == 0 || attrs.balloon().is_some() {
            return false;
        }
        if !seen.insert(id) {
            continue;
        }
        let owned = file.database().query_row(
            "SELECT LayerId FROM Offscreen WHERE MainId=?1",
            [i64::from(id)],
            |r| r.get::<_, i64>(0),
        );
        if owned.ok() != Some(src.main_id) {
            return false;
        }
        let Ok(Some(off)) = file.offscreen(i64::from(id)) else {
            return false;
        };
        let p = off.parameter;
        if off.data.is_none() || !crate::shape_ok(p.width as usize, p.height as usize) {
            return false;
        }
        // Keep the existing bbox fallback when a projective layout cannot
        // be verified, but let the caller flag the incomplete placement.
        let [dx, dy] = cache_shift(&attrs, [p.width, p.height]).unwrap_or_else(|| {
            positioned = false;
            [0; 2]
        });
        let (Some(x), Some(y)) = (
            src.offset.0.checked_add(i64::from(l) + dx),
            src.offset.1.checked_add(i64::from(t) + dy),
        ) else {
            return false;
        };
        if x >= w as i64 || y >= h as i64 || x <= -i64::from(p.width) || y <= -i64::from(p.height) {
            continue;
        }
        let (left, top) = (x.max(0), y.max(0));
        let (right, bottom) = (
            (x + i64::from(p.width)).min(w as i64),
            (y + i64::from(p.height)).min(h as i64),
        );
        let len = (right - left) as usize * (bottom - top) as usize;
        if len > budget {
            return false;
        }
        budget -= len;
        let Ok(image) = off.to_rgba_region((left - x, top - y, right - x, bottom - y)) else {
            return false;
        };
        let stride = image.width as usize;
        for (i, &[r, g, b, a]) in image.pixels.as_chunks::<4>().0.iter().enumerate() {
            if a == 0 {
                continue;
            }
            let (k, j) = crate::at(
                w.div_ceil(SIDE),
                left as usize + i % stride,
                top as usize + i / stride,
            );
            crate::composite::over(
                &mut ink.edit(k, 0)[j * 4..j * 4 + 4],
                [r, g, b],
                u32::from(a),
            );
        }
    }
    if ink.is_empty() {
        return false;
    }
    dst.tiles = ink;
    positioned
}

fn ink_bounds(layer: &Layer, [w, h]: [usize; 2], matrix: glam::DMat3) -> Option<[f32; 4]> {
    let inverse = matrix.inverse();
    let rotated = matrix != glam::DMat3::IDENTITY;
    let mut lo = glam::DVec2::splat(f64::INFINITY);
    let mut hi = glam::DVec2::splat(f64::NEG_INFINITY);
    let cols = w.div_ceil(SIDE);
    let (mut l, mut t, mut r, mut b) = (w, h, 0, 0);
    for (&key, tile) in layer.tiles.iter() {
        let x = (key as usize % cols) * SIDE;
        let y = (key as usize / cols) * SIDE;
        for (row, line) in tile
            .chunks_exact(SIDE * 4)
            .enumerate()
            .take((h - y).min(SIDE))
        {
            let pixels = line.as_chunks::<4>().0;
            let visible = |c: &[u8; 4]| c[3] > 0;
            if let Some(first) = pixels.iter().position(visible) {
                let last = pixels.iter().rposition(visible)?;
                if rotated {
                    // Inverse-map the two extremal centres of each occupied
                    // scanline. Inverting a page AABB would include empty
                    // triangular corners and inflate the hit box on every edit.
                    for col in [first, last] {
                        let pt = inverse.transform_point2(glam::DVec2::new(
                            (x + col) as f64 + 0.5,
                            (y + row) as f64 + 0.5,
                        ));
                        lo = lo.min(pt);
                        hi = hi.max(pt);
                    }
                }
                l = l.min(x + first);
                r = r.max(x + last + 1);
                t = t.min(y + row);
                b = b.max(y + row + 1);
            }
        }
    }
    if rotated && l < r && t < b {
        // The bilinear footprint extends half a pixel beyond a glyph. At
        // exact quarter turns centres land on .5, with no extra footprint.
        let min = (lo - glam::DVec2::splat(0.5000001)).ceil();
        let max = (hi + glam::DVec2::splat(0.5000001)).floor();
        return (min.x < max.x && min.y < max.y).then_some([
            min.x as f32,
            min.y as f32,
            max.x as f32,
            max.y as f32,
        ]);
    }
    (l < r && t < b).then_some([l as f32, t as f32, r as f32, b as f32])
}

pub(super) fn attach(
    file: &Clip,
    src: &Original,
    dst: &mut Layer,
    dims: [usize; 2],
    dpi: u16,
) -> bool {
    if src.row.truthy("TextLayerStringArray") {
        let Some((item, _)) = multi::checked(file, src, dst, dims, dpi) else {
            return false;
        };
        dst.kind = Kind::Lettering;
        Arc::make_mut(&mut dst.extra).lettering = Some(item);
        return true;
    }
    let Some((text, _, _, matrix)) = source(src, dpi, None) else {
        return false;
    };
    let Some(bounds) = ink_bounds(dst, dims, matrix) else {
        return false;
    };
    let Some(mut item) = Lettering::from_psd_text(text, dims, bounds) else {
        return false;
    };
    item.apply_transform(matrix);
    if !item.valid() {
        return false;
    }
    dst.kind = Kind::Lettering;
    Arc::make_mut(&mut dst.extra).lettering = Some(item);
    true
}

// Object moves use a transform, whereas CLIP writes a new integral origin
// into the bounding rectangle. Never normalize a scale, rotation, perspective,
// fractional position or a partly clipped glyph box into an ordinary move.
fn page_text(item: &Lettering) -> Option<(TextBlock, [f32; 4])> {
    let ComicObject::Text(block) = item.object() else {
        return None;
    };
    let m = item.transform();
    let delta = m.z_axis.truncate();
    if m != glam::DMat3::from_translation(delta)
        || !delta.is_finite()
        || delta.abs().max_element() > 2_000_000.
        || delta.x.fract() != 0.
        || delta.y.fract() != 0.
        || block.at.into_iter().any(|v| v.fract() != 0.)
    {
        return None;
    }
    let mut text = block.clone();
    let mut bounds = item.text_bounds()?;
    for (i, shift) in delta.to_array().into_iter().enumerate() {
        let shift = shift as f32;
        text.at[i] += shift;
        bounds[i] += shift;
        bounds[i + 2] += shift;
    }
    text.valid().then_some((text, bounds))
}

// The caller has already compared the remapped layer info and actual pixels.
// Compare the complete public lettering representation in page coordinates.
pub(crate) fn same_position(a: &Layer, b: &Layer) -> bool {
    if a.kind != Kind::Lettering || b.kind != Kind::Lettering {
        return false;
    }
    let (Some(edited), Some(saved)) = (&a.extra.lettering, &b.extra.lettering) else {
        return false;
    };
    if edited.transform() == glam::DMat3::IDENTITY || saved.transform() != glam::DMat3::IDENTITY {
        return false;
    }
    matches!((page_text(edited),page_text(saved)),(Some(before),Some(after)) if before==after)
}

struct Changes {
    units: Option<i32>,
    delta: [i32; 2],
    size: Option<i32>,
    rgb: Option<[u8; 3]>,
    leading: Option<u16>,
    extent: [i32; 2],
    fixed_frame: bool,
    retain_glyph: bool,
}

impl Changes {
    fn encoded(&self, mut attrs: Attributes, counted: bool) -> Option<Vec<u8>> {
        if let Some(units) = self.units {
            if counted {
                for r in &mut attrs.records {
                    if CHAR_RUNS.contains(&r.id) {
                        r.data.get_mut(8..12)?.copy_from_slice(&units.to_le_bytes());
                    }
                }
            }
            if attrs.get(SELECTION).is_some() {
                attrs.set(SELECTION, ints([units, 0]));
            }
        }
        if let Some(rgb) = self.rgb {
            // CSP stores two identical little-endian u16 copies per channel.
            attrs.set(
                story::ATTR_COLOR,
                rgb.into_iter().flat_map(|v| [v; 4]).collect(),
            );
        }
        if counted && let Some(leading) = self.leading {
            let mut line = attrs.get(13)?.to_vec();
            // Only the ratio mode with no additional fixed-size offset.
            if line[18..26] != [0; 8] {
                return None;
            }
            line[26..34].copy_from_slice(&f64::from(leading).to_le_bytes());
            attrs.set(13, line);
        }
        let [l, t, r, b] = attrs.bbox()?;
        let [bw, bh] = attrs.block_size()?;
        let (old_w, old_h) = (r.checked_sub(l)?, b.checked_sub(t)?);
        // A fixed rotation has already passed the independent main and
        // auxiliary geometry checks. Keep both native quads byte for byte.
        if self.fixed_frame {
            if self.size.is_some()
                || self.leading.is_some()
                || self.delta != [0, 0]
                || self.extent[0] > old_w
                || self.extent[1] > old_h
            {
                return None;
            }
            if !self.retain_glyph {
                attrs.clear_render_offscreen();
            }
            return Some(attrs.to_bytes());
        }
        let top = inset(&attrs, old_w, old_h, bw, bh)?;
        let x = l.checked_add(self.delta[0])?;
        let y = t.checked_add(self.delta[1])?;
        let (mut w, mut h) = (old_w, old_h);
        // Preserve independent bitmap and layout sizes on a colour change
        // or a move. Reflow only if text or typography actually changed.
        if self.units.is_some() || self.leading.is_some() || self.size.is_some() {
            let scale = if let Some(centipoints) = self.size {
                let old = integer(attrs.get(ids::FONT_SIZE)?)?;
                if old <= 0 {
                    return None;
                }
                attrs.set(ids::FONT_SIZE, ints([centipoints]));
                f64::from(centipoints) / f64::from(old)
            } else {
                1.
            };
            let scaled = |value: i32| (f64::from(value) * scale).round_ties_even() as i32;
            let pad = scaled(top);
            w = self.extent[0].max(scaled(bw)).max(1);
            h = self.extent[1].max(scaled(old_h)).max(1);
            let block_h = h.checked_add(pad)?;
            if w > 1_000_000 || block_h > 1_000_000 {
                return None;
            }
            if w != old_w || h != old_h || self.size.is_some() {
                attrs.set(ids::BLOCK_SIZE, ints([w, block_h]));
                attrs.set(
                    ids::QUAD,
                    ints([
                        0,
                        pad * 100,
                        w * 100,
                        pad * 100,
                        w * 100,
                        block_h * 100,
                        0,
                        block_h * 100,
                    ]),
                );
                if attrs.get(73).and_then(integer) == Some(1) {
                    attrs.set(story::ATTR_ORIGIN, ints([0, -pad]));
                }
            }
        }
        attrs.set_bbox([x, y, x.checked_add(w)?, y.checked_add(h)?]);
        attrs.clear_render_offscreen();
        Some(attrs.to_bytes())
    }
}

fn ints<const N: usize>(values: [i32; N]) -> Vec<u8> {
    values.into_iter().flat_map(i32::to_le_bytes).collect()
}

pub(super) fn replace(file: &mut Clip, id: i64, old: &Layer, next: &Layer) -> io::Result<()> {
    let src = file.layers.get(id).ok_or_else(unsupported)?;
    let dpi = file.canvas.resolution.round().clamp(1., 9600.) as u16;
    let selected = if src.row.truthy("TextLayerStringArray") {
        Some(multi::verify_edit(file, src, old, next, dpi).ok_or_else(unsupported)?)
    } else {
        None
    };
    let block = if let Some(index) = selected {
        Some(multi::block(src, index).ok_or_else(unsupported)?)
    } else {
        None
    };
    let (original, attrs, add, matrix) = source(src, dpi, block).ok_or_else(unsupported)?;
    let old_item = old.extra.lettering.as_ref().ok_or_else(unsupported)?;
    let new_item = next.extra.lettering.as_ref().ok_or_else(unsupported)?;
    let fixed_frame = selected.is_some() || matrix != glam::DMat3::IDENTITY;
    let (text, [_, _, r, b]) = if fixed_frame {
        rotation::replacement(new_item, &original, matrix)
    } else {
        page_text(new_item)
    }
    .ok_or_else(unsupported)?;
    if !matches!(old_item.object(),ComicObject::Text(t) if t==&original)
        || old_item.transform() != matrix
        || text == original
        || text.content.contains('\r')
    {
        return Err(unsupported());
    }
    // This whitelist also rejects font swaps, outline, direction, wrapping and
    // alignment changes instead of silently retaining contradictory metadata.
    let allowed = TextBlock {
        content: text.content.clone(),
        at: text.at,
        color: text.color,
        size: text.size,
        leading: text.leading,
        ..original.clone()
    };
    if allowed != text {
        return Err(unsupported());
    }
    let mut edits = Vec::new();
    let mut units = None;
    if text.content != original.content {
        let raw = block
            .map(|v| v.0)
            .or_else(|| src.row.blob("TextLayerString"))
            .ok_or_else(unsupported)?;
        let newline = if raw.windows(2).any(|p| p == b"\r\n") {
            "\r\n"
        } else if raw.contains(&b'\r') {
            "\r"
        } else {
            "\n"
        };
        let replacement = text.content.replace('\n', newline);
        units = Some(replacement.encode_utf16().count() as i32);
        let value = if selected.is_none_or(|n| n == 0)
            && matches!(src.row.get("TextLayerString"), Some(Value::Text(_)))
        {
            Value::Text(replacement)
        } else {
            Value::Blob(replacement.into_bytes())
        };
        edits.push(("TextLayerString", value));
    }
    let size = if text.size != original.size {
        let points = (f64::from(text.size) * 7200. / f64::from(dpi)).round_ties_even() as i32;
        if (f64::from(points) * f64::from(dpi) / 7200.).round() as u16 != text.size {
            return Err(unsupported());
        }
        Some(points)
    } else {
        None
    };
    let rgb = (text.color != original.color).then_some(text.color);
    if let Some(aux) = &add
        && ((size.is_some() && attrs.get(ids::FONT_SIZE) != aux.get(ids::FONT_SIZE))
            || (rgb.is_some() && attrs.get(story::ATTR_COLOR) != aux.get(story::ATTR_COLOR)))
    {
        return Err(unsupported());
    }

    let changes = Changes {
        fixed_frame,
        retain_glyph: selected.is_some(),
        units,
        delta: [
            (text.at[0] - original.at[0]) as i32,
            (text.at[1] - original.at[1]) as i32,
        ],
        size,
        rgb,
        leading: (text.leading != original.leading).then_some(text.leading),
        extent: [
            (r - text.at[0]).ceil() as i32,
            (b - text.at[1]).ceil() as i32,
        ],
    };
    let main = changes.encoded(attrs, true).ok_or_else(unsupported)?;
    edits.push(("TextLayerAttributes", Value::Blob(main)));
    if let Some(a) = add {
        let aux = changes.encoded(a, false).ok_or_else(unsupported)?;
        edits.push(("TextLayerAddAttributesV01", Value::Blob(join_array(&[aux]))));
    }
    if let Some(index) = selected {
        multi::merge_records(src, index, &mut edits).ok_or_else(unsupported)?;
        let id_glyph = block
            .and_then(|v| attributes(v.1))
            .ok_or_else(unsupported)?;
        multi::write_glyph(file, id, &id_glyph, next)?;
    }
    file.set_layer_values(id, edits).map_err(err)?;
    patch::pixels(file, id, &next.tiles, 0)
}
