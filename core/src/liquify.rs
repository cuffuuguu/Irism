//! Sparse inverse displacement brush. The working image is never its own
//! sampling source. Repeated strokes deform coordinates, then the compositor
//! reads original pixels through the field once per affected display tile.
use crate::*;
use glam::{Vec2, Vec4};
use rayon::prelude::*;
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::Arc,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LiquifyMode {
    #[default]
    Push,
    Expand,
    Pinch,
    Clockwise,
    CounterClockwise,
    Restore,
}

#[derive(Clone, Copy, Debug)]
pub struct LiquifyBrush {
    pub mode: LiquifyMode,
    pub diameter: f32,
    pub strength: f32,
    pub pressure: bool,
}

impl Default for LiquifyBrush {
    fn default() -> Self {
        Self {
            mode: LiquifyMode::Push,
            diameter: 160.,
            strength: 0.65,
            pressure: true,
        }
    }
}

impl LiquifyBrush {
    fn valid(self) -> bool {
        (6.0..=1024.).contains(&self.diameter) && (0.0..=1.).contains(&self.strength)
    }
}

type Field = Option<Arc<Vec<Vec2>>>;
type Delta = BTreeMap<u32, Field>;

struct Drag {
    brush: LiquifyBrush,
    last: Sample,
    before: Delta,
}

pub struct LiquifySession {
    source: Snapshot,
    pixels: Vec<Option<Tile>>,
    preview: Studio,
    field: Vec<Field>,
    dirty: BTreeSet<u32>,
    undo: VecDeque<Delta>,
    redo: Vec<Delta>,
    drag: Option<Drag>,
}

impl Studio {
    pub fn liquify_available(&self) -> bool {
        let d = self.doc();
        !self.busy()
            && !self.e.quick_mask()
            && self.e.target() == Target::Pixels
            && self.e.selected_layers().len() == 1
            && d.editable(d.active)
            && !d.current().alpha_lock
            && d.current().kind == Kind::Paint
            && !d.layers[d.active].extra.selection_layer
            && !d.layers[d.active].tiles.is_empty()
    }
    pub fn liquify(&self) -> Option<LiquifySession> {
        if !self.liquify_available() {
            return None;
        }
        let d = self.doc();
        let mut pixels = vec![None; d.span()];
        for (&k, v) in d.layers[d.active].tiles.iter() {
            pixels[k as usize] = Some(v.clone());
        }
        let mut preview = Studio::new(Engine::from_snapshot(d.clone()));
        preview.e.selection = self.e.selection.clone();
        preview.preview = self.preview;
        preview.helpers = self.helpers;
        preview.checkers = self.checkers;
        Some(LiquifySession {
            source: d.clone(),
            pixels,
            preview,
            field: vec![None; d.span()],
            dirty: BTreeSet::new(),
            undo: VecDeque::new(),
            redo: vec![],
            drag: None,
        })
    }
}

impl LiquifySession {
    pub fn matches(&self, s: &Studio) -> bool {
        let d = s.doc();
        d.id() == self.source.id()
            && d.version() == self.source.version()
            && d.page_index() == self.source.page_index()
            && d.current().id == self.source.current().id
            && d.w == self.source.w
            && d.h == self.source.h
            && s.e.selection == self.preview.e.selection
            && s.liquify_available()
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn is_drawing(&self) -> bool {
        self.drag.is_some()
    }
    pub fn changed(&self) -> bool {
        self.field.iter().any(Option::is_some)
    }

    /// Region of the viewport that needs presentation after the last dab.
    pub fn dirty_bounds(&self) -> Option<[usize; 4]> {
        let doc = &self.source;
        let mut bounds = self
            .preview
            .e
            .dirty_bounds()
            .unwrap_or([doc.w, doc.h, 0, 0]);
        for &key in &self.dirty {
            let x = key as usize % doc.cols() * SIDE;
            let y = key as usize / doc.cols() * SIDE;
            bounds[0] = bounds[0].min(x);
            bounds[1] = bounds[1].min(y);
            bounds[2] = bounds[2].max((x + SIDE).min(doc.w));
            bounds[3] = bounds[3].max((y + SIDE).min(doc.h));
        }
        (bounds[2] > bounds[0] && bounds[3] > bounds[1]).then_some(bounds)
    }

    pub fn begin(&mut self, brush: LiquifyBrush, p: Sample) -> bool {
        if self.drag.is_some()
            || !brush.valid()
            || !p.valid()
            || p.x < 0.
            || p.y < 0.
            || p.x >= self.source.w as f32
            || p.y >= self.source.h as f32
        {
            return false;
        }
        let mut drag = Drag {
            brush,
            last: p,
            before: Delta::new(),
        };
        if brush.mode != LiquifyMode::Push {
            self.dab(&mut drag, p, Vec2::ZERO, 1.);
        }
        self.drag = Some(drag);
        true
    }

    pub fn update(&mut self, mut p: Sample) {
        if !p.valid() {
            return;
        }
        let Some(mut drag) = self.drag.take() else {
            return;
        };
        let r = drag.brush.diameter * 0.5;
        p.x = p.x.clamp(-r, self.source.w as f32 + r);
        p.y = p.y.clamp(-r, self.source.h as f32 + r);
        let from = drag.last;
        let vector = Vec2::new(p.x - from.x, p.y - from.y);
        let distance = vector.length();
        // Subdivide by brush radius. Strength depends on the distance moved,
        // not how many WinTab or Ink packets arrived along the path.
        if distance >= 0.025 {
            let count = (distance / (r * 0.22).max(0.8)).ceil().clamp(1., 8192.) as usize;
            let step = vector / count as f32;
            let amount = (step.length() * 3. / r).min(1.);
            for i in 1..=count {
                let t = i as f32 / count as f32;
                let force = from.pressure + (p.pressure - from.pressure) * (t - 0.5 / count as f32);
                let next = Sample::new(from.x + vector.x * t, from.y + vector.y * t, force);
                self.dab(&mut drag, next, step, amount);
            }
            drag.last = p;
        } else {
            drag.last.pressure = p.pressure;
        }
        self.drag = Some(drag);
    }

    /// A stationary pen can continue a radial effect without requiring pen jitter.
    pub fn hold(&mut self) -> bool {
        let Some(mut drag) = self.drag.take() else {
            return false;
        };
        let active = drag.brush.mode != LiquifyMode::Push;
        if active {
            let p = drag.last;
            self.dab(&mut drag, p, Vec2::ZERO, 0.62);
        }
        self.drag = Some(drag);
        active
    }

    pub fn end(&mut self, cancel: bool) {
        if let Some(drag) = self.drag.take() {
            if cancel {
                self.swap(drag.before);
            } else {
                self.remember(drag.before);
            }
        }
    }
    fn remember(&mut self, change: Delta) {
        if change.is_empty() {
            return;
        }
        self.redo.clear();
        self.undo.push_back(change);
        let mut size = self.undo.iter().map(Delta::len).sum::<usize>();
        // Each saved displacement tile costs at most 32 KiB. Keep the most
        // recent stroke even when that stroke alone exceeds the local budget.
        while self.undo.len() > 1 && (size > 1536 || self.undo.len() > 64) {
            size -= self.undo.pop_front().unwrap().len();
        }
    }
    fn swap(&mut self, mut change: Delta) -> Delta {
        for (&k, v) in change.iter_mut() {
            std::mem::swap(v, &mut self.field[k as usize]);
            self.dirty.insert(k);
        }
        change
    }
    pub fn undo(&mut self) {
        if self.drag.is_none()
            && let Some(change) = self.undo.pop_back()
        {
            let inverse = self.swap(change);
            self.redo.push(inverse);
        }
    }
    pub fn redo(&mut self) {
        if self.drag.is_none()
            && let Some(change) = self.redo.pop()
        {
            let inverse = self.swap(change);
            self.undo.push_back(inverse);
        }
    }
    pub fn reset(&mut self) {
        if self.drag.is_some() {
            return;
        }
        let mut before = Delta::new();
        for (i, f) in self.field.iter_mut().enumerate() {
            if f.is_some() {
                before.insert(i as u32, f.take());
                self.dirty.insert(i as u32);
            }
        }
        self.remember(before);
    }

    #[inline]
    fn displacement(&self, q: Vec2) -> Vec2 {
        let x = q.x.floor() as i32;
        let y = q.y.floor() as i32;
        let u = q.x - x as f32;
        let v = q.y - y as f32;
        let get = |x: i32, y: i32| {
            if x < 0 || y < 0 || x >= self.source.w as i32 || y >= self.source.h as i32 {
                return Vec2::ZERO;
            }
            let (k, j) = at(self.source.cols(), x as usize, y as usize);
            self.field[k as usize].as_ref().map_or(Vec2::ZERO, |a| a[j])
        };
        get(x, y)
            .lerp(get(x + 1, y), u)
            .lerp(get(x, y + 1).lerp(get(x + 1, y + 1), u), v)
    }

    fn dab(&mut self, drag: &mut Drag, p: Sample, step: Vec2, amount: f32) {
        let brush = drag.brush;
        let strength = brush.strength
            * if brush.pressure {
                p.pressure.clamp(0., 1.)
            } else {
                1.
            };
        if strength <= 0. {
            return;
        }
        let r = brush.diameter * 0.5;
        let center = Vec2::new(p.x - 0.5, p.y - 0.5);
        let sel = self.preview.e.selection.as_ref();
        let d = &self.source;
        let [l, t, right, bottom] = sel.map_or([0, 0, d.w, d.h], Selection::bounds);
        let x0 = l.max((center.x - r).floor() as usize);
        let y0 = t.max((center.y - r).floor() as usize);
        let x1 = right.min((center.x + r).ceil() as usize + 1);
        let y1 = bottom.min((center.y + r).ceil() as usize + 1);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let mut tiles = vec![];
        for ty in y0 / SIDE..y1.div_ceil(SIDE) {
            for tx in x0 / SIDE..x1.div_ceil(SIDE) {
                let k = ty * d.cols() + tx;
                if brush.mode != LiquifyMode::Restore || self.field[k].is_some() {
                    tiles.push((k, tx * SIDE, ty * SIDE));
                }
            }
        }
        // Compute every tile against the same field, including at tile seams.
        let calculate = |(k, left, top): (usize, usize, usize)| {
            let old = self.field[k].as_deref();
            let mut tile: Option<Vec<Vec2>> = None;
            for y in y0.max(top)..y1.min(top + SIDE) {
                for x in x0.max(left)..x1.min(left + SIDE) {
                    let pos = Vec2::new(x as f32, y as f32);
                    let rel = pos - center;
                    let t = 1. - rel.length_squared() / (r * r);
                    if t <= 0. || sel.is_some_and(|s| s.sample(x, y) == 0) {
                        continue;
                    }
                    let j = (y - top) * SIDE + x - left;
                    let before = old.map_or(Vec2::ZERO, |v| v[j]);
                    let weight = t * t * strength;
                    let moved = if brush.mode == LiquifyMode::Restore {
                        let v = before * (1. - (weight * amount * 1.35).min(1.));
                        if v.length_squared() < 0.000001 {
                            Vec2::ZERO
                        } else {
                            v
                        }
                    } else {
                        let pull = match brush.mode {
                            LiquifyMode::Push => -step * weight,
                            LiquifyMode::Expand => rel * ((-0.38 * weight * amount).exp() - 1.),
                            LiquifyMode::Pinch => rel * ((0.38 * weight * amount).exp() - 1.),
                            LiquifyMode::Clockwise | LiquifyMode::CounterClockwise => {
                                let sign = if brush.mode == LiquifyMode::Clockwise {
                                    -1.
                                } else {
                                    1.
                                };
                                let (s, c) = (sign * 0.68 * weight * amount).sin_cos();
                                Vec2::new(rel.x * c - rel.y * s, rel.x * s + rel.y * c) - rel
                            }
                            LiquifyMode::Restore => unreachable!(),
                        };
                        pull + self.displacement(pos + pull)
                    };
                    if moved != before {
                        let buffer = tile.get_or_insert_with(|| {
                            old.cloned().unwrap_or_else(|| vec![Vec2::ZERO; AREA])
                        });
                        buffer[j] = moved;
                    }
                }
            }
            tile.map(|v| {
                let next =
                    if brush.mode == LiquifyMode::Restore && v.iter().all(|q| *q == Vec2::ZERO) {
                        None
                    } else {
                        Some(Arc::new(v))
                    };
                (k as u32, next)
            })
        };
        let results: Vec<_> = if tiles.len() >= 12
            && let Some(pool) = crate::parallel::workers()
        {
            pool.install(|| tiles.into_par_iter().filter_map(calculate).collect())
        } else {
            tiles.into_iter().filter_map(calculate).collect()
        };
        for (k, tile) in results {
            let prev = std::mem::replace(&mut self.field[k as usize], tile);
            drag.before.entry(k).or_insert(prev);
            self.dirty.insert(k);
        }
    }

    #[inline]
    fn read(&self, x: usize, y: usize) -> Rgba {
        let (k, j) = at(self.source.cols(), x, y);
        self.pixels[k as usize]
            .as_ref()
            .map_or([0; 4], |v| v.as_chunks::<4>().0[j])
    }

    // Catmull-Rom interpolation in premultiplied space. Frozen pixels are
    // never sampled into the selection. A feathered destination mixes once,
    // regardless of the number of brush strokes made during this session.
    fn sample(&self, x: usize, y: usize, offset: Vec2) -> Rgba {
        let origin = self.read(x, y);
        let selection = self.preview.e.selection.as_ref();
        let coverage = selection.map_or(255, |s| s.sample(x, y));
        if coverage == 0 || offset == Vec2::ZERO {
            return origin;
        }
        let target = Vec2::new(x as f32, y as f32) + offset;
        let (i, j) = (target.x.floor() as i32, target.y.floor() as i32);
        let weights = |t: f32| {
            let t2 = t * t;
            let t3 = t2 * t;
            [
                -0.5 * t + t2 - 0.5 * t3,
                1. - 2.5 * t2 + 1.5 * t3,
                0.5 * t + 2. * t2 - 1.5 * t3,
                -0.5 * t2 + 0.5 * t3,
            ]
        };
        let wx = weights(target.x - i as f32);
        let wy = weights(target.y - j as f32);
        let premul = |[r, g, b, a]: Rgba| Vec4::new(r as f32, g as f32, b as f32, 1.) * a as f32;
        let mut sum = Vec4::ZERO;
        let mut lo = Vec4::splat(f32::MAX);
        let mut hi = Vec4::ZERO;
        for (row, sy) in wy.into_iter().enumerate() {
            let yy = (j + row as i32 - 1).clamp(0, self.source.h as i32 - 1) as usize;
            for (col, sx) in wx.into_iter().enumerate() {
                let xx = (i + col as i32 - 1).clamp(0, self.source.w as i32 - 1) as usize;
                let c = if selection.is_some_and(|s| s.sample(xx, yy) == 0) {
                    origin
                } else {
                    self.read(xx, yy)
                };
                let color = premul(c);
                sum += color * (sx * sy);
                if (1..=2).contains(&row) && (1..=2).contains(&col) {
                    lo = lo.min(color);
                    hi = hi.max(color);
                }
            }
        }
        // Reject ringing outside the central bilinear footprint at ink edges.
        let q = premul(origin).lerp(sum.clamp(lo, hi), coverage as f32 / 255.);
        if q.w < 0.5 {
            return [0; 4];
        }
        let rgb = (q / q.w).round();
        [rgb.x as u8, rgb.y as u8, rgb.z as u8, q.w.round() as u8]
    }

    fn render_tile(&self, k: u32) -> (u32, Option<Tile>) {
        let d = &self.source;
        let original = &self.pixels[k as usize];
        let Some(map) = &self.field[k as usize] else {
            return (k, original.clone());
        };
        let left = k as usize % d.cols() * SIDE;
        let top = k as usize / d.cols() * SIDE;
        let mut out = original
            .as_deref()
            .cloned()
            .unwrap_or_else(|| vec![0; BYTES]);
        for (j, p) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            if map[j] != Vec2::ZERO {
                *p = self.sample(left + j % SIDE, top + j / SIDE, map[j]);
            }
        }
        if original.as_deref() == Some(&out) {
            return (k, original.clone());
        }
        (k, out.iter().any(|&v| v != 0).then(|| Arc::new(out)))
    }

    fn flush(&mut self) {
        if self.dirty.is_empty() {
            return;
        }
        let keys = std::mem::take(&mut self.dirty)
            .into_iter()
            .collect::<Vec<_>>();
        let jobs: Vec<_> = if keys.len() >= 4
            && let Some(pool) = crate::parallel::workers()
        {
            pool.install(|| keys.into_par_iter().map(|k| self.render_tile(k)).collect())
        } else {
            keys.into_iter().map(|k| self.render_tile(k)).collect()
        };
        let e = &mut self.preview.e;
        let active = e.state.active;
        let layer = &mut e.state.layers[active];
        for (k, tile) in jobs {
            if let Some(t) = tile {
                layer.tiles.insert(k, t);
            } else {
                layer.tiles.remove(&k);
            }
            e.dirty.insert(k);
        }
    }

    pub fn invalidate(&mut self) {
        self.preview.e.invalidate()
    }
    pub fn render(&mut self, pixels: &mut [u8], bgra: bool) -> std::io::Result<usize> {
        self.flush();
        self.preview.render(pixels, bgra)
    }
    pub fn preview(&mut self) -> &Snapshot {
        self.flush();
        self.preview.doc()
    }

    /// Commit just the active raster plane. All metadata, selection coverage,
    /// layer masks and other pages stay in the live document.
    pub fn apply(&mut self, s: &mut Studio) -> bool {
        if self.drag.is_some() || !self.matches(s) {
            return false;
        }
        let source = &self.source.layers[self.source.active].tiles;
        let d = s.doc();
        let live = &d.layers[d.active].tiles;
        if live.len() != source.len()
            || !live
                .iter()
                .all(|(k, t)| source.get(k).is_some_and(|a| Arc::ptr_eq(t, a)))
        {
            return false;
        }
        self.flush();
        let d = self.preview.doc();
        let tiles = &d.layers[d.active].tiles;
        let old = &self.source.layers[self.source.active].tiles;
        if tiles.len() == old.len()
            && tiles
                .iter()
                .all(|(k, v)| old.get(k).is_some_and(|a| a == v))
        {
            return true;
        }
        s.e.edit(|d| {
            let i = d.active;
            d.layers[i].tiles = tiles.clone();
            true
        })
    }
}
