//! Rulers are transient canvas settings. Both the raster and vector paths
//! project incoming samples through the same guide used by desktop inking.
use super::{Session, Workspace};
use crate::{
    Brush, Dynamics, Engine, PerspectiveMode, PerspectiveRuler, Rgb, Sample, Shape, Symmetry,
    SymmetryMode, VectorGuide,
};

const MODES: [PerspectiveMode; 4] = [
    PerspectiveMode::One,
    PerspectiveMode::Two,
    PerspectiveMode::Three,
    PerspectiveMode::Fisheye,
];
const SYMMETRIES: [SymmetryMode; 3] = [
    SymmetryMode::Mirror,
    SymmetryMode::Radial,
    SymmetryMode::Kaleidoscope,
];

pub(super) struct State {
    symmetry: Symmetry,
    perspective: PerspectiveRuler,
    handle: usize,
    guide: Option<VectorGuide>,
    pub(super) changed: bool,
}

impl Default for State {
    fn default() -> Self {
        let mut perspective = PerspectiveRuler::default();
        perspective.auto = true;
        Self {
            symmetry: Symmetry::default(),
            perspective,
            handle: 0,
            guide: None,
            changed: false,
        }
    }
}

fn size(e: &Engine) -> [f32; 2] {
    [e.doc().width() as f32, e.doc().height() as f32]
}

impl State {
    pub(super) fn begin(&mut self, e: &Engine, point: Sample) -> Symmetry {
        self.guide = self
            .perspective
            .enabled
            .then(|| VectorGuide::native(self.perspective, size(e), point));
        self.symmetry
    }

    pub(super) fn shape(
        &self,
        e: &mut Engine,
        kind: Shape,
        a: [f32; 2],
        b: [f32; 2],
        brush: Brush,
    ) -> bool {
        if kind != Shape::Line || !self.perspective.enabled {
            return e.symmetric_shape(kind, a, b, brush, Dynamics::default(), self.symmetry);
        }
        let start = Sample::new(a[0], a[1], 1.);
        let mut guide = VectorGuide::native(self.perspective, size(e), start);
        let dynamics = Dynamics {
            stabilizer: 0.,
            ..Default::default()
        };
        if !e.begin_symmetric(brush, dynamics, start, None, self.symmetry) {
            return false;
        }
        let tip = guide.advance(Sample::new(b[0], b[1], 1.), true, |q| e.push(q));
        e.push(tip);
        e.end()
    }
}

impl Workspace {
    pub(in crate::ffi) fn push(&mut self, engine: &mut Engine, point: Sample) {
        if !point.valid() {
            return;
        }
        let vector = &mut self.vector;
        let mut push = |p| {
            if vector.busy() {
                vector.push(engine, p)
            } else {
                engine.push(p)
            }
        };
        let p = match self.rulers.guide.as_mut() {
            Some(guide) => guide.advance(point, false, &mut push),
            None => point,
        };
        push(p);
    }
}

pub(super) fn info(s: &Session, field: u32) -> u32 {
    let state = &s.workspace.rulers;
    let sym = state.symmetry;
    let p = state.perspective;
    let size = size(&s.engine);
    let percent = |value: f32, len: f32| (value * 100. / len).round().clamp(0., 100.) as u32;
    match field {
        1500 => sym.enabled.into(),
        1501 => SYMMETRIES.iter().position(|&v| v == sym.mode).unwrap_or(0) as u32,
        1502 => sym.sectors.into(),
        1503 => sym.angle.round().rem_euclid(360.) as u32,
        1504 | 1505 => {
            let i = (field - 1504) as usize;
            percent(sym.origin(size)[i], size[i])
        }
        1507 => sym.show_axes.into(),
        1510 => MODES.iter().position(|&v| v == p.mode).unwrap_or(0) as u32,
        1511 => p.enabled.into(),
        1512 if !p.auto => p.axis() as u32 + 1,
        1513 => p.visible.into(),
        1514 => state.handle as u32,
        1515 | 1516 => {
            let i = (field - 1515) as usize;
            percent(p.handle(size, state.handle)[i], size[i])
        }
        1518 => p.lens(size).degrees.round() as u32,
        1519 => (p.lens(size).radius * 100. / size[0].min(size[1]))
            .round()
            .clamp(5., 150.) as u32,
        _ => 0,
    }
}

fn coordinates(text: &str) -> Option<[f32; 2]> {
    let mut items = text
        .split(|c: char| c.is_whitespace() || matches!(c, ',' | '，' | '、'))
        .filter(|x| !x.is_empty());
    let xy = [items.next()?.parse().ok()?, items.next()?.parse().ok()?];
    items.next().is_none().then_some(xy)
}

pub(super) fn action(s: &mut Session, op: u32, arg: i32, text: &str) -> bool {
    let size = size(&s.engine);
    let state = &mut s.workspace.rulers;
    let mut sym = state.symmetry;
    let mut p = state.perspective;
    let mut handle = state.handle;
    match (op, arg) {
        (1500, 0..=1) => sym.enabled = arg != 0,
        (1501, 0..=2) => {
            sym.mode = SYMMETRIES[arg as usize];
            if sym.mode == SymmetryMode::Kaleidoscope {
                sym.sectors = sym.sectors.next_multiple_of(2);
            }
            sym.enabled = true;
        }
        (1502, 2..=12) => sym.sectors = arg as u8,
        (1503, 0..=359) => sym.angle = arg as f32,
        (1504 | 1505, 0..=100) => {
            let axis = (op - 1504) as usize;
            let mut center = sym.origin(size);
            center[axis] = size[axis] * arg as f32 / 100.;
            sym.center = Some(center);
        }
        (1506, _) => sym.center = None,
        (1507, 0..=1) => sym.show_axes = arg != 0,
        (1508 | 1509, _) => {
            sym.enabled = true;
            sym.mode = SymmetryMode::Mirror;
            sym.angle = if op == 1508 { 90. } else { 0. };
        }
        (1510, 0..=3) => {
            p.mode = MODES[arg as usize];
            p.enabled = true;
            p.visible = true;
            p.auto = true;
            handle = 0;
        }
        (1511, 0..=1) => p.enabled = arg != 0,
        (1512, 0) => p.auto = true,
        (1512, 1..=3) => {
            if !p.select_axis(arg as usize - 1) {
                return false;
            }
        }
        (1513, 0..=1) => p.visible = arg != 0,
        (1514, 0..=2) if (arg as usize) < p.count() => handle = arg as usize,
        (1515 | 1516, 0..=100) | (1517, _) => {
            let xy = if op == 1517 {
                let Some(xy) = coordinates(text) else {
                    return false;
                };
                xy
            } else {
                let mut xy = p.handle(size, handle);
                let axis = (op - 1515) as usize;
                xy[axis] = size[axis] * arg as f32 / 100.;
                xy
            };
            // Editing a handle and choosing a stroke direction are separate
            // controls. The desktop placement helper selects the edited axis.
            let (axis, auto) = (p.axis(), p.auto);
            if !p.place_axis(size, handle, xy) {
                return false;
            }
            p.select_axis(axis);
            p.auto = auto;
        }
        (1518, 30..=180) | (1519, 5..=150) => {
            let mut lens = p.lens(size);
            if op == 1518 {
                lens.degrees = arg as f32;
            } else {
                lens.radius = (size[0].min(size[1]) * arg as f32 / 100.).max(0.5);
            }
            if !p.set_lens(lens) {
                return false;
            }
        }
        (1520, _) => {
            p = PerspectiveRuler::default();
            p.auto = true;
            handle = 0;
        }
        _ => return false,
    }
    if !sym.valid() {
        return false;
    }
    state.changed |= sym != state.symmetry || p != state.perspective || state.handle != handle;
    state.symmetry = sym;
    state.perspective = p;
    state.handle = handle;
    true
}

type Point = [f32; 2];
const COLORS: [Rgb; 3] = [[16, 140, 193], [219, 106, 46], [135, 89, 197]];

/// The surface receives only sparse guide pixels inside the freshly copied
/// rectangle. Evaluate each line at document pixel centres: a partial frame
/// must be identical to a full redraw, including the phase of the dashes.
struct Overlay<F> {
    bounds: [usize; 4],
    pixel: F,
}

impl<F: FnMut(usize, usize, Rgb, u32)> Overlay<F> {
    fn line(&mut self, a: Point, b: Point, infinite: bool, color: Rgb, strength: u32) {
        let dx = (a[0] - b[0]).abs();
        let dy = (a[1] - b[1]).abs();
        if dx.max(dy) < 0.0001 {
            return;
        }
        let u = usize::from(dy > dx);
        let v = 1 - u;
        let mut start = self.bounds[u];
        let mut end = self.bounds[u + 2];
        if !infinite {
            start = start.max(a[u].min(b[u]).round() as usize);
            end = end.min(a[u].max(b[u]).round() as usize);
        }
        let slope = (b[v] as f64 - a[v] as f64) / (b[u] as f64 - a[u] as f64);
        for i in start..end {
            let value = a[v] as f64 + slope * (i as f64 + 0.5 - a[u] as f64);
            if value < self.bounds[v] as f64 || value >= self.bounds[v + 2] as f64 {
                continue;
            }
            let j = value as usize;
            let (x, y) = if u == 0 { (i, j) } else { (j, i) };
            if strength > 200 || i % 7 != 0 {
                (self.pixel)(x, y, color, strength);
            }
        }
    }

    fn marker(&mut self, point: Point, color: Rgb) {
        for axis in 0..2 {
            let [mut a, mut b] = [point; 2];
            a[axis] -= 5.;
            b[axis] += 5.;
            self.line(a, b, false, color, 245);
        }
    }
}

impl State {
    pub(super) fn overlay(
        &self,
        size: Point,
        bounds: [usize; 4],
        pixel: impl FnMut(usize, usize, Rgb, u32),
    ) {
        let mut g = Overlay { bounds, pixel };
        let sym = self.symmetry;
        if sym.enabled && sym.show_axes {
            let c = sym.origin(size);
            let count = sym.count();
            let radius = size[0] + size[1];
            for i in 0..count {
                let angle = sym.angle + i as f32 * 360. / count as f32;
                let (mut y, mut x) = angle.to_radians().sin_cos();
                if x.abs() < 1e-6 {
                    x = 0.;
                }
                if y.abs() < 1e-6 {
                    y = 0.;
                }
                g.line(
                    c,
                    [c[0] + x * radius, c[1] + y * radius],
                    false,
                    COLORS[2],
                    154,
                );
            }
            g.marker(c, COLORS[2]);
        }
        let p = self.perspective;
        if !p.visible {
            return;
        }
        if p.mode == PerspectiveMode::Fisheye {
            let lens = p.lens(size);
            let vertex = |n| {
                let (s, c) = (std::f32::consts::TAU * n as f32 / 256.).sin_cos();
                [
                    lens.center[0] + c * lens.radius,
                    lens.center[1] + s * lens.radius,
                ]
            };
            for n in 0..256 {
                g.line(vertex(n), vertex(n + 1), false, [86, 121, 129], 138);
            }
        } else if p.mode == PerspectiveMode::One {
            let point = p.handle(size, 0);
            for (axis, direction) in [[1., 0.], [0., 1.]].into_iter().enumerate() {
                let end = [point[0] + direction[0], point[1] + direction[1]];
                g.line(point, end, true, COLORS[axis + 1], 118);
            }
        } else {
            let [a, b] = p.points(size);
            g.line(a, b, true, [86, 121, 129], 138);
        }
        for (axis, color) in COLORS.iter().copied().enumerate().take(p.count()) {
            let strength = if p.enabled && (p.auto || p.axis() == axis) {
                110
            } else {
                60
            };
            let point = p.handle(size, axis);
            if p.mode == PerspectiveMode::Fisheye {
                for curve in p.fisheye_guides(size, axis) {
                    for pair in curve.windows(2) {
                        g.line(pair[0], pair[1], false, color, strength);
                    }
                }
            } else if p.mode == PerspectiveMode::One {
                for [x, y] in [
                    [0., 0.],
                    [0.25, 0.],
                    [0.75, 0.],
                    [1., 0.],
                    [1., 0.25],
                    [1., 0.75],
                ] {
                    let edge = [x * size[0], y * size[1]];
                    g.line(point, edge, true, color, strength);
                    if point != size.map(|n| n * 0.5) {
                        g.line(
                            point,
                            [size[0] - edge[0], size[1] - edge[1]],
                            true,
                            color,
                            strength,
                        );
                    }
                }
            } else {
                let u = usize::from(
                    (point[1] - size[1] * 0.5).abs() > (point[0] - size[0] * 0.5).abs(),
                );
                for n in 0..=6 {
                    let mut edge = [0.; 2];
                    if point[u] < size[u] * 0.5 {
                        edge[u] = size[u];
                    }
                    edge[1 - u] = size[1 - u] * n as f32 / 6.;
                    g.line(point, edge, true, color, strength);
                }
            }
            g.marker(point, color);
        }
    }
}
