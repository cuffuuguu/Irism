//! C boundary for the experimental AppKit, Android and UIKit clients.
//! Calls on a live handle must be serialized by the host.
use crate::pen_input::{PenEvent, PenPhase, PenSource, PenStream};
use crate::*;
use std::ffi::{CStr, c_char};

mod wheel;
#[cfg(feature = "experimental-workspace")]
mod canvas;
#[cfg(feature = "experimental-workspace")]
mod pen_bindings;
#[cfg(feature = "experimental-workspace")]
mod ink;
#[cfg(feature = "experimental-workspace")]
mod release;
#[cfg(feature = "experimental-workspace")]
mod liquid;

#[cfg(feature = "experimental-workspace")]
mod workspace;
struct Session {
    #[cfg(feature = "experimental-workspace")]
    workspace: workspace::Workspace,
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
    #[cfg(all(feature = "experimental-workspace", target_os = "android"))]
    let Some(engine) = workspace::limits::configure(engine) else {
        return std::ptr::null_mut();
    };
    let len = engine.doc().width() * engine.doc().height() * 4;
    #[cfg(feature = "experimental-workspace")]
    let view = {
        // Do not allocate an unrestricted full-frame preview for a sparse
        // desktop manuscript. Keep the previous document on refusal.
        let mut bytes = Vec::new();
        if len > 96_000_000 * 4 || bytes.try_reserve_exact(len).is_err() {
            return std::ptr::null_mut();
        }
        bytes.resize(len, 255);
        bytes
    };
    #[cfg(not(feature = "experimental-workspace"))]
    let view = vec![255; len];
    Box::into_raw(Box::new(Session {
        #[cfg(feature = "experimental-workspace")]
        workspace: workspace::Workspace::default(),
        wheel: wheel::Wheel::new(engine.doc()),
        display: Vec::new(),
        pen: None,
        next_context: None,
        contact: PenStream::default(),
        last_pressure: 1.,
        engine,
        view,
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
    #[cfg(all(feature = "experimental-workspace", target_os = "android"))]
    {
        let _ = recover;
        return workspace::limits::recover(&p).map_or(std::ptr::null_mut(), wrap);
    }
    #[cfg(not(all(feature = "experimental-workspace", target_os = "android")))]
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
            3 => PenSource::AndroidStylus,
            #[cfg(target_os = "linux")]
            4 => PenSource::LinuxStylus,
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
    // Transparent ink changes the operation without substituting a generic
    // eraser for the selected material. A physical pen eraser still wins.
    let transparent = kind & 0x100 != 0;
    let kind = kind & !0x100;
    let tip = match kind {
        1 => Tip::Pencil,
        2 => Tip::Eraser,
        _ => Tip::Ink,
    };
    let s = unsafe { &mut *ptr };
    #[cfg(feature = "experimental-workspace")]
    if workspace::editing_figure(s)
        || s.workspace.busy()
        || !(kind <= 5 || (10..=153).contains(&kind))
    {
        s.next_context = None;
        s.pen = None;
        return false;
    }
    let event = s.event(PenPhase::Down, x, y, pressure);
    let Some(event) = s.contact.push(event) else {
        return false;
    };
    s.last_pressure = event.sample_with(pressure).pressure;
    let brush = Brush {
        tip: if event.eraser || transparent {
            Tip::Eraser
        } else {
            tip
        },
        diameter: size,
        rgb: [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8],
        opacity,
    };
    let point = event.sample_with(pressure);
    #[cfg(feature = "experimental-workspace")]
    let use_eraser = event.eraser
        || (transparent
            && (3..=5).contains(&kind)
            && s.engine.doc().current().kind == Kind::Vector);
    #[cfg(not(feature = "experimental-workspace"))]
    let started = s.engine.begin(brush, point);
    #[cfg(feature = "experimental-workspace")]
    let started = s.workspace.begin(
        &mut s.engine,
        if use_eraser { 2 } else { kind },
        brush,
        point,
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
        #[cfg(feature = "experimental-workspace")]
        s.workspace.push(&mut s.engine, point);
        #[cfg(not(feature = "experimental-workspace"))]
        s.engine.push(point);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gw_action(ptr: *mut Session, what: u32, arg: usize) -> bool {
    let s = unsafe { &mut *ptr };
    #[cfg(feature = "experimental-workspace")]
    if workspace::editing_figure(s) {
        return false;
    }
    #[cfg(feature = "experimental-workspace")]
    if s.workspace.vector.busy() {
        if what > 1 {
            return false;
        }
        s.finish_packet(what == 1);
        return s.workspace.vector.finish(&mut s.engine, what == 1);
    }
    #[cfg(feature = "experimental-workspace")]
    if s.workspace.busy() {
        if what == 1 {
            s.workspace.cancel();
        } else {
            return false;
        }
    }
    #[cfg(feature = "experimental-workspace")]
    if what > 1 && s.contact.active().is_some() {
        return false;
    }
    if what <= 1 {
        s.finish_packet(what == 1);
    }
    let e = &mut s.engine;
    let applied = match what {
        0 => e.end(),
        1 => {
            e.cancel();
            true
        }
        2..=6 => crate::workbench::commands::basic(e, what, arg),
        _ => false,
    };
    #[cfg(feature = "experimental-workspace")]
    if applied && matches!(what, 2 | 3) {
        let bytes = e.doc().width() * e.doc().height() * 4;
        if bytes != s.view.len() {
            if s.view
                .try_reserve(bytes.saturating_sub(s.view.len()))
                .is_err()
            {
                if what == 2 {
                    e.redo();
                } else {
                    e.undo();
                }
                return false;
            }
            s.view.resize(bytes, 255);
            s.display.clear();
            e.invalidate();
        }
        workspace::proof::resync(s);
    }
    applied
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gw_pixels(ptr: *mut Session) -> *const u8 {
    let s = unsafe { &mut *ptr };
    #[cfg(feature = "experimental-workspace")]
    let region = liquid::bounds(s);
    #[cfg(feature = "experimental-workspace")]
    let dirty = liquid::render(s);
    #[cfg(not(feature = "experimental-workspace"))]
    let dirty = s.engine.render(&mut s.view, false);
    #[cfg(feature = "experimental-workspace")]
    if workspace::proof::active(s) {
        if let Some(rendered) = workspace::proof::render(s, region) {
            return rendered;
        }
        s.display.clear();
        workspace::proof::disable(s);
    }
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
    #[cfg(feature = "experimental-workspace")]
    if unsafe { &*ptr }.workspace.vector.busy() {
        return std::ptr::null_mut();
    }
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


#[cfg(feature="experimental-workspace")]
unsafe fn export_bytes(data:&[u8],out:*mut u8,cap:usize)->usize{
    if !out.is_null() && cap>=data.len(){
        unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(),out,data.len());
            if cap>data.len(){*out.add(data.len())=0;} }
    }
    data.len()
}
