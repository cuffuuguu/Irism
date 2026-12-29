//! Hit-test in screen pixels so the controls remain usable at any zoom. Geometry
//! lives in the object's coordinate system, including after perspective transforms.
use super::*;
type Pt = [f32; 2];
#[derive(Clone, Copy)]
enum Grip {
    A,
    B,
    Center,
    Tail(usize),
    Cut(usize, usize),
    Wrap,
}

fn add(a: Pt, b: Pt) -> Pt {
    [a[0] + b[0], a[1] + b[1]]
}
fn sub(a: Pt, b: Pt) -> Pt {
    [a[0] - b[0], a[1] - b[1]]
}
fn center(a: Pt, b: Pt) -> Pt {
    [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5]
}
fn corners(what: Grip, a: Pt, b: Pt, d: Pt) -> (Pt, Pt) {
    match what {
        Grip::A => (add(a, d), b),
        Grip::B => (a, add(b, d)),
        _ => (add(a, d), add(b, d)),
    }
}
fn grips(tool: Tool, object: &ComicObject, bounds: Option<[f32; 4]>) -> Vec<(Grip, Pt)> {
    let mut controls = vec![];
    match object {
        ComicObject::Text(t) => {
            controls.push((Grip::A, t.at));
            let i = usize::from(t.vertical);
            let extent = bounds.map(|b| b[i + 2] - b[i]).unwrap_or_default();
            let mut wrap = t.at;
            wrap[i] += if t.wrap != 0 {
                t.wrap as f32
            } else {
                extent.max(t.size as f32)
            };
            controls.push((Grip::Wrap, wrap));
        }
        ComicObject::Balloon(b) => {
            if tool == Tool::Balloon {
                controls.extend([
                    (Grip::A, b.a),
                    (Grip::B, b.b),
                    (Grip::Center, center(b.a, b.b)),
                ]);
            }
            if let Some([from, to]) = b.tail {
                if tool == Tool::Tail {
                    controls.push((Grip::Tail(0), from));
                }
                controls.push((Grip::Tail(1), to));
            }
        }
        ComicObject::Frame(f) => {
            if tool == Tool::Frame {
                controls.extend([
                    (Grip::A, f.a),
                    (Grip::B, f.b),
                    (Grip::Center, center(f.a, f.b)),
                ]);
            }
            if tool == Tool::Split {
                for (i, [a, b]) in f.split_guides().enumerate() {
                    controls.extend([(Grip::Cut(i, 0), a), (Grip::Cut(i, 1), b)]);
                }
            }
        }
        ComicObject::Lines(m) => controls.extend([(Grip::A, m.from), (Grip::B, m.to)]),
    }
    controls
}
fn change(mut obj: ComicObject, what: Grip, delta: Pt, end: Pt) -> Option<ComicObject> {
    match &mut obj {
        ComicObject::Text(t) => {
            if matches!(what, Grip::Wrap) {
                let i = usize::from(t.vertical);
                t.wrap = (end[i] - t.at[i]).round().clamp(t.size as f32, 32000.) as u16;
            } else {
                t.at = add(t.at, delta);
            }
        }
        ComicObject::Balloon(b) => {
            if let Grip::Tail(i) = what {
                let mut tail = b.tail?;
                tail[i] = add(tail[i], delta);
                if !b.set_tail(tail[0], tail[1]) {
                    return None;
                }
            } else {
                let (u, v) = corners(what, b.a, b.b, delta);
                if let Some([start, tip]) = b.tail {
                    let root = std::array::from_fn(|i| {
                        u[i] + (start[i] - b.a[i]) * (v[i] - u[i]) / (b.b[i] - b.a[i])
                    });
                    b.a = u;
                    b.b = v;
                    let target = if matches!(what, Grip::Center) {
                        add(tip, delta)
                    } else {
                        tip
                    };
                    if !b.set_tail(root, target) {
                        return None;
                    }
                }
                b.a = u;
                b.b = v;
            }
        }
        ComicObject::Frame(f) => {
            if let Grip::Cut(i, j) = what {
                let mut guide = f.split_guides().nth(i)?;
                guide[j] = add(guide[j], delta);
                if !f.adjust_split(i, guide[0], guide[1]) {
                    return None;
                }
            } else {
                let (u, v) = corners(what, f.a, f.b, delta);
                if !f.resize(u, v) {
                    return None;
                }
            }
        }
        ComicObject::Lines(m) => {
            (m.from, m.to) = corners(what, m.from, m.to, delta);
        }
    }
    obj.valid().then_some(obj)
}

impl App {
    /// Outer None denotes a new gesture. An impossible edit returns Some(None)
    /// so dragging a panel into a degenerate shape cannot create a second frame.
    pub(super) fn drag_handle(&self, a: Pt, b: Pt) -> Option<Option<ComicObject>> {
        let doc = self.work.doc();
        let layer = doc.lettering(doc.active())?;
        let object = self.relevant_comic()?;
        if !doc.visible(doc.active()) {
            return None;
        }
        let (x, y) = self.project(a);
        let grip = grips(self.work.tool, object, layer.text_bounds())
            .into_iter()
            .filter_map(|(which, pos)| {
                let (u, v) = self.project(layer.page_point(pos)?);
                let distance = (x as f32 - u as f32).hypot(y as f32 - v as f32);
                (distance <= 7.).then_some((which, distance))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))?
            .0;
        let p = layer.local(a)?;
        let q = layer.local(b)?;
        Some(change(object.clone(), grip, sub(q, p), q))
    }

    pub(crate) fn comic_handles(&self, segment: &impl Fn(Pt, Pt), mark: impl Fn(Pt)) -> bool {
        let doc = self.work.doc();
        let active = doc.active();
        let Some(layer) = doc.lettering(active) else {
            return false;
        };
        let Some(original) = self.relevant_comic() else {
            return false;
        };
        if !doc.editable(active) || doc.current().alpha_lock {
            return false;
        }
        let dragging = self.work.gesture().and_then(|(tool, a, b, _)| {
            if tool == self.work.tool {
                self.drag_handle(a, b)
            } else {
                None
            }
        });
        let obj = dragging
            .as_ref()
            .and_then(Option::as_ref)
            .unwrap_or(original);
        let line = |a: Pt, b: Pt| {
            if let (Some(x), Some(y)) = (layer.page_point(a), layer.page_point(b)) {
                segment(x, y);
            }
        };
        let outline = |path: &[Pt]| {
            for (&p, &q) in path.iter().zip(path.iter().cycle().skip(1)) {
                line(p, q);
            }
        };
        if dragging.is_some() {
            match obj {
                ComicObject::Frame(f) => {
                    if let Some(panels) = f.panels() {
                        for p in panels {
                            outline(&p);
                        }
                    }
                }
                ComicObject::Balloon(b) => outline(&b.contour()),
                ComicObject::Lines(m) => line(m.from, m.to),
                ComicObject::Text(t) => {
                    if let Some([x, y, r, b]) = layer.text_bounds() {
                        let mut extent = [r - x, b - y];
                        if t.wrap > 0 {
                            extent[usize::from(t.vertical)] = t.wrap as f32;
                        }
                        let [u, v] = t.at;
                        outline(&[
                            [u, v],
                            [u + extent[0], v],
                            add(t.at, extent),
                            [u, v + extent[1]],
                        ]);
                    }
                }
            }
        }
        for (_, p) in grips(self.work.tool, obj, layer.text_bounds()) {
            if let Some(q) = layer.page_point(p) {
                mark(q);
            }
        }
        dragging.is_some()
    }
}
