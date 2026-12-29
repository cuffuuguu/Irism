//! C boundary for UIKit. Calls on a live handle must be serialized by the host.
use crate::*;
use std::ffi::{CStr, c_char};
struct Session {
    engine: Engine,
    view: Vec<u8>,
}
fn wrap(engine: Engine) -> *mut Session {
    let len = engine.doc().width() * engine.doc().height() * 4;
    Box::into_raw(Box::new(Session {
        engine,
        view: vec![255; len],
    }))
}
unsafe fn path(p: *const c_char) -> Option<std::path::PathBuf> {
    if p.is_null() {
        None
    } else {
        unsafe { CStr::from_ptr(p) }.to_str().ok().map(Into::into)
    }
}
#[unsafe(no_mangle)]
extern "C" fn gw_create(w: u32, h: u32, n: u32) -> *mut Session {
    Engine::new(w as _, h as _, n as _).map_or(std::ptr::null_mut(), wrap)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gw_open(p: *const c_char, recover: bool) -> *mut Session {
    let Some(p) = (unsafe { path(p) }) else {
        return std::ptr::null_mut();
    };
    (if recover {
        Engine::recover(&p)
    } else {
        Engine::open(&p)
    })
    .map_or(std::ptr::null_mut(), wrap)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gw_drop(ptr: *mut Session) {
    if !ptr.is_null() {
        drop(unsafe { Box::from_raw(ptr) })
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gw_info(ptr: *const Session, what: u32) -> usize {
    let e = &unsafe { &*ptr }.engine;
    let d = e.doc();
    match what {
        0 => d.width(),
        1 => d.height(),
        2 => d.layer_count(),
        3 => d.active(),
        4 => d.version() as usize,
        5 => d.visible(d.active()) as usize,
        6 => e.limit_hit as usize,
        7 => e.can_undo() as usize,
        8 => e.can_redo() as usize,
        _ => 0,
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gw_begin(
    ptr: *mut Session,
    x: f32,
    y: f32,
    pressure: f32,
    kind: u32,
    size: f32,
    rgb: u32,
    opacity: u8,
) -> bool {
    let tip = match kind {
        1 => Tip::Pencil,
        2 => Tip::Eraser,
        _ => Tip::Ink,
    };
    unsafe { &mut *ptr }.engine.begin(
        Brush {
            tip,
            diameter: size,
            rgb: [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8],
            opacity,
        },
        Sample::new(x, y, pressure),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gw_move(ptr: *mut Session, x: f32, y: f32, p: f32) {
    unsafe { &mut *ptr }.engine.push(Sample::new(x, y, p))
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gw_action(ptr: *mut Session, what: u32, arg: usize) -> bool {
    let e = &mut unsafe { &mut *ptr }.engine;
    match what {
        0 => e.end(),
        1 => {
            e.cancel();
            true
        }
        2 => e.undo(),
        3 => e.redo(),
        4 => e.select(arg),
        5 => e.toggle(),
        6 => e.clear_layer(),
        _ => false,
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gw_pixels(ptr: *mut Session) -> *const u8 {
    let s = unsafe { &mut *ptr };
    s.engine.render(&mut s.view, false);
    s.view.as_ptr()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gw_snapshot(ptr: *const Session) -> *mut Snapshot {
    unsafe { &*ptr }
        .engine
        .snapshot()
        .map_or(std::ptr::null_mut(), |s| Box::into_raw(Box::new(s)))
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gw_write_and_release(ptr: *mut Snapshot, p: *const c_char, png: bool) -> bool {
    if ptr.is_null() {
        return false;
    }
    let s = unsafe { Box::from_raw(ptr) };
    let Some(p) = (unsafe { path(p) }) else {
        return false;
    };
    (if png { s.export(&p, true) } else { s.save(&p) }).is_ok()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn apple_bridge_roundtrip_with_active_work() {
        unsafe {
            let doc = gw_create(2048, 2048, 30);
            assert!(!doc.is_null());
            assert_eq!(gw_info(doc, 2), 30);
            assert!(gw_action(doc, 4, 12));
            assert!(gw_begin(doc, 100., 100., 0.2, 0, 24., 0x18a25c, 255));
            assert!(gw_snapshot(doc).is_null());
            for i in 1..=100 {
                gw_move(doc, 100. + i as f32, 100., i as f32 / 100.)
            }
            assert!(gw_action(doc, 0, 0));
            let pixels = std::slice::from_raw_parts(gw_pixels(doc), 2048 * 2048 * 4);
            let offset = 4 * (100 * 2048 + 190);
            assert_eq!(&pixels[offset..offset + 4], &[24, 162, 92, 255]);
            let snap = gw_snapshot(doc);
            assert!(gw_action(doc, 2, 0));
            assert_eq!(gw_info(doc, 8), 1);
            let path = std::env::temp_dir().join(format!("ffi-{}.gwh", (*snap).id()));
            let name = std::ffi::CString::new(path.to_str().unwrap()).unwrap();
            assert!(gw_write_and_release(snap, name.as_ptr(), false));
            let second = gw_open(name.as_ptr(), false);
            assert!(!second.is_null());
            assert_eq!(gw_info(second, 3), 12);
            assert!(gw_action(doc, 3, 0));
            assert_eq!(
                (*doc).engine.doc().rgba(false),
                (*second).engine.doc().rgba(false)
            );
            gw_drop(doc);
            gw_drop(second);
            std::fs::remove_file(path).unwrap()
        }
    }
}
