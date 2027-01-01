//! Native clients supply glyph coverage and the source string. Keep object
//! transforms, off-page ink, undo and persistence in the same Engine as Studio.
use super::Session;
use crate::TextAlign;
use crate::workbench::typography::{self, Limits, Metrics};
use crate::{
    ComicObject, Convert, GlyphMask, MAX_DIM, Rgb, Snapshot, TEXT_UNITS, Target, TextBlock,
    Transform, TransformFilter,
};
use std::ffi::c_void;

const MAX_PIXELS: usize = 4 * 1024 * 1024;
const MAX_EDGE: usize = 8192;
const CENTRE: i32 = i32::MIN;

#[derive(PartialEq, Eq)]
struct EditKey {
    document: u128,
    revision: u64,
    page: usize,
    layer: u32,
}
impl EditKey {
    fn new(d: &Snapshot) -> Self {
        Self {
            document: d.id(),
            revision: d.version(),
            page: d.page_index(),
            layer: d.current().id,
        }
    }
}

pub(super) struct State {
    size: u16,
    bold: bool,
    family: String,
    replace: Option<EditKey>,
    format: Option<(u16, u16, TextAlign, bool)>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            size: 48,
            bold: false,
            family: "sans-serif".into(),
            replace: None,
            format: None,
        }
    }
}

fn current(doc: &Snapshot) -> Option<&TextBlock> {
    match doc.lettering(doc.active())?.object() {
        ComicObject::Text(t) => Some(t),
        _ => None,
    }
}

pub(super) fn content(s: &Session) -> &str {
    current(s.engine.doc()).map_or("", |t| t.content.as_str())
}

pub(super) fn info(s: &Session, field: u32) -> u32 {
    let t = current(s.engine.doc());
    match field {
        470 => s.workspace.lettering.size.into(),
        471 => s.workspace.lettering.bold.into(),
        472 => t.is_some().into(),
        473 => t.map_or(0, |v| v.size.into()),
        474 => t.is_some_and(|v| v.bold).into(),
        475 => t.map_or(125, |v| v.leading.into()),
        476 => t.map_or(0, |v| v.wrap.into()),
        477 => t.map_or(0, |v| v.align as u32),
        478 => t.is_some_and(|v| v.italic).into(),
        479 => t.map_or(0, |v| v.stroke.into()),
        _ => 0,
    }
}

fn editable(d: &Snapshot) -> bool {
    d.editable(d.active())
        && !d.current().alpha_lock
        && current(d).is_some_and(|t| !t.vertical)
        && d.lettering(d.active())
            .is_some_and(|l| l.partial_text_frame().is_none())
}

pub(super) fn action(s: &mut Session, op: u32, arg: i32, text: &str) -> bool {
    if s.engine.is_drawing() || s.engine.quick_mask() {
        return false;
    }
    let state = &mut s.workspace.lettering;
    let doc = s.engine.doc();
    match op {
        470 if (4..=1024).contains(&arg) => {
            let family = text.trim();
            if !family.is_empty() {
                if family.contains(['\0', '\r', '\n'])
                    || family.encode_utf16().take(32).count() > 31
                {
                    return false;
                }
                state.family = family.into();
            }
            state.size = arg as u16;
        }
        471 if matches!(arg, 0 | 1) => state.bold = arg != 0,
        472 if current(doc).is_some() && s.engine.target() == Target::Pixels => {
            state.replace = None;
            return s.engine.rasterize_lettering();
        }
        473 => {
            state.replace = None;
            state.format = None;
        }
        474 => {
            state.replace = None;
            state.format = None;
            if !editable(doc) || s.engine.target() != Target::Pixels {
                return false;
            }
            state.replace = Some(EditKey::new(doc));
        }
        475 if (50..=400).contains(&arg) => {
            let mut fields = text.split_ascii_whitespace();
            let Some(wrap) = fields
                .next()
                .and_then(|x| x.parse::<u16>().ok())
                .filter(|x| *x <= 32000)
            else {
                return false;
            };
            let Some(align) = fields
                .next()
                .and_then(|x| x.parse().ok())
                .and_then(alignment)
            else {
                return false;
            };
            let italic = match fields.next() {
                Some("1") => true,
                Some("0") => false,
                _ => return false,
            };
            if fields.next().is_some() {
                return false;
            }
            state.format = Some((arg as u16, wrap, align, italic));
        }
        _ => return false,
    }
    true
}

fn axis(position: i32, length: usize, extent: usize) -> Option<i32> {
    let p = if position == CENTRE {
        (extent as i32 - length as i32).div_euclid(2)
    } else {
        position
    };
    // Partial overhang is legitimate. Entirely invisible new content is not.
    (p < extent as i32 && p > -(length as i32)).then_some(p)
}

/// Pixel input is tightly packed, unpremultiplied sRGB RGBA8. For text we
/// consume only the alpha plane, and use the actual document foreground.
pub(super) fn place(
    s: &mut Session,
    rgba: &[u8],
    w: usize,
    h: usize,
    x: i32,
    y: i32,
    text: &str,
) -> bool {
    let state = &mut s.workspace.lettering;
    let replace = state.replace.take();
    let format = state.format.take();
    let max_pixels = if cfg!(target_os = "android") && text.is_empty() {
        super::limits::mobile().area
    } else {
        MAX_PIXELS
    };
    if s.engine.is_drawing()
        || s.engine.quick_mask()
        || !(1..=MAX_EDGE).contains(&w)
        || !(1..=MAX_EDGE).contains(&h)
        || w * h > max_pixels
        || rgba.len() != w * h * 4
        || !rgba.chunks_exact(4).any(|v| v[3] != 0)
    {
        return false;
    }
    let doc = s.engine.doc();
    let (id, at) = if let Some(key) = replace {
        if text.is_empty()
            || key != EditKey::new(doc)
            || !editable(doc)
            || s.engine.target() != Target::Pixels
        {
            return false;
        }
        let Some(old) = current(doc) else {
            return false;
        };
        (Some(key.layer), old.at)
    } else {
        if !doc.parent_unlocked(doc.active())
            || (cfg!(target_os = "android") && doc.layer_count() >= super::limits::mobile().layers)
        {
            return false;
        }
        let (Some(x), Some(y)) = (axis(x, w, doc.width()), axis(y, h, doc.height())) else {
            return false;
        };
        if text.is_empty() {
            if doc.rgb_profile.is_empty() {
                return s.engine.place_rgba("Image", w, h, rgba, x, y);
            }
            let Ok(convert) =
                Convert::new(&[], false, &doc.rgb_profile, false, doc.settings().intent)
            else {
                return false;
            };
            let mut pixels = rgba.to_vec();
            return convert.rgba(&mut pixels).is_ok()
                && s.engine.place_rgba("Image", w, h, &pixels, x, y);
        }
        (None, [x as f32, y as f32])
    };
    if text.encode_utf16().take(TEXT_UNITS + 1).count() > TEXT_UNITS {
        return false;
    }
    let mut block = TextBlock {
        at,
        content: text.into(),
        family: state.family.clone(),
        size: state.size,
        bold: state.bold,
        color: super::rgb(s.wheel.value(0)),
        ..id.and_then(|_| current(doc)).cloned().unwrap_or_default()
    };
    let mut origin = [0, 0];
    if let Some((leading, wrap, align, italic)) = format {
        block.leading = leading;
        block.wrap = wrap;
        block.align = align;
        block.italic = italic;
        // Keep the same logical text origin as GDI, independent of the
        // padding around the glyph mask. New objects are centred by mask.
        let margin = typography::margin(block.size);
        origin = [-margin; 2];
        if id.is_none() {
            block.at = at.map(|v| v + margin as f32);
        }
    }
    if !block.valid() {
        return false;
    }
    let glyph = GlyphMask {
        origin,
        size: [w, h],
        alpha: rgba.chunks_exact(4).map(|v| v[3]).collect(),
    };
    s.engine
        .put_lettering(id, "Text", ComicObject::Text(block), Some(&glyph))
}

fn alignment(value: i32) -> Option<TextAlign> {
    [TextAlign::Start, TextAlign::Center, TextAlign::End]
        .get(value as usize)
        .copied()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn iw_type_family(p: *const Session, dst: *mut u16, capacity: usize) -> usize {
    let Some(t) = unsafe { p.as_ref() }.and_then(|s| current(s.engine.doc())) else {
        return 0;
    };
    let units: Vec<_> = t.family.encode_utf16().collect();
    if dst.is_null() || units.len() > capacity {
        return 0;
    }
    unsafe { std::ptr::copy_nonoverlapping(units.as_ptr(), dst, units.len()) };
    units.len()
}

type Measure = unsafe extern "C" fn(*mut c_void, *const u16, u32, *mut i32) -> i32;

/// See typography.h. The callback is synchronous and must not retain any buffers.
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_type_plan(
    src: *const u16,
    len: usize,
    spec: *const i32,
    context: *mut c_void,
    measure: Option<Measure>,
    dst: *mut i32,
    capacity: usize,
) -> usize {
    let Some(measure) = measure else { return 0 };
    if src.is_null() || spec.is_null() || dst.is_null() || !(1..=TEXT_UNITS).contains(&len) {
        return 0;
    }
    let Ok(content) = String::from_utf16(unsafe { std::slice::from_raw_parts(src, len) }) else {
        return 0;
    };
    let [size, leading, wrap, align, ascent, height, stroke] =
        unsafe { spec.cast::<[i32; 7]>().read() };
    let (Ok(size), Ok(leading), Ok(wrap), Some(align), Ok(stroke)) = (
        u16::try_from(size),
        u16::try_from(leading),
        u16::try_from(wrap),
        alignment(align),
        u8::try_from(stroke),
    ) else {
        return 0;
    };
    let block = TextBlock {
        content,
        size,
        leading,
        wrap,
        align,
        stroke,
        ..Default::default()
    };
    let Some(layout) = typography::plan(
        &block,
        Metrics { height, ascent },
        Limits::PORTABLE,
        |units, advances| {
            let out = advances.map_or(std::ptr::null_mut(), |a| a.as_mut_ptr());
            let width = unsafe { measure(context, units.as_ptr(), units.len() as u32, out) };
            (width >= 0).then_some(width)
        },
    ) else {
        return 0;
    };
    let mut words = vec![layout.width, layout.height, layout.runs.len() as i32];
    for run in layout.runs {
        words.extend([run.x, run.baseline, run.text.encode_utf16().count() as i32]);
        words.extend(run.text.encode_utf16().map(i32::from));
    }
    if words.len() > capacity {
        return 0;
    }
    unsafe { std::ptr::copy_nonoverlapping(words.as_ptr(), dst, words.len()) };
    words.len()
}

pub(super) fn gesture(s: &mut Session, tool: u32, points: &[[f32; 2]], _: Rgb) -> bool {
    let (Some(&a), Some(&b)) = (points.first(), points.last()) else {
        return false;
    };
    if s.engine.is_drawing()
        || s.engine.quick_mask()
        || a.into_iter()
            .chain(b)
            .any(|v| !v.is_finite() || v.abs() > 1_000_000.)
    {
        return false;
    }
    let doc = s.engine.doc();
    match tool {
        29 if current(doc).is_some()
            && s.engine.target() == Target::Pixels
            && s.engine.selection().is_none()
            && s.engine.selected_layers().len() == 1
            && s.engine.can_transform() =>
        {
            let dx = (b[0] - a[0]).round();
            let dy = (b[1] - a[1]).round();
            if (dx == 0. && dy == 0.) || dx.abs() > MAX_DIM as f32 || dy.abs() > MAX_DIM as f32 {
                return false;
            }
            s.engine.transform_filtered(
                Transform::translate(dx.into(), dy.into()),
                TransformFilter::Nearest,
            )
        }
        30 => {
            let hit = (0..doc.layer_count()).rev().find(|&i| {
                doc.visible(i)
                    && doc.info(i).is_some_and(|l| l.opacity != 0)
                    && doc.lettering(i).is_some_and(|l| {
                        matches!(l.object(), ComicObject::Text(_))
                            && l.hit(a)
                            && !l.protected_text_hit(a)
                    })
            });
            hit.is_some_and(|i| s.engine.select(i))
        }
        _ => false,
    }
}
