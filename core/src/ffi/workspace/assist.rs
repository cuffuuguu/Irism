//! Hand-directed cleanup and flats. The editor stores only tool choices;
//! all persistent ink, influence, divider and colour hints belong to Engine.
use super::Session;
use crate::*;

pub(super) struct Settings {
    diameter: u16,
    local_strength: u8,
    erase: bool,
    mode: u8,
    show: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            diameter: 8,
            local_strength: 65,
            erase: false,
            mode: 0,
            show: true,
        }
    }
}

pub(super) fn info(s: &Session, field: u32) -> u32 {
    let p = s.engine.doc();
    let i = p.active();
    let effect = p.cleanup_index(i).and_then(|k| p.info(k));
    let flats = p.flat_data(i);
    let options = &s.workspace.assist;
    match field {
        370 => effect.is_some() as u32,
        372 => effect.map_or(50, |l| (u32::from(l.strength) * 100 + 127) / 255),
        373 => effect.is_some_and(|l| !l.hidden) as u32,
        379 => options.diameter.into(),
        380 => flats.is_some() as u32,
        381 if flats.is_some() => p.flat_source(i).map_or(0, |k| k as u32 + 1),
        382 => flats.map_or(3, |d| d.gap.into()),
        383 => flats.map_or(2, |d| d.fringe.into()),
        385 => options.erase as u32,
        386 => options.mode.into(),
        391 => options.show as u32,
        392 => options.local_strength.into(),
        393 => s.engine.can_cleanup_brush() as u32,
        _ => 0,
    }
}

fn fillable(e: &Engine) -> bool {
    let p = e.doc();
    let i = p.active();
    e.target() == Target::Pixels
        && p.flat_data(i).is_some()
        && p.editable(i)
        && !p.current().alpha_lock
        && p.flat_source(i)
            .is_some_and(|j| p.flat_reference_has_ink(j))
}

pub(super) fn action(s: &mut Session, op: u32, arg: i32, _text: &str) -> bool {
    let e = &mut s.engine;
    if e.is_drawing() || e.quick_mask() {
        return false;
    }
    let options = &mut s.workspace.assist;
    let i = e.doc().active();
    let effect = e.doc().cleanup_index(i);
    let flats = e.doc().flat_data(i);
    match op {
        370..=372 if (0..=100).contains(&arg) => {
            let local = op == 371;
            let strength = crate::cleanup::cleanup_percent(arg as f32, local && effect.is_some());
            if op == 372 {
                e.set_cleanup_strength(strength)
            } else if local && effect.is_some() {
                e.set_cleanup_influence(strength)
            } else {
                e.add_cleanup("清稿", local, strength)
            }
        }
        373 => e.toggle_cleanup(),
        374 => effect.is_some_and(|k| k != 0 && e.select(k - 1)),
        375 => e.next_cleanup_pass("清稿副本"),
        376 => e.set_cleanup_influence(0),
        377 => e.set_cleanup_influence(CLEANUP_NEUTRAL),
        378 => e.select_uncertain_lines(),
        379 if (1..=256).contains(&arg) => {
            options.diameter = arg as u16;
            true
        }
        380 => flats.is_none() && e.doc().flat_reference_has_ink(i) && e.add_flats("底色"),
        381 if flats.is_some() => e.doc().flat_source(i).is_some_and(|k| e.select(k)),
        382 | 383 => {
            let (Some(cfg), Ok(n)) = (flats, u8::try_from(arg)) else {
                return false;
            };
            let (gap, fringe) = if op == 382 {
                (n, cfg.fringe)
            } else {
                (cfg.gap, n)
            };
            e.flat_settings(gap, fringe)
        }
        384 => e.clear_dividers(),
        385 if (0..=1).contains(&arg) => {
            options.erase = arg != 0;
            true
        }
        386 if (0..=3).contains(&arg) => {
            options.mode = arg as u8;
            true
        }
        387 => fillable(e) && e.apply_flat_hints(),
        388 => e.clear_flat_hints(false),
        389 if fillable(e) => {
            let [r, g, b] = super::rgb(s.wheel.value(0));
            e.flat_enclose_selection([r, g, b, 255])
        }
        390 if arg >= 0
            && (arg as usize) < e.doc().layer_count()
            && e.doc().flat_reference_has_ink(arg as usize) =>
        {
            let Some(id) = e.doc().info(arg as usize).map(|l| l.id) else {
                return false;
            };
            e.set_flat_source(id)
        }
        391 if (0..=1).contains(&arg) => {
            options.show = arg != 0;
            e.invalidate();
            true
        }
        392 if (1..=100).contains(&arg) => {
            options.local_strength = arg as u8;
            true
        }
        _ => false,
    }
}

pub(super) fn gesture(s: &mut Session, tool: u32, points: &[[f32; 2]], rgb: Rgb) -> bool {
    let e = &mut s.engine;
    if e.is_drawing() || e.quick_mask() || !crate::flats::path_valid(points) {
        return false;
    }
    let options = &s.workspace.assist;
    let layer = e.doc().active();
    if tool == 25 && e.target() == Target::Pixels {
        return e.cleanup_brush(points, options.diameter.into(), options.local_strength);
    }
    if tool == 28 {
        if !fillable(e) {
            return false;
        }
        let [r, g, b] = rgb;
        let colour = [r, g, b, 255];
        return match options.mode {
            0 => e.flat_drag(points, colour),
            1 => e.flat_enclose(points, colour),
            2 => e.add_flat_hint(points, colour),
            3 => e.add_flat_hint(points, [0; 4]),
            _ => false,
        };
    }
    let (row, channel, erase) = match tool {
        // Only legacy cleanup layers have an editable influence map.
        25 | 26 if e.target() == Target::Influence => {
            let Some(row) = e.doc().cleanup_index(layer) else {
                return false;
            };
            (row, Target::Influence, tool == 26)
        }
        27 if e.doc().flat_data(layer).is_some() => (layer, Target::Divider, options.erase),
        _ => return false,
    };
    if !e.doc().editable(row) || e.target() == Target::Mask {
        return false;
    }
    // Reject pathological jumps before changing the active layer. Bound the
    // brush work as well as the number of input points: a small array can
    // still zig-zag across a giant canvas thousands of times.
    let (w, h) = (e.doc().width() as f32, e.doc().height() as f32);
    if points
        .iter()
        .any(|&[x, y]| x < -w || y < -h || x > 2. * w || y > 2. * h)
    {
        return false;
    }
    let length: f64 = points
        .windows(2)
        .map(|pair| {
            let [x, y] = pair[0];
            f64::from((x - pair[1][0]).hypot(y - pair[1][1]))
        })
        .sum();
    if length * f64::from(options.diameter.max(8)) > 32_000_000. {
        return false;
    }
    let prior = e.target();
    if row != layer && !e.select(row) {
        return false;
    }
    let brush = Brush {
        diameter: options.diameter.into(),
        opacity: 255,
        rgb,
        tip: if erase { Tip::Eraser } else { Tip::Ink },
    };
    let sample = |[x, y]: [f32; 2]| Sample::new(x, y, 1.);
    let ok = if e.set_target(channel) && e.begin(brush, sample(points[0])) {
        for p in points.iter().skip(1) {
            e.push(sample(*p));
            if e.limit_hit {
                break;
            }
        }
        e.end()
    } else {
        false
    };
    // The next ordinary brush must not remain a divider. Never leave the
    // artist on a different layer if an influence stroke was rejected.
    if row == layer || !ok {
        if row != layer {
            e.select(layer);
        }
        e.set_target(prior);
    }
    ok
}

/// Separate straight RGBA view. It is never sampled by the bucket, the
/// eyedropper or the file writer. Empty guides need no per-pixel scan.
pub(super) fn overlay(s: &Session, out: &mut [u8]) -> bool {
    let p = s.engine.doc();
    let (w, h, i) = (p.width(), p.height(), p.active());
    let Some(out) = out.get_mut(..w * h * 4) else {
        return false;
    };
    out.fill(0);
    if !s.workspace.assist.show || !p.visible(i) || s.engine.quick_mask() {
        return false;
    }
    let Some(flats) = p.flat_data(i) else {
        return false;
    };
    let mut painted = false;
    let cols = p.cols();
    for (&key, tile) in p.layers[i].divider.iter() {
        let left = key as usize % cols * SIDE;
        let top = key as usize / cols * SIDE;
        for (j, &v) in tile.iter().enumerate() {
            if v == 0 {
                continue;
            }
            let (x, y) = (left + j % SIDE, top + j / SIDE);
            if x >= w || y >= h {
                continue;
            }
            let offset = (y * w + x) * 4;
            out[offset..offset + 4].copy_from_slice(&[247, 24, 158, mul(v, 225)]);
            painted = true;
        }
    }
    // Bound work across all imported hints, including malformed or very
    // long trajectories. Remote points must never wrap to another row.
    let mut budget = 1_000_000usize;
    for hint in &flats.hints {
        let [r, g, b, a] = hint.color;
        let display = s.wheel.space.to_display([r, g, b]);
        let Some(mut previous) = hint.path.first().copied() else {
            continue;
        };
        for &[x, y] in &hint.path {
            let dx = x - previous[0];
            let dy = y - previous[1];
            let steps = dx.abs().max(dy.abs()).ceil().max(1.) as usize;
            if steps > budget {
                return painted;
            }
            budget -= steps;
            for k in 1..=steps {
                let t = k as f32 / steps as f32;
                let (u, v) = (
                    (previous[0] + dx * t).floor() as i32,
                    (previous[1] + dy * t).floor() as i32,
                );
                for oy in -2i32..=2 {
                    for ox in -2i32..=2 {
                        let d = ox * ox + oy * oy;
                        if d > 5 {
                            continue;
                        }
                        let (x, y) = ((u + ox) as usize, (v + oy) as usize);
                        if x >= w || y >= h {
                            continue;
                        }
                        let offset = (y * w + x) * 4;
                        let [r, g, b] = if a == 0 {
                            if ((x >> 1) ^ (y >> 1)) & 1 == 0 {
                                [40; 3]
                            } else {
                                [250; 3]
                            }
                        } else if d > 2 {
                            if out[offset + 3] == 255 {
                                continue;
                            }
                            if grey(display) > 128 {
                                [16; 3]
                            } else {
                                [255; 3]
                            }
                        } else {
                            display
                        };
                        out[offset..offset + 4].copy_from_slice(&[
                            r,
                            g,
                            b,
                            if d > 2 { 210 } else { 255 },
                        ]);
                        painted = true;
                    }
                }
            }
            previous = [x, y];
        }
    }
    painted
}
