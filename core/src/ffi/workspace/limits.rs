//! Android workspace budgets. Keep open, create, resize, layer edits and
//! draft recovery on the same limits. The desktop never calls the setter.
use crate::{BYTES, Engine, ffi::Session, memory};
use std::{
    fs::File,
    io::{Read, Seek},
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
};

const MIB: usize = 1024 * 1024;
static BUDGET: AtomicUsize = AtomicUsize::new(256);

#[derive(Clone, Copy)]
pub(super) struct Mobile {
    pub(super) mib: usize,
    pub(super) side: usize,
    pub(super) area: usize,
    pub(super) layers: usize,
    pub(super) bytes: usize,
    pub(super) planes: usize,
    pub(super) tiles: usize,
    document_bytes: usize,
    history_bytes: usize,
}

impl Mobile {
    pub(super) fn new(request: usize) -> Self {
        let tier = request.clamp(256, 1024) / 256;
        let mib = tier * 256;
        let side = [4096, 4096, 6144, 8192][tier - 1];
        let area = [4, 9, 12, 16][tier - 1] * MIB;
        // One quarter is resident RGBA tiles plus allocation overhead.
        // Engine::set_working_set reserves one third within its allowance.
        // The rest of the process still needs the OS bitmap, selection,
        // colour conversion, decoder buffers and the previous document.
        let document_bytes = (mib * MIB / 4 / BYTES) * (BYTES + 96) * 3 / 2;
        let tiles = memory::tiles_for(document_bytes).min(memory::tile_limit());
        Self {
            mib,
            side,
            area,
            layers: tier * 32,
            bytes: mib * MIB / 8,
            planes: tiles * crate::AREA,
            tiles,
            document_bytes,
            history_bytes: mib * MIB / 12,
        }
    }

    pub(super) fn fits(self, w: usize, h: usize, layers: usize) -> bool {
        (1..=self.side).contains(&w)
            && (1..=self.side).contains(&h)
            && w * h <= self.area
            && (1..=self.layers).contains(&layers)
    }

    // Only the active sheet gets a host bitmap. Hidden pages are still
    // charged to the same tile allowance and per-page structural bounds.
    pub(super) fn pages(self) -> usize {
        (self.mib / 256 * 8).min(crate::MAX_PAGES)
    }
    pub(super) fn fits_book(self, d: &crate::Snapshot) -> bool {
        d.page_count() <= self.pages()
            && d.sheets()
                .all(|p| self.fits(p.width(), p.height(), p.layer_count()))
            && d.total_tiles() <= self.tiles
    }
    fn accepts(self, e: &Engine) -> bool {
        self.fits_book(e.doc())
    }

    fn apply(self, mut e: Engine) -> Option<Engine> {
        if !self.accepts(&e) {
            return None;
        }
        e.set_working_set(self.document_bytes, self.history_bytes, None);
        Some(e)
    }

    // Private app-generated slots can be larger than the compressed import
    // limit. Read them as a stream; never allocate a file-sized buffer.
    pub(super) fn restore(self, path: &Path) -> Option<Engine> {
        let mut input = File::open(path).ok()?;
        let info = input.metadata().ok()?;
        if !info.is_file() {
            return None;
        }
        let mut header = [0u8; 24];
        input.read_exact(&mut header).ok()?;
        let le = |n| Some(u32::from_le_bytes(super::files::word(&header, n)?) as usize);
        if !crate::native_header(&header)
            || !self.fits(le(8)?, le(12)?, le(16)?)
            || le(20)? >= le(16)?
        {
            return None;
        }
        input.rewind().ok()?;
        let e = Engine::decode_native(input, info.len(), self.tiles).ok()?;
        self.accepts(&e).then_some(e)
    }
}

pub(super) fn mobile() -> Mobile {
    Mobile::new(BUDGET.load(Ordering::Relaxed))
}

pub(in crate::ffi) fn configure(e: Engine) -> Option<Engine> {
    mobile().apply(e)
}
#[cfg(any(target_os = "android", test))]
pub(in crate::ffi) fn accepts_canvas(w: usize, h: usize, layers: usize, pages: usize) -> bool {
    let b = mobile();
    b.fits(w, h, layers) && (1..=b.pages()).contains(&pages)
}
pub(in crate::ffi) fn recover(path: &Path) -> Option<Engine> {
    mobile().restore(path)
}

#[unsafe(no_mangle)]
extern "C" fn iw_mobile_budget(mib: u32) -> u32 {
    if mib != 0 {
        let next = Mobile::new(mib as usize);
        #[cfg(target_os = "android")]
        memory::configure_mib(next.mib);
        BUDGET.store(next.mib, Ordering::Relaxed);
    }
    mobile().mib as u32
}

#[unsafe(no_mangle)]
extern "C" fn iw_mobile_limit(field: u32) -> u32 {
    let b = mobile();
    (match field {
        0 => b.side,
        1 => b.area,
        2 => b.layers,
        3 => b.bytes,
        4 => b.tiles,
        5 => b.planes,
        6 => b.pages(),
        _ => 0,
    }) as u32
}

#[unsafe(no_mangle)]
extern "C" fn iw_mobile_fits(w: u32, h: u32, layers: u32) -> bool {
    mobile().fits(w as usize, h as usize, layers as usize)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn iw_mobile_trim(ptr: *mut Session, level: u32) {
    let Some(s) = (unsafe { ptr.as_mut() }) else {
        return;
    };
    // Reconstructible display buffers only. Keep active tool state, the
    // clipboard, edited tiles and the working render buffer intact.
    s.display = Vec::new();
    s.wheel.trim();
    // Android RUNNING_CRITICAL or COMPLETE; backgrounding alone must not
    // erase history. Engine always pins the nearest undo and redo entries.
    if (level == 15 || level >= 80) && !s.engine.is_drawing() && !s.workspace.busy() {
        let b = mobile();
        s.engine
            .set_working_set(b.document_bytes, b.history_bytes / 4, None);
        s.engine
            .set_working_set(b.document_bytes, b.history_bytes, None);
    }
}
