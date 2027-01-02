use super::*;
use crate::workbench::canvas::*;
unsafe fn text<'a>(p: *const c_char) -> Option<&'a str> {
    if p.is_null() {
        return None;
    }
    let v = unsafe { CStr::from_ptr(p) };
    (v.count_bytes() <= 64).then(|| v.to_str().ok()).flatten()
}
#[unsafe(no_mangle)]
extern "C" fn gw_canvas_preset(index: u32, field: u32) -> u32 {
    let Some(size) = SIZES.get(index.wrapping_sub(1) as usize) else {
        return 0;
    };
    match *size {
        Size::Pixels(w, h, d) => [w, h, 0, d],
        Size::Paper(_, w, h) => [w, h, 1, 0],
    }
    .get(field as usize)
    .copied()
    .unwrap_or(0)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gw_canvas_convert(p: *const c_char, from: u32, to: u32, dpi: u32) -> f64 {
    if from > 3 || to > 3 || !(1..=MAX_DPI as u32).contains(&dpi) {
        return 0.;
    }
    let Some(v) = unsafe { text(p) }.and_then(|v| length(v, from as usize)) else {
        return 0.;
    };
    let n = v * scale(from as usize, dpi as usize);
    if !(1.0..=crate::MAX_DIM as f64).contains(&n.round()) {
        return 0.;
    }
    if to == 0 {
        n.round()
    } else {
        n / scale(to as usize, dpi as usize)
    }
}
unsafe fn checked(
    w: *const c_char,
    h: *const c_char,
    unit: u32,
    dpi: u32,
    pages: u32,
    layers: u32,
) -> Result<[usize; 4], u32> {
    let a = validate(
        unsafe { text(w) }.ok_or(1u32)?,
        unsafe { text(h) }.ok_or(2u32)?,
        unit as _,
        dpi as _,
        pages as _,
    )?;
    if layers == 0 || layers > crate::MAX_LAYERS as u32 {
        return Err(7);
    }
    #[cfg(target_os = "android")]
    if !workspace::limits::accepts_canvas(a[0], a[1], layers as _, a[3]) {
        return Err(7);
    }
    Ok(a)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gw_canvas_check(
    w: *const c_char,
    h: *const c_char,
    unit: u32,
    dpi: u32,
    pages: u32,
    pw: *mut u32,
    ph: *mut u32,
) -> u32 {
    match unsafe { checked(w, h, unit, dpi, pages, 1) } {
        Ok([x, y, ..]) => {
            unsafe {
                if !pw.is_null() {
                    *pw = x as u32;
                }
                if !ph.is_null() {
                    *ph = y as u32;
                }
            }
            0
        }
        Err(code) => code,
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gw_canvas_create(
    w: *const c_char,
    h: *const c_char,
    unit: u32,
    dpi: u32,
    pages: u32,
    rgb: u32,
) -> *mut Session {
    unsafe { gw_canvas_create_layers(w, h, unit, dpi, pages, rgb, 1) }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gw_canvas_create_layers(
    w: *const c_char,
    h: *const c_char,
    unit: u32,
    dpi: u32,
    pages: u32,
    rgb: u32,
    layers: u32,
) -> *mut Session {
    let Ok(a) = (unsafe { checked(w, h, unit, dpi, pages, layers) }) else {
        return std::ptr::null_mut();
    };
    let [_, r, g, b] = rgb.to_be_bytes();
    create(a, [r, g, b], layers as usize).map_or(std::ptr::null_mut(), wrap)
}
