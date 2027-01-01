//! Command adapter shared by the AppKit and Android canvases. All changes go
//! through Engine so failure, dirty tiles and history work as on desktop.
use crate::workbench::commands::{Axis, Command};
use crate::*;

pub(super) fn info(e: &Engine, field: u32) -> u32 {
    let layer = e.doc().current();
    match field {
        10 => u32::from(layer.opacity),
        11 => u32::from(layer.alpha_lock),
        12 => u32::from(layer.locked),
        13 => u32::from(e.is_sample_reference(e.doc().active())),
        14 => u32::from(layer.clip),
        15 => workbench::blend_index(layer.kind, layer.blend, layer.pass_through) as u32,
        16 => u32::from(e.selection().is_some()),
        _ => 0,
    }
}

pub(super) fn action(e: &mut Engine, op: u32, arg: i32) -> bool {
    let command = match op {
        10 => Command::NewLayer(Lang::En),
        11 => Command::Duplicate,
        12 => Command::Remove,
        13 => Command::Order(LayerOrder::Up),
        14 => Command::Order(LayerOrder::Down),
        15 if (0..=255).contains(&arg) => Command::Opacity(arg as u8),
        16 => Command::ToggleAlphaLock,
        17 => Command::ToggleLock,
        18 => Command::ToggleReference,
        19 => Command::ToggleClipping,
        20 => Command::Deselect,
        21 => Command::SelectAll,
        22 => Command::InvertSelection,
        23 => Command::Refine(
            if arg < 0 {
                SelectionEdge::Shrink
            } else {
                SelectionEdge::Grow
            },
            arg.unsigned_abs() as usize,
        ),
        24 if arg > 0 => Command::Refine(SelectionEdge::Feather, arg as usize),
        26 => Command::Flip(Axis::Horizontal, TransformFilter::Nearest),
        27 => Command::Flip(Axis::Vertical, TransformFilter::Nearest),
        28 if arg % 360 != 0 => Command::Transform {
            offset: [0.; 2],
            scale: [1.; 2],
            degrees: f64::from(arg % 360),
            filter: TransformFilter::Bicubic,
        },
        29 if (1..=10000).contains(&arg) && arg != 100 => Command::Transform {
            offset: [0.; 2],
            scale: [f64::from(arg) / 100.; 2],
            degrees: 0.,
            filter: if arg < 100 {
                TransformFilter::Area
            } else {
                TransformFilter::Bicubic
            },
        },
        30 if arg as usize == workbench::THROUGH => Command::Through,
        30 => {
            let Some(&blend) = Blend::ALL.get(arg as usize) else {
                return false;
            };
            Command::Blend(blend)
        }
        _ => return false,
    };
    command.apply_active(e)
}

pub(super) fn gesture(
    e: &mut Engine,
    tool: u32,
    points: &[[f32; 2]],
    mode: u32,
    rgb: Rgb,
    tolerance: u8,
    source: u32,
) -> bool {
    if e.is_drawing()
        || e.quick_mask()
        || points.is_empty()
        || points.len() > 65536
        || points
            .iter()
            .flatten()
            .any(|n| !n.is_finite() || n.abs() > 1e6)
    {
        return false;
    }
    let mode = match mode {
        0 => Combine::Replace,
        1 => Combine::Add,
        2 => Combine::Subtract,
        3 => Combine::Intersect,
        _ => return false,
    };
    let source = match source {
        0 => SampleSource::Current,
        1 => SampleSource::Visible,
        2 => SampleSource::Reference,
        _ => return false,
    };
    let [x, y] = points[0];
    let [u, v] = points[points.len() - 1];
    let w = e.doc().width() as f32;
    let h = e.doc().height() as f32;
    match tool {
        1 | 2 => {
            if x == u
                || y == v
                || x.min(u) >= w
                || y.min(v) >= h
                || x.max(u) <= 0.
                || y.max(v) <= 0.
            {
                return false;
            }
            let rect = [
                x.min(u).floor() as i32,
                y.min(v).floor() as i32,
                x.max(u).ceil() as i32,
                y.max(v).ceil() as i32,
            ];
            e.select_rect(rect, tool == 2, mode)
        }
        3 => e.select_lasso_aa(points, mode),
        4 | 5 if x >= 0. && x < w && y >= 0. && y < h => {
            let (x, y) = (x as usize, y as usize);
            if tool == 4 {
                e.magic_wand_from(x, y, tolerance, source, 0, 0, true, mode)
            } else {
                let [r, g, b] = rgb;
                e.target() == Target::Pixels
                    && e.bucket_from(x, y, tolerance, source, 0, 0, [r, g, b, 255])
            }
        }
        6 if e.target() == Target::Pixels || e.independent_mask() => {
            let dx = (u - x).round();
            let dy = (v - y).round();
            if (dx == 0. && dy == 0.) || dx.abs() > MAX_DIM as f32 || dy.abs() > MAX_DIM as f32 {
                return false;
            }
            e.transform_filtered(
                Transform::translate(dx.into(), dy.into()),
                TransformFilter::Nearest,
            )
        }
        _ => false,
    }
}
