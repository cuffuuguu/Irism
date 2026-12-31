//! Reconcile Irism's bottom-to-top postorder stack with CSP's linked layer
//! tree. Names and stack positions can change; a layer's Irism id does not.
use super::*;
use crate::exchange::unsupported;
use std::collections::BTreeMap;
mod erase;

// Allow only the per-kind data for which we can produce a real CLIP edit.
// In particular, RGB channel curves and plugin payloads must stay untouched.
// A painted layer's brush history is local to Irism; export its rendered ink.
fn stable_extra(layer: &Layer, original: &Extra) -> bool {
    if layer.extra.as_ref() == original {
        return true;
    }
    let mut permitted = original.clone();
    permitted.traces.clone_from(&layer.extra.traces);
    match layer.kind {
        Kind::Lettering => permitted.lettering.clone_from(&layer.extra.lettering),
        Kind::Vector => permitted.vector.clone_from(&layer.extra.vector),
        Kind::Adjustment if matches!(layer.adjustment, Some(ToneAdjustment::ClipCurves(..)))
            && original.clip_curve_points.as_ref().map(|p| p.len())
                == layer.extra.clip_curve_points.as_ref().map(|p| p.len()) => {
            permitted.clip_curve_points.clone_from(&layer.extra.clip_curve_points);
        }
        Kind::Paint if original.clip_gradient.is_some() && layer.extra.clip_gradient.is_some() => {
            permitted.clip_gradient = layer.extra.clip_gradient;
        }
        _ => (),
    }
    &permitted == layer.extra.as_ref()
}

fn clipping_bases(doc: &Snapshot) -> BTreeMap<u32, Option<u32>> {
    let mut base = BTreeMap::new();
    let mut result = BTreeMap::new();
    for l in &doc.layers {
        if l.clip {
            result.insert(l.id, base.get(&l.parent).copied());
        } else {
            base.insert(l.parent, l.id);
        }
    }
    result
}

pub(crate) fn check(before: &Snapshot, now: &Snapshot) -> io::Result<bool> {
    let previous_bases = clipping_bases(before);
    let current_bases = clipping_bases(now);
    let mut changed = before.layers.len() != now.layers.len();
    let mut removed = false;
    for (i, a) in before.layers.iter().enumerate() {
        let Some(j) = now.find(a.id) else {
            // Paint is also the fallback for foreign objects. Check the
            // original CSP node and all its references in prepare() too.
            if a.kind != Kind::Paint
                || a.role != Role::Artwork
                || a.info.mask
                || a.clip
                || a.locked
                || a.alpha_lock
                || a.extra.clip_gradient.is_some()
                || !before.unlocked(i)
            {
                return Err(unsupported());
            }
            removed = true;
            continue;
        };
        let b = &now.layers[j];
        // Moving a whole clipping chain is safe. Silently attaching the
        // existing chain to another object can change CSP-only effects.
        if a.clip && b.clip && previous_bases.get(&a.id) != current_bases.get(&a.id) {
            return Err(unsupported());
        }
        let outer_ink = !a.same_outer(b, false);
        let outer_mask = !a.same_outer(b, true);
        let mut info = a.info.clone();
        info.name.clone_from(&b.name);
        info.parent = b.parent;
        info.hidden = b.hidden;
        info.opacity = b.opacity;
        info.blend = b.blend;
        info.pass_through = b.pass_through;
        info.clip = b.clip;
        info.locked = b.locked;
        info.alpha_lock = b.alpha_lock;
        if a.kind == Kind::Adjustment && b.kind == Kind::Adjustment {
            info.adjustment = b.adjustment;
        }
        if b.info.mask && (a.info.mask
            || matches!(a.kind, Kind::Paint | Kind::Group) && a.role == Role::Artwork)
        {
            info.mask = true;
            info.mask_enabled = b.mask_enabled;
            info.mask_default = b.mask_default;
        }
        if info != b.info
            || ((a.mask != b.mask || outer_mask) && !b.info.mask)
            || outer_ink && (b.kind != Kind::Paint || b.role != Role::Artwork)
            || a.pigment != b.pigment
            || a.guard != b.guard
            || a.divider != b.divider
            || !stable_extra(b, &a.extra)
            || a.tiles != b.tiles
                && (!matches!(b.kind, Kind::Paint | Kind::Lettering | Kind::Vector)
                    || b.role != Role::Artwork)
        {
            return Err(unsupported());
        }
        changed |= i != j
            || outer_ink
            || outer_mask
            || a.info != b.info
            || a.tiles != b.tiles
            || a.mask != b.mask
            || a.extra.lettering != b.extra.lettering
            || a.extra.vector != b.extra.vector
            || a.extra.clip_curve_points != b.extra.clip_curve_points
            || a.extra.clip_gradient != b.extra.clip_gradient;
    }
    for b in now.layers.iter().filter(|b| before.find(b.id).is_none()) {
        // Do not let an added lookalike be mistaken for a deleted original.
        // A separate save/reopen also prevents recycling one of the old IDs.
        if removed
            || !matches!(b.kind, Kind::Paint | Kind::Group)
            || b.position_locked || b.mask_unlinked || b.palette_color.is_some()
            || b.role != Role::Artwork
            || !b.info.mask && (!b.mask.is_empty() || b.outer_bounds(true).is_some())
            || b.kind == Kind::Group && b.outer_bounds(false).is_some()
            || b.adjustment.is_some()
            || b.source.is_some()
            || !stable_extra(b, &Extra::default())
            || !b.pigment.is_empty()
            || !b.guard.is_empty()
            || !b.divider.is_empty()
        {
            return Err(unsupported());
        }
    }
    Ok(changed)
}

#[derive(Clone, Copy)]
pub(super) struct Entry {
    pub id: i64,
    pub kind: LayerKind,
    pub original: Option<usize>,
}
pub(super) struct Stack {
    items: BTreeMap<u32, Entry>,
    root: i64,
    deleted: bool,
}

pub(super) fn postorder(nodes: &[LayerNode], out: &mut Vec<(i64, LayerKind)>) {
    for n in nodes {
        postorder(&n.children, out);
        out.push((n.layer.main_id, n.layer.kind));
    }
}

/// Pack only the occupied tile rectangle for a newly added raster. This is
/// a temporary transfer window: the CLIP mipmap itself still spans the full
/// canvas. A preview uses exact integer box boundaries or the original full
/// image, so cropping never shifts the phase of the resampling filter.
pub(super) fn raster_window(
    page: &Page,
    layer: &Layer,
    preview_size: Option<(u32, u32)>,
) -> io::Result<(RgbaImage, (i64, i64))> {
    let ink = &layer.tiles;
    let (w, h) = (page.w, page.h);
    let size = preview_size.unwrap_or((w as u32, h as u32));
    let (pw, ph) = (size.0 as usize, size.1 as usize);
    if !shape_ok(pw, ph) || ink.is_empty() {
        return Err(unsupported());
    }
    let aligned = w % pw == 0 && h % ph == 0;
    let (sx, sy) = if aligned { (w / pw, h / ph) } else { (1, 1) };
    let cols = page.cols();
    let corner = |k: u32| ((k as usize % cols) * SIDE, (k as usize / cols) * SIDE);
    let (mut left, mut top, mut right, mut bottom) =
        if aligned { (w, h, 0, 0) } else { (0, 0, w, h) };
    for &key in ink.keys() {
        let (x, y) = corner(key);
        if x >= w || y >= h {
            return Err(unsupported());
        }
        left = left.min(x / sx * sx);
        top = top.min(y / sy * sy);
        right = right.max(((x + SIDE).div_ceil(sx) * sx).min(w));
        bottom = bottom.max(((y + SIDE).div_ceil(sy) * sy).min(h));
    }
    let (width, height) = (right - left, bottom - top);
    let mut image = RgbaImage::try_new(width as u32, height as u32).map_err(err)?;
    // A preview blends the retouch over CSP's original composite. Apply its
    // mask before downsampling, but keep the editable colour plane intact.
    let masked = preview_size.is_some() && layer.info.mask && layer.mask_enabled;
    for (&key, tile) in ink.iter() {
        let (x, y) = corner(key);
        let n = (w - x).min(SIDE) * 4;
        let mask = layer.mask.get(&key);
        for r in 0..(h - y).min(SIDE) {
            let dst = ((y + r - top) * width + x - left) * 4;
            let src = r * SIDE * 4;
            let row = &mut image.pixels[dst..dst + n];
            row.copy_from_slice(&tile[src..src + n]);
            if masked {
                for (i, pixel) in row.chunks_exact_mut(4).enumerate() {
                    let alpha = mask.map_or(layer.mask_default, |m| m[r * SIDE + i]);
                    pixel[3] = mul(pixel[3], alpha);
                }
            }
        }
    }
    if !aligned {
        image = image.resize_area(size.0, size.1);
    } else if sx != 1 || sy != 1 {
        image = image.resize_area((width / sx) as u32, (height / sy) as u32);
    }
    Ok((image, ((left / sx) as i64, (top / sy) as i64)))
}

impl Stack {
    pub fn prepare(file: &mut Clip, before: &Snapshot, now: &Snapshot) -> io::Result<Self> {
        let mut original = Vec::new();
        postorder(&file.layers.root.children, &mut original);
        if original.len() != before.layers.len() || !file.layers.unreachable.is_empty() {
            return Err(unsupported());
        }
        let mut result = Self {
            items: BTreeMap::new(),
            root: file.canvas.root_folder,
            deleted: false,
        };
        let mut removals = Vec::new();
        for (i, (id, kind)) in original.into_iter().enumerate() {
            if now.find(before.layers[i].id).is_none() {
                removals.push(id);
                continue;
            }
            result.items.insert(
                before.layers[i].id,
                Entry {
                    id,
                    kind,
                    original: Some(i),
                },
            );
        }
        if !removals.is_empty() {
            if result.items.len() != now.layers.len() {
                return Err(unsupported());
            }
            erase::apply(file, &removals)?;
            result.deleted = true;
        }
        // Parents are last in Irism's postorder. Allocate new folders before
        // their children. Link order is set in a separate pass below.
        for layer in now.layers.iter().rev() {
            if result.items.contains_key(&layer.id) {
                continue;
            }
            let parent = result.parent(layer)?;
            let (spec, kind) = match layer.kind {
                Kind::Group => (NewLayer::Folder, LayerKind::Folder),
                Kind::Paint => (NewLayer::Raster, LayerKind::Raster),
                _ => return Err(unsupported()),
            };
            let id = file.add_layer(parent, spec, &layer.name).map_err(err)?;
            if layer.outer_bounds(false).is_some() {
                patch::layer_pixels(file, id, None, layer, false, None)?;
            } else if !layer.tiles.is_empty() {
                let (pixels, offset) = raster_window(now, layer, None)?;
                file.set_layer_pixels(id, &pixels, offset).map_err(err)?;
            }
            result.items.insert(
                layer.id,
                Entry {
                    id,
                    kind,
                    original: None,
                },
            );
        }
        Ok(result)
    }

    pub fn get(&self, id: u32) -> io::Result<Entry> {
        self.items.get(&id).copied().ok_or_else(unsupported)
    }
    pub(super) fn parent(&self, l: &Layer) -> io::Result<i64> {
        match l.parent {
            Some(id) => Ok(self.get(id)?.id),
            None => Ok(self.root),
        }
    }

    /// Rewire each sibling chain once. The typed view is reloaded only
    /// when all chains are consistent, so crossing moves cannot orphan data.
    pub fn relink(&self, file: &mut Clip, now: &Snapshot) -> io::Result<()> {
        let mut first = BTreeMap::new();
        first.insert(self.root, 0i64);
        let db = file.database();
        for l in now.layers.iter().rev() {
            let id = self.get(l.id)?.id;
            let next = first.insert(self.parent(l)?, id).unwrap_or_default();
            if l.kind == Kind::Group {
                first.entry(id).or_default();
            }
            db.execute("UPDATE Layer SET LayerNextIndex=?1 WHERE MainId=?2 AND COALESCE(LayerNextIndex,0)<>?1",
                params![next,id]).map_err(err)?;
        }
        for (folder, child) in first {
            db.execute("UPDATE Layer SET LayerFirstChildIndex=?1 WHERE MainId=?2 AND COALESCE(LayerFirstChildIndex,0)<>?1",
                params![child,folder]).map_err(err)?;
        }
        if self.deleted || self.items.values().any(|e| e.original.is_none()) {
            let selected = self.get(now.current().id)?.id;
            db.execute(
                "UPDATE Canvas SET CanvasCurrentLayer=?1 WHERE MainId=?2",
                params![selected, file.canvas.main_id],
            )
            .map_err(err)?;
        }
        file.reload().map_err(err)?;
        let mut stored = Vec::new();
        postorder(&file.layers.root.children, &mut stored);
        if !file.layers.unreachable.is_empty() || stored.len() != now.layers.len() {
            return Err(unsupported());
        }
        for (l, (id, kind)) in now.layers.iter().zip(stored) {
            let expected = self.get(l.id)?;
            if id != expected.id || kind != expected.kind {
                return Err(unsupported());
            }
        }
        Ok(())
    }
}

/// Keep unsupported flag bits and original, potentially unrecognized blend
/// codes unless the artist explicitly edits that individual property.
pub(super) fn properties(
    file: &Clip,
    id: i64,
    old: Option<&Layer>,
    layer: &Layer,
) -> io::Result<()> {
    let db = file.database();
    if old.is_some_and(|a| a.name != layer.name) {
        db.execute(
            "UPDATE Layer SET LayerName=?1 WHERE MainId=?2",
            params![&layer.name, id],
        )
        .map_err(err)?;
    }
    if old.is_none_or(|a| a.opacity != layer.opacity) {
        let opacity = (layer.opacity as i64 * 256 + 127) / 255;
        db.execute(
            "UPDATE Layer SET LayerOpacity=?1 WHERE MainId=?2",
            params![opacity, id],
        )
        .map_err(err)?;
    }
    if old.is_none_or(|a| a.blend != layer.blend || a.pass_through != layer.pass_through) {
        let mode = if layer.pass_through {
            30
        } else {
            blend(layer.blend)
        };
        db.execute(
            "UPDATE Layer SET LayerComposite=?1 WHERE MainId=?2",
            params![mode, id],
        )
        .map_err(err)?;
    }
    if old.is_none_or(|a| a.clip != layer.clip) {
        db.execute(
            "UPDATE Layer SET LayerClip=?1 WHERE MainId=?2",
            params![layer.clip, id],
        )
        .map_err(err)?;
    }
    if old.is_none_or(|a| a.locked != layer.locked || a.alpha_lock != layer.alpha_lock) {
        let flags = i64::from(layer.locked) | i64::from(layer.alpha_lock) * 16;
        db.execute(
            "UPDATE Layer SET LayerLock=(COALESCE(LayerLock,0) & ~17) | ?1 WHERE MainId=?2",
            params![flags, id],
        )
        .map_err(err)?;
    }
    if old.is_none_or(|a| a.hidden != layer.hidden || a.info.mask != layer.info.mask
        || a.mask_enabled != layer.mask_enabled) {
        let mask = if layer.info.mask { 3i64 } else { 1 };
        let flags = i64::from(!layer.hidden) | i64::from(layer.info.mask && layer.mask_enabled) * 2;
        db.execute("UPDATE Layer SET LayerVisibility=(COALESCE(LayerVisibility,0) & ~?1) | ?2 WHERE MainId=?3",
            params![mask,flags,id]).map_err(err)?;
    }
    Ok(())
}
