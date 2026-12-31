//! Changes to an existing CSP layer use its own pixel coordinates. The mask
//! has a separate origin and moving either cache must not move the layer.
use super::*;
use crate::exchange::unsupported;
use csp_format::offscreen::{BLOCK_PIXELS, BLOCK_SIZE, BlockData, Offscreen};
use std::collections::BTreeSet;
pub(super) mod cache;

/// CSP stores several display sizes in a single thumbnail atlas. Invalidate
/// the affected entries as CSP does when creating a layer, rather than
/// writing a flattened image over the atlas. Parent folders also cache ink.
#[derive(Default)]
pub(super) struct Thumbnails(BTreeSet<i64>);
impl Thumbnails {
    pub(super) fn mark(&mut self, file: &Clip, id: i64, mask: bool) -> io::Result<()> {
        let mut at = id;
        for _ in 0..=MAX_DEPTH {
            let layer = file.layers.get(at).ok_or_else(unsupported)?;
            if mask && id == at {
                self.0.insert(layer.row.int("LayerLayerMaskThumbnail"));
            }
            self.0.insert(layer.row.int("LayerRenderThumbnail"));
            if at == file.canvas.root_folder {
                return Ok(());
            }
            at = file.layer_parent(at).map_err(err)?;
        }
        Err(unsupported())
    }
    pub(super) fn apply(mut self, file: &Clip) -> io::Result<()> {
        self.0.remove(&0);
        if self.0.is_empty() {
            return Ok(());
        }
        let columns =
            csp_format::database::columns(file.database(), "LayerThumbnail").map_err(err)?;
        let changes = columns
            .into_iter()
            .filter(|(name, _)| {
                name.starts_with("Thumbnail")
                    && (name.ends_with("NeedRefresh") || name.ends_with("NeedRefresh1"))
            })
            .map(|(name, _)| format!("{}=5", csp_format::database::quote(&name)))
            .collect::<Vec<_>>();
        if !changes.is_empty() {
            let sql = format!(
                "UPDATE LayerThumbnail SET {} WHERE MainId=?1",
                changes.join(",")
            );
            let mut update = file.database().prepare(&sql).map_err(err)?;
            for id in self.0 {
                update.execute([id]).map_err(err)?;
            }
        }
        Ok(())
    }
}

fn supported(p: Parameter, mask: bool) -> bool {
    let kind = p.kind();
    if !shape_ok(p.width as usize, p.height as usize)
        || !(match kind {
            PixelKind::Color | PixelKind::Gray => !mask,
            PixelKind::Alpha => mask,
            _ => false,
        })
    {
        return false;
    }
    let mut expected = Parameter::new(kind, p.width, p.height);
    // CSP sometimes writes zero for the unused colour area in alpha planes.
    if mask && p.block_pixels == 0 {
        expected.block_pixels = 0
    }
    p == expected
}

/// Whether there is new paint outside the stored rectangle. Most imported
/// offscreens already cover the canvas, or are only partly painted.
fn needs_growth<const N: usize>(
    canvas: &[u8],
    w: usize,
    (x, y): (i64, i64),
    p: Parameter,
    default: u8,
) -> bool {
    let left = x.clamp(0, w as i64) as usize * N;
    let right = (x + i64::from(p.width)).clamp(0, w as i64) as usize * N;
    let rows = canvas.chunks_exact(w * N);
    rows.enumerate().any(|(r, row)| {
        if (0..i64::from(p.height)).contains(&(r as i64 - y)) {
            row[..left]
                .iter()
                .chain(&row[right..])
                .any(|v| *v != default)
        } else {
            row.iter().any(|v| *v != default)
        }
    })
}

/// Rebuild the first level from the *whole* source, not the clipped view
/// shown in the document. Never change an offset if the edits fit.
fn merge<const N: usize>(
    base: &Offscreen,
    pos: (i64, i64),
    plane: &Plane<N>,
    default: u8,
    w: usize,
    h: usize,
    outer: Option<&outer::Edit<'_>>,
) -> io::Result<(RgbaImage, (i64, i64))> {
    let p = base.parameter;
    let (x, y) = pos;
    let canvas = plane.bytes(w, h, default);
    let (mut x0, mut y0, mut x1, mut y1) = (x, y, x + i64::from(p.width), y + i64::from(p.height));
    if (x0 > 0 || y0 > 0 || x1 < w as i64 || y1 < h as i64)
        && needs_growth::<N>(&canvas, w, pos, p, default)
    {
        x0 = x0.min(0);
        y0 = y0.min(0);
        x1 = x1.max(w as i64);
        y1 = y1.max(h as i64);
    }
    let mut rect = [x0, y0, x1, y1];
    if let Some(edit) = outer {
        edit.expand(&mut rect);
    }
    let [x0, y0, x1, y1] = rect;
    if !shape_ok((x1 - x0) as usize, (y1 - y0) as usize) {
        return Err(too_large());
    }
    let mut image = if (x0, y0, x1 - x0, y1 - y0) == (x, y, p.width as i64, p.height as i64) {
        base.to_rgba().map_err(err)?
    } else {
        let mut all = RgbaImage::try_new((x1 - x0) as u32, (y1 - y0) as u32).map_err(err)?;
        if N == 1 {
            all.fill([0, 0, 0, default]);
        }
        all.paste(&base.to_rgba().map_err(err)?, x - x0, y - y0);
        all
    };
    let left = x0.max(0) as usize;
    let right = x1.clamp(0, w as i64) as usize;
    if left < right {
        for row in y0.max(0)..y1.min(h as i64) {
            let src = &canvas[(row as usize * w + left) * N..(row as usize * w + right) * N];
            let dst = image.row_mut((row - y0) as u32);
            let start = (left as i64 - x0) as usize * 4;
            let dst = &mut dst[start..start + (right - left) * 4];
            if N == 4 {
                dst.copy_from_slice(src)
            } else {
                for (pixel, a) in dst.chunks_exact_mut(4).zip(src) {
                    pixel[3] = *a;
                }
            }
        }
    }
    if let Some(edit) = outer {
        edit.apply(
            &mut image, (x0, y0), w, h,
            [x, y, x + i64::from(p.width), y + i64::from(p.height)],
        )?;
    }
    Ok((image, (x0 - x, y0 - y)))
}

/// Fully transparent blocks are usually implicit. They must be explicit
/// when an opaque mask default would otherwise paint them back in, or when
/// they still contain hidden RGB from outside the canvas.
fn blocks(image: &RgbaImage, p: Parameter, opaque_default: bool) -> io::Result<BlockData> {
    let kind = p.kind();
    let mut result =
        BlockData::from_raw_blocks(&vec![None; p.block_count()], p.block_bytes()).map_err(err)?;
    let mut raw = vec![0; p.block_bytes()];
    for (i, block) in result.blocks.iter_mut().enumerate() {
        let (x0, y0) = p.block_origin(i);
        raw.fill(0);
        for y in 0..BLOCK_SIZE.min(p.height - y0) {
            let first = ((y0 + y) as usize * p.width as usize + x0 as usize) * 4;
            let span = BLOCK_SIZE.min(p.width - x0) as usize;
            let row = &image.pixels[first..first + span * 4];
            for (x, c) in row.chunks_exact(4).enumerate() {
                let j = y as usize * BLOCK_SIZE as usize + x;
                raw[j] = c[3];
                match kind {
                    PixelKind::Color => {
                        let at = BLOCK_PIXELS + 4 * j;
                        raw[at..at + 3].copy_from_slice(&[c[2], c[1], c[0]]);
                    }
                    PixelKind::Gray if c[0] == c[1] && c[1] == c[2] => raw[BLOCK_PIXELS + j] = c[0],
                    PixelKind::Alpha => (),
                    _ => return Err(unsupported()),
                }
            }
        }
        if opaque_default || raw.iter().any(|v| *v != 0) {
            block.zlib = Some(csp_format::offscreen::compress(&raw));
        }
    }
    let checks = result
        .tables
        .iter_mut()
        .find(|t| t.name == "BlockCheckSum")
        .ok_or_else(unsupported)?;
    checks.values = result.blocks.iter().map(|b| b.checksum()).collect();
    Ok(result)
}

/// The dependency removes the previous external chunk when replacing an
/// offscreen. Don't touch aliased storage or a mip belonging to another layer.
fn check_owner(file: &Clip, id: i64, off: i64) -> io::Result<()> {
    let ok: bool = file
        .database()
        .query_row(
            "SELECT COUNT(*)=1 FROM Offscreen o WHERE o.MainId=?1 AND o.LayerId=?2
         AND (SELECT COUNT(*) FROM MipmapInfo WHERE Offscreen=?1)=1
         AND NOT EXISTS (SELECT 1 FROM LayerThumbnail WHERE ThumbnailOffscreen=?1)
         AND NOT EXISTS (SELECT 1 FROM Offscreen b WHERE b.MainId<>?1
            AND CAST(b.BlockData AS BLOB)=CAST(o.BlockData AS BLOB) AND length(o.BlockData)>0)",
            params![off, id],
            |row| row.get(0),
        )
        .map_err(err)?;
    if !ok {
        return Err(unsupported());
    }
    Ok(())
}

pub(super) fn pixels<const N: usize>(
    file: &mut Clip,
    id: i64,
    plane: &Plane<N>,
    default: u8,
) -> io::Result<()> {
    write_pixels(file, id, plane, default, None, None)
}

pub(super) fn layer_pixels(
    file: &mut Clip,
    id: i64,
    before: Option<&Layer>,
    after: &Layer,
    mask: bool,
    display: Option<&DisplayTransform>,
) -> io::Result<()> {
    let changed = before.is_none_or(|old| !old.same_outer(after, mask)
        || mask && old.mask_default != after.mask_default);
    let edit = changed.then_some(outer::Edit { before, after, mask });
    if mask {
        write_pixels(file, id, &after.mask, after.mask_default, edit, None)
    } else {
        write_pixels(file, id, &after.tiles, 0, edit, display)
    }
}

fn write_pixels<const N: usize>(
    file: &mut Clip,
    id: i64,
    plane: &Plane<N>,
    default: u8,
    edit: Option<outer::Edit<'_>>,
    display: Option<&DisplayTransform>,
) -> io::Result<()> {
    let src = file.layers.get(id).ok_or_else(unsupported)?;
    let mask = N == 1;
    let (mipmap, pos, offset) = if mask {
        (src.mask_mipmap, src.mask_origin(), src.mask_render_offset)
    } else {
        (src.render_mipmap, src.pixel_origin(), src.render_offset)
    };
    let mip = file.mipmap(mipmap).map_err(err)?.ok_or_else(unsupported)?;
    if mip.layer_id != id || mip.levels.is_empty() || mip.levels.len() as i64 != mip.count {
        return Err(unsupported());
    }
    cache::check_chain(file, &mip, mask)?;
    let mut keys = BTreeSet::new();
    for level in &mip.levels {
        check_owner(file, id, level.offscreen)?;
        let row = file.row("Offscreen", level.offscreen).map_err(err)?.ok_or_else(unsupported)?;
        if let Some(key) = row.get("BlockData").and_then(csp_format::database::value_as_text)
            && file.external(&key).is_some()
            && !keys.insert(key)
        {
            return Err(unsupported());
        }
    }
    if !keys.is_empty() {
        cache::check_external(file, &keys)?;
    }
    let mut buffer = None::<RgbaImage>;
    let mut shift = (0, 0);
    let mut grown = false;
    for (i, level) in mip.levels.iter().enumerate() {
        if level.scale != 100.0 / 2f64.powi(i as i32) {
            return Err(unsupported());
        }
        let off = file
            .offscreen(level.offscreen)
            .map_err(err)?
            .ok_or_else(unsupported)?;
        let mut p = off.parameter;
        if !supported(p, mask) {
            return Err(unsupported());
        }
        let image = if let Some(larger) = buffer.take() {
            let next = larger.halve();
            if grown || (next.width, next.height) == (p.width, p.height) {
                next
            } else {
                if p.width > larger.width || p.height > larger.height {
                    return Err(unsupported());
                }
                larger.resize_area(p.width, p.height)
            }
        } else {
            let (mut base, delta) = merge(
                &off,
                pos,
                plane,
                default,
                file.canvas.width_px as usize,
                file.canvas.height_px as usize,
                edit.as_ref(),
            )?;
            if let Some(op) = display {
                op.paint(&mut base.pixels)?;
            }
            shift = delta;
            grown = (base.width, base.height) != (p.width, p.height);
            base
        };
        let mut attr = off.attribute;
        if grown {
            p = Parameter::new(p.kind(), image.width, image.height);
            let v = &mut attr
                .sections
                .iter_mut()
                .find(|s| s.name == "Parameter")
                .ok_or_else(unsupported)?
                .values;
            v[..4].copy_from_slice(&[p.width, p.height, p.blocks_x, p.blocks_y]);
        }
        // Inverting an empty mask changes only its default. Keep the source
        // layout and extra sections, and carry the new default at every zoom.
        if mask && attr.init_color().map_or(0, |init| init.alpha as u8) != default {
            let init = attr.sections.iter_mut().find(|s| s.name == "InitColor")
                .and_then(|s| s.values.get_mut(1..3)).ok_or_else(unsupported)?;
            init[0] = u32::from(default != 0);
            init[1] = u32::from(default) * 0x0101_0101;
        }
        let opaque = attr
            .init_color()
            .is_some_and(|c| c.do_initialize && c.alpha as u8 != 0);
        let data = blocks(&image, p, opaque)?;
        attr.set_block_sizes(&data.record_sizes());
        file.set_offscreen(level.offscreen, &attr, Some(&data))
            .map_err(err)?;
        buffer = Some(image);
    }
    if shift != (0, 0) {
        let x = i32::try_from(offset.0 + shift.0).map_err(|_| unsupported())?;
        let y = i32::try_from(offset.1 + shift.1).map_err(|_| unsupported())?;
        let (cx, cy) = if mask {
            ("LayerMaskOffscrOffsetX", "LayerMaskOffscrOffsetY")
        } else {
            ("LayerRenderOffscrOffsetX", "LayerRenderOffscrOffsetY")
        };
        file.set_layer_values(id, [(cx, x.into()), (cy, y.into())])
            .map_err(err)?;
    }
    Ok(())
}
