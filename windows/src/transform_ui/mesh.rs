//! Local history is intentionally separate from document undo. Each grip
//! captures the original grid once. A rejected proposal never changes it.
use super::*;
use geometry::{length, mul};
use paint::{boxy, label, line, ring};
type Indices = Vec<usize>;
struct DragGrid {
    initial: MeshGrid,
    nodes: Indices,
    pointer: P,
    anchor: P,
}
struct BoxPick {
    start: [i32; 2],
    end: [i32; 2],
    points: Vec<[i32; 2]>,
    previous: Indices,
    add: bool,
}
impl BoxPick {
    fn edges(&self) -> [i32; 4] {
        let ([x, y], [u, v]) = (self.start, self.end);
        [x.min(u), y.min(v), x.max(u), y.max(v)]
    }
}
pub(super) struct Lattice {
    marquee: Option<BoxPick>,
    pub(super) box_mode: bool,
    pub(super) map: MeshWarp,
    pub(super) dirty: bool,
    pub(super) selected: Indices,
    grip: Option<DragGrid>,
    pub(super) undo: Vec<MeshGrid>,
    pub(super) redo: Vec<MeshGrid>,
}
pub(super) fn title(l: Lang) -> &'static str {
    l.text("網格變形", "メッシュ変形", "Mesh transform")
}
fn snapped_delta(d: P) -> P {
    let a = std::f64::consts::FRAC_PI_4;
    let angle = (d[1].atan2(d[0]) / a).round() * a;
    let (s, c) = angle.sin_cos();
    mul([c, s], c * d[0] + s * d[1])
}
fn centre(grid: &MeshGrid, nodes: &[usize]) -> P {
    mul(
        nodes.iter().fold([0.; 2], |a, &i| add(a, grid.knots()[i])),
        1. / nodes.len().max(1) as f64,
    )
}
impl Lattice {
    pub(super) fn new(bounds: [usize; 4]) -> Option<Self> {
        Some(Self {
            map: MeshGrid::new(bounds, 4, 4)?.prepare()?,
            selected: Vec::new(),
            marquee: None,
            box_mode: false,
            grip: None,
            undo: Vec::new(),
            redo: Vec::new(),
            dirty: true,
        })
    }
    fn remember(&mut self, before: MeshGrid) {
        if &before != self.map.grid() {
            if self.undo.len() >= 64 {
                self.undo.remove(0);
            }
            self.undo.push(before);
            self.redo.clear();
        }
    }
    fn propose(&mut self, g: MeshGrid) -> bool {
        let Some(warp) = g.prepare() else {
            return false;
        };
        let resized = g.dimensions() != self.map.grid().dimensions();
        let old = std::mem::replace(&mut self.map, warp);
        if resized {
            self.selected.clear();
        }
        self.dirty = true;
        if self.grip.is_none() {
            self.remember(old.grid().clone());
        }
        true
    }
    pub(super) fn history(&mut self, redo: bool) {
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some(prev) = from.pop() {
            if prev.dimensions() != self.map.grid().dimensions() {
                self.selected.clear();
            }
            to.push(self.map.grid().clone());
            self.map = prev.prepare().unwrap();
            self.dirty = true;
        }
    }
    fn affected(&self) -> Indices {
        if self.selected.is_empty() {
            (0..self.map.grid().knots().len()).collect()
        } else {
            self.selected.clone()
        }
    }
    pub(super) fn offset(&mut self, delta: P) -> bool {
        let mut g = self.map.grid().clone();
        for i in self.affected() {
            if !g.set(i, add(g.knots()[i], delta)) {
                return false;
            }
        }
        self.propose(g)
    }
    pub(super) fn action(&mut self, id: &str) -> bool {
        let mut g = self.map.grid().clone();
        let [cols, rows] = g.dimensions();
        match id {
            "undo" | "redo" => {
                self.history(id == "redo");
                return true;
            }
            "transform.reset" => {
                self.selected.clear();
                g.reset();
            }
            "transform.mesh.marquee" => {
                self.box_mode = !self.box_mode;
                return true;
            }
            "transform.mesh.smooth" => g.smooth = !g.smooth,
            "transform.mesh.all" => {
                self.selected = (0..g.knots().len()).collect();
                return true;
            }
            "transform.mesh.none" => {
                self.selected.clear();
                return true;
            }
            "transform.mesh.x+" | "transform.mesh.x-" | "transform.mesh.y+"
            | "transform.mesh.y-" => {
                let mut counts = [cols, rows];
                let v = &mut counts[usize::from(id.contains(".y"))];
                *v = if id.ends_with('+') {
                    (*v + 1).min(12)
                } else {
                    (*v - 1).max(2)
                };
                if counts == [cols, rows] {
                    return true;
                }
                let Some(next) = g.remesh(counts[0], counts[1]) else {
                    return false;
                };
                g = next;
            }
            "flip.x" | "flip.y" => {
                let axis = usize::from(id == "flip.y");
                let q = g.knots().to_vec();
                for y in 0..rows {
                    for x in 0..cols {
                        let j = if axis == 0 {
                            y * cols + cols - 1 - x
                        } else {
                            (rows - 1 - y) * cols + x
                        };
                        g.set(y * cols + x, q[j]);
                    }
                }
                self.selected.clear();
            }
            _ => return false,
        }
        self.propose(g)
    }
    fn begin(&mut self, at: P, pick: Indices, ctrl: bool, scale: f64) {
        let grid = self.map.grid();
        if ctrl {
            if pick.is_empty() {
                self.selected.clear();
                return;
            }
            let remove = pick.iter().all(|n| self.selected.contains(n));
            for n in pick {
                if remove {
                    self.selected.retain(|&v| v != n);
                } else if !self.selected.contains(&n) {
                    self.selected.push(n);
                }
            }
            return;
        }
        if pick.is_empty() {
            self.selected.clear();
        } else if !pick.iter().all(|n| self.selected.contains(n)) {
            self.selected = pick;
        }
        let nodes = self.affected();
        let anchor = nodes
            .iter()
            .map(|&i| grid.knots()[i])
            .min_by(|a, b| length(sub(*a, at)).total_cmp(&length(sub(*b, at))))
            .unwrap();
        let anchor = if length(sub(anchor, at)) * scale < 11. {
            anchor
        } else {
            at
        };
        self.grip = Some(DragGrid {
            initial: grid.clone(),
            nodes,
            pointer: at,
            anchor,
        });
    }
    fn motion(&mut self, to: P, shift: bool, alt: bool) -> bool {
        let Some(d) = &self.grip else {
            return false;
        };
        let delta = sub(to, d.pointer);
        let mut g = d.initial.clone();
        let center = centre(&g, &d.nodes);
        let a = sub(d.pointer, center);
        let b = sub(to, center);
        let similarity = alt && d.nodes.len() > 1 && length(a) > 0.5;
        let delta = if shift { snapped_delta(delta) } else { delta };
        for &id in &d.nodes {
            let p = d.initial.knots()[id];
            let q = if similarity {
                let v = sub(p, center);
                let dot = (a[0] * b[0] + a[1] * b[1]) / length(a).powi(2);
                let cross = (a[0] * b[1] - a[1] * b[0]) / length(a).powi(2);
                add(
                    center,
                    [dot * v[0] - cross * v[1], dot * v[1] + cross * v[0]],
                )
            } else {
                add(p, delta)
            };
            if !g.set(id, q) {
                return false;
            }
        }
        self.propose(g)
    }
    fn select_box(&mut self, to: [i32; 2], subtract: bool) {
        let Some(selection) = self.marquee.as_mut() else {
            return;
        };
        selection.end = to;
        let [l, t, r, b] = selection.edges();
        self.selected = if subtract || selection.add {
            selection.previous.clone()
        } else {
            Vec::new()
        };
        for (i, &[x, y]) in selection.points.iter().enumerate() {
            if x >= l && x <= r && y >= t && y <= b {
                if subtract {
                    self.selected.retain(|&j| j != i);
                } else if !self.selected.contains(&i) {
                    self.selected.push(i);
                }
            }
        }
    }
    pub(super) fn release(&mut self, cancel: bool) {
        if let Some(pick) = self.marquee.take() {
            if cancel {
                self.selected = pick.previous;
            }
            self.box_mode = false;
            return;
        }
        if let Some(d) = self.grip.take() {
            if cancel {
                self.map = d.initial.prepare().unwrap();
                self.dirty = true;
            } else {
                self.remember(d.initial);
            }
        }
    }
}
// Sample the deformed guides. Their hit areas follow the curves, not the
// original straight grid or the axis-aligned screen bounding box.
fn lines(g: &MeshGrid, mut visit: impl FnMut(usize, usize, P, P)) {
    let [cols, rows] = g.dimensions();
    let [l, t, r, b] = g.bounds().map(|v| v as f64);
    let n = if g.smooth { 12 } else { 1 };
    for y in 0..rows {
        for x in 0..cols {
            let i = y * cols + x;
            for (dx, dy) in [(1, 0), (0, 1)] {
                if x + dx >= cols || y + dy >= rows {
                    continue;
                }
                let mut a = g.knots()[i];
                for k in 1..=n {
                    let u = k as f64 / n as f64;
                    let q = g.point([
                        l + (x as f64 + dx as f64 * u) * (r - l) / (cols - 1) as f64,
                        t + (y as f64 + dy as f64 * u) * (b - t) / (rows - 1) as f64,
                    ]);
                    visit(i, i + dx + dy * cols, a, q);
                    a = q;
                }
            }
        }
    }
}
fn handles(g: &MeshGrid, p: P, scale: f64) -> Indices {
    if let Some((i, _)) = g
        .knots()
        .iter()
        .enumerate()
        .map(|(i, q)| (i, length(sub(*q, p)) * scale))
        .filter(|v| v.1 <= 9.)
        .min_by(|a, b| a.1.total_cmp(&b.1))
    {
        return vec![i];
    }
    let mut best = 5.5;
    let mut edge = Vec::new();
    lines(g, |i, j, a, b| {
        let ab = sub(b, a);
        let ap = sub(p, a);
        let t = ((ap[0] * ab[0] + ap[1] * ab[1]) / length(ab).powi(2).max(1e-10)).clamp(0., 1.);
        let d = length(sub(ap, mul(ab, t))) * scale;
        if d < best {
            edge = vec![i, j];
            best = d;
        }
    });
    edge
}
impl App {
    pub(super) fn mesh_down(&mut self, x: f32, y: f32, source: Source, ctrl: bool) {
        let at = self.document_point(x, y);
        let scale = self.scale() as f64;
        let mesh = self.transform_ui.as_ref().unwrap().mesh.as_ref().unwrap();
        let pick = handles(mesh.map.grid(), at, scale);
        let start_box =
            mesh.box_mode || pick.is_empty() && (ctrl || mesh.map.inverse(at).is_none());
        let points = start_box.then(|| {
            mesh.map
                .grid()
                .knots()
                .iter()
                .map(|&p| {
                    let (x, y) = self.project(p.map(|v| v as f32));
                    [x, y]
                })
                .collect()
        });
        let mesh = self.transform_ui.as_mut().unwrap().mesh.as_mut().unwrap();
        if let Some(points) = points {
            let start = [x as i32, y as i32];
            mesh.marquee = Some(BoxPick {
                start,
                end: start,
                points,
                previous: mesh.selected.clone(),
                add: ctrl,
            });
            mesh.select_box(start, false);
        } else {
            mesh.begin(at, pick, ctrl, scale);
        }
        if mesh.grip.is_some() || mesh.marquee.is_some() {
            self.drag = Drag::Transform;
            self.mouse_start = (source == Source::Mouse).then(|| (Instant::now(), x, y));
        }
    }
    pub(super) fn mesh_motion(&mut self, mut q: P, shift: bool, alt: bool) {
        if self
            .transform_ui
            .as_ref()
            .and_then(|s| s.mesh.as_ref())
            .is_some_and(|m| m.marquee.is_some())
        {
            let (x, y) = self.project(q.map(|v| v as f32));
            self.transform_ui
                .as_mut()
                .unwrap()
                .mesh
                .as_mut()
                .unwrap()
                .select_box([x, y], alt);
            return;
        }
        if let Some(grip) = self
            .transform_ui
            .as_ref()
            .and_then(|s| s.mesh.as_ref())
            .and_then(|m| m.grip.as_ref())
            && !alt
        {
            let target = add(grip.anchor, sub(q, grip.pointer));
            let snap = self.snap_position(target.map(|v| v as f32)).map(f64::from);
            q = add(q, sub(snap, target));
        }
        let s = self.transform_ui.as_mut().unwrap();
        s.invalid = !s.mesh.as_mut().unwrap().motion(q, shift, alt);
    }
    pub(super) fn mesh_buttons(&self) -> Vec<(RECT, &'static str, String)> {
        let Some(m) = self.transform_ui.as_ref().and_then(|s| s.mesh.as_ref()) else {
            return vec![];
        };
        let l = self.work.lang();
        let [cols, rows] = m.map.grid().dimensions();
        let q = self.transform_screen();
        let r = self.strip(q).card;
        let y = if r.top - 35 >= self.top() + 2 {
            r.top - 34
        } else {
            r.bottom + 3
        };
        let mut out = vec![];
        let mut x = r.left;
        let w = r.right - r.left;
        for (id, caption, start, end) in [
            ("transform.mesh.x-", "−".to_string(), 0, 8),
            ("transform.mesh.x+", format!("↔ {cols}  +"), 8, 27),
            ("transform.mesh.y-", "−".to_string(), 27, 35),
            ("transform.mesh.y+", format!("↕ {rows}  +"), 35, 54),
            (
                "transform.mesh.smooth",
                if m.map.grid().smooth {
                    l.text("平滑", "滑らか", "Smooth")
                } else {
                    l.text("直線", "直線", "Linear")
                }
                .to_string(),
                54,
                70,
            ),
            (
                "transform.mesh.marquee",
                controls::marquee(l).to_string(),
                70,
                85,
            ),
            (
                "transform.mesh.none",
                l.text("取消選點", "選択解除", "Deselect").to_string(),
                85,
                100,
            ),
        ] {
            let next = r.left + w * end / 100;
            let _ = start;
            out.push((rect(x, y, (next - x - 1).max(1), 31), id, caption));
            x = next;
        }
        out
    }
    pub(super) unsafe fn draw_mesh(&self, dc: HDC, s: &TransformUi, m: &Lattice, accent: u32) {
        let g = m.map.grid();
        let project = |p: P| self.project([p[0] as f32, p[1] as f32]);
        for (color, width) in [(0x202632, 3), (accent, 1)] {
            lines(g, |_, _, a, b| {
                let (x, y) = project(a);
                let (u, v) = project(b);
                line(dc, x, y, u, v, color, width);
            });
        }
        for (i, p) in g.knots().iter().enumerate() {
            let (x, y) = project(*p);
            let selected = m.selected.contains(&i);
            let q = if selected { 0xffce71 } else { accent };
            boxy(dc, rect(x - 6, y - 6, 13, 13), 0x191d25, 10);
            boxy(dc, rect(x - 4, y - 4, 9, 9), q, 7);
            if selected {
                ring(dc, rect(x - 8, y - 8, 17, 17), q, 2);
            }
        }
        if m.selected.len() > 1 {
            let (x, y) = project(centre(g, &m.selected));
            line(dc, x - 5, y, x + 5, y, 0xfed78a, 2);
            line(dc, x, y - 5, x, y + 5, 0xfed78a, 2);
        }
        if let Some(selection) = &m.marquee {
            let [x, y, u, v] = selection.edges();
            for (a, b, c, d) in [(x, y, u, y), (u, y, u, v), (u, v, x, v), (x, v, x, y)] {
                line(dc, a, b, c, d, 0x182433, 3);
                line(dc, a, b, c, d, 0xffce71, 1);
            }
        }
        for (r, id, caption) in self.mesh_buttons() {
            let hover = self.hover.is_some_and(|(x, y)| hit(r, x, y));
            boxy(
                dc,
                r,
                if m.box_mode && id == "transform.mesh.marquee" {
                    0x236069
                } else if hover {
                    0x52677c
                } else {
                    0x30343a
                },
                4,
            );
            label(
                dc,
                r,
                &caption,
                if s.invalid { 0xfbba85 } else { 0xe3e4e6 },
                12,
                false,
                true,
            );
        }
    }
}
