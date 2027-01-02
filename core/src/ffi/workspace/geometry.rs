//! Modal spatial edits for the native tablet and desktop hosts. Dragging
//! changes only the draft. Commit always goes through the engine's normal
//! history, selection, mask, off-canvas and layer-lock checks.
use super::Session;
use crate::{Engine, MeshGrid, Studio, Target, Transform, TransformFilter, TransformPreview};
use std::cell::{Cell, RefCell};

type Point = [f64; 2];
const FILTERS: [TransformFilter; 4] = [
    TransformFilter::Nearest,
    TransformFilter::Bilinear,
    TransformFilter::Bicubic,
    TransformFilter::Area,
];

#[derive(Default)]
pub(super) struct State {
    editor: Option<Box<Editor>>,
}

#[derive(Clone)]
struct Draft {
    size: [usize; 2],
    offset: [i32; 2],
    dpi: u16,
    anchor: u32,
    filter: usize,
    linked: bool,
    grid: MeshGrid,
}

struct Editor {
    mode: u32,
    original: [usize; 2],
    revision: u64,
    layer: usize,
    initial: Draft,
    draft: Draft,
    drag: Option<Drag>,
    view: Cell<Option<View>>,
    paint: Option<RefCell<TransformPreview>>,
}

#[derive(Clone, Copy)]
struct View {
    pixels: [usize; 2],
    origin: Point,
    scale: f64,
}
struct Drag {
    before: Draft,
    start: Point,
    hit: Option<usize>,
    view: View,
}

fn fits([w, h]: [usize; 2], layers: usize) -> bool {
    crate::model::shape_ok(w, h)
        && if cfg!(target_os = "android") {
            super::limits::mobile().fits(w, h, layers)
        } else {
            layers <= crate::MAX_LAYERS
        }
}

impl Draft {
    fn quad(&self) -> Option<Transform> {
        let k = self.grid.knots();
        Transform::quad(self.grid.bounds(), [k[0], k[1], k[3], k[2]])
    }
    fn place(&mut self, source: [usize; 2]) {
        self.offset = std::array::from_fn(|i| {
            let diff = self.size[i] as i32 - source[i] as i32;
            let align = if i == 0 {
                self.anchor % 3
            } else {
                self.anchor / 3
            };
            diff * align as i32 / 2
        });
    }
    fn scale_axis(&mut self, i: usize, value: usize, original: [usize; 2]) {
        self.size[i] = value;
        if self.linked {
            let ratio = value as f64 / original[i] as f64;
            self.size[1 - i] = (ratio * original[1 - i] as f64).round().max(1.) as usize;
        }
    }
}

impl Editor {
    fn open(s: &mut Session, mode: u32) -> Option<Self> {
        let e = &mut s.engine;
        let doc = e.doc();
        let original = [doc.width(), doc.height()];
        let [w, h] = original;
        if !fits(original, doc.layer_count()) {
            return None;
        }
        let revision = doc.version();
        let layer = doc.active();
        let dpi = doc.settings().dpi;
        let (bounds, paint) = if mode <= 2 {
            if s.view.len() != 4 * w * h {
                return None;
            }
            if e.render(&mut s.view, false) != 0 {
                s.display.clear();
            }
            ([0, 0, w, h], None)
        } else {
            if !e.can_transform()
                || (mode == 6 && !e.can_mesh_transform())
                || (e.target() != Target::Pixels && !e.independent_mask())
            {
                return None;
            }
            // Rebuild the same edit target on a copy-on-write snapshot. Never
            // move the live engine into a temporary studio or change its rows.
            let mut copy = Engine::from_snapshot(e.snapshot()?);
            let mut rows = e.selected_layers();
            let active = rows.iter().position(|&i| i == layer)?;
            rows.swap(0, active);
            if !copy.select_layer_rows(&rows) {
                return None;
            }
            copy.target = e.target();
            copy.selection = e.selection().cloned();
            let studio = Studio::new(copy);
            (
                studio.active_bounds(),
                Some(RefCell::new(TransformPreview::new(&studio, [0, 0, w, h])?)),
            )
        };
        let n = if mode == 6 { 4 } else { 2 };
        let draft = Draft {
            size: original,
            offset: [0; 2],
            dpi,
            anchor: 4,
            filter: 2,
            linked: mode == 2,
            grid: MeshGrid::new(bounds, n, n)?,
        };
        Some(Self {
            mode,
            original,
            revision,
            layer,
            initial: draft.clone(),
            draft,
            drag: None,
            view: Cell::new(None),
            paint,
        })
    }
    fn current(&self, e: &Engine) -> bool {
        let d = e.doc();
        self.revision == d.version()
            && self.layer == d.active()
            && self.original == [d.width(), d.height()]
    }
    fn changed(&self) -> bool {
        let d = &self.draft;
        match self.mode {
            1 => d.size != self.original || d.offset != [0; 2],
            2 => d.size != self.original || d.dpi != self.initial.dpi,
            _ => d.grid.changed(),
        }
    }
    fn change(&mut self, op: u32, arg: i32, layers: usize) -> bool {
        if self.drag.is_some() {
            return false;
        }
        let mut d = self.draft.clone();
        match (op, arg) {
            (1101 | 1102, 1..=300000) if self.mode <= 2 => {
                d.scale_axis((op - 1101) as usize, arg as usize, self.original);
                if !fits(d.size, layers) {
                    return false;
                }
                if self.mode == 1 {
                    d.place(self.original);
                }
            }
            (1103, 0..=8) if self.mode == 1 => {
                d.anchor = arg as u32;
                d.place(self.original);
            }
            (1104, 0..=3) if self.mode != 1 => d.filter = arg as usize,
            (1105 | 1106, 2..=8) if self.mode == 6 => {
                let mut dim = d.grid.dimensions();
                dim[(op - 1105) as usize] = arg as usize;
                let Some(next) = d.grid.remesh(dim[0], dim[1]) else {
                    return false;
                };
                d.grid = next;
            }
            (1107, 0 | 1) if self.mode == 6 => {
                d.grid.smooth = arg == 1;
                if d.grid.prepare().is_none() {
                    return false;
                }
            }
            (1108, 1..=9600) if self.mode == 2 => d.dpi = arg as u16,
            (1109, 0 | 1) if self.mode <= 2 => d.linked = arg == 1,
            (1110, _) => d = self.initial.clone(),
            _ => return false,
        }
        self.draft = d;
        true
    }
    fn commit(&self, e: &mut Engine) -> bool {
        if self.drag.is_some() || !self.current(e) || !self.changed() {
            return false;
        }
        let d = &self.draft;
        let [w, h] = d.size;
        let filter = FILTERS[d.filter];
        if !fits(d.size, e.doc().layer_count()) {
            return false;
        }
        match self.mode {
            1 => e.resize_canvas(w, h, d.offset[0], d.offset[1]),
            2 => {
                // Estimate resident tiles before constructing any expanded
                // planes. The exact allocation check still runs on commit.
                let tiles = |[a, b]: [usize; 2]| a.div_ceil(crate::SIDE) * b.div_ceil(crate::SIDE);
                let previous = tiles(self.original);
                let next = tiles(d.size);
                let projected = e.doc().tile_count().saturating_mul(next).div_ceil(previous);
                if next > previous && projected > e.allocation_limit() {
                    e.limit_hit = true;
                    return false;
                }
                e.resample_filtered(w, h, filter, Some(d.dpi))
            }
            6 => d
                .grid
                .prepare()
                .is_some_and(|m| e.mesh_transform_filtered(&m, filter)),
            _ => d.quad().is_some_and(|tr| e.transform_filtered(tr, filter)),
        }
    }
    fn handles(&self) -> Vec<Point> {
        if self.mode > 2 {
            return self.draft.grid.knots().to_vec();
        }
        let [w, h] = self.draft.size.map(|n| n as f64);
        vec![[0., 0.], [w, 0.], [0., h], [w, h]]
    }
    fn shift(&self, drag: &Drag, point: Point, layers: usize) -> Option<Draft> {
        let mut d = drag.before.clone();
        let [dx, dy] = [point[0] - drag.start[0], point[1] - drag.start[1]];
        if self.mode <= 2 {
            if let Some(i) = drag.hit {
                let left = i % 2 == 0;
                let top = i < 2;
                let dw = if left { -dx } else { dx };
                let dh = if top { -dy } else { dy };
                let [w, h] = d.size;
                let nw = (w as f64 + dw).round().max(1.) as usize;
                let nh = (h as f64 + dh).round().max(1.) as usize;
                if !d.linked {
                    d.size = [nw, nh];
                } else if dw.abs() >= dh.abs() {
                    d.scale_axis(0, nw, self.original)
                } else {
                    d.scale_axis(1, nh, self.original)
                }
                if !fits(d.size, layers) {
                    return None;
                }
                if self.mode == 1 {
                    if left {
                        d.offset[0] += d.size[0] as i32 - w as i32;
                    }
                    if top {
                        d.offset[1] += d.size[1] as i32 - h as i32;
                    }
                }
            } else if self.mode == 1 {
                d.offset[0] += dx.round() as i32;
                d.offset[1] += dy.round() as i32;
            } else {
                return None;
            }
            if self.mode == 1 {
                for i in 0..2 {
                    d.offset[i] =
                        d.offset[i].clamp(1 - self.original[i] as i32, d.size[i] as i32 - 1);
                }
            }
            return Some(d);
        }
        for (i, &p) in drag.before.grid.knots().iter().enumerate() {
            let delta = match drag.hit {
                None => [dx, dy],
                Some(j) if self.mode == 5 || self.mode == 4 => {
                    let sign = if self.mode == 4 && i != j { -1. } else { 1. };
                    if dx.abs() > dy.abs() {
                        if i / 2 != j / 2 {
                            continue;
                        }
                        [dx * sign, 0.]
                    } else {
                        if i % 2 != j % 2 {
                            continue;
                        }
                        [0., dy * sign]
                    }
                }
                Some(j) if i == j => [dx, dy],
                _ => continue,
            };
            if !d.grid.set(i, [p[0] + delta[0], p[1] + delta[1]]) {
                return None;
            }
        }
        if self.mode == 6 {
            d.grid.prepare()?;
        } else {
            d.quad()?;
        }
        Some(d)
    }

    fn drag(&mut self, phase: u32, n: Point, layers: usize) -> bool {
        if phase >= 3 || n.iter().any(|x| !(0.0..=1.0).contains(x)) {
            if let Some(old) = self.drag.take() {
                self.draft = old.before;
            }
            return phase == 3;
        }
        if phase == 0 {
            if self.drag.is_some() {
                return false;
            }
            let Some(view) = self.view.get() else {
                return false;
            };
            let start = view.at(n);
            let radius = (view.pixels[0].min(view.pixels[1]) as f64 * 0.055).clamp(10., 32.);
            let mut best = radius;
            let mut hit = None;
            for (i, p) in self.handles().iter().enumerate() {
                let distance = (p[0] - start[0]).hypot(p[1] - start[1]) * view.scale;
                if distance < best {
                    hit = Some(i);
                    best = distance;
                }
            }
            if hit.is_none()
                && (self.mode == 2
                    || (0..2).any(|i| start[i] < 0. || start[i] >= self.draft.size[i] as f64))
            {
                return false;
            }
            self.drag = Some(Drag {
                before: self.draft.clone(),
                start,
                hit,
                view,
            });
            return true;
        }
        let Some(drag) = &self.drag else { return false };
        let next = self.shift(drag, drag.view.at(n), layers);
        if phase == 2
            && let Some(drag) = self.drag.take()
            && next.is_none()
        {
            self.draft = drag.before;
        }
        if let Some(next) = next {
            self.draft = next;
            true
        } else {
            false
        }
    }
}

impl View {
    fn new(pixels: [usize; 2], paper: [usize; 2]) -> Self {
        let [w, h] = pixels.map(|v| v as f64);
        let [a, b] = paper.map(|v| v as f64);
        let scale = 0.82 * (w / a).min(h / b);
        Self {
            pixels,
            scale,
            origin: [(w - a * scale) * 0.5, (h - b * scale) * 0.5],
        }
    }
    fn at(self, n: Point) -> Point {
        std::array::from_fn(|i| (n[i] * self.pixels[i] as f64 - self.origin[i]) / self.scale)
    }
    fn project(self, p: Point) -> Point {
        std::array::from_fn(|i| p[i] * self.scale + self.origin[i])
    }
    fn mark(self, buf: &mut [u8], p: Point, r: i32, c: [u8; 4]) {
        let [x, y] = p.map(|v| v.round() as i32);
        let [w, h] = self.pixels;
        for j in (y - r).max(0)..=(y + r).min(h as i32 - 1) {
            for i in (x - r).max(0)..=(x + r).min(w as i32 - 1) {
                let start = 4 * (j as usize * w + i as usize);
                buf[start..start + 4].copy_from_slice(&c);
            }
        }
    }
    fn overlay(self, out: &mut [u8], edit: &Editor) {
        let handles = edit.handles();
        let cols = edit.draft.grid.dimensions()[0];
        for (i, p) in handles.iter().enumerate() {
            for delta in [1, cols] {
                if i < delta || (delta == 1 && i % cols == 0) {
                    continue;
                }
                let a = self.project(handles[i - delta]);
                let b = self.project(*p);
                let steps = (a[0] - b[0])
                    .abs()
                    .max((a[1] - b[1]).abs())
                    .ceil()
                    .clamp(1., 2048.) as usize;
                for j in 0..steps {
                    let t = j as f64 / steps as f64;
                    let xy = std::array::from_fn(|k| a[k] + t * (b[k] - a[k]));
                    let c = if j / 6 % 2 == 0 {
                        [29, 86, 123, 255]
                    } else {
                        [112, 230, 249, 255]
                    };
                    self.mark(out, xy, 0, c);
                }
            }
        }
        let radius = (self.pixels[0].min(self.pixels[1]) as i32 / 88).clamp(3, 8);
        for (i, p) in handles.iter().enumerate() {
            let xy = self.project(*p);
            self.mark(out, xy, radius + 1, [29, 75, 95, 255]);
            let active = edit.drag.as_ref().is_some_and(|d| d.hit == Some(i));
            self.mark(
                out,
                xy,
                radius,
                if active {
                    [255, 199, 100, 255]
                } else {
                    [122, 240, 248, 255]
                },
            );
        }
    }
}

// Preview the actual destination pixel grid, not a continuously scaled
// version of the source. The preview filters the flattened display surface;
// commit filters each original plane with the engine's full kernel.
#[derive(Default, Clone, Copy)]
struct Samples {
    taps: [(usize, f32); 6],
    count: usize,
}

fn samples(pos: f64, source: usize, dest: usize, filter: usize) -> Samples {
    let mut out = Samples::default();
    if !(0.0..dest as f64).contains(&pos) {
        return out;
    }
    let scale = source as f64 / dest as f64;
    let left = pos.floor() * scale;
    let center = left + 0.5 * scale;
    let mut add = |x: f64, weight: f64| {
        if weight == 0. {
            return;
        }
        out.taps[out.count] = ((x as usize).min(source - 1), weight as f32);
        out.count += 1;
    };
    if filter == 0 {
        add(center, 1.);
    } else if filter == 3 && scale > 1. {
        let first = left.floor();
        let right = left + scale;
        let span = (right.ceil() - first) as usize;
        if span <= 6 {
            for i in 0..span {
                let x = first + i as f64;
                add(x, ((x + 1.).min(right) - x.max(left)) / scale);
            }
        } else {
            for i in 0..6 {
                add(left + (i as f64 + 0.5) * scale / 6., 1. / 6.);
            }
        }
    } else {
        let start = (center - 0.5).floor();
        let t = center - 0.5 - start;
        let u = 1. - t;
        if filter == 1 {
            add(start, u);
            add(start + 1., t);
        } else {
            add(start - 1., -0.5 * t * u * u);
            add(start, 1. - 2.5 * t * t + 1.5 * t * t * t);
            add(start + 1., 1. - 2.5 * u * u + 1.5 * u * u * u);
            add(start + 2., -0.5 * u * t * t);
        }
    }
    out
}

fn sample_grid(out: &mut [u8], v: View, d: &Draft, source: &[u8], size: [usize; 2]) {
    let [w, h] = v.pixels;
    let axis = |i: usize, p: usize| {
        samples(
            (p as f64 + 0.5 - v.origin[i]) / v.scale,
            size[i],
            d.size[i],
            d.filter,
        )
    };
    let cols: Vec<_> = (0..w).map(|x| axis(0, x)).collect();
    for y in 0..h {
        let row = axis(1, y);
        for (x, col) in cols.iter().enumerate() {
            let dst = &mut out[(y * w + x) * 4..][..4];
            if col.count == 0 || row.count == 0 {
                dst.copy_from_slice(&[35, 37, 41, 255]);
                continue;
            }
            let mut color = [0.0f32; 3];
            for &(j, wy) in &row.taps[..row.count] {
                for &(i, wx) in &col.taps[..col.count] {
                    let k = (j * size[0] + i) * 4;
                    for c in 0..3 {
                        color[c] += source[k + c] as f32 * wx * wy;
                    }
                }
            }
            dst[..3].copy_from_slice(&color.map(|v| v.round() as u8));
            dst[3] = 255;
        }
    }
}

fn draw(out: &mut [u8], v: View, edit: &Editor, source: &[u8], size: [usize; 2], bgra: bool) {
    if edit.mode == 2 {
        sample_grid(out, v, &edit.draft, source, size);
        return;
    }
    let [w, h] = v.pixels;
    let [sw, sh] = size;
    let [cw, ch] = edit.draft.size.map(|n| n as f64);
    let [dx, dy] = edit.draft.offset.map(f64::from);
    let [ox, oy] = v.origin;
    for y in 0..h {
        let b = (y as f64 + 0.5 - oy) / v.scale;
        for x in 0..w {
            let a = (x as f64 + 0.5 - ox) / v.scale;
            let dst = (y * w + x) * 4;
            let color = if !(0.0..cw).contains(&a) || !(0.0..ch).contains(&b) {
                [35, 37, 41, 255]
            } else {
                let (u, t) = if edit.mode == 1 {
                    (a - dx, b - dy)
                } else {
                    (a * sw as f64 / cw, b * sh as f64 / ch)
                };
                if !(0.0..sw as f64).contains(&u) || !(0.0..sh as f64).contains(&t) {
                    let gray = if (x / 8 + y / 8) % 2 == 0 { 175 } else { 213 };
                    [gray, gray, gray, 255]
                } else {
                    let i = (t as usize * sw + u as usize) * 4;
                    let (r, g, b) = (source[i], source[i + 1], source[i + 2]);
                    if bgra { [b, g, r, 255] } else { [r, g, b, 255] }
                }
            };
            out[dst..dst + 4].copy_from_slice(&color);
        }
    }
}

pub(super) fn preview(s: &Session, out: &mut [u8], w: usize, h: usize) -> bool {
    let Some(edit) = s.workspace.geometry.editor.as_deref() else {
        return false;
    };
    if !(64..=1024).contains(&w)
        || !(64..=1024).contains(&h)
        || out.len() < 4 * w * h
        || !edit.current(&s.engine)
    {
        return false;
    }
    let out = &mut out[..4 * w * h];
    let mut v = View::new([w, h], edit.draft.size);
    if let Some(drag) = &edit.drag
        && drag.view.pixels == [w, h]
    {
        v = drag.view;
        if edit.mode <= 2
            && let Some(i) = drag.hit
        {
            if i % 2 == 0 {
                v.origin[0] += (drag.before.size[0] as f64 - edit.draft.size[0] as f64) * v.scale;
            }
            if i < 2 {
                v.origin[1] += (drag.before.size[1] as f64 - edit.draft.size[1] as f64) * v.scale;
            }
        }
    }
    if let Some(preview) = &edit.paint {
        let mut paint = preview.borrow_mut();
        // Use quick sampling only while a handle is moving. Pointer-up and
        // the committed layer always use the selected interpolation kernel.
        let filter = if edit.drag.is_some() && edit.original[0] * edit.original[1] > 512 * 512 {
            TransformFilter::Nearest
        } else {
            FILTERS[edit.draft.filter]
        };
        let ok = if edit.mode == 6 {
            edit.draft
                .grid
                .prepare()
                .is_some_and(|m| paint.render_mesh_filtered(&m, filter).is_ok())
        } else {
            edit.draft
                .quad()
                .is_some_and(|tr| paint.render_filtered(tr, filter).is_ok())
        };
        if !ok {
            return false;
        }
        let (source, sw, sh) = paint.surface();
        draw(out, v, edit, source, [sw, sh], true);
    } else {
        if s.view.len() != 4 * edit.original[0] * edit.original[1] {
            return false;
        }
        draw(out, v, edit, &s.view, edit.original, false);
        let space = &s.wheel.space;
        if !space.is_srgb() && space.is_supported() && space.paint_display(out).is_err() {
            return false;
        }
    }
    v.overlay(out, edit);
    edit.view.set(Some(v));
    true
}

pub(super) fn drag(s: &mut Session, phase: u32, x: f32, y: f32) -> bool {
    let Some(edit) = s.workspace.geometry.editor.as_deref_mut() else {
        return false;
    };
    edit.current(&s.engine) && edit.drag(phase, [x as f64, y as f64], s.engine.doc().layer_count())
}

pub(super) fn action(s: &mut Session, op: u32, arg: i32, _text: &str) -> bool {
    if op == 1112 {
        return s.workspace.geometry.editor.take().is_some();
    }
    if s.engine.is_drawing()
        || s.engine.quick_mask()
        || s.contact.active().is_some()
        || s.workspace.gesture.is_some()
        || super::figure::info(s, 700) != 0
    {
        return false;
    }
    if op == 1100 {
        if !(1..=6).contains(&arg) || s.workspace.geometry.editor.is_some() {
            return false;
        }
        let Some(edit) = Editor::open(s, arg as u32) else {
            return false;
        };
        s.workspace.geometry.editor = Some(Box::new(edit));
        return true;
    }
    let Some(edit) = s.workspace.geometry.editor.as_deref_mut() else {
        return false;
    };
    if !edit.current(&s.engine) {
        return false;
    }
    if op != 1111 {
        return edit.change(op, arg, s.engine.doc().layer_count());
    }
    let [w, h] = edit.draft.size;
    let bytes = 4 * w * h;
    if s.view
        .try_reserve_exact(bytes.saturating_sub(s.view.len()))
        .is_err()
        || !edit.commit(&mut s.engine)
    {
        return false;
    }
    if edit.original != [w, h] {
        s.view.resize(bytes, 255);
        s.display.clear();
        s.engine.invalidate();
    }
    s.workspace.geometry.editor = None;
    true
}

pub(super) fn info(s: &Session, field: u32) -> u32 {
    let Some(edit) = s.workspace.geometry.editor.as_deref() else {
        return 0;
    };
    let d = &edit.draft;
    match field {
        1100 => edit.mode,
        1101 | 1102 => d.size[(field - 1101) as usize] as u32,
        1103 => d.anchor,
        1104 => d.filter as u32,
        1105 | 1106 => d.grid.dimensions()[(field - 1105) as usize] as u32,
        1107 => u32::from(d.grid.smooth),
        1108 => u32::from(d.dpi),
        1109 => u32::from(d.linked),
        1113 => u32::from(edit.drag.is_none() && edit.changed() && edit.current(&s.engine)),
        1114 => 1,
        _ => 0,
    }
}
