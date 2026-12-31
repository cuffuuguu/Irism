//! A sampling view borrows (or shares) all tile data. Filtering this view
//! never changes layer visibility, selection, the export roles or history.
use crate::*;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::{borrow::Cow, sync::Arc};
mod enclosed;
mod gaps;
pub(crate) use gaps::seal_sample_gaps;
mod target;
pub use target::ClosedTarget;
mod vector;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SampleSource {
    Current,
    Reference,
    #[default]
    Visible,
    Selected,
    Folder,
}

impl SampleSource {
    pub(crate) fn from_merged(merged: bool) -> Self {
        if merged { Self::Visible } else { Self::Current }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SampleExpansion {
    #[default]
    Round,
    Square,
    /// Grow to the first ink-density peak. Contraction uses a round tip.
    Dense,
}

/// Exclusions only apply to multi-layer sources. The display paper is
/// always excluded. Path controls only affect the bucket and magic wand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SampleOptions {
    pub source: SampleSource,
    pub closed_target: ClosedTarget,
    pub exclude_helpers: bool,
    pub exclude_draft: bool,
    pub exclude_locked: bool,
    pub exclude_current: bool,
    pub exclude_text: bool,
    pub vector_path: bool,
    pub include_path: bool,
    pub include_selected: bool,
    pub fill_disconnected: bool,
    pub skip_color: Option<Rgb>,
    pub expansion: SampleExpansion,
    pub fill_narrow: bool,
    pub anti_alias: bool,
}

impl From<SampleSource> for SampleOptions {
    fn from(source: SampleSource) -> Self {
        Self {
            source,
            ..Self::default()
        }
    }
}

impl SampleOptions {
    fn filtered(self) -> bool {
        self.source != SampleSource::Current
            && (self.exclude_draft
                || self.exclude_locked
                || self.exclude_current
                || self.exclude_text
                || self.exclude_helpers)
    }
}

impl Engine {
    pub fn is_sample_reference(&self, i: usize) -> bool {
        self.state
            .layers
            .get(i)
            .is_some_and(|l| l.extra.sample_reference)
    }

    /// A locked ink layer can still be used as a boundary. This metadata
    /// edit works on the whole layer selection as one undoable change.
    pub fn set_sample_reference(&mut self, enabled: bool) -> bool {
        let rows = self.selected_layers();
        self.edit(|s| {
            let mut changed = false;
            for i in rows {
                let extra = &mut s.layers[i].extra;
                if extra.sample_reference != enabled {
                    Arc::make_mut(extra).sample_reference = enabled;
                    changed = true;
                }
            }
            changed
        })
    }

    /// A marked layer needs at least one visible pixel. This lets the
    /// host warn about fully masked references before starting a gesture.
    pub fn sample_source_available(&self, source: impl Into<SampleOptions>) -> bool {
        self.sample_view(source.into()).is_some()
    }

    pub fn sample_from(
        &self,
        x: usize,
        y: usize,
        source: impl Into<SampleOptions>,
    ) -> Option<Rgba> {
        self.sample_view(source.into())?.pixel(x, y)
    }

    pub(crate) fn sample_view(&self, options: SampleOptions) -> Option<SampleView<'_>> {
        self.sample_view_impl(options, true)
    }

    /// Brush anti-overflow caches its own coverage tiles for the duration of the stroke.
    /// Skip the whole-image visibility probe on each pen-down.
    pub(crate) fn brush_reference_page(&self) -> Option<Page> {
        let options = SampleOptions {
            source: SampleSource::Reference,
            exclude_current: true,
            ..SampleOptions::default()
        };
        Some(self.sample_view_impl(options, false)?.page.into_owned())
    }

    fn sample_view_impl(&self, options: SampleOptions, check_ink: bool) -> Option<SampleView<'_>> {
        let p = &self.state.page;
        let source = options.source;
        if source == SampleSource::Visible && !options.filtered() {
            if !p.layers.iter().enumerate().any(|(i, l)| {
                !matches!(l.kind, Kind::Cleanup | Kind::Group | Kind::Adjustment)
                    && !l.hidden
                    && l.opacity > 0
                    && p.chain(i).is_some_and(|chain| {
                        chain.iter().all(|&j| {
                            let l = &p.layers[j];
                            !l.hidden && l.opacity > 0
                        })
                    })
            }) {
                return None;
            }
            return Some(SampleView {
                page: Cow::Borrowed(p),
                source,
            });
        }
        // Selected paint can supplement a marked reference, never stand
        // in for a missing, excluded or fully masked one.
        if source == SampleSource::Reference && options.include_selected {
            self.sample_view(SampleOptions {
                include_selected: false,
                ..options
            })?;
        }
        // A root-level editing layer has no siblings in a containing
        // folder. In that case CSP's "Layer in folder" means current only.
        let source = match (source, p.current().parent) {
            (SampleSource::Folder, None) => SampleSource::Current,
            _ => source,
        };
        let mut keep = vec![false; p.layer_count()];
        let mut visible = vec![false; p.layer_count()];
        let mut parents = vec![None; p.layer_count()];
        let mut folders = std::collections::BTreeMap::new();
        // Layer folders follow their children in document order. Walk
        // backwards to propagate folder membership and visibility once.
        for (i, layer) in p.layers.iter().enumerate().rev() {
            if layer.kind == Kind::Group {
                folders.insert(layer.id, i);
            }
            let parent = layer.parent.and_then(|id| folders.get(&id).copied());
            parents[i] = parent;
            let excluded = options.filtered()
                && (options.exclude_draft && layer.role == Role::Guide
                    || options.exclude_locked && layer.locked
                    || options.exclude_helpers
                        && (matches!(layer.role, Role::Reference | Role::Practice)
                            || layer.kind == Kind::Scene
                            || layer.extra.selection_layer)
                    || options.exclude_text
                        && p.lettering(i).is_some_and(|l| {
                            matches!(l.object(), ComicObject::Text(_) | ComicObject::Balloon(_))
                        })
                    || options.exclude_current
                        && (i == p.active
                            || (p.current().kind == Kind::Cleanup
                                && p.current().source == Some(layer.id))));
            // A hide-all mask with no overrides is certainly empty, even
            // for the brush path that postpones per-tile composition.
            let hidden_by_mask = source == SampleSource::Reference
                && layer.info.mask
                && layer.mask_enabled
                && layer.mask_default == 0
                && layer.mask.is_empty();
            visible[i] = !excluded
                && !hidden_by_mask
                && !layer.hidden
                && layer.opacity > 0
                && parent.is_none_or(|j| visible[j]);
            if !visible[i] {
                continue;
            }
            keep[i] = parent.is_some_and(|j| keep[j])
                || match source {
                    SampleSource::Current => i == p.active,
                    SampleSource::Reference => {
                        layer.extra.sample_reference
                            || options.include_selected && self.layer_selected(i)
                    }
                    SampleSource::Selected => self.layer_selected(i),
                    SampleSource::Folder => Some(layer.id) == p.current().parent,
                    SampleSource::Visible => true,
                };
            // Cleanup is a replacement rendition, not an independent
            // sibling in the compositor. Keep its source with it.
            if layer.kind == Kind::Paint
                && let Some(j) = p.cleanup_index(i)
            {
                keep[i] = keep[i] || keep[j];
                keep[j] = keep[i] && visible[j];
            }
        }
        let mut usable = false;
        for i in 0..p.layer_count() {
            if !keep[i] {
                continue;
            }
            if let Some(parent) = parents[i] {
                keep[parent] = true;
            }
            let layer = &p.layers[i];
            if !matches!(layer.kind, Kind::Cleanup | Kind::Group | Kind::Adjustment)
                && (source != SampleSource::Reference || !p.visible_ink(i).is_empty())
            {
                usable = true;
            }
        }
        if !usable {
            return None;
        }
        // Leave siblings in their original positions, including hidden
        // clipping bases. Removing a base can reattach its children to an
        // unrelated layer lower in the stack.
        let mut view = p.clone();
        for (layer, included) in view.layers.iter_mut().zip(keep) {
            layer.hidden |= !included;
        }
        if source == SampleSource::Current {
            // A clipped editing layer is still usable on its own. Never
            // pull in base pixels from another layer for Current.
            let mut i = if p.current().kind == Kind::Cleanup {
                p.active.checked_sub(1)?
            } else {
                p.active
            };
            loop {
                view.layers[i].clip = false;
                let Some(parent) = parents[i] else { break };
                i = parent;
            }
        }
        let filtered = SampleView {
            page: Cow::Owned(view),
            source,
        };
        (!check_ink
            || source != SampleSource::Reference
            || options.include_selected
            || filtered.has_ink())
        .then_some(filtered)
    }
}

pub(crate) struct SampleView<'a> {
    page: Cow<'a, Page>,
    source: SampleSource,
}

impl SampleView<'_> {
    fn has_ink(&self) -> bool {
        let mut tile = [0; BYTES];
        let mut checked = vec![false; self.page.span()];
        // Test only populated tiles. Picking over a sparse reference
        // should not require scanning all blank rows above it.
        self.page.layers.iter().enumerate().any(|(i, l)| {
            !l.hidden
                && self.page.visible_ink(i).keys().any(|&key| {
                    if std::mem::replace(&mut checked[key as usize], true) {
                        return false;
                    }
                    self.page.compose(key, &mut tile, None, View::DISPLAY);
                    tile.as_chunks::<4>().0.iter().any(|c| c[3] != 0)
                })
        })
    }
    pub(crate) fn pixel(&self, x: usize, y: usize) -> Option<Rgba> {
        let p = &self.page;
        if x >= p.w || y >= p.h {
            return None;
        }
        let (key, index) = at(p.cols(), x, y);
        let mut tile = [0; BYTES];
        p.compose(key, &mut tile, None, View::DISPLAY);
        tile[index * 4..index * 4 + 4].try_into().ok()
    }

    /// Only the one-byte coverage map spans the canvas. Compose into
    /// one tile at a time, with no display paper or profile conversion.
    pub(crate) fn mask(&self, coverage: impl Fn(Rgba) -> u8 + Sync) -> Option<Vec<u8>> {
        let p = &self.page;
        let mut result = vec![0; p.w * p.h];
        let cols = p.cols();
        let band = |(ty, rows): (usize, &mut [u8])| {
            let mut tile = [0; BYTES];
            let mut ink = false;
            for tx in 0..cols {
                p.compose((ty * cols + tx) as u32, &mut tile, None, View::DISPLAY);
                let left = tx * SIDE;
                let width = SIDE.min(p.w - left);
                for (dest, src) in rows.chunks_exact_mut(p.w).zip(tile.chunks_exact(SIDE * 4)) {
                    for (value, &c) in dest[left..left + width]
                        .iter_mut()
                        .zip(src.as_chunks::<4>().0)
                    {
                        ink |= c[3] != 0;
                        *value = coverage(c);
                    }
                }
            }
            ink
        };
        // Never short-circuit: every band must populate its mask, even
        // once the first visible reference pixel has been found.
        let any_ink = if p.h > SIDE
            && p.span() >= 18
            && let Some(pool) = crate::parallel::workers()
        {
            pool.install(|| {
                result
                    .par_chunks_mut(p.w * SIDE)
                    .enumerate()
                    .map(band)
                    .reduce(|| false, |a, b| a | b)
            })
        } else {
            result
                .chunks_mut(p.w * SIDE)
                .enumerate()
                .map(band)
                .fold(false, |a, b| a | b)
        };
        // An empty, fully masked or orphaned reference is not a request
        // to paint every pixel of the destination.
        (self.source != SampleSource::Reference || any_ink).then_some(result)
    }
}
