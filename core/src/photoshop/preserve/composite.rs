//! Update the compatibility image without flattening unedited special effects.
//! The original is stored as RGB planes with a white matte under partial alpha.
use super::*;
use crate::exchange::for_each_changed_pixel;
use rust_motion_psd::{ImageData, resources::ids};

fn patch(
    source: &mut PsdFile,
    before: &Snapshot,
    now: &Snapshot,
    mut planes: Vec<u8>,
) -> io::Result<()> {
    let n = now.w * now.h;
    // A fourth channel can be a saved selection or spot colour. Its
    // position alone is insufficient to identify merged transparency.
    let alpha = source.merged_has_alpha();
    let extras = source.header.channels > 3 + u16::from(alpha);
    let mut add_alpha = false;
    let mut dirty = false;
    for_each_changed_pixel(before, now, |i, _, rgba| {
        dirty = true;
        let a = rgba[3];
        if a != 255 && !alpha && !add_alpha {
            add_alpha = true;
            if !extras {
                planes.resize(4 * n, 255);
            }
        }
        for c in 0..3 {
            planes[c * n + i] = if a == 0 {
                rgba[c]
            } else {
                mul(rgba[c], a) + (255 - a)
            };
        }
        if alpha || (add_alpha && !extras) {
            planes[3 * n + i] = a;
        }
    });
    if add_alpha {
        // Inserting transparency before the extra channels would shift
        // indexes referenced by opaque PSD resources. Do not repurpose them.
        if extras {
            return Err(unsupported());
        }
        source.header.channels = 4;
        source
            .layer_info
            .as_mut()
            .ok_or_else(unsupported)?
            .merged_alpha = true;
    }
    if dirty {
        let encoded = ImageData::encode(source.image_data.compression, &planes, &source.header)
            .map_err(io::Error::other)?;
        // Engine verification compares editable layers, not auxiliary planes.
        // Verify the actual encoded bytes before releasing the source copy.
        if extras && encoded.decode(&source.header).map_err(io::Error::other)? != planes {
            return Err(unsupported());
        }
        source.image_data = encoded;
    }
    Ok(())
}

/// Build only the backdrop tiles touched by newly appended raster layers.
/// The PSD is already restricted to RGB8 here. Remove its white matte once
/// for those tiles and keep the original planar bytes everywhere else.
fn retouch(
    now: &Snapshot,
    added: &[Layer],
    planes: &[u8],
    alpha: bool,
) -> io::Result<(Snapshot, Snapshot)> {
    let keys: BTreeSet<_> = added
        .iter()
        .filter(|l| !l.hidden && l.opacity != 0)
        .flat_map(|l| l.tiles.keys().copied())
        .collect();
    if keys.len() > crate::memory::tile_limit() {
        return Err(too_large());
    }
    let n = now.w * now.h;
    let mut base = Snapshot::fresh(Page::new(now.w, now.h, 1).ok_or_else(unsupported)?);
    for k in keys {
        let x = k as usize % now.cols() * SIDE;
        let y = k as usize / now.cols() * SIDE;
        let mut tile = vec![0; BYTES];
        for row in 0..(now.h - y).min(SIDE) {
            for col in 0..(now.w - x).min(SIDE) {
                let i = (y + row) * now.w + x + col;
                let a = if alpha { planes[3 * n + i] } else { 255 };
                if a == 0 {
                    continue;
                }
                let offset = (row * SIDE + col) * 4;
                for c in 0..3 {
                    let value = planes[c * n + i];
                    tile[offset + c] = if a == 255 {
                        value
                    } else {
                        let ink = u32::from(value.saturating_sub(255 - a));
                        ((ink * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8
                    };
                }
                tile[offset + 3] = a;
            }
        }
        base.layers[0].tiles.insert(k, Arc::new(tile));
    }
    base.layers.extend_from_slice(added);
    base.next = now.next;
    let painted = base.clone();
    // Matching layer metadata lets the shared diff skip untouched tiles.
    for layer in &mut base.layers[1..] {
        layer.tiles = Ink::default();
    }
    Ok((base, painted))
}

pub(super) fn update(
    source: &mut PsdFile,
    before: &Snapshot,
    now: &Snapshot,
    top: Option<&[Layer]>,
    budget: planes::ReadBudget,
) -> io::Result<()> {
    let channels = source.header.channels;
    let extras = channels > 3 + u16::from(source.merged_has_alpha());
    let real = source.has_real_merged_data() != Some(false);
    if real && top.is_some_and(|layers| {
        layers.iter().all(|l| l.hidden || l.opacity == 0 || l.tiles.is_empty())
    }) {
        return Ok(());
    }
    let n = now.w * now.h;
    budget.check(n, usize::from(channels.max(4)) * if extras { 3 } else { 2 })?;
    if !real {
        if extras {
            // A synthetic RGBA replacement would lose the extra channels.
            return Err(unsupported());
        }
        // A document explicitly saved without a compatibility image has no
        // source appearance to preserve. Populate its placeholder from Irism.
        let mut b = PsdBuilder::new(now.w as u32, now.h as u32).version(source.header.version);
        b.composite(PixelData::Rgba8(now.page.rgba(false)));
        let fresh = b.build().map_err(io::Error::other)?;
        source.header.channels = fresh.header.channels;
        source
            .layer_info
            .as_mut()
            .ok_or_else(unsupported)?
            .merged_alpha = source.header.channels == 4;
        source.image_data = fresh.image_data;
        if let Some(resource) = source
            .resources
            .iter_mut()
            .find(|r| r.id == ids::VERSION_INFO)
        {
            *resource.data.get_mut(4).ok_or_else(unsupported)? = 1;
        }
        return Ok(());
    }
    let planes = source.decode_merged().map_err(io::Error::other)?;
    if planes.len() != n * channels as usize {
        return Err(unsupported());
    }
    if let Some(added) = top {
        // The upper layers are independent. Blend translucent brush marks
        // over the original composite instead of Irism's approximation.
        let (base, painted) = retouch(now, added, &planes, source.merged_has_alpha())?;
        patch(source, &base, &painted, planes)
    } else {
        // For edits inside the stack the imported preview can differ from CSP.
        // Detect changes by comparing the two Irism renders, then update only
        // those pixels in the source application's original encoded planes.
        patch(source, before, now, planes)
    }
}
