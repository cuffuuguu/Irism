//! Editable lines for the two native hosts. A transient brush stroke paints
//! the display cache while the pen is down. Cancel that preview before
//! committing exactly one vector operation to the same engine.
use super::{Session, brushes::Brushes};
use crate::*;
use std::collections::BTreeSet;

const MODES: [VectorBrush; 5] = [
    VectorBrush::Thicken,
    VectorBrush::Thin,
    VectorBrush::Smooth,
    VectorBrush::Sharpen,
    VectorBrush::Erase,
];
const TIPS: [VectorTip; 4] = [
    VectorTip::Round,
    VectorTip::Chisel,
    VectorTip::Pencil,
    VectorTip::Airbrush,
];

pub(in crate::ffi) struct State {
    pen: Option<Pen>,
    radius: u32,
    mode: u32,
    eraser: u32,
}

impl Default for State {
    fn default() -> Self {
        Self {
            pen: None,
            radius: 24,
            mode: 0,
            eraser: 0,
        }
    }
}

struct Pen {
    path: VectorPath,
    symmetry: Symmetry,
    brush: Brush,
    dynamics: Dynamics,
    last: Sample,
    overflow: bool,
}

fn editable(engine: &Engine) -> bool {
    let doc = engine.doc();
    !engine.quick_mask()
        && !engine.is_drawing()
        && engine.selection().is_none()
        && engine.target() == Target::Pixels
        && engine.selected_layers().len() == 1
        && doc.editable(doc.active())
        && !doc.current().alpha_lock
        && doc.vector(doc.active()).is_some()
}

// Match the desktop vector editor's pressure-to-width mapping. Imported
// textures and colour mixing are not part of the IRSP centre-line format.
fn node(b: Brush, d: Dynamics, p: Sample) -> VectorNode {
    let q = p.pressure.clamp(0., 1.).powf(d.gamma);
    let width = b.diameter * (d.min_size + (1. - d.min_size) * q);
    VectorNode::new(p.x, p.y, width.clamp(0.25, 2048.))
}

impl State {
    pub(in crate::ffi) fn busy(&self) -> bool {
        self.pen.is_some()
    }

    pub(super) fn begin(
        &mut self,
        engine: &mut Engine,
        kind: u32,
        mut brush: Brush,
        point: Sample,
        controls: [i32; 2],
        brushes: &Brushes,
        symmetry: Symmetry,
    ) -> bool {
        if self.busy()
            || !editable(engine)
            || !brush.valid()
            || !point.valid()
            || point.pressure < 0.
            || controls[1] == 0
        {
            return false;
        }
        let Some(profile) = brushes.vector_dynamics(kind) else {
            return false;
        };
        let dynamics = Dynamics {
            stabilizer: if controls[0] < 0 {
                profile.stabilizer
            } else {
                controls[0] as f32 / 100.
            },
            gamma: profile.gamma,
            min_size: profile.min_size,
            spacing: 0.075,
            tilt: false,
            ..Dynamics::default()
        };
        if controls[1] > 0 {
            brush.opacity = (brush.opacity as f32 * controls[1] as f32 / 100.)
                .round()
                .max(1.) as u8;
        }
        if brush.tip != Tip::Eraser {
            brush.tip = Tip::Ink;
        }
        let [r, g, b] = brush.rgb;
        let path = VectorPath {
            nodes: vec![node(brush, dynamics, point)],
            color: [r, g, b, brush.opacity],
        };
        // Temporarily expose only the RGBA cache as a brush target. Leave
        // the paths in place, and make the *public* kind Vector again before
        // returning to the host. The pending stroke's rollback snapshot is
        // tagged Paint, so finish restores its tag too.
        let i = engine.doc().active();
        engine.state.layers[i].kind = Kind::Paint;
        // Vector erasing is a hit-tested edit, not a mirrored drawing.
        let symmetry = if brush.tip == Tip::Eraser {
            Symmetry::default()
        } else {
            symmetry
        };
        let started = engine.begin_symmetric(brush, dynamics, point, None, symmetry);
        engine.state.layers[i].kind = Kind::Vector;
        if !started {
            return false;
        }
        self.pen = Some(Pen {
            path,
            symmetry,
            brush,
            dynamics,
            last: point,
            overflow: false,
        });
        true
    }

    pub(in crate::ffi) fn push(&mut self, engine: &mut Engine, point: Sample) {
        let Some(pen) = self.pen.as_mut() else { return };
        if pen.overflow || !point.valid() || point.pressure <= 0. {
            return;
        }
        let last = *pen.path.nodes.last().unwrap();
        let dx = point.x - last.point[0];
        let dy = point.y - last.point[1];
        let f = 1. - pen.dynamics.stabilizer * 0.91 / (1. + dx.hypot(dy) / 95.);
        let mut next = node(pen.brush, pen.dynamics, point);
        next.point = [last.point[0] + dx * f, last.point[1] + dy * f];
        pen.last = point;
        if next.point == last.point {
            pen.path.nodes.last_mut().unwrap().width = next.width.max(last.width);
        } else if pen.path.nodes.len() >= MAX_POINTS - 1 {
            pen.overflow = true;
            engine.limit_hit = true;
            return;
        } else {
            pen.path.nodes.push(next);
        }
        engine.push(point);
    }

    pub(in crate::ffi) fn finish(&mut self, engine: &mut Engine, cancel: bool) -> bool {
        let Some(mut pen) = self.pen.take() else {
            return false;
        };
        let failed = engine.limit_hit || pen.overflow;
        engine.cancel();
        let i = engine.doc().active();
        engine.state.layers[i].kind = Kind::Vector;
        engine.limit_hit = failed;
        // A stylus can report zero on contact, then begin reporting pressure
        // while moving. A gesture with no positive samples leaves no dot.
        if cancel || failed || pen.last.pressure <= 0. {
            return cancel;
        }
        let end = node(pen.brush, pen.dynamics, pen.last);
        let path = &mut pen.path;
        if path.nodes.len() == 1 || path.nodes.last().unwrap().point != end.point {
            path.nodes.push(end);
        }
        let page = engine.doc();
        let edit = if pen.brush.tip == Tip::Eraser {
            let radius = (pen.brush.diameter * 0.5).max(0.1);
            let start = path.nodes[0].point;
            let trace: Vec<_> = path.nodes.iter().map(|n| n.point).collect();
            match self.eraser {
                0 => VectorEdit::Brush(VectorBrush::Erase, trace, radius),
                1 if trace.iter().any(|&p| p != start) => VectorEdit::TrimSweep(trace, radius),
                mode => {
                    let Some(hit) = page
                        .vector(page.active())
                        .and_then(|v| v.nearest_segment(start, radius))
                    else {
                        return false;
                    };
                    if mode == 1 {
                        VectorEdit::Trim(hit)
                    } else {
                        VectorEdit::Delete(hit.path)
                    }
                }
            }
        } else if pen.symmetry.count() > 1 {
            let size = [page.width() as f32, page.height() as f32];
            let mut paths = vec![pen.path];
            for copy in pen.symmetry.copies(size) {
                let mut mirrored = paths[0].clone();
                for node in &mut mirrored.nodes {
                    node.point = copy.point(node.point);
                }
                if !paths.contains(&mirrored) {
                    paths.push(mirrored);
                }
            }
            VectorEdit::AddStrokes(paths)
        } else {
            VectorEdit::Add(pen.path)
        };
        engine.edit_vector(page.current().id, edit)
    }
}

pub(super) fn info(s: &Session, field: u32) -> u32 {
    let state = &s.workspace.vector;
    let doc = s.engine.doc();
    match field {
        260 => u32::from(doc.vector(doc.active()).is_some()),
        261 => doc.vector(doc.active()).map_or(0, |d| d.paths.len() as u32),
        262 => state.radius,
        263 => state.mode,
        266 => state.eraser,
        _ => 0,
    }
}

pub(super) fn action(s: &mut Session, op: u32, arg: i32, text: &str) -> bool {
    if s.workspace.vector.busy() || s.engine.is_drawing() || s.engine.quick_mask() {
        return false;
    }
    match op {
        260 => {
            return s.engine.add_vector_layer(if text.trim().is_empty() {
                "Vector"
            } else {
                text.trim()
            });
        }
        262 if (1..=256).contains(&arg) => s.workspace.vector.radius = arg as u32,
        263 if (0..=4).contains(&arg) => s.workspace.vector.mode = arg as u32,
        266 if (0..=2).contains(&arg) => s.workspace.vector.eraser = arg as u32,
        _ => {
            if !editable(&s.engine) {
                return false;
            }
            let page = s.engine.doc();
            let Some(drawing) = page.vector(page.active()) else {
                return false;
            };
            let edit = match op {
                261 => VectorEdit::Rasterize,
                264 if (0..=3).contains(&arg) => {
                    VectorEdit::SetTips((0..drawing.paths.len()).collect(), TIPS[arg as usize])
                }
                265 if (10..=400).contains(&arg) && arg != 100 => {
                    let mut all = BTreeSet::new();
                    for (i, path) in drawing.paths.iter().enumerate() {
                        if !drawing.supports_line_correction(i) {
                            return false;
                        }
                        all.extend(
                            (0..path.nodes.len() - usize::from(drawing.is_closed(i)))
                                .map(|j| (i, j)),
                        );
                    }
                    if all.is_empty() {
                        return false;
                    }
                    VectorEdit::ScaleWidths(all, arg as f32 / 100.)
                }
                _ => return false,
            };
            return s.engine.edit_vector(page.current().id, edit);
        }
    }
    true
}

pub(super) fn gesture(s: &mut Session, tool: u32, points: &[[f32; 2]], rgb: Rgb) -> bool {
    if !editable(&s.engine)
        || !(1..=MAX_POINTS).contains(&points.len())
        || points
            .iter()
            .flatten()
            .any(|v| !v.is_finite() || v.abs() > 1_000_000.)
    {
        return false;
    }
    let start = points[0];
    let end = points[points.len() - 1];
    let page = s.engine.doc();
    let Some(drawing) = page.vector(page.active()) else {
        return false;
    };
    let radius = s.workspace.vector.radius as f32;
    let edit = if tool == 13 {
        VectorEdit::Brush(
            MODES[s.workspace.vector.mode as usize],
            points.to_vec(),
            radius,
        )
    } else {
        let Some(at) = drawing.nearest_segment(start, 8.) else {
            return false;
        };
        if !drawing.supports_line_correction(at.path) {
            return false;
        }
        match tool {
            12 => VectorEdit::Correct(VectorCorrection::Pinch {
                at,
                delta: [end[0] - start[0], end[1] - start[1]],
                radius,
                lock_ends: true,
            }),
            14 => VectorEdit::Recolor(at.path, rgb),
            15 => VectorEdit::Correct(VectorCorrection::Simplify {
                path: at.path,
                tolerance: 0.75,
            }),
            _ => return false,
        }
    };
    s.engine.edit_vector(page.current().id, edit)
}
