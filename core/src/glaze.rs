//! Editable tint layers. Only pigment is painted. Tiles are the straight-alpha
//! result for the renderer, clipboard and interchange, and the fallback when a
//! source is removed. All propagation completes inside the originating edit.
use crate::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
mod tone;
pub(crate) use tone::Tone;
mod menus;
mod tuning;
pub use tuning::{GlazePreview, GlazeTuning};

impl Layer {
    pub(crate) fn tint_input(&self) -> &Ink {
        if self.extra.has_pigment {
            &self.pigment
        } else {
            &self.tiles
        }
    }
}

impl Page {
    pub fn glaze_missing(&self, i: usize) -> bool {
        self.layers
            .get(i)
            .is_some_and(|l| l.extra.has_pigment && self.glaze_source(i).is_none())
    }

    /// Coordinates are in canvas pixels, independent of source visibility.
    pub fn glaze_pigment(&self, i: usize, x: usize, y: usize) -> Option<Rgba> {
        let layer = self.layers.get(i)?;
        (layer.extra.has_pigment && x < self.w && y < self.h)
            .then(|| layer.pigment.read(self.cols(), x, y, 0))
    }

    fn artwork(&self, i: usize) -> bool {
        self.chain(i).is_some_and(|chain| {
            chain
                .into_iter()
                .all(|j| self.layers[j].role == Role::Artwork && self.layers[j].kind != Kind::Scene)
        })
    }

    fn source_id(&self, i: usize) -> Option<u32> {
        let l = self.layers.get(i)?;
        if !self.artwork(i) || l.kind == Kind::Adjustment {
            return None;
        }
        if l.kind == Kind::Cleanup {
            let id = l.source?;
            let j = self.find(id)?;
            return (self.layers[j].kind == Kind::Paint && self.artwork(j)).then_some(id);
        }
        Some(l.id)
    }

    pub fn glaze_source(&self, i: usize) -> Option<usize> {
        let l = self.layers.get(i)?;
        if !l.extra.has_pigment {
            return None;
        }
        let j = self.find(l.source?)?;
        (self.source_id(j) == l.source).then_some(j)
    }

    /// Compose a selected group in isolation. The source layer's eye switch
    /// controls display, while children, opacity and masks control its contents.
    fn source_tile(&self, i: usize, k: u32) -> Vec<u8> {
        let l = &self.layers[i];
        let mut buf = vec![0; BYTES];
        if l.kind == Kind::Group {
            self.group_into(Some(l.id), k, &mut buf, View::EXPORT);
        } else if let Some(ink) = self.visible_ink(i).get(&k) {
            buf.copy_from_slice(ink);
        } else {
            return buf;
        }
        let masked = l.info.mask && l.mask_enabled;
        if masked || l.opacity != 255 {
            let mask = l.mask.get(&k);
            for (j, pix) in buf.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let m = if masked {
                    mask.map_or(l.mask_default, |m| m[j])
                } else {
                    255
                };
                pix[3] = mul(mul(pix[3], l.opacity), m);
            }
        }
        buf
    }
}

impl Engine {
    /// Create a sibling above the active layer, or above the entire selected
    /// folder. An effect and its underlying paint layer must stay adjacent.
    pub fn add_glaze(&mut self, name: &str, source: u32) -> bool {
        self.edit(|s| {
            let p = &mut s.page;
            let Some(id) = p.find(source).and_then(|i| p.source_id(i)) else {
                return false;
            };
            if p.layer_count() >= MAX_LAYERS
                || name.trim().is_empty()
                || !p.parent_unlocked(p.active)
            {
                return false;
            }
            let mut layer = p.fresh(name.trim());
            layer.kind = Kind::Glaze;
            layer.source = Some(id);
            Arc::make_mut(&mut layer.extra).has_pigment = true;
            layer.parent = p.current().parent;
            let mut dest = p.active + 1;
            if p.layers
                .get(dest)
                .is_some_and(|l| l.kind == Kind::Cleanup && l.source == Some(p.current().id))
            {
                dest += 1;
            }
            // Do not break an existing chain of clipped siblings.
            for (j, next) in p.layers.iter().enumerate().skip(dest) {
                if next.parent == layer.parent {
                    if !next.clip {
                        break;
                    }
                    dest = j + 1;
                }
            }
            p.layers.insert(dest, layer);
            p.active = dest;
            true
        })
    }

    pub fn set_glaze_source(&mut self, source: u32) -> bool {
        self.edit(|s| {
            let p = &mut s.page;
            let Some(id) = p.find(source).and_then(|i| p.source_id(i)) else {
                return false;
            };
            if !p.unlocked(p.active) {
                return false;
            }
            let l = &mut p.layers[p.active];
            if !l.extra.has_pigment || l.source == Some(id) {
                return false;
            }
            l.source = Some(id);
            true // Page::valid rejects direct, transitive and folder cycles.
        })
    }

    pub fn bake_glaze(&mut self) -> bool {
        self.edit(|s| {
            let p = &mut s.page;
            if !p.unlocked(p.active) {
                return false;
            }
            let l = &mut p.layers[p.active];
            if !l.extra.has_pigment {
                return false;
            }
            l.kind = Kind::Paint;
            l.source = None;
            l.pigment = Ink::default();
            Arc::make_mut(&mut l.extra).has_pigment = false;
            Arc::make_mut(&mut l.extra).glaze_tuning = None;
            true
        })
    }
}

/// A folder depends on each of its children. A glaze may target a folder or
/// another glaze, even if stacking order and calculation order differ.
fn dependencies(p: &Page) -> (Vec<Vec<usize>>, Vec<usize>) {
    let n = p.layer_count();
    let ids: BTreeMap<_, _> = p
        .layers
        .iter()
        .enumerate()
        .map(|(i, l)| (l.id, i))
        .collect();
    let mut users = vec![Vec::new(); n];
    let mut needs = vec![0usize; n];
    for (i, l) in p.layers.iter().enumerate() {
        if let Some(&j) = l.parent.and_then(|id| ids.get(&id)) {
            users[i].push(j);
            needs[j] += 1;
        }
        if let Some(&j) = l.source.and_then(|id| ids.get(&id)) {
            users[j].push(i);
            needs[i] += 1;
        }
    }
    (users, needs)
}

fn order(p: &Page) -> Option<Vec<usize>> {
    let n = p.layer_count();
    let (users, mut needs) = dependencies(p);
    let mut queue: Vec<_> = (0..n).filter(|&i| needs[i] == 0).collect();
    let mut out = vec![];
    let mut count = 0;
    while let Some(i) = queue.pop() {
        count += 1;
        if p.layers[i].extra.has_pigment {
            out.push(i);
        }
        for &j in &users[i] {
            needs[j] -= 1;
            if needs[j] == 0 {
                queue.push(j);
            }
        }
    }
    (count == n).then_some(out)
}

pub(crate) fn valid(p: &Page) -> bool {
    let mut any = false;
    for l in &p.layers {
        if l.extra.has_pigment {
            any = true;
            if l.kind != Kind::Glaze
                || !matches!(l.source, Some(id) if id > 0 && id < p.next)
                || l.extra.glaze_tuning.is_some_and(|t| !t.valid())
            {
                return false;
            }
        } else if !l.pigment.is_empty() || l.extra.glaze_tuning.is_some() {
            return false;
        }
    }
    !any || order(p).is_some()
}

// The compositor applies layer opacity and the mask after reading the result.
// Include that coverage in the value solve without baking it into the alpha.
fn coverage(l: &Layer, k: u32) -> (u8, Option<Tile>) {
    if !l.info.mask || !l.mask_enabled {
        (l.opacity, None)
    } else if let Some(mask) = l.mask.get(&k) {
        (l.opacity, Some(mask.clone()))
    } else {
        (mul(l.opacity, l.mask_default), None)
    }
}

fn resolve(
    tone: &Tone,
    dst: &mut [u8],
    raw: &[u8],
    src: &[u8],
    opacity: u8,
    mask: Option<&[u8]>,
    tuning: Option<GlazeTuning>,
) {
    for (j, ((d, tint), source)) in dst
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(raw.as_chunks::<4>().0)
        .zip(src.as_chunks::<4>().0)
        .enumerate()
    {
        let alpha = mul(tint[3], source[3]);
        if alpha == 0 {
            *d = [0; 4];
            continue;
        }
        let amount = mul(mul(alpha, opacity), mask.map_or(255, |m| m[j]));
        let color = [tint[0], tint[1], tint[2]];
        let rgb = tone.tint(tuning.map_or(color, |t| t.apply(color)), source, amount);
        *d = [rgb[0], rgb[1], rgb[2], alpha];
    }
}

/// Live preview uses only the dab rectangle and caches its source per stroke.
pub(crate) fn preview(
    layer: &mut Layer,
    initial: &Page,
    tone: &Tone,
    lookup: &mut BTreeMap<u32, Vec<u8>>,
    k: u32,
    bounds: [usize; 4],
) {
    let Some(raw) = layer.pigment.get(&k) else {
        return;
    };
    let source = lookup
        .entry(k)
        .or_insert_with(|| initial.source_tile(initial.glaze_source(initial.active).unwrap(), k));
    let [x0, y0, x1, y1] = bounds;
    let (opacity, mask) = coverage(layer, k);
    let dst = layer.tiles.edit(k, 0);
    for y in y0..y1 {
        let j = (y * SIDE + x0) * 4;
        let end = j + (x1 - x0) * 4;
        resolve(
            tone,
            &mut dst[j..end],
            &raw[j..end],
            &source[j..end],
            opacity,
            mask.as_ref().map(|m| &m[j / 4..end / 4]),
            layer.extra.glaze_tuning,
        );
    }
}

// Collect just the changing source tiles. Metadata or topology changes may
// affect a full group. In either case intersect with pigment before rendering.
fn source_diff(p: &Page, src: usize, old: &Page, before: usize, keys: &mut BTreeSet<u32>) -> bool {
    let start = p.start(src);
    let prev = old.start(before);
    if src - start != before - prev {
        return true;
    }
    for (i, j) in (start..=src).zip(prev..=before) {
        let a = &p.layers[i];
        let b = &old.layers[j];
        if a.id != b.id
            || a.kind != b.kind
            || a.adjustment != b.adjustment
            || a.extra.clip_curve_points != b.extra.clip_curve_points
            || a.extra.rgb_curves != b.extra.rgb_curves
            || a.parent != b.parent
            || a.role != b.role
            || a.opacity != b.opacity
            || a.info.mask != b.info.mask
            || a.mask_enabled != b.mask_enabled
            || a.mask_default != b.mask_default
            || i != src
                && (a.hidden != b.hidden
                    || a.clip != b.clip
                    || a.blend != b.blend
                    || a.pass_through != b.pass_through)
        {
            return true;
        }
        p.visible_ink(i).diff(old.visible_ink(j), keys);
        a.mask.diff(&b.mask, keys);
    }
    false
}

pub(crate) fn refresh_page(
    p: &mut Page,
    old: Option<&Page>,
    tone: &Tone,
    dirty: &mut BTreeSet<u32>,
) -> usize {
    if !p.layers.iter().any(|l| l.extra.has_pigment) {
        return 0;
    }
    let mut count = 0;
    for i in order(p).unwrap_or_default() {
        let Some(src) = p.glaze_source(i) else {
            continue;
        }; // frozen fallback
        let l = &p.layers[i];
        let mut keys = BTreeSet::new();
        let full = old.is_none_or(|old| {
            let Some(j) = old.find(l.id) else { return true };
            let before = &old.layers[j];
            let Some(origin) = old.glaze_source(j) else {
                return true;
            };
            l.pigment.diff(&before.pigment, &mut keys);
            l.mask.diff(&before.mask, &mut keys);
            l.source != before.source
                || l.extra.glaze_tuning != before.extra.glaze_tuning
                || l.opacity != before.opacity
                || l.info.mask != before.info.mask
                || l.mask_enabled != before.mask_enabled
                || l.mask_default != before.mask_default
                || source_diff(p, src, old, origin, &mut keys)
        });
        if full {
            keys.extend(l.pigment.keys());
            keys.extend(l.tiles.keys());
        }
        for k in keys {
            let l = &p.layers[i];
            let Some(raw) = l.pigment.get(&k) else {
                if p.layers[i].tiles.remove(&k).is_some() {
                    dirty.insert(k);
                    count += 1;
                }
                continue;
            };
            let src_tile = p.source_tile(src, k);
            let mut output = vec![0; BYTES];
            let (opacity, mask) = coverage(l, k);
            resolve(
                tone,
                &mut output,
                raw,
                &src_tile,
                opacity,
                mask.as_ref().map(|m| m.as_slice()),
                l.extra.glaze_tuning,
            );
            count += 1;
            dirty.insert(k);
            if output.iter().all(|&b| b == 0) {
                p.layers[i].tiles.remove(&k);
            } else if l.tiles.get(&k).is_none_or(|t| **t != output) {
                p.layers[i].tiles.insert(k, Arc::new(output));
            }
        }
    }
    count
}

pub(crate) fn refresh(s: &mut Snapshot, old: &Snapshot, dirty: &mut BTreeSet<u32>) -> usize {
    if s.page_count() != old.page_count() || s.index != old.index {
        return 0;
    }
    let profile = !Arc::ptr_eq(&s.rgb_profile, &old.rgb_profile);
    if !profile && !s.layers.iter().any(|l| l.extra.has_pigment) {
        return 0;
    }
    let tone = Tone::new(s);
    if profile {
        for page in &mut s.others {
            if page.layers.iter().any(|l| l.extra.has_pigment) {
                refresh_page(Arc::make_mut(page), None, &tone, &mut BTreeSet::new());
            }
        }
    }
    let before = (!profile && s.w == old.w && s.h == old.h).then_some(&old.page);
    refresh_page(&mut s.page, before, &tone, dirty)
}
