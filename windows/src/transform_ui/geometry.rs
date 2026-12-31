//! Drag algebra in document coordinates. Every drag is relative to the quad at
//! pointer down, including when a modifier changes part way through a gesture.
use super::Transform;

pub(super) type P = [f64; 2];
pub(super) type Quad = [P; 4];
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    ScaleRotate,
    Scale,
    Rotate,
    Free,
    Skew,
    Parallel,
    Perspective,
}
impl Mode {
    pub(super) fn command(id: &str) -> Option<Self> {
        Some(match id {
            "transform" => Self::ScaleRotate,
            "transform.scale" => Self::Scale,
            "transform.rotate" => Self::Rotate,
            "transform.free" => Self::Free,
            "transform.skew" => Self::Skew,
            "transform.parallel" => Self::Parallel,
            "transform.perspective" => Self::Perspective,
            _ => return None,
        })
    }
    pub(super) fn rotates(self) -> bool {
        matches!(self, Self::ScaleRotate | Self::Rotate | Self::Free)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Handle {
    Move,
    Pivot,
    Corner(usize),
    Edge(usize),
    Rotate,
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Grip {
    pub handle: Handle,
    pub from: P,
    pub start: Quad,
}
pub(super) fn rect_quad([l, t, r, b]: [usize; 4]) -> Quad {
    [[l, t], [r, t], [r, b], [l, b]].map(|p| p.map(|v| v as f64))
}
pub(super) fn add(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1]]
}
pub(super) fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}
pub(super) fn mul(a: P, f: f64) -> P {
    [a[0] * f, a[1] * f]
}
pub(super) fn length(a: P) -> f64 {
    a[0].hypot(a[1])
}
pub(super) fn center(q: Quad) -> P {
    mul(q.into_iter().fold([0.; 2], add), 0.25)
}
pub(super) fn edge(q: Quad, i: usize) -> P {
    mul(add(q[i], q[(i + 1) % 4]), 0.5)
}
fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn cross(a: P, b: P) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
pub(super) fn measures(q: Quad) -> [f64; 3] {
    let u = sub(q[1], q[0]);
    [
        length(u),
        length(sub(q[3], q[0])),
        u[1].atan2(u[0]).to_degrees(),
    ]
}

/// Relative edits use the same local axes as the frame handles. Scaling in
/// page coordinates would shear a rotated selection. The frame centre is
/// kept fixed before applying the requested rotation and page-space offset.
pub(super) fn adjust_about(q: Quad, [x, y, w, h, degrees]: [f64; 5], o: P) -> Option<Quad> {
    if !(0.1..=10000.).contains(&w.abs())
        || !(0.1..=10000.).contains(&h.abs())
        || x.abs() > 300000.
        || y.abs() > 300000.
        || ![x, y, degrees].iter().all(|v| v.is_finite())
    {
        return None;
    }
    let u = sub(q[1], q[0]);
    let v = sub(q[3], q[0]);
    let det = cross(u, v);
    let turn = Transform::around([0.; 2], [0.; 2], [1.; 2], degrees % 360.);
    Some(q.map(|point| {
        if w == 100. && h == 100. && degrees % 360. == 0. {
            return add(point, [x, y]);
        }
        let p = sub(point, o);
        let [a, b] = add(
            mul(u, (w / 100.) * cross(p, v) / det),
            mul(v, (h / 100.) * cross(u, p) / det),
        );
        add(add(o, [x, y]), turn.point(a, b))
    }))
}
fn project(d: P, axis: P) -> P {
    mul(axis, dot(d, axis) / dot(axis, axis).max(1e-16))
}
fn limited(d: P, shift: bool) -> P {
    if !shift {
        d
    } else if d[0].abs() >= d[1].abs() {
        [d[0], 0.]
    } else {
        [0., d[1]]
    }
}

pub(super) fn rotate_knob(screen: Quad) -> P {
    let top = edge(screen, 0);
    let tangent = sub(screen[1], screen[0]);
    let n = if length(tangent) > 0.5 {
        [tangent[1], -tangent[0]]
    } else {
        [0., -1.]
    };
    let sign = if dot(n, sub(top, center(screen))) < 0. {
        -1.
    } else {
        1.
    };
    add(top, mul(n, 26. * sign / length(n)))
}

pub(super) fn hit_handle(screen: Quad, p: P, mode: Mode) -> Option<Handle> {
    let dist = |x| length(sub(x, p));
    if mode.rotates() && dist(rotate_knob(screen)) <= 10. {
        return Some(Handle::Rotate);
    }
    // Keep the interior draggable on tiny or nearly edge-on selections.
    let middle = dist(center(screen));
    if middle <= 3. {
        return Some(Handle::Move);
    }
    let mut best = None;
    let mut radius = 9_f64.min(middle);
    for i in 0..4 {
        for (part, pt) in [
            (Handle::Corner(i), screen[i]),
            (Handle::Edge(i), edge(screen, i)),
        ] {
            let n = dist(pt);
            if n < radius {
                best = Some(part);
                radius = n;
            }
        }
    }
    if let Some(handle) = best {
        return Some(if mode == Mode::Rotate {
            Handle::Rotate
        } else {
            handle
        });
    }
    let turns: [f64; 4] =
        std::array::from_fn(|i| cross(sub(screen[(i + 1) % 4], screen[i]), sub(p, screen[i])));
    if turns.iter().all(|&v| v >= 0.) || turns.iter().all(|&v| v <= 0.) || middle <= 8. {
        Some(Handle::Move)
    } else {
        mode.rotates().then_some(Handle::Rotate)
    }
}

impl Grip {

    pub(super) fn drag_about(
        self,
        to: P,
        mode: Mode,
        shift: bool,
        ctrl: bool,
        alt: bool,
        origin: P,
    ) -> Quad {
        let q = self.start;
        let d = sub(to, self.from);
        if d == [0.; 2] {
            return q;
        }
        let (i, corner) = match self.handle {
            Handle::Pivot => return q,
            Handle::Move => {
                let delta = limited(d, shift).map(f64::round);
                return q.map(|p| add(p, delta));
            }
            Handle::Rotate => {
                let o = origin;
                let (a, b) = (sub(self.from, o), sub(to, o));
                let mut deg = cross(a, b).atan2(dot(a, b)).to_degrees();
                if shift {
                    let top = sub(q[1], q[0]);
                    let start = top[1].atan2(top[0]).to_degrees();
                    deg = ((deg + start) / 15.).round() * 15. - start;
                }
                let tr = Transform::around(o, [0.; 2], [1.; 2], deg);
                return q.map(|p| tr.point(p[0], p[1]));
            }
            Handle::Corner(i) => (i, true),
            Handle::Edge(i) => (i, false),
        };
        let mode = if ctrl { Mode::Free } else { mode };
        let next = (i + 1) % 4;
        let prev = (i + 3) % 4;
        let opposite = (i + 2) % 4;
        match mode {
            Mode::Free => {
                let mut result = q;
                let delta = limited(d, shift);
                result[i] = add(q[i], delta);
                if !corner {
                    result[next] = add(q[next], delta);
                }
                result
            }
            Mode::Skew | Mode::Parallel | Mode::Perspective => {
                // Follow the adjacent side most closely aligned with the drag.
                let axis = |j| project(d, sub(q[j], q[i]));
                let j = if corner && length(axis(prev)) > length(axis(next)) {
                    prev
                } else {
                    next
                };
                let mut delta = axis(j);
                if mode == Mode::Perspective && !corner {
                    let normal = sub(edge(q, i), center(q));
                    let f = dot(d, normal) / dot(normal, normal).max(1e-16);
                    delta = mul(sub(q[i], q[j]), 0.5 * f);
                }
                let mut result = q;
                result[i] = add(q[i], delta);
                if mode == Mode::Perspective {
                    result[j] = sub(q[j], delta);
                } else if !corner || mode == Mode::Parallel {
                    result[j] = add(q[j], delta);
                }
                result
            }
            Mode::ScaleRotate | Mode::Scale | Mode::Rotate => {
                let fixed = if corner {
                    q[opposite]
                } else {
                    edge(q, opposite)
                };
                let pivot = if alt { origin } else { fixed };
                let grab = if corner { q[i] } else { edge(q, i) };
                let axis = sub(grab, pivot);
                if shift {
                    let scale = 1. + dot(d, axis) / dot(axis, axis).max(1e-16);
                    return q.map(|p| add(pivot, mul(sub(p, pivot), scale)));
                }
                // Scale in the box's own basis, also after rotation or shear.
                let u = sub(q[prev], q[opposite]);
                let v = sub(q[next], q[opposite]);
                let det = cross(u, v);
                let sx = if corner && cross(axis, v).abs() > 1e-9 {
                    cross(d, v) / cross(axis, v)
                } else {
                    0.
                };
                let sy = if cross(u, axis).abs() > 1e-9 {
                    cross(u, d) / cross(u, axis)
                } else {
                    0.
                };
                q.map(|p| {
                    let a = sub(p, pivot);
                    add(
                        p,
                        add(
                            mul(u, sx * cross(a, v) / det),
                            mul(v, sy * cross(u, a) / det),
                        ),
                    )
                })
            }
        }
    }
}
