//! Main-thread recovery policy. No worker retains a live Session reference.
use super::{Session, editing_figure};
use crate::{
    Snapshot,
    workbench::documents::{KEEP_AUTOMATIC, Recovery, ViewStamp, retain_version},
};
use std::{ffi::c_char, io, time::Instant};

struct Handle {
    owner: usize,
    timeline: Recovery,
}
impl Handle {
    fn view(&self, session: &Session) -> Option<(ViewStamp, bool)> {
        if self.owner != std::ptr::from_ref(session) as usize {
            return None;
        }
        let busy = session.engine.is_drawing()
            || session.contact.active().is_some()
            || session.workspace.busy()
            || editing_figure(session);
        Some((ViewStamp::of(session.engine.doc()), busy))
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn iw_recovery_new(session: *const Session, already_saved: bool) -> *mut Handle {
    let Some(s) = (unsafe { session.as_ref() }) else {
        return std::ptr::null_mut();
    };
    Box::into_raw(Box::new(Handle {
        owner: session as usize,
        timeline: Recovery::new(ViewStamp::of(s.engine.doc()), already_saved),
    }))
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_recovery_drop(r: *mut Handle) {
    if !r.is_null() {
        drop(unsafe { Box::from_raw(r) })
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_recovery_state(r: *const Handle, s: *const Session) -> u32 {
    let (Some(handle), Some(session)) = (unsafe { r.as_ref() }, unsafe { s.as_ref() }) else {
        return 32;
    };
    let Some((stamp, busy)) = handle.view(session) else {
        return 32;
    };
    handle.timeline.state(stamp, busy)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_recovery_delay(r: *mut Handle, s: *const Session) -> u32 {
    let (Some(handle), Some(session)) = (unsafe { r.as_mut() }, unsafe { s.as_ref() }) else {
        return u32::MAX;
    };
    let Some((stamp, busy)) = handle.view(session) else {
        return u32::MAX;
    };
    handle.timeline.delay(Instant::now(), stamp, busy)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_recovery_begin(r: *mut Handle, s: *const Session, force: bool) -> u64 {
    let (Some(handle), Some(session)) = (unsafe { r.as_mut() }, unsafe { s.as_ref() }) else {
        return 0;
    };
    let Some((stamp, busy)) = handle.view(session) else {
        return 0;
    };
    handle.timeline.begin(Instant::now(), stamp, busy, force)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_recovery_finish(r: *mut Handle, ticket: u64, result: u32) -> bool {
    let Some(handle) = (unsafe { r.as_mut() }) else {
        return false;
    };
    let state = match result {
        1 => Ok(()),
        2 => Err(io::ErrorKind::StorageFull),
        _ => Err(io::ErrorKind::Other),
    };
    handle.timeline.finish(Instant::now(), ticket, state)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_recovery_write(snapshot: *mut Snapshot, file: *const c_char) -> u32 {
    if snapshot.is_null() {
        return 0;
    }
    let doc = unsafe { Box::from_raw(snapshot) };
    let Some(path) = (unsafe { super::super::path(file) }) else {
        return 0;
    };
    match doc.save_recovery_slot(&path) {
        Ok(()) => 1,
        Err(err) if err.kind() == io::ErrorKind::StorageFull => 2,
        Err(_) => 0,
    }
}
#[unsafe(no_mangle)]
extern "C" fn iw_recovery_keep() -> u32 {
    KEEP_AUTOMATIC
}
#[unsafe(no_mangle)]
extern "C" fn iw_recovery_archive(rank: u32, pinned: bool, writing: bool) -> bool {
    retain_version(rank, pinned, writing)
}
