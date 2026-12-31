use crate::*;
use std::{collections::BTreeMap, sync::Arc};

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Target {
    #[default]
    Pixels,
    Mask,
    Divider,
    Influence,
}
impl Target {
    pub(crate) fn supported(self, l: &LayerInfo) -> bool {
        match self {
            Self::Pixels => true,
            Self::Mask => l.mask,
            Self::Divider => l.kind == Kind::Flats || (l.kind == Kind::Paint && l.source.is_some()),
            Self::Influence => l.kind == Kind::Cleanup,
        }
    }
}
fn label_ok(label: &str) -> bool {
    !label.trim().is_empty() && label.len() <= 1024 && !label.contains('\0')
}
impl Page {
    /// Keep the original clipping base when inserting under a clipped sibling.
    /// Match the compositor's sibling order, skipping cleanup and folder contents.
    pub(crate) fn insert_new_layer(&mut self, index: usize, mut layer: Layer) {
        layer.clip = self.layers[index..]
            .iter()
            .find(|l| l.parent == layer.parent && l.kind != Kind::Cleanup)
            .is_some_and(|l| l.clip);
        self.layers.insert(index, layer);
        self.active = index;
    }
}
impl Engine {
    /// Move a whole sibling block in one undoable drag.
    pub fn reorder(&mut self, to: usize) -> bool {
        self.edit(|s| {
            let p = &mut s.page;
            if to >= p.layer_count()
                || to == p.active
                || p.current().locked
                || p.layers[to].parent != p.current().parent
            {
                return false;
            }
            let (a, b) = p.cleanup_block(p.active);
            if (a..=b).contains(&to) {
                return false;
            }
            let size = b + 1 - a;
            let offset = p.active - a;
            if to > b {
                let end = p.cleanup_block(to).1;
                p.layers[a..=end].rotate_left(size);
                p.active = end + 1 - size + offset
            } else {
                let first = p.cleanup_block(to).0;
                p.layers[first..=b].rotate_right(size);
                p.active = first + offset
            }
            true
        })
    }
    fn prop(&mut self, f: impl FnOnce(&mut LayerInfo)) -> bool {
        self.edit(|s| {
            let l = &mut s.page.layers[s.page.active];
            let old = l.info.clone();
            f(&mut l.info);
            l.info != old
        })
    }
    /// An eye click targets a row, independently of the current paint or mask target.
    pub fn toggle_row(&mut self, row: usize) -> bool {
        self.edit(|s| {
            let Some(layer) = s.page.layers.get_mut(row) else {return false;};
            layer.info.hidden = !layer.info.hidden;
            true
        })
    }
    pub fn toggle(&mut self) -> bool {
        self.prop(|l| l.hidden = !l.hidden)
    }
    pub fn rename(&mut self, name: &str) -> bool {
        label_ok(name) && self.prop(|l| l.name = name.trim().into())
    }
    pub fn opacity(&mut self, a: u8) -> bool {
        self.prop(|l| l.opacity = a)
    }
    pub fn blend(&mut self, b: Blend) -> bool {
        if self.state.current().kind == Kind::Cleanup {
            return false;
        }
        self.prop(|l| {
            l.blend = b;
            l.pass_through = false
        })
    }
    pub fn lock(&mut self, locked: bool) -> bool {
        self.prop(|l| l.locked = locked)
    }
    pub fn alpha_lock(&mut self, locked: bool) -> bool {
        if self.state.current().kind == Kind::Cleanup {
            return false;
        }
        self.prop(|l| l.alpha_lock = locked)
    }
    pub(crate) fn can_clip_to_below(&self) -> bool {
        let p = &self.state.page;
        !p.current().pass_through
            && p.layers[..p.active]
                .iter()
                .enumerate()
                .rev()
                .find(|(_, l)| l.parent == p.current().parent && !l.clip && l.kind != Kind::Cleanup)
                .is_some_and(|(i, l)| {
                    if l.adjustment.is_some() {
                        return false;
                    }
                    // PSD folders default to pass-through. Clipping isolates the
                    // folder temporarily. Only allow that if its contents do not
                    // need the parent backdrop (adjustments or blend effects).
                    !l.pass_through || (l.kind == Kind::Group
                        && p.layers[p.start(i)..i].iter().all(|child|
                            child.adjustment.is_none() && child.blend == Blend::Normal))
                })
    }
    pub fn clipping(&mut self, clip: bool) -> bool {
        if self.state.current().kind == Kind::Cleanup
            || !self.state.unlocked(self.state.active)
            || clip && !self.can_clip_to_below()
        {
            return false;
        }
        self.prop(|l| l.clip = clip)
    }
    pub fn role(&mut self, role: Role) -> bool {
        if matches!(self.state.current().kind, Kind::Scene | Kind::Cleanup) {
            return false;
        }
        self.prop(|l| l.role = role)
    }
    /// Retouch above the entire source stack, even when a child is active.
    pub fn add_top_paint_layer(&mut self, name: &str) -> bool {
        if !label_ok(name) {
            return false;
        }
        self.edit(|s| {
            if s.layers.len() >= MAX_LAYERS {
                return false;
            }
            let layer = s.page.fresh(name.trim());
            s.page.layers.push(layer);
            s.page.active = s.page.layers.len() - 1;
            true
        })
    }
    pub fn add_layer(&mut self, name: &str) -> bool {
        if !label_ok(name) {
            return false;
        }
        self.edit(|s| {
            let p = &mut s.page;
            if p.layers.len() == MAX_LAYERS || !p.parent_unlocked(p.active) {
                return false;
            }
            let mut l = p.fresh(name.trim());
            let i = if p.current().kind == Kind::Group {
                if !p.editable(p.active) {
                    return false;
                }
                l.parent = Some(p.current().id);
                p.active
            } else {
                l.parent = p.current().parent;
                p.active + 1
            };
            p.insert_new_layer(i, l);
            true
        })
    }
    /// Wrap the active layer or group and all its children into a new folder.
    pub fn group(&mut self, name: &str) -> bool {
        if !label_ok(name) {
            return false;
        }
        self.edit(|s| {
            let p = &mut s.page;
            if p.layers.len() >= MAX_LAYERS {
                return false;
            }
            let mut folder = p.fresh(name.trim());
            folder.kind = Kind::Group;
            folder.parent = p.current().parent;
            let (first, last) = p.cleanup_block(p.active);
            let source = if p.current().kind == Kind::Cleanup {
                first
            } else {
                p.active
            };
            p.layers[source].parent = Some(folder.id);
            p.active = last + 1;
            p.layers.insert(p.active, folder);
            true
        })
    }
    pub fn ungroup(&mut self) -> bool {
        self.edit(|s| {
            let p = &mut s.page;
            if p.current().kind != Kind::Group
                || p.layers.len() < 2
                || !p.unlocked(p.active)
                || p.layers
                    .iter()
                    .any(|l| !l.extra.has_pigment && l.source == Some(p.current().id))
            {
                return false;
            }
            let group = p.layers.remove(p.active);
            for l in &mut p.layers {
                if l.parent == Some(group.id) {
                    l.clip |= group.clip;
                    l.hidden |= group.hidden;
                    l.parent = group.parent
                }
            }
            p.active = p.active.saturating_sub(1);
            true
        })
    }
    pub fn move_out(&mut self) -> bool {
        self.edit(|s| {
            let p = &mut s.page;
            let Some(parent) = p.current().parent.and_then(|id| p.find(id)) else {
                return false;
            };
            if p.layers[parent].locked || p.current().locked {
                return false;
            }
            let (start, end) = p.cleanup_block(p.active);
            let source = if p.current().kind == Kind::Cleanup {
                start
            } else {
                p.active
            };
            p.layers[source].parent = p.layers[parent].parent;
            let span = end - start + 1;
            p.layers[start..=parent].rotate_left(span);
            p.active = parent - (end - p.active);
            true
        })
    }
    pub fn move_into(&mut self, group_id: u32) -> bool {
        self.edit(|s| {
            let p = &mut s.page;
            let Some(gi) = p.find(group_id) else {
                return false;
            };
            let (start, end) = p.cleanup_block(p.active);
            if p.layers[gi].kind != Kind::Group
                || (start..=end).contains(&gi)
                || p.layers[gi].locked
                || p.current().locked
            {
                return false;
            }
            let source = if p.current().kind == Kind::Cleanup {
                start
            } else {
                p.active
            };
            p.layers[source].parent = Some(group_id);
            let part: Vec<_> = p.layers.drain(start..=end).collect();
            let dest = p.find(group_id).unwrap();
            p.active = dest + (p.active - start);
            p.layers.splice(dest..dest, part);
            true
        })
    }
    pub fn move_layer(&mut self, up: bool) -> bool {
        self.edit(|s| {
            let p = &mut s.page;
            if p.current().locked {
                return false;
            }
            let (start, end) = p.cleanup_block(p.active);
            let size = end + 1 - start;
            let offset = p.active - start;
            if up {
                let Some(j) = ((end + 1)..p.layer_count())
                    .find(|&j| p.layers[j].parent == p.current().parent)
                else {
                    return false;
                };
                let last = p.cleanup_block(j).1;
                p.layers[start..=last].rotate_left(size);
                p.active = last + 1 - size + offset;
            } else {
                if start == 0 || p.layers[start - 1].parent != p.current().parent {
                    return false;
                }
                let j = p.cleanup_block(start - 1).0;
                p.layers[j..=end].rotate_right(size);
                p.active = j + offset;
            }
            true
        })
    }
    pub fn duplicate(&mut self) -> bool {
        self.edit(|s| {
            let p = &mut s.page;
            let (start, end) = p.cleanup_block(p.active);
            if p.layer_count() + end + 1 - start > MAX_LAYERS {
                return false;
            }
            let mut copies = p.layers[start..=end].to_vec();
            let mut ids = BTreeMap::new();
            for l in &mut copies {
                ids.insert(l.id, p.next);
                l.id = p.next;
                p.next += 1
            }
            for l in &mut copies {
                if let Some(&id) = l.parent.and_then(|id| ids.get(&id)) {
                    l.parent = Some(id)
                }
                if let Some(&id) = l.source.and_then(|id| ids.get(&id)) {
                    l.source = Some(id)
                }
            }
            let top = &mut copies[p.active - start];
            top.name = format!("{} ②", top.name.chars().take(240).collect::<String>());
            let k = end + 1;
            p.active += copies.len();
            p.layers.splice(k..k, copies);
            true
        })
    }
    pub fn remove_layer(&mut self) -> bool {
        self.edit(|s| {
            let p = &mut s.page;
            let first = p.start(p.active);
            let last = p.cleanup_block(p.active).1;
            if last - first + 1 == p.layer_count()
                || !p.parent_unlocked(last)
                || p.layers[first..=last].iter().any(|l| l.locked)
            {
                return false;
            }
            p.layers.drain(first..=last);
            p.active = first.saturating_sub(1);
            true
        })
    }
    pub fn clear_layer(&mut self) -> bool {
        if self.quick.is_some() {
            return self.edit_quick(Engine::clear_layer);
        }
        self.clear_selection(self.selection.clone())
    }
    pub(crate) fn clear_selection(&mut self, sel: Option<Selection>) -> bool {
        let target = self.target;
        self.edit(|s| {
            let p = &mut s.page;
            if !p.editable(p.active) {
                return false;
            }
            let (cols, w, h) = (p.cols(), p.w, p.h);
            if target == Target::Pixels && p.glaze_missing(p.active) {
                return false;
            }
            let l = &mut p.layers[p.active];
            if target == Target::Mask {
                if !l.info.mask {
                    return false;
                }
                if let Some(sel) = sel {
                    let fallback = l.mask_default;
                    for (x, y, v) in sel.pixels(w, h) {
                        let old = l.mask.read(cols, x, y, fallback)[0];
                        l.mask.set(cols, x, y, [mix(old, 255, v)], fallback);
                    }
                } else {
                    l.mask.clear();
                    Arc::make_mut(&mut l.outside).mask.clear();
                    l.mask_default = 255
                }
                return true;
            }
            if target == Target::Divider {
                return crate::flats::clear_channel(l, true, sel.as_ref(), w, h);
            }
            let outside_ink = if l.extra.has_pigment {
                !l.outside.pigment.is_empty()
            } else {
                !l.outside.tiles.is_empty()
            };
            let ink = if l.extra.has_pigment {
                &mut l.pigment
            } else {
                &mut l.tiles
            };
            if target != Target::Pixels
                || ink.is_empty() && !outside_ink
                || l.info.alpha_lock
                || !matches!(l.info.kind, Kind::Paint | Kind::Flats | Kind::Glaze)
            {
                return false;
            }
            if let Some(sel) = sel {
                let mut changed = false;
                for (x, y, v) in sel.pixels(w, h) {
                    let mut c = ink.read(cols, x, y, 0);
                    if c[3] == 0 {
                        continue;
                    }
                    c[3] = mul(c[3], 255 - v);
                    if c[3] == 0 {
                        c = [0; 4]
                    }
                    ink.set(cols, x, y, c, 0);
                    if l.info.kind == Kind::Flats || l.extra.flats.is_some() {
                        l.guard.set(cols, x, y, [255], 0)
                    }
                    changed = true
                }
                if !changed {
                    return false;
                }
                ink.retain(|_, t| t.iter().any(|&b| b != 0))
            } else {
                ink.clear();
                let outer = Arc::make_mut(&mut l.outside);
                outer.tiles.clear();
                outer.pigment.clear();
                outer.guard.clear();
                l.guard.clear()
            }
            Arc::make_mut(&mut l.extra).traces.clear();
            true
        })
    }
    pub fn add_mask(&mut self, hide: bool) -> bool {
        let sel = self.selection.clone();
        let ok = self.edit(|s| {
            let p = &mut s.page;
            if !p.unlocked(p.active) {
                return false;
            }
            let l = &mut p.layers[p.active];
            if l.info.mask || l.locked {
                return false;
            }
            l.info.mask = true;
            l.mask_unlinked = false;
            l.mask_enabled = true;
            if let Some(sel) = sel {
                l.mask_default = if hide { 255 } else { 0 };
                let cols = p.w.div_ceil(SIDE);
                for (x, y, v) in sel.pixels(p.w, p.h) {
                    l.mask.set(
                        cols,
                        x,
                        y,
                        [if hide { 255 - v } else { v }],
                        l.info.mask_default,
                    )
                }
            } else {
                l.mask_default = if hide { 0 } else { 255 }
            }
            true
        });
        if ok {
            self.target = Target::Mask
        }
        ok
    }
    pub fn mask_enabled(&mut self, enabled: bool) -> bool {
        self.state.unlocked(self.state.active)
            && self.state.current().mask
            && self.prop(|l| l.mask_enabled = enabled)
    }
    pub fn link_mask(&mut self, linked: bool) -> bool {
        self.state.current().mask
            && self.state.unlocked(self.state.active)
            && self.selected_layers().len() == 1
            && self.prop(|l| l.mask_unlinked = !linked)
    }
    /// Shift-clicking a mask must not redirect the next stroke or change the layer set.
    pub fn toggle_mask_row(&mut self, row: usize) -> bool {
        if !self.state.info(row).is_some_and(|l| l.mask) || !self.state.unlocked(row) {
            return false;
        }
        self.edit(|s| {
            let info = &mut s.page.layers[row].info;
            info.mask_enabled = !info.mask_enabled;
            true
        })
    }
    pub fn remove_mask(&mut self, apply: bool) -> bool {
        self.edit(|s| {
            let p = &mut s.page;
            if !p.unlocked(p.active) {
                return false;
            }
            let l = &mut p.layers[p.active];
            if !l.info.mask || apply && (l.kind != Kind::Paint || l.alpha_lock) {
                return false;
            }
            if apply {
                let default = l.mask_default;
                let bake = |tiles: &mut Ink, mask: &Matte| {
                    for (k, t) in tiles.iter_mut() {
                        let m = mask.get(k);
                        for (i, pix) in Arc::make_mut(t)
                            .as_chunks_mut::<4>()
                            .0
                            .iter_mut()
                            .enumerate()
                        {
                            pix[3] = mul(pix[3], m.map_or(default, |v| v[i]));
                            if pix[3] == 0 {
                                *pix = [0; 4]
                            }
                        }
                    }
                    tiles.retain(|_, t| t.iter().any(|&v| v != 0))
                };
                bake(&mut l.tiles, &l.mask);
                let outer = Arc::make_mut(&mut l.outside);
                bake(&mut outer.tiles, &outer.mask);
            }
            l.mask.clear();
            Arc::make_mut(&mut l.outside).mask.clear();
            l.mask_default = 255;
            l.info.mask = false;
            l.mask_unlinked = false;
            l.mask_enabled = true;
            true
        })
    }
    /// Flatten the selected sibling pair into the lower layer, leaving other layers intact.
    pub fn merge_down(&mut self) -> bool {
        self.edit(|s| {
            let p = &mut s.page;
            let i = p.active;
            if i == 0
                || p.cleanup_index(i).is_some()
                || !p.editable(i)
                || !p.editable(i - 1)
                || p.layers[i - 1].parent != p.current().parent
                || p.layers[i - 1].clip
                || p.layers[i - 1].role != p.current().role
                || p.layers[i - 1..=i].iter().any(|l| l.kind != Kind::Paint)
            {
                return false;
            }
            let mut pair = p.clone();
            pair.layers = p.layers[i - 1..=i].to_vec();
            pair.active = 0;
            for l in &mut pair.layers {
                l.parent = None
            }
            let mut merged = Layer::new(p.layers[i - 1].id, p.layers[i - 1].name.clone());
            merged.parent = p.current().parent;
            merged.role = p.current().role;
            let keys: std::collections::BTreeSet<_> =
                pair.layers.iter().flat_map(Layer::keys).collect();
            for k in keys {
                let mut t = vec![0; BYTES];
                pair.compose(k, &mut t, None, View::DISPLAY);
                if t.iter().any(|&a| a != 0) {
                    merged.tiles.insert(k, Arc::new(t));
                }
            }
            let Some(outside) = pair.bake_outside(View::DISPLAY) else { return false };
            Arc::make_mut(&mut merged.outside).tiles = outside;
            p.layers.remove(i);
            p.active = i - 1;
            p.layers[p.active] = merged;
            true
        })
    }
    pub fn place_rgba(
        &mut self,
        name: &str,
        w: usize,
        h: usize,
        rgba: &[u8],
        x: i32,
        y: i32,
    ) -> bool {
        if !shape_ok(w, h) || rgba.len() != w * h * 4 || !label_ok(name) {
            return false;
        }
        self.edit(|s| {
            let p = &mut s.page;
            if p.layer_count() == MAX_LAYERS {
                return false;
            }
            let mut layer = p.fresh(name);
            layer.parent = p.current().parent;
            layer.tiles = Ink::from_bytes(w, h, rgba, 0);
            if (x != 0 || y != 0 || w != p.w || h != p.h)
                && !crate::transform::off_canvas::shift(
                    &mut layer, [w, h], [p.w, p.h], [i64::from(x), i64::from(y)],
                ) {
                return false;
            }
            p.insert_new_layer(p.active + 1, layer);
            true
        })
    }
    pub fn from_rgba(w: usize, h: usize, rgba: &[u8]) -> Option<Self> {
        if !shape_ok(w, h) || rgba.len() != w * h * 4 {
            return None;
        }
        let mut p = Page::new(w, h, 1)?;
        p.layers[0].tiles = Ink::from_bytes(w, h, rgba, 0);
        Some(Self::from_snapshot(Snapshot::fresh(p)))
    }
    pub fn dpi(&mut self, dpi: u16) -> bool {
        self.edit(|s| {
            if !(1..=9600).contains(&dpi) || s.settings.dpi == dpi {
                return false;
            }
            s.settings.dpi = dpi;
            s.sync_screen_dpi();
            true
        })
    }
    pub fn rename_page(&mut self, label: &str) -> bool {
        label_ok(label)
            && self.edit(|s| {
                s.label = label.trim().into();
                true
            })
    }
    pub fn switch_page(&mut self, i: usize) -> bool {
        if self.is_drawing()
            || self.quick.is_some()
            || i >= self.state.page_count()
            || i == self.state.index
        {
            return false;
        }
        self.state.switch(i);
        self.layer_set = LayerSet::default();
        self.selection = None;
        self.last_selection = None;
        self.target = self.state.current().default_target();
        self.invalidate();
        true
    }
    pub fn add_page(&mut self, duplicate: bool) -> bool {
        self.insert_page(duplicate, self.state.w, self.state.h, false)
    }
    pub fn insert_blank_before(&mut self) -> bool {
        self.insert_page(false, self.state.w, self.state.h, true)
    }
    /// Insert after the active page and select the new blank sheet. A single
    /// undo reverses both operations even when the dimensions differ.
    pub fn add_sized_page(&mut self, w: usize, h: usize) -> bool {
        self.insert_page(false, w, h, false)
    }
    fn insert_page(&mut self, duplicate: bool, w: usize, h: usize, before: bool) -> bool {
        self.edit(|s| {
            if s.page_count() >= MAX_PAGES || !shape_ok(w, h) {
                return false;
            }
            let mut next = if duplicate {
                s.page.clone()
            } else {
                Page::new(w, h, 1).unwrap()
            };
            let mut n = s.page_count() + 1;
            next.label = n.to_string();
            while s.sheets().any(|p| p.label == next.label) {
                n += 1;
                next.label = n.to_string();
            }
            let old = std::mem::replace(&mut s.page, next);
            s.others.insert(s.index, Arc::new(old));
            s.index += usize::from(!before);
            true
        })
    }
    pub fn remove_page(&mut self) -> bool {
        self.edit(|s| {
            if s.others.is_empty() {
                return false;
            }
            s.index = s.index.min(s.others.len() - 1);
            s.page = Arc::unwrap_or_clone(s.others.remove(s.index));
            true
        })
    }
    pub fn move_page(&mut self, to: usize) -> bool {
        self.edit(|s| {
            if to >= s.page_count() || to == s.index {
                return false;
            }
            s.index = to;
            true
        })
    }
}
