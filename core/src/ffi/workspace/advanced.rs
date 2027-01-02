use super::*;
use std::{ffi::CStr, ptr, slice};
fn idle(s: &Session) -> bool {
    !super::editing_figure(s)
        && !s.workspace.busy()
        && !s.engine.is_drawing()
        && s.contact.active().is_none()
}
unsafe fn utf8<'a>(p: *const c_char) -> Option<&'a str> {
    if p.is_null() {
        return Some("");
    }
    let bytes = unsafe { CStr::from_ptr(p) }.to_bytes();
    if bytes.len() > 65536 {
        return None;
    };
    std::str::from_utf8(bytes).ok()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_command(p: *mut Session, op: u32, arg: i32, text: *const c_char) -> bool {
    let (Some(s), Some(t)) = (unsafe { p.as_mut() }, unsafe { utf8(text) }) else {
        return false;
    };
    s.command_text(op, arg, t)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_preview(
    p: *const Session,
    index: u32,
    out: *mut u8,
    len: usize,
    w: u32,
    h: u32,
) -> bool {
    let Some(s) = (unsafe { p.as_ref() }) else {
        return false;
    };
    if out.is_null() || !(1..=512).contains(&w) || !(1..=512).contains(&h) {
        return false;
    }
    let n = (w * h * 4) as usize;
    if len < n {
        return false;
    }
    unsafe { out.write_bytes(0, n) }
    composition::preview(
        s,
        index,
        unsafe { slice::from_raw_parts_mut(out, n) },
        w as usize,
        h as usize,
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_place_rgba(
    p: *mut Session,
    buf: *const u8,
    len: usize,
    w: u32,
    h: u32,
    x: i32,
    y: i32,
    text: *const c_char,
) -> bool {
    let (Some(s), Some(t)) = (unsafe { p.as_mut() }, unsafe { utf8(text) }) else {
        return false;
    };
    if !idle(s)
        || buf.is_null()
        || !(1..=16384).contains(&w)
        || !(1..=16384).contains(&h)
        || w * h > 16_777_216
    {
        return false;
    }
    let n = (w * h * 4) as usize;
    if len < n {
        return false;
    }
    lettering::place(
        s,
        unsafe { slice::from_raw_parts(buf, n) },
        w as usize,
        h as usize,
        x,
        y,
        t,
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_text_content(p: *const Session, out: *mut u8, len: usize) -> usize {
    let text = unsafe { p.as_ref() }.map(lettering::content).unwrap_or("");
    if out.is_null() || len == 0 {
        return text.len();
    }
    unsafe { copy_text(text, out, len) }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn iw_import(
    file: *const c_char,
    mobile: bool,
    status: *mut u32,
) -> *mut Session {
    if !status.is_null() {
        unsafe { *status = 0 }
    }
    let Some(path) = (unsafe { path(file) }) else {
        return ptr::null_mut();
    };
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let data = match ext.as_str() {
        "psd" | "psb" | "clip" | "procreate" => exchange::open(&path, mobile),
        _ if mobile => files::open(&path).map(|e| (e, 0)),
        _ => None,
    };
    let Some((engine, flags)) = data else {
        return ptr::null_mut();
    };
    let s = wrap(engine);
    if !s.is_null() {
        unsafe { (*s).workspace.import_status = flags }
        if !status.is_null() {
            unsafe { *status = flags }
        }
    }
    s
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_export(p: *mut Snapshot, file: *const c_char, fmt: u32) -> bool {
    if p.is_null() {
        return false;
    }
    let snap = unsafe { Box::from_raw(p) };
    unsafe { path(file) }.is_some_and(|f| {
        if fmt <= 3 {
            exchange::write(&snap, &f, fmt)
        } else {
            output::write(&snap, &f, fmt)
        }
    })
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_can_write(p: *const Session, fmt: u32) -> bool {
    unsafe { p.as_ref() }.is_some_and(|s| {
        idle(s)
            && if fmt <= 3 {
                exchange::can_write(s.engine.doc(), fmt)
            } else {
                output::can_write(s.engine.doc(), fmt)
            }
    })
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_place(p: *mut Session, file: *const c_char) -> bool {
    let (Some(s), Some(path)) = (unsafe { p.as_mut() }, unsafe { path(file) }) else {
        return false;
    };
    if !idle(s) {
        return false;
    }
    let Some(src) = files::picture(&path) else {
        return false;
    };
    let doc = src.doc();
    let mut pixels = doc.rgba(false);
    match doc.display_transform(false) {
        Ok(Some(transform)) => {
            if transform.paint(&mut pixels).is_err() {
                return false;
            }
        }
        Ok(None) => {}
        Err(_) => return false,
    }
    lettering::place(
        s,
        &pixels,
        doc.width(),
        doc.height(),
        i32::MIN,
        i32::MIN,
        "",
    )
}

#[unsafe(no_mangle)]
unsafe extern "C" fn iw_figure_preview(
    p: *const Session,
    out: *mut u8,
    len: usize,
    w: u32,
    h: u32,
) -> bool {
    let Some(s) = (unsafe { p.as_ref() }) else {
        return false;
    };
    if out.is_null() || !(96..=768).contains(&w) || !(96..=768).contains(&h) {
        return false;
    }
    let n = (w * h * 4) as usize;
    if len < n {
        return false;
    }
    unsafe { out.write_bytes(0, n) }
    figure::preview(
        s,
        unsafe { slice::from_raw_parts_mut(out, n) },
        w as usize,
        h as usize,
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_figure_drag(p: *mut Session, phase: u32, x: f32, y: f32) -> bool {
    unsafe { p.as_mut() }.is_some_and(|s| figure::drag(s, phase, x, y))
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_brush_preview(
    p: *const Session,
    kind: u32,
    size: f32,
    opacity: u8,
    out: *mut u8,
    len: usize,
) -> bool {
    if out.is_null() || len < 224 * 48 * 4 || !size.is_finite() {
        return false;
    }
    let Some(pixels) = unsafe { p.as_ref() }.and_then(|s| brushes::preview(s, kind, size, opacity))
    else {
        return false;
    };
    if pixels.len() != 224 * 48 * 4 {
        return false;
    }
    unsafe { ptr::copy_nonoverlapping(pixels.as_ptr(), out, pixels.len()) };
    true
}

#[unsafe(no_mangle)]
unsafe extern "C" fn iw_brush_mark(
    p: *const Session,
    kind: u32,
    size: f32,
    out: *mut u8,
    len: usize,
) -> bool {
    if out.is_null() || len < 224 * 48 {
        return false;
    }
    let Some(mark) = unsafe { p.as_ref() }.and_then(|s| brushes::mark(s, kind, size)) else {
        return false;
    };
    if mark.len() != 224 * 48 {
        return false;
    }
    unsafe { ptr::copy_nonoverlapping(mark.as_ptr(), out, mark.len()) };
    true
}

struct Inference(String, crate::reference::Hypotheses);
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_infer(
    dir: *const c_char,
    text: *const c_char,
    seed: u64,
) -> *mut Inference {
    let (Some(dir), Some(prompt)) = (unsafe { path(dir) }, unsafe { utf8(text) }) else {
        return ptr::null_mut();
    };
    let Some(prompt) = crate::workbench::pose::prompt(prompt) else {
        return ptr::null_mut();
    };
    let Some(batch) = semantic::regress(&dir, &[prompt.to_owned()]) else {
        return ptr::null_mut();
    };
    let Some(goal) = batch.first() else {
        return ptr::null_mut();
    };
    let Some(model) = diffusion::Model::load(&dir.join("motion.safetensors")) else {
        return ptr::null_mut();
    };
    let Some(poses) = model.predict(*goal, seed) else {
        return ptr::null_mut();
    };
    Box::into_raw(Box::new(Inference(prompt.to_owned(), poses)))
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_take_pose(p: *mut Session, result: *mut Inference) -> bool {
    let batch = if result.is_null() {
        None
    } else {
        Some(unsafe { Box::from_raw(result) })
    };
    let Some(s) = (unsafe { p.as_mut() }) else {
        return false;
    };
    s.workspace.composition.pending = batch.map(|b| (b.0, b.1));
    s.workspace.composition.pending.is_some()
}
