//! Safe permutations of independent raster records. The application layer
//! order excludes folder dividers, but PSD resource arrays include them.
use super::*;
use rust_motion_psd::resources::ids;

fn clip_base(page: &Page, i: usize) -> Option<u32> {
    let l = &page.layers[i];
    page.layers[..i]
        .iter()
        .rev()
        .find(|a| a.parent == l.parent && !a.clip)
        .map(|a| a.id)
}

fn independent(page: &Page, index: usize) -> bool {
    let layer = &page.layers[index];
    layer.kind == Kind::Paint
        && layer.role == Role::Artwork
        && !layer.clip
        && !page.layers[index + 1..]
            .iter()
            .find(|l| l.parent == layer.parent)
            .is_some_and(|l| l.clip)
        && page
            .chain(index)
            .is_some_and(|chain| chain.iter().all(|&i| !page.layers[i].locked))
}

fn plain_record(rec: &LayerRecord) -> bool {
    let channels = rec.channels.iter().map(|c| c.id).collect::<BTreeSet<_>>();
    // Photoshop backgrounds with implicit opacity must stay at the bottom.
    if !(-1..=2).all(|id| channels.contains(&id))
        || channels.len() != rec.channels.len()
        || channels.iter().any(|id| !(-2..=2).contains(id))
        || rec.clipping != 0
        || rec.extra_trailing.iter().any(|&v| v != 0)
        || (rec.flags.bit4_useful() && rec.flags.pixel_data_irrelevant())
        || matches!(rec.blend_mode, P::Unknown(_) | P::Dissolve | P::PassThrough)
        || !rec
            .blending_ranges
            .data
            .chunks(8)
            .all(|row| row == [0, 0, 255, 255, 0, 0, 255, 255])
        || rec.blocks.iter().any(|b| {
            !matches!(
                &b.key,
                b"luni"
                    | b"lyid"
                    | b"lspf"
                    | b"clbl"
                    | b"infx"
                    | b"tsly"
                    | b"iOpa"
                    | b"lclr"
                    | b"fxrp"
                    | b"lmgm"
            )
        })
    {
        return false;
    }
    if let Some(lock) = rec.block(b"lspf") {
        let Ok(bytes) = <&[u8; 4]>::try_from(lock.data.as_slice()) else {
            return false;
        };
        if u32::from_be_bytes(*bytes) & !ALPHA != 0 {
            return false;
        }
    }
    match &rec.mask {
        MaskData::None => !channels.contains(&-2),
        MaskData::Mask(m) => {
            channels.contains(&-2)
                && m.real.is_none()
                && m.parameters.is_none()
                && m.flags & !LayerMask::FLAG_DISABLED == 0
        }
        MaskData::Raw(_) => false,
    }
}

fn can_remove(source: &PsdFile, before: &Page, slots: &[Slot], removed: &BTreeSet<usize>) -> bool {
    // Deleting a record can leave live references in an opaque object, an old
    // preview, a layer comp, or a linked set. Restrict deletion to flat,
    // ordinary originals with known resource layouts. Never delete and insert
    // in a single operation; similar-looking new layers aren't old layers.
    if slots.iter().any(|s| matches!(s, Slot::Added(_)))
        || !source.global_blocks.is_empty()
        || source
            .global_layer_mask
            .as_ref()
            .is_some_and(|m| !m.data.is_empty())
        || before
            .layers
            .iter()
            .any(|l| l.kind != Kind::Paint || l.parent.is_some())
        || source.layers().iter().any(|rec| !plain_record(rec))
        || source.resources.iter().any(|res| {
            !matches!(
                res.id,
                ids::RESOLUTION_INFO
                    | ids::LAYER_STATE
                    | ids::LAYER_GROUP_INFO
                    | ids::ICC_PROFILE
                    | 1044
                    | ids::VERSION_INFO
                    | 1069
                    | 1072
            )
        })
    {
        return false;
    }
    for &i in removed {
        let rec = &source.layers()[i];
        if !rec.is_visible()
            || rec.layer_mask().is_some()
            || outside(before, rec.rect)
            || rec.layer_id().is_none()
            || rec.flags.transparency_protected()
        {
            return false;
        }
        // Selection IDs identify actual records, not file positions.
        for res in source.resources.iter().filter(|r| r.id == 1069) {
            if res.data.len() < 2 {
                return false;
            }
            let n = u16::from_be_bytes([res.data[0], res.data[1]]) as usize;
            if res.data.len() != 2 + n * 4
                || res.data[2..]
                    .chunks_exact(4)
                    .any(|v| Some(u32::from_be_bytes(v.try_into().unwrap())) == rec.layer_id())
            {
                return false;
            }
        }
    }
    true
}

/// Returns true when surviving originals changed order or a layer was removed.
/// Insertions alone use the separate insertion path.
pub(super) fn validate(
    source: &PsdFile,
    before: &Page,
    after: &Page,
    indices: &[(usize, Option<usize>)],
    slots: &[Slot],
) -> io::Result<bool> {
    let count = source.layers().len();
    let mut positions = vec![None; count];
    for (pos, slot) in slots.iter().enumerate() {
        if let Slot::Original(i) = *slot
            && positions[i].replace(pos).is_some()
        {
            return Err(unsupported());
        }
    }
    let mut logical = vec![None; count];
    for (i, &(record, _)) in indices.iter().enumerate() {
        logical[record] = Some(i);
        let l = &before.layers[i];
        if let Some(j) = after.find(l.id)
            && l.clip
            && after.layers[j].clip
            && clip_base(before, i) != clip_base(after, j)
        {
            return Err(unsupported());
        }
    }
    let mut removed = BTreeSet::new();
    let mut affected = BTreeSet::new();
    for (i, &a) in positions.iter().enumerate() {
        let Some(a) = a else {
            removed.insert(i);
            affected.insert(i);
            continue;
        };
        // Check both ends of every inversion. Even a stationary group must
        // not be crossed by two rasters swapping sides around that group.
        for (j, &b) in positions.iter().enumerate().skip(i + 1) {
            if b.is_some_and(|b| b < a) {
                affected.insert(i);
                affected.insert(j);
            }
        }
    }
    if affected.is_empty() {
        return Ok(false);
    }
    if source
        .global_blocks
        .iter()
        .any(|b| !matches!(&b.key, b"Mtrn" | b"Patt" | b"Pat2" | b"Pat3"))
        || !removed.is_empty() && !can_remove(source, before, slots, &removed)
    {
        return Err(unsupported());
    }
    let mut used = BTreeSet::new();
    for rec in source.layers() {
        if rec.block(b"lyid").is_some() && !used.insert(rec.layer_id().ok_or_else(unsupported)?) {
            return Err(unsupported());
        }
    }
    for i in affected {
        let j = logical[i].ok_or_else(unsupported)?;
        if !plain_record(&source.layers()[i])
            || !independent(before, j)
            || after
                .find(before.layers[j].id)
                .is_some_and(|k| !independent(after, k))
        {
            return Err(unsupported());
        }
        for res in source
            .resources
            .iter()
            .filter(|r| r.id == ids::LAYER_GROUP_INFO)
        {
            if res.data.get(i * 2..i * 2 + 2) != Some(&[0, 0]) {
                return Err(unsupported());
            }
        }
    }
    Ok(true)
}
