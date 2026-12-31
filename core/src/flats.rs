//! Artist-triggered regional fills on ordinary raster layers. The reference
//! is only read during a fill. Subsequent ink edits never rewrite paint.
use crate::*;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

mod regions;
mod scan;
pub(crate) use regions::{sample_drag, seal_sample_gaps};
use regions::Regions;

pub const MAX_FLAT_GAP: u8 = 12;
pub const MAX_FLAT_FRINGE: u8 = 6;
const MAX_HINTS: usize = 240;
const MAX_HINT_POINTS: usize = 65536;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct FlatHint {
    /// Alpha zero requests a transparent region.
    pub color: Rgba,
    pub path: Vec<[f32; 2]>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct FlatData {
    pub gap: u8,
    pub fringe: u8,
    pub hints: Vec<Arc<FlatHint>>,
}
impl Default for FlatData {
    fn default() -> Self {
        Self {
            gap: 3,
            fringe: 2,
            hints: vec![],
        }
    }
}
pub(crate) fn path_valid(path: &[[f32; 2]]) -> bool {
    !path.is_empty()
        && path.len() <= MAX_HINT_POINTS
        && path
            .iter()
            .flatten()
            .all(|v| v.is_finite() && v.abs() <= 1e6)
}
impl FlatData {
    /// Initial seal width in document pixels. Scale the 3 px working value
    /// up for print-size canvases. Existing files and manual values are kept.
    fn new_for_size(w: usize,h:usize) -> Self {
        let gap=((w.max(h)+375)/750).clamp(3,6) as u8;
        Self{gap,..Self::default()}
    }
    pub(crate) fn valid(&self) -> bool {
        self.gap <= MAX_FLAT_GAP
            && self.fringe <= MAX_FLAT_FRINGE
            && self.hints.len() <= MAX_HINTS
            && self.hints.iter().map(|h| h.path.len()).sum::<usize>() <= MAX_HINT_POINTS
            && self.hints.iter().all(|h| path_valid(&h.path))
    }
    pub(crate) fn transform(&mut self, t: Transform) {
        for h in &mut self.hints {
            for p in &mut Arc::make_mut(h).path {
                *p = t.point(p[0] as f64, p[1] as f64).map(|v| v as f32);
            }
        }
    }
    pub(crate) fn convert(&mut self, op: &Convert) -> std::io::Result<()> {
        for h in &mut self.hints {
            if h.color[3] != 0 {
                op.rgba(&mut Arc::make_mut(h).color)?
            }
        }
        Ok(())
    }
}
impl Page {
    /// Insert below the selected sibling and its clipping base. Cleanup
    /// renditions belong to the sibling below them, and folders include all
    /// their children, even when a folder is itself clipped.
    pub(crate) fn below_clip_chain(&self, index: usize) -> Option<usize> {
        let parent = self.info(index)?.parent;
        self.layers[..=index]
            .iter()
            .rposition(|l| l.parent == parent && l.kind != Kind::Cleanup && !l.clip)
            .map(|base| self.cleanup_block(base).0)
    }

    /// A scan's opaque paper hides any paint below it. Keep its cleanup,
    /// clipped siblings and their children together, then insert the new
    /// multiply layer before the next independent sibling or folder end.
    fn above_clip_chain(&self, index: usize) -> Option<usize> {
        let parent = self.info(index)?.parent;
        for j in self.cleanup_block(index).1 + 1..self.layer_count() {
            let layer = &self.layers[j];
            if layer.parent == parent && layer.kind != Kind::Cleanup && !layer.clip {
                return Some(self.start(j));
            }
        }
        match parent {
            Some(id) => self.find(id),
            None => Some(self.layer_count()),
        }
    }

    pub fn flat_data(&self, i: usize) -> Option<&FlatData> {
        self.layers.get(i)?.extra.flats.as_ref()
    }
    pub fn flat_source(&self, i: usize) -> Option<usize> {
        let layer = self.layers.get(i)?;
        let source = self.find(layer.source?)?;
        (source != i && matches!(self.layers[source].kind, Kind::Paint | Kind::Cleanup))
            .then_some(source)
    }
    /// Check the selected reference, not the rest of the document. The guide
    /// uses this before entering flats, never on a pointer move or repaint.
    pub fn flat_reference_has_ink(&self, row: usize) -> bool {
        if !self.visible(row)
            || !matches!(self.layers[row].kind, Kind::Paint | Kind::Cleanup)
            || self.layers[row].opacity == 0
        {
            return false;
        }
        let line = &self.layers[self.cleanup_block(row).0];
        if line.opacity == 0 {
            return false;
        }
        let paper = scan::Paper::detect(self, row);
        let cols = self.cols();
        self.visible_ink(row).iter().any(|(&key, tile)| {
            let x = key as usize % cols * SIDE;
            let y = key as usize / cols * SIDE;
            let width = (self.w - x).min(SIDE);
            let mask = (line.info.mask && line.mask_enabled).then(|| line.mask.get(&key));
            (0..(self.h - y).min(SIDE)).any(|r| {
                (r * SIDE..r * SIDE + width).any(|j| {
                    let px = &tile[j * 4..j * 4 + 4];
                    let a = mask.map_or(px[3], |t| mul(px[3], t.map_or(line.mask_default, |m| m[j])));
                    a > 0 && paper.is_none_or(|p| p.is_ink(&px[..3], a))
                })
            })
        })
    }
    pub fn divider_at(&self, i: usize, x: usize, y: usize) -> u8 {
        if x >= self.w || y >= self.h {
            return 0;
        }
        self.layers
            .get(i)
            .map_or(0, |l| l.divider.read(self.cols(), x, y, 0)[0])
    }
    pub fn flat_protected(&self, i: usize, x: usize, y: usize) -> bool {
        x < self.w
            && y < self.h
            && self.layers.get(i).is_some_and(|l| {
                l.extra.flats.is_some() && l.guard.read(self.cols(), x, y, 0)[0] != 0
            })
    }
}

pub(crate) fn clear_channel(
    layer: &mut Layer, divider: bool, selection: Option<&Selection>, w: usize, h: usize,
) -> bool {
    let inner = if divider { &mut layer.divider } else { &mut layer.guard };
    let changed = clear_marks(inner, selection, w, h);
    if selection.is_some() {
        return changed;
    }
    let outside = Arc::make_mut(&mut layer.outside);
    let outer = if divider {&mut outside.divider} else {&mut outside.guard};
    clear_marks(outer, None, w, h) || changed
}
pub(crate) fn clear_marks(
    plane: &mut Matte,
    selection: Option<&Selection>,
    w: usize,
    h: usize,
) -> bool {
    if plane.is_empty() {
        return false;
    }
    let Some(sel) = selection else {
        plane.clear();
        return true;
    };
    let mut changed = false;
    let cols = w.div_ceil(SIDE);
    for (x, y, _) in sel.pixels(w, h) {
        if plane.read(cols, x, y, 0)[0] != 0 {
            plane.set(cols, x, y, [0], 0);
            changed = true;
        }
    }
    if changed {
        plane.retain(|_, tile| tile.iter().any(|&v| v != 0))
    }
    changed
}

enum Fill<'a> {
    Path(&'a [[f32; 2]], Rgba),
    Enclose(Selection, Rgba),
    Hints,
}

impl Engine {
    /// The new layer stays Kind::Paint. Layer order and source identity are
    /// independent, including after moving or duplicating the containing group.
    pub fn add_flats(&mut self, name: &str) -> bool {
        if name.trim().is_empty() || name.len() > 1024 || name.contains('\0') {
            return false;
        }
        self.edit(|s| {
            let p = &mut s.page;
            let i = p.active;
            if p.layer_count() >= MAX_LAYERS
                || !p.parent_unlocked(i)
                || !matches!(p.current().kind, Kind::Paint | Kind::Cleanup)
            {
                return false;
            }
            let scan = scan::Paper::detect(p, i).is_some();
            let insert = if scan {
                p.above_clip_chain(i)
            } else {
                p.below_clip_chain(i)
            };
            let Some(insert) = insert else {
                return false;
            };
            let mut l = p.fresh(name.trim());
            if scan {
                l.blend = Blend::Multiply;
            }
            l.parent = p.current().parent;
            l.source = Some(p.current().id);
            Arc::make_mut(&mut l.extra).flats = Some(FlatData::new_for_size(p.w,p.h));
            p.layers.insert(insert, l);
            p.active = insert;
            true
        })
    }
    pub fn set_flat_source(&mut self, id: u32) -> bool {
        self.edit(|s| {
            let p = &mut s.page;
            let i = p.active;
            let Some(source) = p.find(id) else {
                return false;
            };
            if i == source
                || !p.editable(i)
                || p.current().kind != Kind::Paint
                || p.current().source == Some(id)
                || !matches!(p.layers[source].kind, Kind::Paint | Kind::Cleanup)
            {
                return false;
            }
            let new_defaults=FlatData::new_for_size(p.w,p.h);
            let l = &mut p.layers[i];
            if l.extra.flats.is_none() {
                // If an existing ordinary layer is adopted, preserve everything
                // already painted until the artist explicitly releases it.
                for (&k, t) in l.tiles.iter() {
                    let g = l.guard.edit(k, 0);
                    for (d, c) in g.iter_mut().zip(t.as_chunks::<4>().0) {
                        if c[3] != 0 {
                            *d = 255
                        }
                    }
                    l.guard.compact(k, 0);
                }
                Arc::make_mut(&mut l.extra).flats = Some(new_defaults);
            }
            l.source = Some(id);
            true
        })
    }
    fn edit_flats(&mut self, op: impl FnOnce(&mut Layer, usize, usize) -> bool) -> bool {
        self.edit(|s| {
            let p = &mut s.page;
            let i = p.active;
            if !p.editable(i) || p.flat_data(i).is_none() || p.current().kind != Kind::Paint {
                return false;
            }
            op(&mut p.layers[i], p.w, p.h)
        })
    }
    pub fn detach_flats(&mut self) -> bool {
        self.edit_flats(|l, _, _| {
            Arc::make_mut(&mut l.extra).flats = None;
            l.source = None;
            l.guard.clear();
            l.divider.clear();
            let outer = Arc::make_mut(&mut l.outside);
            outer.guard.clear();
            outer.divider.clear();
            true
        })
    }
    pub fn flat_settings(&mut self, gap: u8, fringe: u8) -> bool {
        if gap > MAX_FLAT_GAP || fringe > MAX_FLAT_FRINGE {
            return false;
        }
        self.edit_flats(|l, _, _| {
            let f = Arc::make_mut(&mut l.extra).flats.as_mut().unwrap();
            if (gap, fringe) == (f.gap, f.fringe) {
                return false;
            }
            f.gap = gap;
            f.fringe = fringe;
            true
        })
    }
    pub fn clear_dividers(&mut self) -> bool {
        let sel = self.selection.clone();
        self.edit_flats(|l, w, h| clear_channel(l, true, sel.as_ref(), w, h))
    }
    pub fn release_flat_protection(&mut self) -> bool {
        let sel = self.selection.clone();
        self.edit_flats(|l, w, h| clear_channel(l, false, sel.as_ref(), w, h))
    }
    pub fn add_flat_hint(&mut self, path: &[[f32; 2]], color: Rgba) -> bool {
        if !path_valid(path) {
            return false;
        }
        self.edit_flats(|l, w, h| {
            let f = Arc::make_mut(&mut l.extra).flats.as_mut().unwrap();
            if f.hints.len() >= MAX_HINTS
                || !path
                    .iter()
                    .any(|&[x, y]| x >= 0. && y >= 0. && x < w as f32 && y < h as f32)
            {
                return false;
            }
            let color = if color[3] == 0 { [0; 4] } else { color };
            f.hints.push(Arc::new(FlatHint {
                path: path.to_vec(),
                color,
            }));
            true
        })
    }
    pub fn clear_flat_hints(&mut self, last_only: bool) -> bool {
        self.edit_flats(|l, _, _| {
            let hints = &mut Arc::make_mut(&mut l.extra).flats.as_mut().unwrap().hints;
            if hints.is_empty() {
                return false;
            }
            if last_only {
                hints.pop();
            } else {
                hints.clear()
            }
            true
        })
    }
    pub fn flat_bucket(&mut self, x: usize, y: usize, color: Rgba) -> bool {
        if x >= self.state.w || y >= self.state.h {
            return false;
        }
        self.flat_drag(&[[x as f32 + 0.5, y as f32 + 0.5]], color)
    }
    pub fn flat_drag(&mut self, path: &[[f32; 2]], color: Rgba) -> bool {
        path_valid(path) && self.flat_fill(Fill::Path(path, color))
    }
    pub fn flat_enclose(&mut self, path: &[[f32; 2]], color: Rgba) -> bool {
        if self.is_drawing() || self.quick_mask() {
            return false;
        }
        // Reuse the lasso winding rule without altering the artist's selection.
        let selection = self.selection.take();
        let prior = self.last_selection.take();
        let valid = self.select_lasso(path, Combine::Replace);
        let polygon = std::mem::replace(&mut self.selection, selection);
        self.last_selection = prior;
        valid && polygon.is_some_and(|s| self.flat_fill(Fill::Enclose(s, color)))
    }
    pub fn flat_enclose_selection(&mut self, color: Rgba) -> bool {
        self.selection
            .clone()
            .is_some_and(|sel| self.flat_fill(Fill::Enclose(sel, color)))
    }
    pub fn apply_flat_hints(&mut self) -> bool {
        self.flat_fill(Fill::Hints)
    }
    fn flat_fill(&mut self, fill: Fill) -> bool {
        if self.target != Target::Pixels {
            return false;
        }
        let selection = self.selection.clone();
        self.edit(|s| {
            let p = &mut s.page;
            let i = p.active;
            let (Some(source), Some(data)) = (p.flat_source(i), p.flat_data(i)) else {
                return false;
            };
            if p.current().kind != Kind::Paint || !p.editable(i) {
                return false;
            }
            let mut regions = Regions::new(p, source, i, data);
            let ready = match fill {
                Fill::Path(path, color) => regions.drag(path, color, &p.layers[i]),
                Fill::Enclose(poly, color) => regions.enclose(&poly, color),
                Fill::Hints => regions.hints(&data.hints),
            };
            ready && regions.write(&mut p.layers[i], selection.as_ref())
        })
    }
}
