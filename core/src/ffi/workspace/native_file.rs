//! Regular-file desktop saves use the same revision checks, staging,
//! backups and conflict sibling policy as Windows. Provider URIs stay
//! behind the Android document picker.
use super::{Engine, Session, Snapshot, path, wrap};
use crate::Revision;
use std::{ffi::c_char, fs, io, path::Path, ptr};

#[repr(C)]
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
struct FileRevision {
    length: u64,
    checksum: u32,
}

impl From<Revision> for FileRevision {
    fn from(r: Revision) -> Self {
        Self {
            length: r.len,
            checksum: r.digest,
        }
    }
}

fn is_native(file: &Path) -> bool {
    file.extension()
        .is_some_and(|v| v.eq_ignore_ascii_case("irsp"))
}

// Read twice so a save by another instance while we decoded the file
// cannot inadvertently give the draft a token for a newer revision.
fn open_native(file: &Path) -> Option<(Engine, FileRevision)> {
    if !is_native(file) || !fs::symlink_metadata(file).ok()?.is_file() {
        return None;
    }
    let expected = Revision::read(file).ok()??;
    let loaded = Engine::open(file).ok()?;
    (Revision::read(file).ok()? == Some(expected)).then_some((loaded, expected.into()))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn iw_open_checked(
    file: *const c_char,
    stamp: *mut FileRevision,
) -> *mut Session {
    let Some(stamp) = (unsafe { stamp.as_mut() }) else {
        return ptr::null_mut();
    };
    let Some((engine, revision)) = (unsafe { path(file) }).as_deref().and_then(open_native) else {
        return ptr::null_mut();
    };
    let handle = wrap(engine);
    if !handle.is_null() {
        *stamp = revision;
    }
    handle
}

#[unsafe(no_mangle)]
unsafe extern "C" fn iw_save_checked(
    snapshot: *mut Snapshot,
    file: *const c_char,
    stamp: *mut FileRevision,
    written: *mut u8,
    capacity: usize,
) -> u32 {
    if snapshot.is_null() {
        return 0;
    }
    let snapshot = unsafe { Box::from_raw(snapshot) };
    let (Some(file), Some(stamp)) = (unsafe { path(file) }, unsafe { stamp.as_mut() }) else {
        return 0;
    };
    // Reserve enough space for the conflict suffix and trailing NUL
    // before touching disk. Path came from a valid UTF-8 C string.
    if !is_native(&file) || written.is_null() || capacity < file.as_os_str().len() + 64 {
        return 0;
    }
    let expected = (stamp.length != 0).then_some(Revision {
        len: stamp.length,
        digest: stamp.checksum,
    });
    match snapshot.save_checked(&file, expected) {
        Ok(saved) => {
            let bytes = saved.path.as_os_str().as_encoded_bytes();
            if bytes.len() >= capacity {
                return 0;
            }
            unsafe {
                ptr::copy_nonoverlapping(bytes.as_ptr(), written, bytes.len());
                *written.add(bytes.len()) = 0;
            }
            *stamp = saved.revision.into();
            if saved.conflict { 2 } else { 1 }
        }
        Err(e) if e.kind() == io::ErrorKind::StorageFull => 3,
        Err(_) => 0,
    }
}
