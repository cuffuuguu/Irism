//! Explicit user-directed raster corrections. No automatic line completion.
use super::*;
use glam::Vec2;
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineRepair {
    Trim,
    Push,
    Thicken,
    Thin,
}
pub(super) fn blend_pixel(a: Rgba, b: Rgba, t: u8) -> Rgba {
    if t == 0 {
        return a;
    }
    if t == 255 {
        return b;
    }
    let aa = a[3] as u32 * (255 - t as u32);
    let bb = b[3] as u32 * t as u32;
    let sum = aa + bb;
    if sum < 128 {
        return [0; 4];
    }
    let mut out = [0; 4];
    out[3] = ((sum + 127) / 255) as u8;
    for j in 0..3 {
        out[j] = ((aa * a[j] as u32 + bb * b[j] as u32 + sum / 2) / sum) as u8;
    }
    out
}
fn sample(src: &Ink, cols: usize, w: usize, h: usize, q: Vec2) -> Rgba {
    let x = q.x.floor() as i32;
    let y = q.y.floor() as i32;
    let read = |x: i32, y: i32| {
        if x < 0 || y < 0 || x as usize >= w || y as usize >= h {
            [0; 4]
        } else {
            src.read(cols, x as usize, y as usize, 0)
        }
    };
    let u = ((q.x - x as f32) * 255.).round() as u8;
    let v = ((q.y - y as f32) * 255.).round() as u8;
    let a = blend_pixel(read(x, y), read(x + 1, y), u);
    let b = blend_pixel(read(x, y + 1), read(x + 1, y + 1), u);
    blend_pixel(a, b, v)
}
fn change_width(p: &Page, source: usize, x: usize, y: usize, wider: bool) -> Rgba {
    let mut pixels = [[0; 4]; 9];
    for (j, pix) in pixels.iter_mut().enumerate() {
        let u = (x + j % 3).saturating_sub(1).min(p.w - 1);
        let v = (y + j / 3).saturating_sub(1).min(p.h - 1);
        *pix = p.pixel(source, u, v);
    }
    let scan = pixels.iter().all(|c| c[3] == 255);
    let weight = |c: Rgba| {
        if scan {
            255 - grey([c[0], c[1], c[2]])
        } else {
            c[3]
        }
    };
    let initial = pixels[4];
    let mut best = initial;
    for (i, pix) in pixels.iter().enumerate() {
        let c = if i % 2 == 0 {
            blend_pixel(initial, *pix, 180)
        } else {
            *pix
        };
        if wider && weight(c) > weight(best) || !wider && weight(c) < weight(best) {
            best = c;
        }
    }
    if wider && best != initial {
        // A maximum filter can close a one-pixel eye highlight or fuse
        // two lashes. Both banks can grow in the same pass, so also check
        // for ink two samples away. Use the unedited source on both sides.
        let light = weight(initial);
        let threshold = light + (weight(best) - light).div_ceil(2).min(24);
        for (j, &ink) in pixels.iter().enumerate() {
            if weight(ink) < threshold {
                continue;
            }
            if weight(pixels[8 - j]) >= threshold {
                return initial;
            }
            let u = x as isize + 2 * (1 - (j % 3) as isize);
            let v = y as isize + 2 * (1 - (j / 3) as isize);
            if (0..p.w as isize).contains(&u) && (0..p.h as isize).contains(&v) {
                let across = p.pixel(source, u as usize, v as usize);
                if (!scan || across[3] == 255) && weight(across) >= threshold {
                    return initial;
                }
            }
        }
    }
    if !wider && best != initial {
        // A minimum filter erodes both sides in the same pass. Keep the
        // remaining core if the projected width is only one or two pixels
        // along any normal. The midpoint follows local contrast, including
        // weak pencil on a tinted opaque scan, rather than a fixed alpha.
        let light = pixels.iter().map(|&c| weight(c)).min().unwrap();
        let threshold = light + (weight(initial) - light).div_ceil(2);
        for (j, &outside) in pixels.iter().enumerate() {
            if weight(outside) >= threshold {
                continue;
            }
            if weight(pixels[8 - j]) < threshold {
                return initial;
            }
            let dx = 2 * ((j % 3) as isize - 1);
            let dy = 2 * ((j / 3) as isize - 1);
            let u = x as isize - dx;
            let v = y as isize - dy;
            // Clamping the look-ahead would count the edge pixel twice.
            if !(0..p.w as isize).contains(&u) || !(0..p.h as isize).contains(&v) {
                return initial;
            }
            let inside = p.pixel(source, u as usize, v as usize);
            if scan && inside[3] != 255 || weight(inside) < threshold {
                return initial;
            }
            // Ink immediately beyond the light neighbour marks a narrow
            // break. Eroding its two banks would lengthen the gap by two
            // pixels each pass even when the line itself is wide.
            let u = x as isize + dx;
            let v = y as isize + dy;
            if (0..p.w as isize).contains(&u) && (0..p.h as isize).contains(&v) {
                let beyond = p.pixel(source, u as usize, v as usize);
                if (!scan || beyond[3] == 255) && weight(beyond) >= threshold {
                    return initial;
                }
            }
        }
    }
    best
}
fn neighbors(i: usize, w: usize) -> [usize; 8] {
    [
        i - w,
        i - w + 1,
        i + 1,
        i + w + 1,
        i + w,
        i + w - 1,
        i - 1,
        i - w - 1,
    ]
}
fn turns(n: [u8; 8]) -> usize {
    (0..8).filter(|&i| n[i] == 0 && n[(i + 1) % 8] != 0).count()
}
/// Topology-preserving two-phase thinning (Zhang–Suen). A blank border
/// makes every nonempty pixel's 8-neighbourhood addressable.
fn skeletonize(s: &mut [u8], w: usize, h: usize) -> bool {
    let mut erase = vec![];
    for _ in 0..48 {
        let mut changed = false;
        for pass in 0..2 {
            for y in 1..h - 1 {
                for x in 1..w - 1 {
                    let i = y * w + x;
                    if s[i] == 0 {
                        continue;
                    }
                    let n = neighbors(i, w).map(|q| s[q]);
                    if !(2..=6).contains(&n.iter().sum::<u8>()) || turns(n) != 1 {
                        continue;
                    }
                    let [north, east, south, west] = [n[0], n[2], n[4], n[6]];
                    let test = if pass == 0 {
                        north * east * south + east * south * west
                    } else {
                        north * east * west + north * south * west
                    };
                    if test == 0 {
                        erase.push(i);
                    }
                }
            }
            changed |= !erase.is_empty();
            for i in erase.drain(..) {
                s[i] = 0;
            }
        }
        if !changed {
            return true;
        }
    }
    false
}
fn trim(p: &Page, layer: usize, cx: usize, cy: usize) -> Option<(Matte, bool)> {
    const REACH: usize = 384;
    let x0 = cx.saturating_sub(REACH);
    let y0 = cy.saturating_sub(REACH);
    let x1 = (cx + REACH + 1).min(p.w);
    let y1 = (cy + REACH + 1).min(p.h);
    let w = x1 - x0 + 2;
    let h = y1 - y0 + 2;
    let px = cx - x0 + 1;
    let py = cy - y0 + 1;
    let mut alpha = vec![0; w * h];
    let mut density = vec![0; w * h];
    let mut paper = false;
    let mut transparent = false;
    for y in y0..y1 {
        for x in x0..x1 {
            let [r, g, b, a] = p.pixel(layer, x, y);
            let i = (y - y0 + 1) * w + x - x0 + 1;
            alpha[i] = a;
            density[i] = mul(a, 255 - grey([r, g, b]));
            if x.abs_diff(cx) <= 24 && y.abs_diff(cy) <= 24 {
                paper |= a == 255 && density[i] < 10;
                transparent |= a < 245;
            }
        }
    }
    let scan = paper && !transparent;
    let signal = if scan { density } else { alpha };
    let mut skeleton: Vec<_> = signal.iter().map(|&a| u8::from(a >= 52)).collect();
    if !skeletonize(&mut skeleton, w, h) {
        return None;
    }
    let mut joints = vec![false; w * h];
    let mut nearest = None;
    let mut distance = 17 * 17;
    for (i, &v) in skeleton.iter().enumerate() {
        if v == 0 {
            continue;
        }
        let n = neighbors(i, w);
        if turns(n.map(|j| skeleton[j])) >= 3 {
            joints[i] = true;
            for j in n {
                joints[j] = true;
            }
        }
        let d = (px.abs_diff(i % w)).pow(2) + (py.abs_diff(i / w)).pow(2);
        if d < distance {
            nearest = Some(i);
            distance = d;
        }
    }
    let seed = nearest?;
    if joints[seed] || !joints.iter().any(|&v| v) {
        return None;
    }
    let mut branch = vec![false; w * h];
    branch[seed] = true;
    let mut queue = VecDeque::from([seed]);
    let mut crosses = false;
    while let Some(i) = queue.pop_front() {
        let (x, y) = (i % w, i / w);
        if x <= 2 && x0 > 0 || y <= 2 && y0 > 0 || x >= w - 3 && x1 < p.w || y >= h - 3 && y1 < p.h
        {
            // A branch running outside this bounded window is ambiguous.
            return None;
        }
        for j in neighbors(i, w) {
            if skeleton[j] == 0 || branch[j] {
                continue;
            }
            if joints[j] {
                crosses = true;
                continue;
            }
            branch[j] = true;
            queue.push_back(j);
        }
    }
    if !crosses {
        return None;
    }
    // Expand ownership from all centre lines simultaneously. Protected
    // branches win ties so the other stroke keeps the crossing pixels.
    let mut owned = vec![false; w * h];
    for selected in [false, true] {
        for (i, &v) in skeleton.iter().enumerate() {
            if v != 0 && branch[i] == selected {
                owned[i] = true;
                queue.push_back(i);
            }
        }
    }
    let mut mask = Matte::default();
    while let Some(i) = queue.pop_front() {
        if branch[i] {
            mask.set(p.cols(), x0 + i % w - 1, y0 + i / w - 1, [255], 0);
        }
        for j in neighbors(i, w) {
            if owned[j] || signal[j] == 0 {
                continue;
            }
            owned[j] = true;
            branch[j] = branch[i];
            queue.push_back(j);
        }
    }
    Some((mask, scan))
}

impl Engine {
    /// Trim removes the pointed branch up to the first intersection. Push
    /// inverse-warps a circular neighbourhood along the user's drag. Width
    /// edits reuse the normal pressure-sensitive brush as a coverage mask.
    pub fn repair_line(&mut self, tool: LineRepair, path: &[Sample], diameter: f32) -> bool {
        let Some(&first) = path.first() else {
            return false;
        };
        let Some(&last) = path.last() else {
            return false;
        };
        let d = self.doc();
        if self.is_drawing()
            || d.current().kind != Kind::Paint
            || !d.editable(d.active)
            || d.current().alpha_lock
            || self.target != Target::Pixels
            || path.len() > MAX_POINTS
            || !path.iter().all(Sample::valid)
            || !(0.1..=2048.).contains(&diameter)
            || first.x < 0.
            || first.y < 0.
            || first.x >= d.w as f32
            || first.y >= d.h as f32
        {
            return false;
        }
        let selection = self.selection.clone();
        let mut mask = Matte::default();
        let mut scan = false;
        let center = Vec2::new(last.x, last.y);
        let delta = center - Vec2::new(first.x, first.y);
        let radius = (diameter * 0.5).max(delta.length() * 2.25).max(4.);
        match tool {
            LineRepair::Trim => {
                let Some((m, opaque)) = trim(d, d.active, first.x as usize, first.y as usize)
                else {
                    return false;
                };
                mask = m;
                scan = opaque;
            }
            LineRepair::Push => {
                if delta.length() < 0.1 || radius > 1024. {
                    return false;
                }
                let x0 = (center.x - radius) as usize;
                let x1 = ((center.x + radius).ceil() as usize).min(d.w);
                let y0 = (center.y - radius) as usize;
                let y1 = ((center.y + radius).ceil() as usize).min(d.h);
                for y in y0..y1 {
                    for x in x0..x1 {
                        let at = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                        let t = (1. - (at - center).length_squared() / radius.powi(2)).max(0.);
                        let v = (255. * t * t).round() as u8;
                        if v > 0 {
                            mask.set(d.cols(), x, y, [v], 0);
                        }
                    }
                }
            }
            LineRepair::Thicken | LineRepair::Thin => {
                let Some(mut scratch) = Engine::new(d.w, d.h, 1) else {
                    return false;
                };
                let ink = Brush {
                    diameter,
                    ..Brush::default()
                };
                let dynamics = Dynamics {
                    hardness: 0.6,
                    opacity_pressure: 0.7,
                    ..Dynamics::default()
                };
                if !scratch.begin_with(ink, dynamics, first) {
                    return false;
                }
                for &pt in &path[1..] {
                    scratch.push(pt);
                }
                if !scratch.end() {
                    return false;
                }
                for (&k, t) in scratch.doc().layers[0].tiles.iter() {
                    let coverage = mask.edit(k, 0);
                    for (c, pix) in coverage.iter_mut().zip(t.as_chunks::<4>().0) {
                        *c = pix[3];
                    }
                }
            }
        }
        self.edit(|d| {
            let (cols, layer) = (d.cols(), d.active);
            let src = &d.layers[layer].tiles;
            let mut next = src.clone();
            let mut changed = false;
            for (&k, t) in mask.iter() {
                let x0 = k as usize % cols * SIDE;
                let y0 = k as usize / cols * SIDE;
                for (i, &v) in t.iter().enumerate() {
                    if v == 0 {
                        continue;
                    }
                    let (x, y) = (x0 + i % SIDE, y0 + i / SIDE);
                    let sel = selection.as_ref().map_or(255, |s| s.sample(x, y));
                    if sel == 0 {
                        continue;
                    }
                    let old = src.read(cols, x, y, 0);
                    let new = match tool {
                        LineRepair::Trim => {
                            if scan {
                                [255; 4]
                            } else {
                                [0; 4]
                            }
                        }
                        LineRepair::Push => sample(
                            src,
                            cols,
                            d.w,
                            d.h,
                            Vec2::new(x as f32, y as f32) - delta * (v as f32 / 255.),
                        ),
                        _ => blend_pixel(
                            old,
                            change_width(d, layer, x, y, tool == LineRepair::Thicken),
                            v,
                        ),
                    };
                    let pixel = blend_pixel(old, new, sel);
                    if pixel != old {
                        next.set(cols, x, y, pixel, 0);
                        changed = true;
                    }
                }
                next.compact(k, 0);
            }
            if changed {
                d.layers[layer].tiles = next;
            }
            changed
        })
    }
}
