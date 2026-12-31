//! A single ordered edit history covers paint, spatial edits, groups and page order.
use crate::*;
use std::collections::{BTreeSet, VecDeque};

const UNDO_TILES: usize = 12288;
const UNDO_STEPS: usize = 128;
mod archive;

struct Change {
    frame: archive::Frame,
    selection: Option<Selection>,
    dirty: Option<BTreeSet<u32>>,
    cost: usize,
}
pub struct Engine {
    pub import: ImportReport,
    pub(crate) foreign: Option<crate::exchange::Origin>,
    pub(crate) state: Snapshot,
    pub(crate) pending: Option<Stroke>,
    undo: VecDeque<Change>,
    redo: Vec<Change>,
    pool: archive::Pool,
    pub(crate) dirty: BTreeSet<u32>,
    pub(crate) active_tiles: usize,
    clock: u64,
    pub limit_hit: bool,
    pub(crate) selection: Option<Selection>,
    pub(crate) last_selection: Option<Selection>,
    pub(crate) quick: Option<Box<Engine>>,
    pub(crate) target: Target,
    pub(crate) layer_set: LayerSet,
}
impl Engine {
    pub fn new(w: usize, h: usize, layers: usize) -> Option<Self> {
        Some(Self::from_snapshot(Snapshot::fresh(Page::new(
            w, h, layers,
        )?)))
    }
    pub fn from_snapshot(mut state: Snapshot) -> Self {
        state.page.refresh_outside_markers(None);
        let target = state.current().default_target();
        Self {
            import: ImportReport::default(),
            foreign: None,
            pending: None,
            undo: VecDeque::new(),
            redo: vec![],
            pool: archive::Pool::default(),
            dirty: (0..state.span() as u32).collect(),
            active_tiles: state.total_tiles(),
            clock: state.version,
            state,
            limit_hit: false,
            selection: None,
            last_selection: None,
            quick: None,
            target,
            layer_set: LayerSet::default(),
        }
    }
    pub fn doc(&self) -> &Snapshot {
        &self.state
    }
    pub fn snapshot(&self) -> Option<Snapshot> {
        if self.is_drawing() {
            None
        } else {
            Some(self.state.clone())
        }
    }
    pub fn is_drawing(&self) -> bool {
        self.pending.is_some() || self.quick.as_ref().is_some_and(|q| q.pending.is_some())
    }
    pub fn can_undo(&self) -> bool {
        !self.quick.as_deref().unwrap_or(self).undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.quick.as_deref().unwrap_or(self).redo.is_empty()
    }
    pub fn history_position(&self) -> (usize, usize) {
        let e = self.quick.as_deref().unwrap_or(self);
        (e.undo.len(), e.undo.len() + e.redo.len())
    }
    pub fn history_go(&mut self, pos: usize) -> bool {
        if self.quick.is_some() {
            return self.edit_quick(|q| q.history_go(pos));
        }
        let (current, total) = self.history_position();
        if self.is_drawing() || pos > total || pos == current {
            return false;
        }
        if pos + 1 == current {
            return self.undo();
        }
        if pos == current + 1 {
            return self.redo();
        }
        // Load only the destination. A damaged or inaccessible scratch file
        // must never leave the drawing halfway through a history jump.
        let backwards = pos < current;
        let mut target = if backwards {
            self.undo.remove(pos).unwrap()
        } else {
            self.redo.remove(total - pos)
        };
        let dirty = target.dirty.take();
        if !self.swap(&mut target) {
            target.dirty = dirty;
            if backwards {
                self.undo.insert(pos, target);
            } else {
                self.redo.insert(total - pos, target);
            }
            return false;
        }
        self.last_selection = None;
        // Dirty regions and costs belong to transitions. Move snapshots and
        // their corresponding selections by one step without decoding them.
        let mut advance = |step: &mut Change| {
            std::mem::swap(&mut target.frame, &mut step.frame);
            std::mem::swap(&mut target.selection, &mut step.selection);
        };
        if backwards {
            while self.undo.len() > pos {
                let mut step = self.undo.pop_back().unwrap();
                advance(&mut step);
                self.redo.push(step);
            }
            self.redo.push(target);
        } else {
            while self.redo.len() > total - pos {
                let mut step = self.redo.pop().unwrap();
                advance(&mut step);
                self.undo.push_back(step);
            }
            self.undo.push_back(target);
        }
        true
    }
    pub fn select(&mut self, i: usize) -> bool {
        if self.is_drawing() || self.quick.is_some() || i >= self.state.layer_count() {
            return false;
        }
        self.state.active = i;
        self.layer_set = LayerSet::default();
        self.target = self.state.current().default_target();
        true
    }
    pub fn target(&self) -> Target {
        self.target
    }
    pub fn set_target(&mut self, target: Target) -> bool {
        let l = self.state.current();
        let target = if target == Target::Pixels {
            l.default_target()
        } else {
            target
        };
        if self.is_drawing() || self.quick.is_some() || !target.supported(l) {
            return false;
        }
        self.target = target;
        true
    }
    pub(crate) fn edit(&mut self, op: impl FnOnce(&mut Snapshot) -> bool) -> bool {
        if self.is_drawing() || self.quick.is_some() {
            return false;
        }
        self.limit_hit = false;
        let prev = self.state.clone();
        if !op(&mut self.state) || !self.state.page.align_cleanup() || !self.state.page.valid() {
            self.state = prev;
            return false;
        }
        let mut dirty = BTreeSet::new();
        self.refresh_cleanup(&prev, &mut dirty);
        self.state.page.refresh_outside_markers(Some(&prev.page));
        crate::glaze::refresh(&mut self.state, &prev, &mut dirty);
        if self.state.total_tiles() > self.allocation_limit() {
            self.state = prev;
            self.limit_hit = true;
            return false;
        }
        let global = prev.w != self.state.w
            || prev.h != self.state.h
            || prev.index != self.state.index
            || prev.page_count() != self.state.page_count()
            || prev.settings != self.state.settings
            // Generated screen ink also covers tiles with no stored pixels.
            || ((prev.has_screen() || self.state.has_screen())
                && prev.layers.iter().map(|l| (&l.info, &l.extra.clip_curve_points, &l.extra.rgb_curves))
                    .ne(self.state.layers.iter().map(|l| (&l.info, &l.extra.clip_curve_points, &l.extra.rgb_curves))));
        let mut cost = 0;
        if global {
            cost = prev.tile_count().max(self.state.tile_count())
        } else {
            for (i, a) in prev.layers.iter().enumerate() {
                if let Some(b) = self.state.layers.get(i).filter(|b| b.id == a.id) {
                    cost += a.tiles.diff(&b.tiles, &mut dirty)
                        + a.pigment.diff(&b.pigment, &mut dirty)
                        + a.mask.diff(&b.mask, &mut dirty)
                        + a.guard.diff(&b.guard, &mut dirty)
                        + a.divider.diff(&b.divider, &mut dirty);
                    if !std::sync::Arc::ptr_eq(&a.outside, &b.outside) {
                        cost += a.outside.count().max(b.outside.count());
                    }
                    if a.info != b.info || a.extra.clip_curve_points != b.extra.clip_curve_points
                        || a.extra.rgb_curves != b.extra.rgb_curves
                        || a.extra.layer_style != b.extra.layer_style {
                        dirty.extend(a.keys());
                        dirty.extend(b.keys());
                        if a.kind == Kind::Group
                            || b.kind == Kind::Group
                            || a.parent != b.parent
                            || a.adjustment.is_some()
                            || b.adjustment.is_some()
                        {
                            dirty.extend(
                                prev.layers
                                    .iter()
                                    .chain(self.state.layers.iter())
                                    .flat_map(Layer::keys),
                            );
                        }
                    }
                } else {
                    dirty.extend(a.keys());
                    if self.state.find(a.id).is_none() {
                        cost += a.count()
                    }
                }
            }
            for (i, b) in self.state.layers.iter().enumerate() {
                if !prev.layers.get(i).is_some_and(|a| a.id == b.id) {
                    dirty.extend(b.keys());
                    if prev.find(b.id).is_none() {
                        cost += b.count()
                    }
                }
            }
            if prev.layer_count() != self.state.layer_count()
                || prev
                    .layers
                    .iter()
                    .zip(self.state.layers.iter())
                    .any(|(a, b)| a.id != b.id || a.clip != b.clip)
            {
                dirty.extend(
                    prev.layers
                        .iter()
                        .chain(self.state.layers.iter())
                        .flat_map(Layer::keys),
                );
            }
        }
        if prev.index != self.state.index
            || prev.page_count() != self.state.page_count()
            || prev.current().id != self.state.current().id
        {
            self.layer_set = LayerSet::default();
        }
        if prev.active != self.state.active
            || prev.current().id != self.state.current().id
            || !self.target.supported(self.state.current())
        {
            self.target = self.state.current().default_target()
        }
        let before = self.selection.clone();
        if global {
            if prev.w != self.state.w
                || prev.h != self.state.h
                || prev.index != self.state.index
                || prev.page_count() != self.state.page_count()
            {
                self.selection = None;
                self.last_selection = None
            }
            self.invalidate();
        } else {
            if prev.has_borders() != self.state.has_borders() {
                self.state.grow_border_keys(&mut dirty);
            }
            self.dirty.extend(&dirty)
        }
        self.record(prev, before, (!global).then_some(dirty), cost);
        true
    }
    pub(crate) fn commit_stroke(&mut self, previous: Snapshot, mut dirty: BTreeSet<u32>) -> bool {
        let cost = dirty.len()
            + self.refresh_cleanup(&previous, &mut dirty)
            + crate::glaze::refresh(&mut self.state, &previous, &mut dirty);
        self.dirty.extend(&dirty);
        if self.state.total_tiles() > self.pool_capacity().max(previous.total_tiles()) {
            self.state = previous;
            self.active_tiles = self.state.total_tiles();
            self.limit_hit = true;
            return false;
        }
        self.record(previous, self.selection.clone(), Some(dirty), cost);
        true
    }
    /// The caller also verifies that the current revision is its own freehand
    /// stroke. Never take the entry off the undo stack just to render a preview.
    pub(crate) fn before_freehand(&self) -> Option<&Snapshot> {
        let change = self.undo.back()?;
        let state=change.frame.resident()?;
        (change.selection == self.selection
            && state.id == self.state.id
            && state.index == self.state.index
            && state.current().id == self.state.current().id)
            .then_some(state)
    }
    fn record(
        &mut self,
        state: Snapshot,
        selection: Option<Selection>,
        dirty: Option<BTreeSet<u32>>,
        cost: usize,
    ) {
        self.active_tiles = self.state.total_tiles();
        self.bump();
        self.redo.clear();
        self.undo.push_back(Change {
            frame:archive::Frame::new(state),
            selection,
            dirty,
            cost: cost.max(1),
        });
        self.maintain_history();
    }
    fn bump(&mut self) {
        self.clock = self.clock.saturating_add(1);
        self.state.version = self.clock
    }
    fn swap(&mut self, c: &mut Change) -> bool {
        let Ok(other)=c.frame.load() else {self.pool.warning=true;return false};
        if self.state.index != other.index
            || self.state.w != other.w
            || self.state.h != other.h
            || self.state.page_count() != other.page_count()
        {
            self.last_selection = None;
            c.dirty = None;
        }
        std::mem::swap(&mut self.state, other);
        std::mem::swap(&mut self.selection, &mut c.selection);
        self.layer_set = LayerSet::default();
        // Undoing a divider stroke must not turn the next stroke into visible
        // paint. Layer IDs are page-local; never transfer this mode to another
        // page, layer or a version before the flats link existed.
        if self.target != Target::Divider
            || self.state.index != other.index
            || self.state.page_count() != other.page_count()
            || self.state.current().id != other.current().id
            || !self.target.supported(self.state.current())
        {
            self.target = self.state.current().default_target();
        }
        if let Some(dirty) = &c.dirty {
            self.dirty.extend(dirty)
        } else {
            self.invalidate()
        }
        self.active_tiles = self.state.total_tiles();
        self.limit_hit = false;
        self.bump();
        true
    }
    pub fn undo(&mut self) -> bool {
        if self.quick.is_some() {
            return self.edit_quick(Engine::undo);
        }
        if self.is_drawing() {
            self.cancel();
            return true;
        }
        if let Some(mut c) = self.undo.pop_back() {
            if !self.swap(&mut c){self.undo.push_back(c);return false}
            self.redo.push(c);
            true
        } else {
            false
        }
    }
    pub fn redo(&mut self) -> bool {
        if self.quick.is_some() {
            return self.edit_quick(Engine::redo);
        }
        if self.is_drawing() {
            return false;
        }
        if let Some(mut c) = self.redo.pop() {
            if !self.swap(&mut c){self.redo.push(c);return false}
            self.undo.push_back(c);
            true
        } else {
            false
        }
    }
    /// Install the saved artwork as one undoable edit, even if it has a
    /// different number of pages, size, profile, or active selection.
    pub fn revert_from(&mut self, saved: Engine) -> bool {
        if self.is_drawing() || saved.is_drawing() {
            return false;
        }
        if self.state.id != saved.state.id {
            self.foreign = None;
        }
        let previous = std::mem::replace(&mut self.state, saved.state);
        self.clock = self.clock.max(self.state.version);
        let cost = previous.total_tiles().max(self.state.total_tiles());
        let selection = self.selection.take();
        self.target = self.state.current().default_target();
        self.import = saved.import;
        self.limit_hit = false;
        self.record(previous, selection, None, cost);
        self.invalidate();
        true
    }
    pub fn dirty_bounds(&self) -> Option<[usize; 4]> {
        let mut b = [self.state.w, self.state.h, 0, 0];
        let cols = self.state.cols();
        if self.dirty.is_empty() {
            return None;
        }
        for &k in &self.dirty {
            let x = k as usize % cols * SIDE;
            let y = k as usize / cols * SIDE;
            b[0] = b[0].min(x);
            b[1] = b[1].min(y);
            b[2] = b[2].max((x + SIDE).min(self.state.w));
            b[3] = b[3].max((y + SIDE).min(self.state.h));
        }
        if self.state.has_borders() {
            b = [b[0].saturating_sub(SIDE), b[1].saturating_sub(SIDE),
                 (b[2]+SIDE).min(self.state.w), (b[3]+SIDE).min(self.state.h)];
        }
        Some(b)
    }
    pub fn render(&mut self, surface: &mut [u8], bgra: bool) -> usize {
        assert_eq!(surface.len(), self.state.w * self.state.h * 4);
        if self.dirty.is_empty() {
            return 0;
        }
        self.include_border_tiles();
        let overlay = self.quick_overlay_keys(false);
        if crate::parallel::render_tiles(&self.state, surface, bgra, &self.dirty) {
            let n = self.dirty.len();
            self.dirty.clear();
            self.draw_quick_overlay(surface, bgra, overlay);
            return n;
        }
        let mut tmp = [0u8; BYTES];
        let n = self.dirty.len();
        for k in std::mem::take(&mut self.dirty) {
            self.state.blit(
                k,
                surface,
                &mut tmp,
                Some(self.state.settings.paper),
                View::DISPLAY,
                bgra,
            )
        }
        self.draw_quick_overlay(surface, bgra, overlay);
        n
    }
    pub fn invalidate(&mut self) {
        self.dirty.clear();
        self.dirty.extend(0..self.state.span() as u32)
    }
}
