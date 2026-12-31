//! C boundary for UIKit. Calls on a live handle must be serialized by the host.
use crate::pen_input::{PenEvent, PenPhase, PenSource, PenStream};
use crate::*;
use std::ffi::{CStr, c_char};

mod wheel;
struct Session {
    engine: Engine,
    view: Vec<u8>,
    display: Vec<u8>,
    wheel: wheel::Wheel,
    pen: Option<(f32, f32, f32, u32)>,
    next_context: Option<(PenSource, bool, u16, bool)>,
    contact: PenStream,
    last_pressure: f32,
}
fn wrap(engine: Engine) -> *mut Session {
    let len = engine.doc().width() * engine.doc().height() * 4;
    Box::into_raw(Box::new(Session {
        wheel: wheel::Wheel::new(engine.doc()),
        display: Vec::new(),
        pen: None,
        next_context: None,
        contact: PenStream::default(),
        last_pressure: 1.,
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
unsafe extern "C" fn gw_pen_axes(ptr: *mut Session, tilt_x: f32, tilt_y: f32, roll: f32, ms: u32) {
    if let Some(s) = unsafe { ptr.as_mut() } {
        s.pen = (tilt_x.is_finite() && tilt_y.is_finite()).then_some((
            tilt_x.clamp(-90., 90.),
            tilt_y.clamp(-90., 90.),
            roll,
            ms,
        ));
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gw_pen_context(
    ptr: *mut Session,
    source: u32,
    eraser: bool,
    buttons: u32,
    reported: bool,
) {
    if let Some(s) = unsafe { ptr.as_mut() } {
        s.pen = None;
        let source = match source {
            1 => PenSource::AppKit,
            2 => PenSource::ApplePencil,
            _ => PenSource::Mouse,
        };
        s.next_context = Some((source, eraser, buttons as u16, reported));
    }
}
impl Session {
    fn event(&mut self, phase: PenPhase, x: f32, y: f32, p: f32) -> PenEvent {
        let current = self.contact.active();
        let (source, eraser, buttons, reported) = self.next_context.take().unwrap_or((
            current.map_or(PenSource::Mouse, |e| e.source),
            false,
            0,
            true,
        ));
        let mut e = PenEvent {
            source,
            phase,
            x,
            y,
            eraser,
            buttons,
            pressure: reported.then_some(p),
            ms: current.map_or(0, |e| e.ms),
            ..Default::default()
        };
        if let Some((tx, ty, roll, ms)) = self.pen.take() {
            e.ms = ms;
            if source != PenSource::Mouse || reported {
                e.tilt_x = Some(tx);
                e.tilt_y = Some(ty);
                e.roll = (0.0..360.).contains(&roll).then_some(roll);
            }
        }
        e
    }

    fn finish_packet(&mut self, cancel: bool) {
        self.last_pressure = 1.;
        self.next_context = None;
        self.pen = None;
        if cancel {
            self.contact.cancel();
        } else if let Some(last) = self.contact.active() {
            self.contact.push(PenEvent {
                phase: PenPhase::Up,
                pressure: None,
                buttons: 0,
                ..last
            });
        }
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
    let s = unsafe { &mut *ptr };
    let event = s.event(PenPhase::Down, x, y, pressure);
    let Some(event) = s.contact.push(event) else {
        return false;
    };
    s.last_pressure = event.sample_with(pressure).pressure;
    let started = s.engine.begin(
        Brush {
            tip: if event.eraser { Tip::Eraser } else { tip },
            diameter: size,
            rgb: [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8],
            opacity,
        },
        event.sample_with(pressure),
    );
    if !started {
        s.finish_packet(true);
    }
    started
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gw_move(ptr: *mut Session, x: f32, y: f32, p: f32) {
    let s = unsafe { &mut *ptr };
    let event = s.event(PenPhase::Move, x, y, p);
    if let Some(packet) = s.contact.push(event) {
        let point = packet.sample_with(s.last_pressure);
        s.last_pressure = point.pressure;
        s.engine.push(point)
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gw_action(ptr: *mut Session, what: u32, arg: usize) -> bool {
    let s = unsafe { &mut *ptr };
    if what <= 1 {
        s.finish_packet(what == 1);
    }
    let e = &mut s.engine;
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
    let dirty = s.engine.render(&mut s.view, false);
    // The renderer updates dirty tiles only. Never transform the working buffer in place.
    let space = &s.wheel.space;
    if space.is_supported() && !space.is_srgb() {
        if dirty != 0 || s.display.is_empty() {
            s.display.clone_from(&s.view);
            if space.paint_display(&mut s.display).is_err() {
                s.display.clear();
                return s.view.as_ptr();
            }
        }
        return s.display.as_ptr();
    }
    s.view.as_ptr()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gw_wheel_value(ptr: *const Session, field: u32) -> u32 {
    unsafe { ptr.as_ref() }.map_or(0, |s| s.wheel.value(field))
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gw_wheel_set(ptr: *mut Session, field: u32, value: u32) -> bool {
    unsafe { ptr.as_mut() }.is_some_and(|s| s.wheel.set(field, value))
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gw_wheel_event(
    ptr: *mut Session,
    event: u32,
    side: u32,
    x: f32,
    y: f32,
) -> bool {
    unsafe { ptr.as_mut() }.is_some_and(|s| s.wheel.event(event, side, x, y))
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gw_wheel_bgra(ptr: *mut Session, side: u32) -> *const u8 {
    unsafe { ptr.as_mut() }.map_or(std::ptr::null(), |s| s.wheel.render(side))
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gw_wheel_poll(ptr: *mut Session) -> bool {
    unsafe { ptr.as_mut() }.is_none_or(|s| s.wheel.poll(&s.engine))
}
#[unsafe(no_mangle)]
extern "C" fn gw_pressure(raw: f32, mode: u32) -> f32 {
    if !raw.is_finite() || raw <= 0. {
        return 0.;
    }
    let p = raw.min(1.);
    match mode {
        1 => p.sqrt(),
        2 => p * p,
        3 => 1.,
        _ => p,
    }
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
