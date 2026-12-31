//! Patch a copy of the imported PSD/PSB. Original layer IDs, folder boundaries,
//! channel ordering and unknown records belong to the source application.
use super::*;
use crate::exchange::unsupported;
use rust_motion_psd::{LayerRecord, TaggedBlock};
mod composite;
mod stack;

/// Irism stores the folder after its children. PSD additionally stores a bounding
/// divider below each folder. Reject unmatched or depth-truncated trees.
pub(super) fn original_indices(
    nodes: &[LayerNode],
    indices: &mut Vec<(usize, Option<usize>)>,
    offset: &mut usize,
) -> io::Result<()> {
    for node in nodes {
        if let LayerNode::Group {
            divider, children, ..
        } = node
        {
            if *divider != Some(*offset) {
                return Err(unsupported());
            }
            *offset += 1;
            original_indices(children, indices, offset)?;
        }
        if node.index() != *offset {
            return Err(unsupported());
        }
        indices.push((
            node.index(),
            match node {
                LayerNode::Group { divider, .. } => *divider,
                LayerNode::Layer { .. } => None,
            },
        ));
        *offset += 1;
    }
    Ok(())
}

// PSD protection flags keep the layer's own alpha lock separate from Lock All.
// An existing composite lock also prevents painting in the editor. Bits the
// editor does not expose (artboard, etc.) survive changes verbatim.
const ALPHA: u32 = 1;
const COMPOSITE: u32 = 2;
const POSITION: u32 = 4;
const LOCK_ALL: u32 = 1 << 31;

pub(super) fn read_locks(rec: &LayerRecord, info: &mut LayerInfo) {
    let bits = rec
        .block(b"lspf")
        .and_then(|b| b.data.get(..4))
        .map(|v| u32::from_be_bytes(v.try_into().unwrap()))
        .unwrap_or(0);
    info.alpha_lock = rec.flags.transparency_protected() || bits & ALPHA != 0;
    info.locked = bits & (LOCK_ALL | COMPOSITE) != 0;
    info.position_locked = bits & POSITION != 0;
}

fn single_block<'a>(
    rec: &'a mut LayerRecord,
    key: &[u8; 4],
) -> io::Result<Option<&'a mut TaggedBlock>> {
    let mut blocks = rec.blocks.iter_mut().filter(|b| &b.key == key);
    let first = blocks.next();
    if blocks.next().is_some() {
        return Err(unsupported());
    }
    Ok(first)
}

pub(super) fn write_locks(rec: &mut LayerRecord, info: &LayerInfo) -> io::Result<()> {
    let mut current = info.clone();
    read_locks(rec, &mut current);
    if info.locked == current.locked
        && info.alpha_lock == current.alpha_lock
        && info.position_locked == current.position_locked
    {
        return Ok(());
    }
    if current.alpha_lock != info.alpha_lock {
        rec.flags.set_transparency_protected(info.alpha_lock);
    }
    let existing = single_block(rec, b"lspf")?;
    let mut bits = match existing.as_ref() {
        Some(block) => u32::from_be_bytes(
            block
                .data
                .get(..4)
                .ok_or_else(unsupported)?
                .try_into()
                .unwrap(),
        ),
        None => 0,
    };
    if current.locked != info.locked {
        if info.locked {
            bits |= LOCK_ALL
        } else {
            bits &= !(COMPOSITE | LOCK_ALL)
        }
    }
    if current.alpha_lock != info.alpha_lock {
        if info.alpha_lock {
            bits |= ALPHA
        } else {
            bits &= !ALPHA
        }
    }
    if current.position_locked != info.position_locked {
        if info.position_locked {
            bits |= POSITION
        } else {
            bits &= !POSITION
        }
    }
    if let Some(block) = existing {
        block.data[..4].copy_from_slice(&bits.to_be_bytes());
    } else if bits != 0 {
        rec.blocks
            .push(TaggedBlock::new(*b"lspf", bits.to_be_bytes().to_vec()));
    }
    Ok(())
}

fn update_properties(rec: &mut LayerRecord, prev: &LayerInfo, next: &LayerInfo) -> io::Result<()> {
    if prev.name != next.name {
        if imported_name(&next.name, next.id) != next.name {
            return Err(unsupported());
        }
        let unicode = TaggedBlock::unicode_name(&next.name);
        if let Some(old) = single_block(rec, b"luni")? {
            *old = unicode;
        } else {
            rec.blocks.push(unicode);
        }
        rec.name = next
            .name
            .chars()
            .take(255)
            .map(|c| {
                if c.is_ascii() && !c.is_ascii_control() {
                    c as u8
                } else {
                    b'?'
                }
            })
            .collect();
    }
    if prev.blend != next.blend || prev.pass_through != next.pass_through {
        let mode = if next.pass_through {
            P::PassThrough
        } else {
            to_blend(next.blend)
        };
        // Group records can carry a second blend key as well as a group
        // subtype. Only patch that key, leaving folder state and subtype intact.
        rec.blend_mode = mode;
        let mut found = false;
        for b in &mut rec.blocks {
            if !matches!(&b.key, b"lsct" | b"lsdk") {
                continue;
            }
            if found {
                return Err(unsupported());
            }
            found = true;
            if b.data.len() == 4 {
                continue;
            }
            if b.data.get(4..8) != Some(b"8BIM") || b.data.len() < 12 {
                return Err(unsupported());
            }
            b.data[8..12].copy_from_slice(&mode.key());
        }
    }
    if prev.clip != next.clip {
        rec.clipping = u8::from(next.clip);
    }
    if prev.hidden != next.hidden {
        rec.flags.set_hidden(next.hidden);
    }
    if prev.opacity != next.opacity {
        // Opacity in the editor combines Photoshop Fill and Opacity.
        let fill = rec.fill_opacity();
        rec.opacity = (0..=255u8)
            .filter(|&op| mul(op, fill) == next.opacity)
            .min_by_key(|op| op.abs_diff(rec.opacity))
            .ok_or_else(unsupported)?;
    }
    if prev.locked != next.locked
        || prev.alpha_lock != next.alpha_lock
        || prev.position_locked != next.position_locked
    {
        write_locks(rec, next)?;
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum Slot {
    Original(usize),
    Added(usize),
}

// Recreate the file's bottom-up record order from Irism's stable IDs.
// Folder dividers belong BELOW the children; the actual folder belongs ABOVE.
// A new raster can be placed on either side of the divider without mutating it.
fn plan(
    page: &Page,
    parent: Option<u32>,
    before: &Page,
    indices: &[(usize, Option<usize>)],
    slots: &mut Vec<Slot>,
) -> io::Result<()> {
    for (index, layer) in page
        .layers
        .iter()
        .enumerate()
        .filter(|(_, l)| l.parent == parent)
    {
        let Some(old) = before.find(layer.id) else {
            if layer.kind != Kind::Paint {
                return Err(unsupported());
            }
            slots.push(Slot::Added(index));
            continue;
        };
        if before.layers[old].parent != parent || layer.kind != before.layers[old].kind {
            return Err(unsupported());
        }
        let (record, divider) = indices[old];
        if let Some(i) = divider {
            slots.push(Slot::Original(i));
            plan(page, Some(layer.id), before, indices, slots)?;
        }
        slots.push(Slot::Original(record));
    }
    Ok(())
}

// Adobe image resources 1024, 1026, 1044 and 1072 use file indices,
// parallel arrays, or the next available document ID. Selection IDs and
// links referencing existing layer IDs must never be renumbered.
fn arrange_records(
    source: &mut PsdFile,
    rendered: &mut PsdFile,
    page: &Page,
    slots: &[Slot],
) -> io::Result<()> {
    use rust_motion_psd::resources::ids::{LAYER_GROUP_INFO, LAYER_STATE};
    const ID_SEED: u16 = 1044;
    const ENABLED: u16 = 1072;
    let mut next = 1;
    for layer in source.layers() {
        if layer.block(b"lyid").is_some() {
            let id = layer.layer_id().ok_or_else(unsupported)?;
            next = next.max(id.checked_add(1).ok_or_else(unsupported)?);
        }
    }
    let old_len = source.layers().len();
    let deleted = slots.len() < old_len;
    let mut had_seed = false;
    for res in &mut source.resources {
        match res.id {
            ID_SEED => {
                had_seed = true;
                let seed =
                    u32::from_be_bytes(res.data.as_slice().try_into().map_err(|_| unsupported())?);
                next = next.max(seed);
            }
            LAYER_STATE => {
                let index =
                    u16::from_be_bytes(res.data.as_slice().try_into().map_err(|_| unsupported())?);
                if index == u16::MAX {
                    continue;
                }
                let updated = slots
                    .iter()
                    .position(|s| matches!(s,Slot::Original(i) if *i==index as usize))
                    .ok_or_else(unsupported)?;
                res.data = (updated as u16).to_be_bytes().to_vec();
            }
            LAYER_GROUP_INFO | ENABLED => {
                let new: &[u8] = if res.id == LAYER_GROUP_INFO {
                    &[0, 0]
                } else {
                    &[1]
                };
                let width = new.len();
                if res.data.len() != old_len * width {
                    return Err(unsupported());
                }
                let mut rows = Vec::with_capacity(slots.len() * width);
                for &slot in slots {
                    rows.extend_from_slice(match slot {
                        Slot::Original(i) => &res.data[i * width..(i + 1) * width],
                        Slot::Added(_) => new,
                    });
                }
                res.data = rows;
            }
            _ => {}
        }
    }
    let mut patched = Vec::with_capacity(slots.len());
    let mut old: Vec<_> = std::mem::take(source.layers_mut())
        .into_iter()
        .map(Some)
        .collect();
    let mut fresh = rendered.layers_mut().drain(..);
    for &slot in slots {
        match slot {
            Slot::Original(i) => {
                patched.push(old[i].take().ok_or_else(unsupported)?);
            }
            Slot::Added(i) => {
                let mut rec = fresh.next().ok_or_else(unsupported)?;
                *rec.block_mut(b"lyid").ok_or_else(unsupported)? = TaggedBlock::layer_id(next);
                next = next.checked_add(1).ok_or_else(unsupported)?;
                write_locks(&mut rec, &page.layers[i].info)?;
                patched.push(rec);
            }
        }
    }
    if fresh.next().is_some() {
        return Err(unsupported());
    }
    *source.layers_mut() = patched;
    if deleted && !had_seed {
        source.resources.push(rust_motion_psd::ImageResource::new(
            ID_SEED,
            next.to_be_bytes().to_vec(),
        ));
    }
    for res in &mut source.resources {
        if res.id == ID_SEED {
            res.data = next.to_be_bytes().to_vec();
        }
    }
    Ok(())
}

fn outside(page: &Page, r: Rect) -> bool {
    r.left < 0 || r.top < 0 || r.right > page.w as i32 || r.bottom > page.h as i32
}

fn same_mask(prev: &Layer, next: &Layer) -> bool {
    prev.info.mask == next.info.mask
        && prev.mask_enabled == next.mask_enabled
        && prev.mask_default == next.mask_default
        && prev.mask == next.mask
        && prev.same_outer(next, true)
}

fn update_mask(
    rec: &mut LayerRecord,
    version: Version,
    page: &Page,
    prev: &Layer,
    next: &Layer,
) -> io::Result<()> {
    if !next.info.mask
        || (prev.mask_default != next.mask_default && !matches!(next.mask_default, 0 | 255))
        || rec
            .blocks
            .iter()
            .any(|b| matches!(&b.key, b"vmsk" | b"vsms"))
    {
        return Err(unsupported());
    }
    if !prev.info.mask {
        // A mask not exposed by the importer may still have a record or a
        // cached channel. Also avoid changing an implicit opaque background.
        let ids = rec.channels.iter().map(|c| c.id).collect::<BTreeSet<_>>();
        if !matches!(rec.mask, MaskData::None)
            || ids.len() != rec.channels.len()
            || ids.iter().any(|id| !(-1..=2).contains(id))
            || (next.kind != Kind::Group && ids.len() != 4)
        {
            return Err(unsupported());
        }
        return append_mask(
            rec,
            version,
            mask_spec(page, next, byte_limit(version))?.ok_or_else(unsupported)?,
        );
    }
    let MaskData::Mask(mask) = &mut rec.mask else {
        return Err(unsupported());
    };
    // Dual/vector masks can have a separate cached -2 channel. Do not
    // overwrite it with the -3 real-mask data shown in Irism.
    if mask.real.is_some()
        || mask.parameters.is_some()
        || mask.flags & !LayerMask::FLAG_DISABLED != 0
        || rec.channels.iter().any(|c| c.id == -3)
        || rec.channels.iter().filter(|c| c.id == -2).count() != 1
        || mask.default_color != prev.mask_default
    {
        return Err(unsupported());
    }
    if next.mask_enabled {
        mask.flags &= !LayerMask::FLAG_DISABLED
    } else {
        mask.flags |= LayerMask::FLAG_DISABLED
    }
    // Inverting a uniform mask changes only its default in Irism. The PSD
    // still has explicit samples inside its rectangle; update both.
    let same_outside = prev.same_outer(next, true);
    if prev.mask_default != next.mask_default || prev.mask != next.mask || !same_outside {
        let base = if same_outside { mask.rect } else { Rect::default() };
        let area = planes::extent(page, next, &next.mask, next.mask_default, base)?;
        let ch = rec
            .channels
            .iter_mut()
            .find(|c| c.id == -2)
            .ok_or_else(unsupported)?;
        planes::write_channel(ch, version, page, next, &next.mask, area, next.mask_default)?;
        mask.rect = area;
        mask.default_color = next.mask_default;
    }
    Ok(())
}

fn update_pixels(
    rec: &mut LayerRecord,
    version: Version,
    page: &Page,
    prev: &Layer,
    next: &Layer,
    shared_text: bool,
) -> io::Result<()> {
    let text_changed = prev.extra.lettering != next.extra.lettering;
    let same_outside = prev.same_outer(next, false);
    if !text_changed && prev.tiles == next.tiles && same_outside {
        return Ok(());
    }
    // A rendered cache for a smart object, adjustment, styled text or other
    // unrecognized object must never become an editable raster by accident.
    if (rec.flags.bit4_useful() && rec.flags.pixel_data_irrelevant())
        || matches!(rec.mask, MaskData::Raw(_))
        || rec.blocks.iter().any(|b| {
            !matches!(
                &b.key,
                b"luni"
                    | b"lyid"
                    | b"lspf"
                    | b"clbl"
                    | b"infx"
                    | b"knko"
                    | b"tsly"
                    | b"lmgm"
                    | b"vmgm"
                    | b"iOpa"
                    | b"fxrp"
                    | b"lclr"
                    | b"shmd"
                    | b"lnsr"
            ) && !(text_changed && &b.key == b"TySh")
        })
    {
        return Err(unsupported());
    }
    let ids = rec.channels.iter().map(|c| c.id).collect::<BTreeSet<_>>();
    if ids.len() != rec.channels.len()
        || ids.iter().any(|id| !(-3..=2).contains(id))
        || !(0..=2).all(|i| ids.contains(&i))
    {
        return Err(unsupported());
    }
    let area = if text_changed {
        if shared_text
            || outside(page, rec.rect)
            || rec.blocks.iter().filter(|b| &b.key == b"TySh").count() != 1
        {
            return Err(unsupported());
        }
        let block = rec.block_mut(b"TySh").ok_or_else(unsupported)?;
        *block = type_layer::replace_original(
            block,
            prev.extra.lettering.as_ref().ok_or_else(unsupported)?,
            next.extra.lettering.as_ref().ok_or_else(unsupported)?,
        )
        .ok_or_else(unsupported)?;
        planes::extent(page, next, &next.tiles, 0, Rect::default())?
    } else {
        if next.kind != Kind::Paint {
            return Err(unsupported());
        }
        // A moved layer can be far away from its old position. Include all
        // current pixels without allocating the gap to the old rectangle.
        let base = if same_outside { rec.rect } else { Rect::default() };
        planes::extent(page, next, &next.tiles, 0, base)?
    };
    if rec.layer_mask().is_some_and(|m| {
        (m.flags | m.real.map_or(0, |real| real.flags)) & LayerMask::FLAG_RELATIVE != 0
    })
        && (area.left, area.top) != (rec.rect.left, rec.rect.top)
    {
        return Err(unsupported());
    }
    // A background with no transparency channel can be painted while fully
    // opaque. Reject expansion or erasure rather than change background semantics.
    if !ids.contains(&-1) && area != rec.rect {
        return Err(unsupported());
    }
    for ch in &mut rec.channels {
        if ch.id >= -1 {
            planes::write_channel(ch, version, page, next, &next.tiles, area, 0)?;
        }
    }
    rec.rect = area;
    Ok(())
}

pub(crate) fn preserve(data: Vec<u8>, before: &Snapshot, now: &Snapshot) -> io::Result<Vec<u8>> {
    if data.len() > crate::memory::exchange_limit() {
        return Err(too_large());
    }
    let budget = planes::ReadBudget::new(data.len());
    let mut source = PsdFile::from_bytes(&data).map_err(io::Error::other)?;
    // Parsed channels own their bytes. Release the original buffer before
    // reconstructing any pixel planes or serializing the edited copy.
    drop(data);
    let version = source.header.version;
    if source.header.color_mode != ColorMode::Rgb
        || source.header.depth != 8
        // The reader consumed the active layer store. A second layer store
        // could otherwise make another editor display a different document.
        || source.global_blocks.iter().any(|b|matches!(&b.key, b"Layr"|b"Lr16"|b"Lr32"))
        || source.header.channels < 3
    {
        return Err(unsupported());
    }
    let mut original = Vec::new();
    let mut offset = 0;
    original_indices(
        &source.layer_tree_max_depth(MAX_DEPTH + 1),
        &mut original,
        &mut offset,
    )?;
    if original.len() != before.layers.len() || offset != source.layers().len() {
        return Err(unsupported());
    }
    let mut slots = Vec::new();
    plan(now, None, before, &original, &mut slots)?;
    let reordered = stack::validate(&source, before, now, &original, &slots)?;
    let shared_text = source.global_block(b"Txt2").is_some();
    let mut pixels_unchanged = !reordered;
    for (i, &(index, _)) in original.iter().enumerate() {
        let rec = &mut source.layers_mut()[index];
        let prev = &before.layers[i];
        let Some(j) = now.find(prev.id) else {
            continue;
        };
        let next = &now.layers[j];
        let mask_unchanged = same_mask(prev, next);
        if prev.info == next.info
            && prev.tiles == next.tiles
            && prev.same_outer(next, false)
            && mask_unchanged
            && prev.extra.lettering == next.extra.lettering
        {
            continue;
        }
        pixels_unchanged &= prev.hidden == next.hidden
            && prev.opacity == next.opacity
            && prev.blend == next.blend
            && prev.clip == next.clip
            && prev.pass_through == next.pass_through
            && prev.tiles == next.tiles
            && mask_unchanged
            && prev.extra.lettering == next.extra.lettering;
        update_properties(rec, &prev.info, &next.info)?;
        if !mask_unchanged {
            update_mask(rec, version, now, prev, next)?;
        }
        update_pixels(rec, version, now, prev, next, shared_text)?;
    }
    let added = now.layers.get(original.len()..).unwrap_or_default();
    if pixels_unchanged && added.is_empty() {
        return serialize(source);
    }
    let top_only = pixels_unchanged
        && !reordered
        && slots
            .iter()
            .take(source.layers().len())
            .all(|s| matches!(s, Slot::Original(_)))
        && added.first().is_some_and(|l| !l.clip);
    composite::update(
        &mut source,
        before,
        now,
        top_only.then_some(added),
        budget,
    )?;
    // Only ask the builder for new layer records. A 1x1 placeholder keeps
    // this separate from the full-resolution composite patched above.
    if reordered || slots.iter().any(|s| matches!(s, Slot::Added(_))) {
        let mut builder = PsdBuilder::new(1, 1).version(version);
        for &slot in &slots {
            if let Slot::Added(i) = slot {
                builder.push_layer(layer_spec(&now.layers[i]));
            }
        }
        let mut rendered = builder.build().map_err(io::Error::other)?;
        let mut available = byte_limit(version)
            .checked_sub(source.image_data.data.len())
            .ok_or_else(too_large)?;
        let mut fresh = rendered.layers_mut().iter_mut();
        for &slot in &slots {
            if let Slot::Added(i) = slot {
                let rec = fresh.next().ok_or_else(unsupported)?;
                encode_layer(now, &now.layers[i], rec, version, &mut available)?;
            }
        }
        arrange_records(&mut source, &mut rendered, now, &slots)?;
    }
    serialize(source)
}

fn serialize(mut source: PsdFile) -> io::Result<Vec<u8>> {
    let version = source.header.version;
    // Encoded channel lengths can change even when layer bounds do not.
    // Refresh conventional padding only. Reject opaque trailing information
    // rather than silently discarding it or misaligning later tagged blocks.
    let info = source.layer_info.as_mut().ok_or_else(unsupported)?;
    let custom = |bytes: &Vec<u8>| bytes.len() > 3 || bytes.iter().any(|&v| v != 0);
    if info.padding.as_ref().is_some_and(custom) {
        return Err(unsupported());
    }
    info.pad_to(version, 4).map_err(io::Error::other)?;
    if let rust_motion_psd::LayerInfoPlacement::GlobalBlock { padding, .. } =
        &mut source.layer_info_placement
    {
        if padding.as_ref().is_some_and(custom) {
            return Err(unsupported());
        }
        *padding = None;
    }
    serialize_file(&source)
}
