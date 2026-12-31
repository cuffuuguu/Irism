//! A CSP pass-through folder caches the backdrop as well as its children.
//! An edit below the folder can therefore be hidden by a *sibling* cache.
//! Keep the mipmap descriptors and remove only derived render payloads.
use super::*;
use csp_format::database::{columns, quote, value_as_text};
use std::collections::BTreeMap;

type Children = BTreeMap<Option<u32>, Vec<usize>>;

fn children(doc: &Snapshot) -> Children {
    let mut index = Children::new();
    for (i, layer) in doc.layers.iter().enumerate() {
        index.entry(layer.parent).or_default().push(i);
    }
    index
}

struct Changes<'a> {
    stack: &'a stack::Stack,
    before: &'a Snapshot,
    now: &'a Snapshot,
    original: Children,
    current: Children,
    ink: &'a BTreeSet<u32>,
}

impl Changes<'_> {
    /// Traverse the final bottom-to-top tree. Once the child order diverges,
    /// higher dependent nodes see a different backdrop even if their own
    /// pixels and settings are unchanged. Isolated folders reset this flag.
    fn visit(
        &self,
        parent: Option<u32>,
        mut backdrop: bool,
        targets: &mut Vec<(i64, bool)>,
        depth: usize,
    ) -> io::Result<bool> {
        if depth > MAX_DEPTH {
            return Err(unsupported());
        }
        let old = self
            .original
            .get(&parent)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let new = self
            .current
            .get(&parent)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let mut changed = old.len() != new.len();
        for (pos, &i) in new.iter().enumerate() {
            let layer = &self.now.layers[i];
            let entry = self.stack.get(layer.id)?;
            let reorder = old.get(pos).map(|&j| self.before.layers[j].id) != Some(layer.id);
            backdrop |= reorder;
            let direct = self.ink.contains(&layer.id);
            let mut dirty = direct || reorder;
            if entry.kind.is_folder() {
                let was_pass = entry
                    .original
                    .is_some_and(|j| self.before.layers[j].pass_through);
                let inherited = layer.pass_through && backdrop || was_pass != layer.pass_through;
                let nested = self.visit(Some(layer.id), inherited, targets, depth + 1)?;
                // Reordering an isolated group affects the layers above it,
                // but not its own cached contents.
                if inherited || nested || direct {
                    targets.push((entry.id, true));
                    dirty = true;
                }
            } else if entry.kind == LayerKind::Correction && (backdrop || direct) {
                // Unknown corrections can be represented by cached pixels in
                // Irism. Never discard those pixels as a normal adjustment.
                targets.push((
                    entry.id,
                    layer.kind == Kind::Adjustment && layer.adjustment.is_some(),
                ));
                dirty = true;
            }
            changed |= dirty;
            backdrop |= dirty;
        }
        Ok(changed)
    }
}

pub(in crate::clip) fn invalidate(
    file: &mut Clip,
    stack: &stack::Stack,
    before: &Snapshot,
    now: &Snapshot,
    ink: &BTreeSet<u32>,
) -> io::Result<()> {
    let changes = Changes {
        stack,
        before,
        now,
        original: children(before),
        current: children(now),
        ink,
    };
    let mut targets = Vec::new();
    // Only real layers participate. CSP 5.2.2 recomposes the root on open,
    // even with the saved root bitmap present. Keep that source block intact.
    changes.visit(None, false, &mut targets, 0)?;
    if targets.is_empty() {
        return Ok(());
    }
    let mut keys = BTreeSet::new();
    for (id, rebuildable) in targets {
        collect(file, id, rebuildable, &mut keys)?;
    }
    if keys.is_empty() {
        return Ok(());
    }
    check_external(file, &keys)?;
    for key in keys {
        if !file.remove_external(&key) {
            return Err(unsupported());
        }
    }
    Ok(())
}

// Validate the entire batch before removing anything. The same key may
// also have a non-Offscreen owner in a CSP extension table.
pub(super) fn check_external(file: &Clip, keys: &BTreeSet<String>) -> io::Result<()> {
    let mut seen = BTreeSet::new();
    for (table, column, key) in file.external_references().map_err(err)? {
        if keys.contains(&key)
            && (table != "Offscreen" || column != "BlockData" || !seen.insert(key))
        {
            return Err(unsupported());
        }
    }
    if &seen != keys {
        return Err(unsupported());
    }
    Ok(())
}

fn collect(file: &Clip, id: i64, rebuildable: bool, keys: &mut BTreeSet<String>) -> io::Result<()> {
    let layer = file.layers.get(id).ok_or_else(unsupported)?;
    let m = layer.render_mipmap;
    if m == 0 {
        return Ok(());
    }
    let mip = file.mipmap(m).map_err(err)?.ok_or_else(unsupported)?;
    let mut present = Vec::new();
    for level in &mip.levels {
        let row = file
            .row("Offscreen", level.offscreen)
            .map_err(err)?
            .ok_or_else(unsupported)?;
        if let Some(key) = row.get("BlockData").and_then(value_as_text)
            && file.external(&key).is_some()
        {
            present.push((level, key));
        }
    }
    if present.is_empty() {
        return Ok(());
    }
    let canvas = file.canvas.main_id;
    // A folder bit takes precedence over other layer types in the reader.
    // Do not mistake a hybrid layer's only drawing for a folder cache.
    let derived = match layer.kind {
        LayerKind::Folder | LayerKind::FrameFolder => {
            matches!(layer.layer_type, 0 | 2)
                && !layer.row.is_set("TextLayerString")
                && ![
                    "GradationFillInfo",
                    "FilterLayerInfo",
                    "FirstLayerObject",
                    "ResizableImageInfo",
                ]
                .iter()
                .any(|column| layer.row.truthy(column))
        }
        LayerKind::Correction => {
            layer.layer_type & 1 == 0 && layer.row.blob("FilterLayerInfo").is_some()
        }
        _ => false,
    };
    if !rebuildable
        || mip.layer_id != id
        || mip.count != mip.levels.len() as i64
        || layer.row.int("CanvasId") != canvas
        || !derived
    {
        return Err(unsupported());
    }
    check_chain(file, &mip, false)?;
    for (level, key) in present {
        check_owner(file, id, level.offscreen)?;
        if !keys.insert(key) {
            return Err(unsupported());
        }
    }
    Ok(())
}

// Ordinary pixel and mask edits also replace external chunks. A valid
// reference on the intended layer does not rule out other chain owners.
pub(super) fn check_chain(
    file: &Clip,
    mip: &csp_format::clip::Mipmap,
    mask: bool,
) -> io::Result<()> {
    let (m, id, canvas) = (mip.main_id, mip.layer_id, file.canvas.main_id);
    let owner = if mask { "LayerLayerMaskMipmap" } else { "LayerRenderMipmap" };
    let db = file.database();
    let unique: bool = db
        .query_row(
            &format!("SELECT (SELECT COUNT(*) FROM Mipmap WHERE MainId=?1)=1
             AND EXISTS(SELECT 1 FROM Mipmap WHERE MainId=?1 AND CanvasId=?2)
             AND (SELECT COUNT(*) FROM Layer WHERE {owner}=?1)=1
             AND EXISTS(SELECT 1 FROM Layer WHERE {owner}=?1 AND CanvasId=?2 AND MainId=?3)"),
            params![m, canvas, id],
            |r| r.get(0),
        )
        .map_err(err)?;
    if !unique {
        return Err(unsupported());
    }
    // Include aliases on the same row, masks, frame lines and original
    // material mipmaps, even for optional columns absent on older canvases.
    for (name, _) in columns(db, "Layer").map_err(err)? {
        if name.ends_with("Mipmap") && name != owner {
            let sql = format!(
                "SELECT EXISTS(SELECT 1 FROM Layer WHERE {}=?1)",
                quote(&name)
            );
            if db
                .query_row(&sql, [m], |r| r.get::<_, bool>(0))
                .map_err(err)?
            {
                return Err(unsupported());
            }
        }
    }
    for level in &mip.levels {
        // A second chain can share a MipmapInfo node (and thus all its
        // descendants), even if only one row references the Offscreen.
        let owned: bool = db
            .query_row(
                "SELECT (SELECT COUNT(*) FROM MipmapInfo WHERE MainId=?1)=1
             AND EXISTS(SELECT 1 FROM MipmapInfo WHERE MainId=?1 AND LayerId=?2 AND CanvasId=?3)
             AND (SELECT COUNT(*) FROM Mipmap WHERE BaseMipmapInfo=?1)
                +(SELECT COUNT(*) FROM MipmapInfo WHERE NextIndex=?1)=1
             AND (SELECT COUNT(*) FROM Offscreen WHERE MainId=?4)=1
             AND EXISTS(SELECT 1 FROM Offscreen WHERE MainId=?4 AND CanvasId=?3)",
                params![level.info_id, id, canvas, level.offscreen],
                |r| r.get(0),
            )
            .map_err(err)?;
        if !owned {
            return Err(unsupported());
        }
    }
    Ok(())
}
