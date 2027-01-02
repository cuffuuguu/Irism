//! Present the existing, colour-managed canvas into a retained host surface.
//! The host owns the destination and can pad its scanlines.
use crate::ffi::{Session, gw_pixels};
use std::ptr;

/// Use the raw layer, like the desktop layer list. Hidden and locked layers
/// still have a useful preview. This never consumes pending canvas updates.
///
/// # Safety
/// `ptr` must be a live, serialized session and `out` must be writable for
/// `length` bytes and disjoint from session memory.
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_thumbnail(
    ptr: *const Session,
    index: u32,
    out: *mut u8,
    length: usize,
    side: u32,
) -> bool {
    let Some(s) = (unsafe { ptr.as_ref() }) else {
        return false;
    };
    if out.is_null() || !(16..=128).contains(&side) {
        return false;
    }
    let side = side as usize;
    let index = index as usize;
    let doc = s.engine.doc();
    let Some(layer) = doc.info(index) else {
        return false;
    };
    if length < side * side * 4
        || matches!(layer.kind, crate::Kind::Group | crate::Kind::Adjustment)
    {
        return false;
    }
    let (w, h) = (doc.width(), doc.height());
    let long = w.max(h);
    let fit = |n: usize| ((n * side + long / 2) / long).max(1);
    let (tw, th) = (fit(w), fit(h));
    let (left, top) = ((side - tw) / 2, (side - th) / 2);
    // Bound the amount of work even for large, sparse pages. Average
    // premultiplied samples so transparent pixels cannot leave dark fringes.
    let nx = w.div_ceil(tw).min(4);
    let ny = h.div_ceil(th).min(4);
    let count = (nx * ny) as u32;
    let mut pixels = vec![0u8; tw * th * 4];
    for (i, dst) in pixels.chunks_exact_mut(4).enumerate() {
        let (x, y) = (i % tw, i / tw);
        let mut sum = [0u32; 3];
        let mut alpha = 0u32;
        for v in 0..ny {
            let sy = (2 * (y * ny + v) + 1) * h / (2 * th * ny);
            for u in 0..nx {
                let sx = (2 * (x * nx + u) + 1) * w / (2 * tw * nx);
                let c = doc.pixel(index, sx, sy);
                let a = u32::from(c[3]);
                alpha += a;
                for channel in 0..3 {
                    sum[channel] += u32::from(c[channel]) * a;
                }
            }
        }
        if alpha != 0 {
            for channel in 0..3 {
                dst[channel] = ((sum[channel] + alpha / 2) / alpha) as u8;
            }
            dst[3] = ((alpha + count / 2) / count) as u8;
        }
    }
    // Convert only this tiny patch. Letterboxing and the checkerboard
    // are display-space UI colours, independent of the document profile.
    let space = &s.wheel.space;
    if !space.is_srgb() && space.is_supported() && space.paint_display(&mut pixels).is_err() {
        return false;
    }
    let cell = (side / 8).max(2);
    for y in 0..side {
        for x in 0..side {
            let mut rgba = [115, 118, 123, 255];
            if (left..left + tw).contains(&x) && (top..top + th).contains(&y) {
                let pixel = ((y - top) * tw + x - left) * 4;
                let gray = if (x / cell + y / cell) % 2 == 0 {
                    255
                } else {
                    196
                };
                let a = u32::from(pixels[pixel + 3]);
                for channel in 0..3 {
                    let ink = u32::from(pixels[pixel + channel]);
                    rgba[channel] = ((ink * a + gray * (255 - a) + 127) / 255) as u8;
                }
            }
            unsafe { ptr::copy_nonoverlapping(rgba.as_ptr(), out.add((y * side + x) * 4), 4) };
        }
    }
    true
}

/// `full` is required after replacing the destination or consuming the
/// engine's dirty set through another presentation path (e.g. gw_pixels).
///
/// # Safety
/// The live session must be exclusively accessible during this call. The
/// destination must point to writable, non-overlapping storage of `length`
/// bytes. Only output pixels inside the dirty rectangle are overwritten.
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_render(
    ptr: *mut Session,
    out: *mut u8,
    length: usize,
    stride: usize,
    full: bool,
) -> bool {
    let Some(session) = (unsafe { ptr.as_mut() }) else {
        return false;
    };
    let doc = session.engine.doc();
    let (width, height) = (doc.width(), doc.height());
    let Some(row) = width.checked_mul(4) else {
        return false;
    };
    // Validate the entire destination before rendering. A failed call must
    // not drain the pending dirty tiles needed by the fallback presenter.
    if out.is_null()
        || stride < row
        || stride
            .checked_mul(height)
            .is_none_or(|n| n > length || n > isize::MAX as usize)
        || row.checked_mul(height) != Some(session.view.len())
    {
        return false;
    }
    let whole = [0, 0, width, height];
    let show = super::assist::info(session, 391) != 0
        && doc.flat_data(doc.active()).is_some()
        && doc.visible(doc.active())
        && !session.engine.quick_mask();
    let mut bounds =
        if full || show || session.workspace.shown_overlay || session.workspace.rulers.changed {
            whole
        } else if let Some(bounds) = crate::ffi::liquid::bounds(session) {
            bounds
        } else {
            return true;
        };
    let was_working = session.display.is_empty();
    let src = unsafe { gw_pixels(ptr) };
    // A display transform failure switches the whole buffer to working RGB.
    // Also refresh the full surface if display conversion becomes available again.
    let now_working = unsafe { (&*ptr).display.is_empty() };
    if was_working != now_working {
        bounds = whole;
    }
    let [left, top, right, bottom] = bounds;
    if right > width || bottom > height || left >= right || top >= bottom {
        return false;
    }
    // Do not form a &mut [u8] over uninitialized host memory or row padding.
    unsafe {
        if stride == row && left == 0 && right == width {
            ptr::copy_nonoverlapping(src.add(top * row), out.add(top * row), row * (bottom - top));
        } else {
            for y in top..bottom {
                ptr::copy_nonoverlapping(
                    src.add(y * row + left * 4),
                    out.add(y * stride + left * 4),
                    (right - left) * 4,
                );
            }
        }
    }
    unsafe {
        (*ptr).workspace.shown_overlay = show;
    }
    if show {
        let mut layer = Vec::new();
        if layer.try_reserve_exact(row * height).is_err() {
            return false;
        }
        layer.resize(row * height, 0);
        if super::assist::overlay(unsafe { &*ptr }, &mut layer) {
            for (y, line) in layer.chunks_exact(row).enumerate() {
                let dest = unsafe { std::slice::from_raw_parts_mut(out.add(y * stride), row) };
                for (d, c) in dest.chunks_exact_mut(4).zip(line.chunks_exact(4)) {
                    if c[3] != 0 {
                        crate::composite::over(d, [c[0], c[1], c[2]], c[3] as u32);
                    }
                }
            }
        }
    }
    let rulers = unsafe { &mut (*ptr).workspace.rulers };
    rulers.overlay(
        [width as f32, height as f32],
        bounds,
        |x, y, color, alpha| {
            // Read only the initialized pixel inside this frame's dirty area.
            if (left..right).contains(&x) && (top..bottom).contains(&y) {
                let pixel =
                    unsafe { std::slice::from_raw_parts_mut(out.add(y * stride + x * 4), 4) };
                crate::composite::over(pixel, color, alpha);
            }
        },
    );
    rulers.changed = false;
    true
}
