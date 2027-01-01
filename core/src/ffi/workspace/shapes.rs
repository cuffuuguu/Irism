//! Native drawing and comic tools. The host previews the drag. On release
//! one engine transaction commits the object or raster stroke.
use super::Session;
use crate::*;

#[derive(Clone, Copy)]
pub(super) struct Settings {
    width: u16,
    solid: bool,
    end: Rgb,
    radial: bool,
    gutter: u16,
    balloon: BalloonShape,
    white: bool,
    speed: bool,
    count: u16,
    span: u16,
    opacity: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            width: 4,
            solid: false,
            end: [255; 3],
            radial: false,
            gutter: 16,
            balloon: BalloonShape::Ellipse,
            white: true,
            speed: false,
            count: 72,
            span: 300,
            opacity: 255,
        }
    }
}

const BALLOONS: [BalloonShape; 3] = [
    BalloonShape::Ellipse,
    BalloonShape::Rounded,
    BalloonShape::Burst,
];

pub(super) fn info(s: &Session, field: u32) -> u32 {
    let options = s.workspace.shapes;
    match field {
        340 => options.width.into(),
        341 => options.solid.into(),
        342 => super::pack(options.end),
        343 => options.radial.into(),
        344 => options.gutter.into(),
        345 => BALLOONS
            .iter()
            .position(|v| *v == options.balloon)
            .unwrap_or(0) as u32,
        346 => options.white.into(),
        347 => options.speed.into(),
        348 => options.count.into(),
        349 => options.span.into(),
        350 => options.opacity.into(),
        _ => 0,
    }
}

pub(super) fn action(s: &mut Session, op: u32, arg: i32, _text: &str) -> bool {
    let options = &mut s.workspace.shapes;
    match (op, arg) {
        (340, 1..=256) => options.width = arg as u16,
        (341, 0..=1) => options.solid = arg != 0,
        (342, 0..=0xffffff) => options.end = super::rgb(arg as u32),
        (343, 0..=1) => options.radial = arg != 0,
        (344, 0..=256) => options.gutter = arg as u16,
        (345, 0..=2) => options.balloon = BALLOONS[arg as usize],
        (346, 0..=1) => options.white = arg != 0,
        (347, 0..=1) => options.speed = arg != 0,
        (348, 2..=512) => options.count = arg as u16,
        (349, 1..=4096) => options.span = arg as u16,
        (350, 1..=255) => options.opacity = arg as u8,
        (351..=353, _) => return revise(&mut s.engine, op, None),
        _ => return false,
    }
    true
}

fn revise(e: &mut Engine, op: u32, drag: Option<[[f32; 2]; 2]>) -> bool {
    if e.is_drawing() || e.quick_mask() || e.target() != Target::Pixels {
        return false;
    }
    if op == 353 {
        return e.mask_below_frame();
    }
    let d = e.doc();
    let Some(item) = d.lettering(d.active()) else {
        return false;
    };
    let mut object = item.object().clone();
    // A split or tail must follow earlier layer transforms. Both points
    // are in canvas space, but the editable geometry stays in local space.
    let local = drag.and_then(|[a, b]| Some([item.local(a)?, item.local(b)?]));
    let changed = match (&mut object, op, local) {
        (ComicObject::Frame(f), 21, Some([a, b])) => f.split(a, b),
        (ComicObject::Balloon(b), 23, Some([start, tip])) => b.set_tail(start, tip),
        (ComicObject::Frame(f), 351, None) => f.remove_last_split(),
        (ComicObject::Balloon(b), 352, None) => b.tail.take().is_some(),
        _ => false,
    };
    let id = d.current().id;
    changed && e.put_lettering(Some(id), "", object, None)
}

fn solid(e: &mut Engine, a: [f32; 2], b: [f32; 2], rgba: Rgba, ellipse: bool) -> bool {
    let x0 = a[0].min(b[0]);
    let x1 = a[0].max(b[0]);
    let y0 = a[1].min(b[1]);
    let y1 = a[1].max(b[1]);
    let Some(mask) = Selection::rect([
        x0.floor().max(0.) as usize,
        y0.floor().max(0.) as usize,
        (x1.ceil() as usize).min(e.doc().width()),
        (y1.ceil() as usize).min(e.doc().height()),
    ]) else {
        // Missing masks mean "whole layer" to paint_selection.
        return false;
    };
    let (rx, ry) = ((x1 - x0) * 0.5, (y1 - y0) * 0.5);
    // Stream the shape within its bounding box. Preserve the user's active
    // selection and reselect history, even on a failed or fully clipped fill.
    e.paint_selection(e.selection().cloned(), Some(mask), |x, y| {
        let x = x as f32 + 0.5;
        let y = y as f32 + 0.5;
        let coverage = if ellipse {
            let r = ((x - x0 - rx) / rx).hypot((y - y0 - ry) / ry);
            (0.5 + (1. - r) * rx.min(ry)).clamp(0., 1.)
        } else {
            let overlap =
                |p: f32, lo: f32, hi: f32| ((p + 0.5).min(hi) - (p - 0.5).max(lo)).max(0.);
            overlap(x, x0, x1) * overlap(y, y0, y1)
        };
        let mut c = rgba;
        c[3] = (f32::from(c[3]) * coverage).round() as u8;
        c
    })
}

pub(super) fn gesture(s: &mut Session, tool: u32, points: &[[f32; 2]], rgb: Rgb) -> bool {
    let [a, .., b] = points else { return false };
    let (a, b) = (*a, *b);
    let e = &mut s.engine;
    let d = e.doc();
    if e.is_drawing()
        || e.quick_mask()
        || !matches!(e.target(), Target::Pixels | Target::Mask)
        || !a
            .into_iter()
            .chain(b)
            .all(|v| v.is_finite() && v.abs() <= 1_000_000.)
        || (a[0] - b[0]).hypot(a[1] - b[1]) < 0.5
        || (matches!(tool, 9 | 10 | 20 | 22)
            && ((a[0] - b[0]).abs() < 0.5 || (a[1] - b[1]).abs() < 0.5))
    {
        return false;
    }
    let options = s.workspace.shapes;
    let weight = f32::from(options.width);
    let [r, g, blue] = rgb;
    let color = [r, g, blue, options.opacity];
    match tool {
        9 | 10 if options.solid => solid(e, a, b, color, tool == 10),
        8..=10 => {
            let kind = match tool {
                8 => Shape::Line,
                9 => Shape::Rectangle,
                _ => Shape::Ellipse,
            };
            let brush = Brush {
                rgb,
                diameter: weight,
                opacity: options.opacity,
                ..Brush::default()
            };
            s.workspace.rulers.shape(e, kind, a, b, brush)
        }
        11 => {
            // Gradient stop is set by a display colour chip, whereas the
            // current foreground supplied to gestures is already working RGB.
            let Some([r, g, b2]) = s.wheel.space.try_to_working(options.end) else {
                return false;
            };
            e.gradient(a, b, color, [r, g, b2, options.opacity], options.radial)
        }
        21 | 23 => revise(e, tool, Some([a, b])),
        20 | 22 | 24 if e.target() == Target::Pixels => {
            if cfg!(target_os = "android") && d.layer_count() >= super::limits::mobile().layers {
                return false;
            }
            let (name, obj) = match tool {
                20 => (
                    "漫畫框",
                    ComicObject::Frame(ComicFrame::new(
                        a,
                        b,
                        rgb,
                        weight,
                        f32::from(options.gutter),
                    )),
                ),
                22 => (
                    "對話框",
                    ComicObject::Balloon(Balloon {
                        a,
                        b,
                        color: rgb,
                        shape: options.balloon,
                        weight,
                        fill: options.white.then_some([255; 3]),
                        tail: None,
                        tail_width: (weight * 9.)
                            .min((b[0] - a[0]).abs().min((b[1] - a[1]).abs()) * 0.4)
                            .max(1.),
                    }),
                ),
                _ => (
                    if options.speed {
                        "速度線"
                    } else {
                        "集中線"
                    },
                    ComicObject::Lines(MotionLines {
                        from: a,
                        to: b,
                        focus: !options.speed,
                        color: rgb,
                        weight,
                        count: options.count,
                        span: f32::from(options.span),
                    }),
                ),
            };
            e.put_lettering(None, name, obj, None)
        }
        _ => false,
    }
}
