//! A transient view of the page and one detached figure. The backing store,
//! handles and uncommitted rig never enter the document or its autosaves.
use super::{Anchor, Draft, Editor, Engine, Session, Snapshot};
use crate::{Kind, MAX_LAYERS, Role, Target, reference};
use std::{cell::RefCell, sync::Arc};

pub(super) struct Canvas {
    pub(super) backdrop: RefCell<Option<Backdrop>>,
}
pub(super) struct Backdrop {
    pub(super) size: [usize; 2],
    pub(super) pixels: Vec<u8>,
}

impl Backdrop {
    /// Cache display-space pixels only, never a full-size render or a live
    /// document. Alpha is repurposed here as the draft layer's coverage.
    pub(super) fn new(d: &Snapshot, source: Option<u32>, [w, h]: [usize; 2]) -> Option<Self> {
        let mut page = d.clone();
        let row = source.and_then(|id| page.find(id));
        if let Some(i) = row {
            page.layers[i].hidden = true;
        }
        let (bw, bh, mut raster) = page.framing_preview(w.max(h));
        let paper = d.settings.paper;
        for p in raster.chunks_exact_mut(4) {
            for j in 0..3 {
                p[j] = crate::mix(paper[j], p[j], p[3]);
            }
            p[3] = 255;
        }
        if let Some(transform) = d.display_transform(false).ok()? {
            transform.paint(&mut raster).ok()?;
        }
        let opacity = row.map_or(220, |i| d.layers[i].opacity);
        let mask = row.filter(|&i| d.layers[i].info.mask && d.layers[i].mask_enabled);
        let mut pixels = Vec::new();
        pixels.try_reserve_exact(w * h * 4).ok()?;
        for y in 0..h {
            let sy = (2 * y + 1) * bh / (2 * h);
            for x in 0..w {
                let sx = (2 * x + 1) * bw / (2 * w);
                let k = (sy * bw + sx) * 4;
                pixels.extend_from_slice(&raster[k..k + 3]);
                pixels.push(mask.map_or(opacity, |i| {
                    crate::mul(
                        opacity,
                        d.mask_at(
                            i,
                            (2 * x + 1) * d.width() / (2 * w),
                            (2 * y + 1) * d.height() / (2 * h),
                        ),
                    )
                }));
            }
        }
        Some(Self {
            size: [w, h],
            pixels,
        })
    }
}

/// A locked or hidden explicit selection must not redirect a text edit
/// to a different figure on the page.
pub(in crate::ffi::workspace) fn current_scene(d: &Snapshot) -> Option<u32> {
    let valid = |i: usize| {
        let l = d.info(i)?;
        (l.kind == Kind::Scene && d.editable(i) && d.scene(l.id).is_some()).then_some(l.id)
    };
    if d.current().kind == Kind::Scene {
        return valid(d.active());
    }
    // Regeneration can leave a hidden previous reference between the
    // sketch and the visible replacement. Look through hidden siblings
    // but never redirect an explicit selection of a locked scene.
    if let Some(start) = d.below_clip_chain(d.active()) {
        for i in (0..start).rev() {
            let layer = &d.layers[i];
            if layer.parent != d.current().parent || layer.hidden {
                continue;
            }
            if layer.kind == Kind::Scene {
                return valid(i);
            }
        }
    }
    (0..d.layer_count()).filter_map(valid).max()
}

fn max_rows() -> usize {
    if cfg!(target_os = "android") {
        super::super::limits::mobile().layers
    } else {
        MAX_LAYERS
    }
}
fn writable(d: &Snapshot, i: usize) -> bool {
    d.info(i).is_some_and(|l| {
        l.kind == Kind::Paint
            && l.role == Role::Artwork
            && !l.clip
            && !l.alpha_lock
            && l.opacity != 0
            && d.editable(i)
    })
}

/// Insertion must leave clipped runs, cleanup pairs and nested folders intact.
/// After a non-empty sibling a blank slot can only be inserted at the end of
/// that sibling's block, not in the middle of a group.
fn above(d: &Snapshot, row: usize) -> Option<usize> {
    let parent = d.info(row)?.parent;
    if let Some(i) = ((row + 1)..d.layer_count()).find(|&i| {
        let layer = &d.layers[i];
        layer.parent == parent && layer.kind != Kind::Cleanup && !layer.clip
    }) {
        return Some(d.start(i));
    }
    parent.map_or(Some(d.layer_count()), |id| d.find(id))
}

fn insertion(d: &Snapshot) -> Option<usize> {
    if !d.parent_unlocked(d.active()) {
        return None;
    }
    // A completely fresh figure must not redirect drawing to an unrelated
    // upper layer. Reserve a new sketch together with the reference if the
    // current row contains ink or cannot be painted on.
    let reuse = writable(d, d.active()) && d.layers[d.active()].tiles.is_empty();
    let needed = if reuse { 1 } else { 2 };
    if d.layer_count().saturating_add(needed) > max_rows() {
        return None;
    }
    if reuse {
        d.below_clip_chain(d.active())
    } else {
        above(d, d.active())
    }
}

pub(in crate::ffi::workspace) fn paint_above(d: &mut Snapshot, row: usize) -> bool {
    let Some(reference) = d.info(row) else {
        return false;
    };
    let parent = reference.parent;
    if d.layer_count() > max_rows() {
        return false;
    }
    let qualifies = |i| i > row && writable(d, i) && d.layers[i].parent == parent;
    if qualifies(d.active()) {
        return true;
    }
    // Re-select a sketch the artist has already drawn on, rather than
    // stacking a fresh empty layer each time the rig is revisited.
    if d.active() >= row
        && let Some(at) = (row + 1..d.layer_count()).find(|&i| qualifies(i))
    {
        d.page.active = at;
        return true;
    }
    let Some(at) = above(d, row) else {
        return false;
    };
    if d.layer_count() >= max_rows() || !d.parent_unlocked(row) {
        return false;
    }
    let mut sketch = d.page.fresh("Sketch");
    sketch.parent = parent;
    d.page.insert_new_layer(at, sketch);
    true
}

impl Editor {
    pub(super) fn revise(&mut self, text: &str) -> bool {
        // Interpret all clauses against the detached rig. A single invalid
        // operation or protected joint discards the entire revision.
        let Ok(changes) = reference::interpret_revision(&self.draft.scene, text.trim()) else {
            return false;
        };
        let mut next = self.draft.clone();
        for change in changes {
            if !next.scene.apply(change) {
                return false;
            }
        }
        if !next.scene.valid() || next.scene == self.draft.scene {
            return false;
        }
        next.actor = next.actor.min(next.scene.figures.len().saturating_sub(1));
        next.prop = next.prop.min(next.scene.props.len().saturating_sub(1));
        let before = std::mem::replace(&mut self.draft, next);
        self.record(before, 727);
        true
    }
    pub(super) fn on_canvas(d: &Snapshot, edit: bool) -> Option<Self> {
        let mut result = Self::open(d, false)?;
        if edit {
            let id = current_scene(d)?;
            result.source = Some(id);
            result.draft = Draft {
                scene: d.scene(id)?.clone(),
                ..Draft::default()
            };
        } else {
            insertion(d)?;
            result.draft.scene.figures_only = true;
            result.draft.scene.grid = false;
            result.draft.scene.construction = false;
        }
        result.initial = result.draft.scene.clone();
        result.canvas = Some(Canvas {
            backdrop: RefCell::new(None),
        });
        Some(result)
    }

    pub(super) fn commit_canvas(&self, e: &mut Engine, text: &str) -> bool {
        let d = e.doc();
        let scene = &self.draft.scene;
        if self.drag.is_some() || Anchor::new(d) != self.anchor || !scene.valid() {
            return false;
        }
        let (row, existing) = if let Some(id) = self.source {
            let Some(i) = d.find(id) else {
                return false;
            };
            if !d.editable(i) || d.scene(id) != Some(&self.initial) {
                return false;
            }
            if scene == &self.initial {
                // A plain switch back to the pen is not a document edit.
                let mut trial = d.clone();
                if !paint_above(&mut trial, i) {
                    return false;
                }
                if trial.layer_count() == d.layer_count() {
                    return e.select(trial.active());
                }
                return e.edit(|next| paint_above(next, i));
            }
            (i, true)
        } else {
            let Some(i) = insertion(d) else {
                return false;
            };
            (i, false)
        };
        let replaced = if existing {
            d.layers[row].tiles.len()
        } else {
            0
        };
        if d.total_tiles()
            .saturating_sub(replaced)
            .saturating_add(d.span())
            > e.allocation_limit()
        {
            return false;
        }
        let Some(pixels) = reference::figure_pixels(scene, d) else {
            return false;
        };
        let label = if text.trim().is_empty() {
            "3D"
        } else {
            text.trim()
        };
        if label.len() > 1024 || label.contains('\0') {
            return false;
        }
        let ok = e.edit(|next| {
            if !existing {
                let parent = next.current().parent;
                let mut layer = next.page.fresh(label);
                layer.kind = Kind::Scene;
                layer.role = Role::Reference;
                layer.parent = parent;
                layer.opacity = 220;
                next.page.layers.insert(row, layer);
                if next.page.active >= row {
                    next.page.active += 1;
                }
            }
            let layer = &mut next.page.layers[row];
            layer.tiles = pixels;
            Arc::make_mut(&mut layer.extra).scene = Some(scene.clone());
            paint_above(next, row)
        });
        if ok {
            e.set_target(Target::Pixels);
        }
        ok
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn iw_figure_canvas(
    ptr: *const Session,
    out: *mut u8,
    len: usize,
    w: u32,
    h: u32,
) -> bool {
    let Some(s) = (unsafe { ptr.as_ref() }) else {
        return false;
    };
    let Some(editor) = s.workspace.figure.editor.as_deref() else {
        return false;
    };
    if out.is_null()
        || !(1..=1536).contains(&w)
        || !(1..=1536).contains(&h)
        || editor.canvas.is_none()
        || Anchor::new(s.engine.doc()) != editor.anchor
    {
        return false;
    }
    let n = (w * h * 4) as usize;
    if len < n {
        return false;
    }
    let pixels = unsafe {
        out.write_bytes(0, n);
        std::slice::from_raw_parts_mut(out, n)
    };
    editor.canvas_preview(s.engine.doc(), pixels, w as usize, h as usize)
}
