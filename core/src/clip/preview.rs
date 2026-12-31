use super::{Clip, Snapshot, err};
use crate::{exchange::for_each_changed_pixel, shape_ok, too_large};
use std::io;

/// A CSP preview can contain typography or effects unavailable to either
/// renderer. Change only the footprint of a visible edit in that preview.
pub(super) fn refresh(file: &mut Clip, before: &Snapshot, after: &Snapshot) -> io::Result<()> {
    let Some(mut preview) = file.preview().map_err(err)? else {
        return Ok(());
    };
    let (w, h) = (after.w, after.h);
    let (pw, ph) = (preview.width as usize, preview.height as usize);
    if !shape_ok(pw, ph) {
        return Err(too_large());
    }
    let mut modified = false;
    if (pw, ph) == (w, h) {
        for_each_changed_pixel(before, after, |i, _, rgba| {
            preview.pixels[i * 4..i * 4 + 4].copy_from_slice(&rgba);
            modified = true;
        });
    } else {
        // Downsampled previews can be rounded independently in each axis.
        // A source pixel straddling a boundary contributes to both samples.
        let mut dirty = vec![false; pw * ph];
        for_each_changed_pixel(before, after, |i, _, _| {
            let (x, y) = (i % w, i / w);
            for row in (y * ph / h)..((y + 1) * ph).div_ceil(h) {
                dirty[row * pw + x * pw / w..row * pw + ((x + 1) * pw).div_ceil(w)].fill(true);
            }
            modified = true;
        });
        if modified {
            let (fresh, _, _) = csp_format::render::render_like_preview(file)
                .map_err(err)?
                .ok_or_else(crate::exchange::unsupported)?;
            for (i, yes) in dirty.into_iter().enumerate() {
                if yes {
                    preview.pixels[i * 4..i * 4 + 4]
                        .copy_from_slice(&fresh.pixels[i * 4..i * 4 + 4]);
                }
            }
        }
    }
    if modified {
        file.set_preview(&preview).map_err(err)?;
    }
    Ok(())
}
