//! Fixed-size value exchange. Hosts own each viewport and its active pointer
//! IDs; this boundary retains no native objects or pointers across calls.
use crate::workbench::viewport::{self, Viewport};

#[unsafe(no_mangle)]
unsafe extern "C" fn iw_nav_step(
    data: *mut f64,
    count: usize,
    op: u32,
    a: f64,
    b: f64,
    c: f64,
    d: f64,
) -> bool {
    if data.is_null() || count != 20 {
        return false;
    }
    let values = unsafe { data.cast::<[f64; 20]>().read_unaligned() };
    if !values.iter().all(|v| v.abs() <= 1e24) {
        return false;
    }
    let ptr = data.cast::<Viewport>();
    let mut v = unsafe { ptr.read_unaligned() };
    if !v.step(op, [a, b, c, d]) {
        return false;
    }
    unsafe { ptr.write_unaligned(v) };
    true
}
#[unsafe(no_mangle)]
extern "C" fn iw_nav_route(phase: u32, owner: u32, source: u32, flags: u32) -> u32 {
    viewport::route(phase, owner, source, flags)
}
#[unsafe(no_mangle)]
extern "C" fn iw_nav_button(side: u32, flags: u32) -> u32 {
    viewport::button(side, flags)
}
