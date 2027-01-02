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

// Normalized pressure curves use implicit (0,0) and (1,1) endpoints. No OS
// device or user profile is stored here. Hosts keep this small array in their
// own settings, outside of the document, and pass raw values during training.
fn estimate_force(samples: &[f32]) -> Option<[f32; 6]> {
    if samples.len() > 65536 {
        return None;
    }
    let mut s: Vec<_> = samples
        .iter()
        .copied()
        .filter(|p| p.is_finite() && *p > 0. && *p <= 1.)
        .collect();
    if s.len() < 24 {
        return None;
    }
    s.sort_by(f32::total_cmp);
    let q = |pct: usize| s[(s.len() - 1) * pct / 100];
    let (low, high) = (q(5), q(95));
    if high - low < 0.16 || q(75) - q(25) < 0.035 {
        return None;
    }
    let lo = low.clamp(0.02, 0.36);
    let hi = high.clamp(0.52, 0.985);
    Some([lo, 0.10, q(50).clamp(lo + 0.07, hi - 0.07), 0.50, hi, 0.95])
}
fn valid_knots(pts: &[[f32; 2]]) -> bool {
    let mut prev = [0., 0.];
    if pts.is_empty() || pts.len() > 16 {
        return false;
    }
    for &[x, y] in pts {
        if !(0.01..=0.99).contains(&x)
            || !(0.0..=1.0).contains(&y)
            || x - prev[0] < 0.00999
            || y < prev[1]
        {
            return false;
        }
        prev = [x, y];
    }
    true
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_pressure_fit(
    samples: *const f32,
    n: usize,
    xy: *mut f32,
    len: usize,
) -> bool {
    if samples.is_null() || xy.is_null() || len < 6 || !(24..=65536).contains(&n) {
        return false;
    }
    let Some(knots) = estimate_force(unsafe { std::slice::from_raw_parts(samples, n) }) else {
        return false;
    };
    unsafe { std::ptr::copy_nonoverlapping(knots.as_ptr(), xy, 6) };
    true
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_pressure_value(raw: f32, xy: *const f32, n: usize) -> f32 {
    if !raw.is_finite() || raw <= 0. {
        return 0.;
    }
    let v = raw.min(1.);
    if xy.is_null() || !(1..=16).contains(&n) {
        return v;
    }
    let pts = unsafe { std::slice::from_raw_parts(xy.cast::<[f32; 2]>(), n) };
    if !valid_knots(pts) {
        return v;
    }
    let (mut x0, mut y0) = (0., 0.);
    for [x, y] in pts.iter().copied().chain([[1., 1.]]) {
        if v <= x {
            return y0 + (y - y0) * (v - x0) / (x - x0);
        }
        (x0, y0) = (x, y);
    }
    v
}
/// Validate before activating a persisted personal curve.
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_pressure_valid(xy: *const f32, n: usize) -> bool {
    !xy.is_null()
        && (1..=16).contains(&n)
        && valid_knots(unsafe { std::slice::from_raw_parts(xy.cast::<[f32; 2]>(), n) })
}
