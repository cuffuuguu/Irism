//! A cleanup is an editable rendition of exactly one paint layer. Only the
//! source's appearance is substituted. Its opacity, clip run, mask and blend
//! apply once, in their original order. No background job may write a snapshot.
use crate::*;
use rayon::prelude::*;
use std::{collections::BTreeSet, sync::Arc};
mod fit;
mod manual;
mod preview;
pub use manual::LineRepair;
pub use preview::CleanupPreview;

/// The midpoint leaves room for an ink brush to strengthen a global cleanup.
pub const CLEANUP_NEUTRAL: u8 = 127;

pub(crate) fn cleanup_percent(percent: f32, regional: bool) -> u8 {
    if regional {
        if percent <= 50. {
            (percent * CLEANUP_NEUTRAL as f32 / 50.).round() as u8
        } else {
            (CLEANUP_NEUTRAL as f32 + (percent - 50.) * (255 - CLEANUP_NEUTRAL) as f32 / 50.)
                .round() as u8
        }
    } else {
        (percent * 2.55).round() as u8
    }
}

impl LayerInfo {
    pub(crate) fn influence_default(&self) -> u8 {
        if self.kind == Kind::Cleanup && !self.local {
            CLEANUP_NEUTRAL
        } else {
            0
        }
    }
    pub(crate) fn default_target(&self) -> Target {
        if self.kind == Kind::Cleanup {
            Target::Influence
        } else {
            Target::Pixels
        }
    }
}

impl Page {
    pub(crate) fn cleanup_source_shown(&self, index: usize) -> bool {
        self.info(index)
            .is_some_and(|l| l.kind != Kind::Cleanup || index > 0 && !self.layers[index - 1].hidden)
    }
    pub fn has_cleanup(&self) -> bool {
        self.layers.iter().any(|l| l.kind == Kind::Cleanup)
    }
    /// Look up by source ID, never by the layer's translated display name.
    pub fn cleanup_index(&self, index: usize) -> Option<usize> {
        let l = self.info(index)?;
        if l.kind == Kind::Cleanup {
            return Some(index);
        }
        let effect = self.info(index + 1)?;
        (effect.kind == Kind::Cleanup && effect.source == Some(l.id)).then_some(index + 1)
    }
    pub(crate) fn cleanup_block(&self, index: usize) -> (usize, usize) {
        if let Some(i) = self.cleanup_index(index) {
            (i.saturating_sub(1), i)
        } else {
            (self.start(index), index)
        }
    }
    /// Other modules may insert layers directly above a selected source. Keep
    /// the rendition adjacent and restore the active layer by stable ID.
    pub(crate) fn align_cleanup(&mut self) -> bool {
        if !self.has_cleanup() {
            return true;
        }
        let Some(active) = self.info(self.active).map(|l| l.id) else {
            return false;
        };
        let mut seen = BTreeSet::new();
        let pairs: Vec<_> = self
            .layers
            .iter()
            .filter(|l| l.kind == Kind::Cleanup)
            .map(|l| (l.id, l.source))
            .collect();
        for (id, source) in pairs {
            let Some(si) = source.and_then(|id| self.find(id)) else {
                return false;
            };
            if self.layers[si].kind != Kind::Paint || !seen.insert(source) {
                return false;
            }
            let Some(i) = self.find(id) else {
                return false;
            };
            let (parent, role) = (self.layers[si].parent, self.layers[si].role);
            self.layers[i].parent = parent;
            self.layers[i].role = role;
            if i != si + 1 {
                let fx = self.layers.remove(i);
                self.layers.insert(si + usize::from(i > si), fx);
            }
        }
        let Some(i) = self.find(active) else {
            return false;
        };
        self.active = i;
        true
    }
    pub(crate) fn visible_ink(&self, index: usize) -> &Ink {
        let l = &self.layers[index];
        if l.kind == Kind::Paint
            && let Some(i) = self.cleanup_index(index)
            && !self.layers[i].hidden
        {
            &self.layers[i].tiles
        } else {
            &l.tiles
        }
    }
    /// A copy for layered interchange formats without a cleanup primitive.
    /// Native storage always serializes both the editable source and its effect.
    pub fn resolved_cleanup(&self) -> Page {
        let mut page = self.clone();
        let active = self
            .current()
            .source
            .filter(|_| self.current().kind == Kind::Cleanup)
            .unwrap_or(self.current().id);
        for (i, l) in page.layers.iter_mut().enumerate() {
            if l.kind == Kind::Paint {
                l.tiles = self.visible_ink(i).clone();
            }
        }
        page.layers.retain(|l| l.kind != Kind::Cleanup);
        page.active = page.find(active).unwrap_or(0);
        page
    }
    /// 0 = raw, 127 = follow layer strength, 255 = twice layer strength.
    pub fn cleanup_influence(&self, index: usize, x: usize, y: usize) -> Option<u8> {
        if x >= self.w || y >= self.h {
            return None;
        }
        let fx = &self.layers[self.cleanup_index(index)?];
        Some(fx.guard.read(self.cols(), x, y, fx.influence_default())[0])
    }
}

impl Snapshot {
    /// Layered formats receive one rendered paint layer per source. The live
    /// document and the other pages retain all original traces and masks.
    pub(crate) fn cleanup_export(&self) -> Option<Self> {
        self.page.has_cleanup().then(|| {
            let mut copy = self.clone();
            copy.page = self.page.resolved_cleanup();
            copy
        })
    }
}

/// The candidate only attenuates existing support. On a white scan it removes
/// optical density, on transparent ink it removes coverage.
fn apply_pixel(pixel: &mut Rgba, reduction: u8, scan: bool, amount: u8) {
    let fade = mul(reduction, amount);
    if fade == 0 {
        return;
    }
    if scan {
        for ch in &mut pixel[..3] {
            *ch = mix(*ch, 255, fade)
        }
    } else {
        pixel[3] = mul(pixel[3], 255 - fade);
        if pixel[3] == 0 {
            *pixel = [0; 4];
        }
    }
}
fn amount(l: &Layer, k: u32, j: usize, strength: u8) -> u8 {
    let local = l
        .guard
        .get(&k)
        .map_or_else(|| l.influence_default(), |t| t[j]);
    let a = ((local as u32 * strength as u32 + 63) / 127).min(255) as u8;
    let mask = if l.info.mask && l.mask_enabled {
        l.mask.get(&k).map_or(l.mask_default, |t| t[j])
    } else {
        255
    };
    mul(mul(a, l.opacity), mask)
}
fn affected(prev: &Page, page: &Page, source: &Layer, fx: &Layer) -> BTreeSet<u32> {
    let old_src = prev.find(source.id).map(|i| &prev.layers[i]);
    let old_fx = prev.find(fx.id).map(|i| &prev.layers[i]);
    let mut keys = BTreeSet::new();
    if let (Some(a), Some(b)) = (old_src, old_fx)
        && prev.w == page.w
        && prev.h == page.h
        && b.kind == Kind::Cleanup
        && fx.strength == b.strength
        && fx.local == b.local
        && fx.opacity == b.opacity
        && fx.info.mask == b.info.mask
        && fx.mask_enabled == b.mask_enabled
        && fx.mask_default == b.mask_default
        && fx.source == b.source
    {
        let mut touched = BTreeSet::new();
        a.tiles.diff(&source.tiles, &mut touched);
        // Include the adjacent tiles only when a changed sample can enter
        // their fit halo. Cold tiles keep their original copy-on-write Arcs.
        let cols = page.cols();
        for k in touched {
            let mut low = [SIDE; 2];
            let mut high = [0; 2];
            if let (Some(before), Some(after)) = (a.tiles.get(&k), source.tiles.get(&k)) {
                for (i, (a, b)) in before
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(after.as_chunks::<4>().0)
                    .enumerate()
                {
                    if a != b {
                        low[0] = low[0].min(i % SIDE);
                        low[1] = low[1].min(i / SIDE);
                        high[0] = high[0].max(i % SIDE);
                        high[1] = high[1].max(i / SIDE);
                    }
                }
                if low[0] == SIDE {
                    continue;
                }
            } else {
                low = [0; 2];
                high = [SIDE - 1; 2];
            }
            let cx = k as usize % cols;
            let cy = k as usize / cols;
            for ty in cy.saturating_sub(usize::from(low[1] < fit::HALO))
                ..=(cy + usize::from(high[1] + fit::HALO >= SIDE)).min(page.h.div_ceil(SIDE) - 1)
            {
                for tx in cx.saturating_sub(usize::from(low[0] < fit::HALO))
                    ..=(cx + usize::from(high[0] + fit::HALO >= SIDE)).min(cols - 1)
                {
                    keys.insert((ty * cols + tx) as u32);
                }
            }
        }
        b.guard.diff(&fx.guard, &mut keys);
        b.mask.diff(&fx.mask, &mut keys);
        // Spatial edits and colour conversion may explicitly replace the cache.
        b.tiles.diff(&fx.tiles, &mut keys);
    } else {
        keys.extend(fx.tiles.keys());
        keys.extend(source.tiles.keys());
    }
    keys.retain(|k| source.tiles.contains_key(k) || fx.tiles.contains_key(k));
    keys
}
fn fitted_tile(
    source: &Layer,
    fx: &Layer,
    k: u32,
    shape: [usize; 2],
    traces: &fit::Hints<'_>,
) -> Option<Tile> {
    let base = source.tiles.get(&k)?;
    if fx.strength == 0 || fx.opacity == 0 || (fx.local && !fx.guard.contains_key(&k)) {
        return Some(base.clone());
    }
    let fit = fit::analyze(source, k, shape, traces);
    let mut out = base.clone();
    for (i, &r) in fit.reduction.iter().enumerate() {
        if r == 0 {
            continue;
        }
        let v = amount(fx, k, i, fx.strength);
        if v > 0 {
            apply_pixel(
                &mut Arc::make_mut(&mut out).as_chunks_mut::<4>().0[i],
                r,
                fit.scan[i],
                v,
            );
        }
    }
    Some(out)
}
impl Engine {
    /// Start another pass with a plain raster. The previous paint layer,
    /// editable strength map and pressure history stay together below it.
    /// Hide the previous source so both inks never composite at once.
    pub fn next_cleanup_pass(&mut self, name: &str) -> bool {
        if name.trim().is_empty() || name.len() > 1024 || name.contains('\0') {
            return false;
        }
        self.edit(|d| {
            let p = &mut d.page;
            let Some(i) = p.cleanup_index(p.active) else {
                return false;
            };
            if p.layer_count() >= MAX_LAYERS || !p.editable(i) || !p.editable(i - 1) {
                return false;
            }
            let mut copy = p.layers[i - 1].clone();
            copy.id = p.next;
            p.next += 1;
            copy.name = name.trim().to_string();
            copy.tiles = p.layers[i].tiles.clone();
            copy.source = None;
            copy.extra = Arc::default();
            copy.alpha_lock = false;
            p.layers[i - 1].hidden = true;
            p.layers.insert(i + 1, copy);
            p.active = i + 1;
            true
        })
    }
    pub fn toggle_cleanup(&mut self) -> bool {
        self.edit(|d| {
            let Some(i) = d.cleanup_index(d.active) else {
                return false;
            };
            d.layers[i].hidden = !d.layers[i].hidden;
            true
        })
    }
    pub fn add_cleanup(&mut self, name: &str, local: bool, strength: u8) -> bool {
        let selection = self.selection.clone();
        if name.trim().is_empty() || name.len() > 1024 || local && selection.is_none() {
            return false;
        }
        self.edit(|d| {
            let p = &mut d.page;
            if p.current().kind != Kind::Paint
                || p.cleanup_index(p.active).is_some()
                || !p.visible(p.active)
                || !p.parent_unlocked(p.active)
                || p.layers[p.active].extra.selection_layer
                || p.layer_count() >= MAX_LAYERS
            {
                return false;
            }
            let mut effect = p.fresh(name.trim());
            effect.kind = Kind::Cleanup;
            effect.local = local;
            effect.strength = strength;
            effect.source = Some(p.current().id);
            effect.parent = p.current().parent;
            effect.role = p.current().role;
            if local && let Some(sel) = selection {
                let cols = p.cols();
                for (x, y, v) in sel.pixels(p.w, p.h) {
                    effect.guard.set(cols, x, y, [mul(v, CLEANUP_NEUTRAL)], 0);
                }
            }
            p.active += 1;
            p.layers.insert(p.active, effect);
            true
        })
    }
    pub fn set_cleanup_strength(&mut self, strength: u8) -> bool {
        self.edit(|d| {
            let Some(i) = d.cleanup_index(d.active) else {
                return false;
            };
            if !d.editable(i) || d.layers[i].strength == strength {
                return false;
            }
            d.layers[i].strength = strength;
            true
        })
    }
    /// Brush protection and local overrides survive source erasure/repainting
    /// at the same position. No matching to a newly drawn outline is attempted.
    pub fn set_cleanup_influence(&mut self, value: u8) -> bool {
        let Some(sel) = self.selection.clone() else {
            return false;
        };
        self.edit(|d| {
            let Some(i) = d.cleanup_index(d.active) else {
                return false;
            };
            if !d.editable(i) {
                return false;
            }
            let (w, h, cols) = (d.w, d.h, d.cols());
            let fx = &mut d.layers[i];
            let fallback = fx.influence_default();
            let mut changed = false;
            for (x, y, v) in sel.pixels(w, h) {
                let prev = fx.guard.read(cols, x, y, fallback)[0];
                let next = mix(prev, value, v);
                if next != prev {
                    fx.guard.set(cols, x, y, [next], fallback);
                    changed = true;
                }
            }
            fx.guard.retain(|_, t| t.iter().any(|&x| x != fallback));
            changed
        })
    }
    pub fn select_uncertain_lines(&mut self) -> bool {
        if self.is_drawing() || self.quick_mask() {
            return false;
        }
        let p = self.doc();
        let index = p
            .cleanup_index(p.active)
            .map_or(p.active, |i| i.saturating_sub(1));
        let src = &p.layers[index];
        if src.kind != Kind::Paint {
            return false;
        }
        let mut mask = vec![0; p.w * p.h];
        let traces = fit::Hints::new(src);
        for &k in src.tiles.keys() {
            let fit = fit::analyze(src, k, [p.w, p.h], &traces);
            let x = k as usize % p.cols() * SIDE;
            let y = k as usize / p.cols() * SIDE;
            for (j, &uncertain) in fit.uncertain.iter().enumerate() {
                let (xx, yy) = (x + j % SIDE, y + j / SIDE);
                if xx < p.w && yy < p.h && uncertain {
                    mask[yy * p.w + xx] = 255;
                }
            }
        }
        let Some(sel) = Selection::from_mask(p.w, p.h, mask) else {
            return false;
        };
        self.selection = Some(sel);
        true
    }
    pub(crate) fn refresh_cleanup(
        &mut self,
        previous: &Snapshot,
        dirty: &mut BTreeSet<u32>,
    ) -> usize {
        if previous.index != self.state.index || previous.page_count() != self.state.page_count() {
            return 0;
        }
        let p = &mut self.state.page;
        let mut cost = 0;
        let shape = [p.w, p.h];
        for i in 1..p.layers.len() {
            if p.layers[i].kind != Kind::Cleanup {
                continue;
            }
            let keys = affected(previous, p, &p.layers[i - 1], &p.layers[i]);
            if keys.is_empty() {
                continue;
            }
            let (before, after) = p.layers.split_at_mut(i);
            let (source, fx) = (&before[i - 1], &mut after[0]);
            let hints = fit::Hints::new(source);
            let keys = keys.into_iter().collect::<Vec<_>>();
            // Fit independent tiles from the same immutable source. The
            // pool joins before history is recorded. No older revision
            // can publish a result over a newer edit or an undo.
            for batch in keys.chunks(128) {
                let calculate = |&k: &u32| (k, fitted_tile(source, fx, k, shape, &hints));
                let results: Vec<_> = if batch.len() >= 4
                    && let Some(pool) = crate::parallel::workers()
                {
                    pool.install(|| batch.par_iter().map(calculate).collect())
                } else {
                    batch.iter().map(calculate).collect()
                };
                for (k, next) in results {
                    if next.as_ref() == fx.tiles.get(&k) {
                        continue;
                    }
                    if let Some(t) = next {
                        fx.tiles.insert(k, t);
                    } else {
                        fx.tiles.remove(&k);
                    }
                    cost += 1;
                    dirty.insert(k);
                }
            }
        }
        cost
    }
}
