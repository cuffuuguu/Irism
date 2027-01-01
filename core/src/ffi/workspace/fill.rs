//! Shared bucket and wand sampling. Only successful edits enter document history.
use super::Session;
use crate::*;

const EXPANSION: [SampleExpansion; 3] = [
    SampleExpansion::Round,
    SampleExpansion::Square,
    SampleExpansion::Dense,
];

pub(super) struct State {
    mode: u8,
    options: SampleOptions,
    gap: u8,
    expand: i8,
    contiguous: bool,
    alpha: u8,
    diameter: u16,
    fence: bool,
    fence_tolerance: u8,
    fence_margin: i8,
}

impl Default for State {
    fn default() -> Self {
        Self {
            mode: 0,
            options: SampleOptions::default(),
            gap: 0,
            expand: 0,
            contiguous: true,
            alpha: 100,
            diameter: 40,
            fence: false,
            fence_tolerance: 0,
            fence_margin: 0,
        }
    }
}

impl State {
    pub(super) fn overflow(&self) -> Option<(u8, i8)> {
        self.fence
            .then_some((self.fence_tolerance, self.fence_margin))
    }
}

pub(super) fn info(s: &Session, field: u32) -> u32 {
    let w = &s.workspace;
    let f = &w.fill;
    let o = f.options;
    match field {
        1200 => f.mode as u32,
        1201 => w.source,
        1202 => w.tolerance as u32,
        1203 => f.gap as u32,
        1204 => f.expand as u32,
        1205 => EXPANSION
            .iter()
            .position(|&v| v == o.expansion)
            .unwrap_or_default() as u32,
        1206 => o.fill_narrow as u32,
        1207 => o.anti_alias as u32,
        1208 => (!o.fill_disconnected) as u32,
        1209 => f.contiguous as u32,
        1210 => f.alpha as u32,
        1211 => f.diameter as u32,
        1212 => match o.closed_target {
            ClosedTarget::Transparent => 0,
            ClosedTarget::White => 1,
            ClosedTarget::TransparentOrWhite => 2,
            ClosedTarget::Color(_) => 3,
        },
        1220 => f.fence as u32,
        1221 => f.fence_tolerance as u32,
        1222 => f.fence_margin as u32,
        1230 => s.engine.is_sample_reference(s.engine.doc().active()) as u32,
        1231 => o.exclude_draft as u32,
        1232 => o.exclude_helpers as u32,
        1233 => o.exclude_text as u32,
        1234 => o.exclude_locked as u32,
        1235 => o.exclude_current as u32,
        1236 => o.include_selected as u32,
        1237 => o.vector_path as u32,
        1238 => o.include_path as u32,

        1239 => o.skip_color.is_some() as u32,
        1251 => super::assist::info(s, 386),
        _ => 0,
    }
}

pub(super) fn action(s: &mut Session, op: u32, arg: i32, _text: &str) -> bool {
    if s.engine.is_drawing() || s.engine.quick_mask() {
        return false;
    }
    let w = &mut s.workspace;
    let f = &mut w.fill;
    let o = &mut f.options;
    match (op, arg) {
        (1200, 0..=5) => f.mode = arg as u8,
        (1201, 0..=4) => w.source = arg as u32,
        (1202, 0..=255) => w.tolerance = arg as u8,
        (1203, 0..=32) => f.gap = arg as u8,
        (1204, -32..=32) => f.expand = arg as i8,
        (1205, 0..=2) => o.expansion = EXPANSION[arg as usize],
        (1206, 0 | 1) => o.fill_narrow = arg == 1,
        (1207, 0 | 1) => o.anti_alias = arg == 1,
        (1208, 0 | 1) => o.fill_disconnected = arg == 0,
        (1209, 0 | 1) => f.contiguous = arg == 1,
        (1210, 0..=100) => f.alpha = arg as u8,
        (1211, 1..=2048) => f.diameter = arg as u16,
        (1212, 0) => o.closed_target = ClosedTarget::Transparent,
        (1212, 1) => o.closed_target = ClosedTarget::White,
        (1212, 2) => o.closed_target = ClosedTarget::TransparentOrWhite,
        (1212, 3) | (1213, 0) => {
            o.closed_target = ClosedTarget::Color(super::rgb(s.wheel.value(0)))
        }
        (1220, 0 | 1) => f.fence = arg == 1,
        (1221, 0..=254) => f.fence_tolerance = arg as u8,
        (1222, -16..=16) => f.fence_margin = arg as i8,
        (1230, 0 | 1) => return s.engine.set_sample_reference(arg == 1),
        (1231, 0 | 1) => o.exclude_draft = arg == 1,
        (1232, 0 | 1) => o.exclude_helpers = arg == 1,
        (1233, 0 | 1) => o.exclude_text = arg == 1,
        (1234, 0 | 1) => o.exclude_locked = arg == 1,
        (1235, 0 | 1) => o.exclude_current = arg == 1,
        (1236, 0 | 1) => o.include_selected = arg == 1,
        (1237, 0 | 1) => o.vector_path = arg == 1,
        (1238, 0 | 1) => o.include_path = arg == 1,
        (1239, 0) => o.skip_color = None,
        (1239, 1) | (1240, 0) => o.skip_color = Some(super::rgb(s.wheel.value(0))),
        (1241, 0) => *o = SampleOptions::default(),
        (1250, 0) | (1251, 0..=3) => {
            #[cfg(target_os = "android")]
            if op == 1250 && s.engine.doc().layer_count() >= super::limits::mobile().layers {
                return false;
            }
            if !super::assist::action(s, if op == 1250 { 380 } else { 386 }, arg, "") {
                return false;
            }
            s.workspace.fill.mode = 5;
        }
        (1252, 0) => return super::assist::action(s, 387, 0, ""),
        (1253, 0) => return s.engine.clear_flat_hints(true),
        (1254, 0) => return s.engine.clear_flat_hints(false),
        (1255, 0) => return s.engine.selection().is_some() && s.engine.release_flat_protection(),
        (1256, 0) => {
            if !s.engine.detach_flats() {
                return false;
            }
            if f.mode == 5 {
                f.mode = 0;
            }
        }
        _ => return false,
    }
    true
}

pub(super) fn gesture(s: &mut Session, tool: u32, path: &[[f32; 2]], color: Rgb) -> bool {
    if !matches!(tool, 4 | 5)
        || !crate::flats::path_valid(path)
        || s.engine.is_drawing()
        || s.engine.quick_mask()
    {
        return false;
    }
    let w = &s.workspace;
    let f = &w.fill;
    if tool == 5 && f.mode == 5 {
        return super::assist::gesture(s, 28, path, color);
    }
    let source = match w.source {
        0 => SampleSource::Current,
        1 => SampleSource::Visible,
        2 => SampleSource::Reference,
        3 => SampleSource::Selected,
        4 => SampleSource::Folder,
        _ => return false,
    };
    let o = SampleOptions {
        source,
        ..f.options
    };
    let e = &mut s.engine;
    let [x, y] = path[0];
    let inside = x >= 0. && y >= 0. && x < e.doc().width() as f32 && y < e.doc().height() as f32;
    let tolerance = w.tolerance;
    if tool == 4 {
        let c = match w.combine {
            0 => Combine::Replace,
            1 => Combine::Add,
            2 => Combine::Subtract,
            3 => Combine::Intersect,
            _ => return false,
        };
        return inside
            && e.magic_wand_from(
                x as usize,
                y as usize,
                tolerance,
                o,
                f.gap,
                f.expand,
                f.contiguous,
                c,
            );
    }
    if !matches!(e.target(), Target::Pixels | Target::Mask) || f.alpha == 0 && f.mode != 4 {
        return false;
    }
    let [r, g, b] = color;
    let paint = [r, g, b, ((f.alpha as u16 * 255 + 50) / 100) as u8];
    match f.mode {
        0 if inside => e.bucket_drag_from(path, tolerance, o, f.gap, f.expand, paint),
        1 => e.bucket_enclose_from(path, tolerance, o, f.gap, f.expand, paint),
        2 => e.bucket_unfilled_from(
            path,
            f.diameter as f32,
            tolerance,
            o,
            f.gap,
            f.expand,
            paint,
        ),
        3 | 4 => e.lasso_fill(path, paint, f.mode == 4),
        _ => false,
    }
}
