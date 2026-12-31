//! Snap editable vector segments to an eight-connected, one-pixel barrier.
//! The region flood is four-connected. No path or display tile is edited.
use super::*;

impl SampleView<'_> {
    pub(crate) fn use_centerlines(&mut self) -> Option<Vec<u32>> {
        let mut center = Vec::new();
        let mut budget = 16_000_000usize;
        for i in 0..self.page.layer_count() {
            let p = &self.page;
            let Some(drawing) = p.vector(i) else { continue };
            if !p.visible(i) || !drawing.curved_paths.is_empty() {
                // Imported curves with handles have a rendered cache but
                // their node chords do not describe the original curves.
                continue;
            }
            let chain = p.chain(i)?;
            if chain.iter().any(|&j| {
                let l = &p.layers[j];
                l.clip
                    || p.layers[j + 1..]
                        .iter()
                        .find(|next| next.parent == l.parent && next.kind != Kind::Cleanup)
                        .is_some_and(|next| next.clip && !next.hidden)
            }) {
                // Replacing a clipping base by a hairline would also
                // destroy the coverage of all its clipped siblings.
                continue;
            }
            let mut ink = Ink::default();
            let start = center.len();
            let mut incomplete = false;
            let mut point = |x: usize, y: usize| {
                let c = p.pixel(i, x, y);
                if chain.iter().any(|&j| p.mask_at(j, x, y) == 0) {
                    return;
                }
                if c[3] == 0 {
                    incomplete = true;
                    return;
                }
                let (key, n) = at(p.cols(), x, y);
                let dst = &mut ink.edit(key, 0)[4 * n..4 * n + 4];
                if dst[3] == 0 {
                    center.push((y * p.w + x) as u32);
                    dst.copy_from_slice(&c);
                }
            };
            for path in &drawing.paths {
                for pair in path.nodes.windows(2) {
                    segment(
                        pair[0].point,
                        pair[1].point,
                        [p.w, p.h],
                        &mut budget,
                        &mut point,
                    )?;
                }
            }
            // A cache that disagrees with its geometry, a subpixel line
            // or a wide stroke centred beyond the canvas must not lose
            // its only boundary. Keep that layer's original raster.
            if incomplete || ink.is_empty() {
                center.truncate(start);
            } else {
                self.page.to_mut().layers[i].tiles = ink;
            }
        }
        Some(center)
    }
}

/// Evaluate at pixel centres on the dominant axis. Keeping the original
/// fractional endpoints avoids shifting a sloped path when adding a node.
fn segment(
    a: [f32; 2],
    b: [f32; 2],
    size: [usize; 2],
    budget: &mut usize,
    point: &mut impl FnMut(usize, usize),
) -> Option<()> {
    let mut a = a.map(f64::from);
    let mut b = b.map(f64::from);
    let major = usize::from((a[1] - b[1]).abs() > (a[0] - b[0]).abs());
    let minor = 1 - major;
    if a[major] > b[major] {
        std::mem::swap(&mut a, &mut b);
    }
    let lo = (a[major].floor() as i64).max(0);
    let hi = (b[major].floor() as i64).min(size[major] as i64 - 1);
    if lo > hi {
        return Some(());
    }
    *budget = budget.checked_sub((hi - lo + 1) as usize)?;
    let span = b[major] - a[major];
    for end in [a, b] {
        if end[0] >= 0. && end[1] >= 0. && end[0] < size[0] as f64 && end[1] < size[1] as f64 {
            point(end[0] as usize, end[1] as usize);
        }
    }
    for u in lo..=hi {
        let t = if span > 0. {
            ((u as f64 + 0.5 - a[major]) / span).clamp(0., 1.)
        } else {
            0.
        };
        let v = (a[minor] + t * (b[minor] - a[minor])).floor() as i64;
        if (0..size[minor] as i64).contains(&v) {
            if major == 0 {
                point(u as usize, v as usize);
            } else {
                point(v as usize, u as usize);
            }
        }
    }
    Some(())
}
