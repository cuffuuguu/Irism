//! Drawing budgets are expressed in units of a worst-case RGBA tile.
//! Loader safety bounds are separate from the artist's working set.
use crate::{BYTES, MAX_TILES};
use std::sync::atomic::{AtomicUsize, Ordering};

pub const MIB: usize = 1024 * 1024;
pub const MIN_MIB: usize = 512;
pub const MAX_MIB: usize = 32768;
// A bounded default for embedded hosts and headless tests; the Windows host
// sets this before the first document is opened.
static MEMORY_MIB: AtomicUsize = AtomicUsize::new(if usize::BITS >= 64 { 6144 } else { 1024 });

pub fn configure_mib(mib: usize) {
    MEMORY_MIB.store(mib.clamp(MIN_MIB, MAX_MIB), Ordering::Relaxed)
}

pub fn budget_bytes() -> usize {
    MEMORY_MIB.load(Ordering::Relaxed).saturating_mul(MIB)
}

pub(crate) fn tiles_for(bytes: usize) -> usize {
    // Reserve a third for compositing buffers, indices, recent undo and IO.
    (bytes / 3 * 2 / (BYTES + 96)).min(MAX_TILES)
}
pub fn tile_limit() -> usize {
    tiles_for(budget_bytes())
}
pub fn exchange_limit() -> usize {
    (budget_bytes() / 3).min(4usize.saturating_mul(1024 * MIB))
}

pub(crate) fn source_limit(format: &str) -> usize {
    match format {
        "PSD" | "PSB" => exchange_limit(),
        _ => crate::LIMIT,
    }
}
