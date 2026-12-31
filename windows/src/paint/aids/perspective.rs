//! Guides live only on the display DC. Clip infinite lines in document space
//! before projecting: the vanishing point itself may be far off the page.
use super::*;

fn clip(a: [f32; 2], b: [f32; 2], size: [f32; 2]) -> Option<[[f32; 2]; 2]> {
    let (mut lo, mut hi) = (f64::NEG_INFINITY, f64::INFINITY);
    let start = a.map(f64::from);
    let d = [b[0] as f64 - start[0], b[1] as f64 - start[1]];
    if d == [0.; 2] {
        return None;
    }
    for i in 0..2 {
        if d[i] == 0. {
            if !(0.0..=size[i]).contains(&a[i]) {
                return None;
            }
            continue;
        }
        let s = -start[i] / d[i];
        let t = (size[i] as f64 - start[i]) / d[i];
        lo = lo.max(s.min(t));
        hi = hi.min(s.max(t));
    }
    (hi > lo).then(|| [lo, hi].map(|t| std::array::from_fn(|i| (start[i] + d[i] * t) as f32)))
}

// Sample all four page edges. A single fan aimed at the opposite edge
// misses the top and bottom sectors when A is near the middle of the paper.
fn rays(vp: [f32; 2], size: [f32; 2]) -> Vec<[[f32; 2]; 2]> {
    let mut lines: Vec<[[f32; 2]; 2]> = Vec::with_capacity(12);
    for edge in 0..4 {
        for t in [0., 0.25, 0.75] {
            let uv = match edge {
                0 => [t, 0.],
                1 => [1., t],
                2 => [1. - t, 1.],
                _ => [0., 1. - t],
            };
            let p = [size[0] * uv[0], size[1] * uv[1]];
            if vp[0] == p[0] || vp[1] == p[1] {
                continue;
            }
            let Some(segment) = clip(vp, p, size) else {
                continue;
            };
            // Opposing anchors coincide through a centred vanishing point.
            let near = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < 0.001;
            if !lines.iter().any(|[a, b]| {
                near(*a, segment[0]) && near(*b, segment[1])
                    || near(*b, segment[0]) && near(*a, segment[1])
            }) {
                lines.push(segment);
            }
        }
    }
    lines
}

pub(super) unsafe fn draw(a: &App, dc: HDC, proj: &Projection) {
    use crate::view::RulerHandle;
    let ruler = a.work.effective_ruler();
    if !ruler.visible {
        return;
    }
    let colors = if ruler.enabled && a.work.view.snap_enabled {
        [0x1788b9, 0xc76626, 0x9165c5]
    } else {
        [0x73818c; 3]
    };
    let active = ruler.axis();
    let size = proj.size;
    if ruler.mode == PerspectiveMode::One {
        let vp = ruler.handle(size, 0);
        let color = |i| {
            if ruler.auto || active == i {
                colors[i]
            } else {
                0x87969c
            }
        };
        for ray in rays(vp, size) {
            path(dc, proj, &ray, color(0), PS_DOT);
        }
        for i in 1..=2 {
            if let AxisTarget::Parallel(d) = ruler.target(size, i)
                && let Some(segment) = clip(vp, [vp[0] + d[0], vp[1] + d[1]], size)
            {
                path(dc, proj, &segment, color(i), PS_DASH);
            }
        }
        // Extend the snapped stroke on screen. Leave the ink between the
        // pen-down and the current contact unobscured.
        if let Some(end) = a.work.perspective_contact()
            && let Some((_, start, _, _)) = a.work.gesture()
            && let Some([entry, exit]) = clip(start, end, size)
        {
            for (p, edge) in [(start, entry), (end, exit)] {
                if (0.0..=size[0]).contains(&p[0]) && (0.0..=size[1]).contains(&p[1]) {
                    path(dc, proj, &[p, edge], 0x188e94, PS_DASH);
                }
            }
        }
    } else if ruler.mode == PerspectiveMode::Fisheye {
        let lens = ruler.lens(size);
        let circle: Vec<_> = (0..=256)
            .map(|j| {
                let (s, c) = (j as f32 * std::f32::consts::TAU / 256.).sin_cos();
                [
                    lens.center[0] + lens.radius * c,
                    lens.center[1] + lens.radius * s,
                ]
            })
            .collect();
        path(dc, proj, &circle, 0x567981, PS_SOLID);
        for (i, &colour) in colors.iter().enumerate() {
            for (j, curve) in ruler.fisheye_guides(size, i).iter().enumerate() {
                if !ruler.auto && active != i && j % 2 != 0 {
                    continue;
                }
                path(dc, proj, curve, colour, PS_DOT);
            }
        }
    } else {
        let h = match (ruler.target(size, 0), ruler.target(size, 1)) {
            (AxisTarget::Point(p), AxisTarget::Point(q)) => clip(p, q, size),
            (AxisTarget::Parallel(d), AxisTarget::Point(p))
            | (AxisTarget::Point(p), AxisTarget::Parallel(d)) => {
                clip(p, [p[0] + d[0] * 1024., p[1] + d[1] * 1024.], size)
            }
            _ => None,
        };
        if let Some(guide) = h {
            path(dc, proj, &guide, 0x51727f, PS_DASH);
        }
        for (i, &colour) in colors.iter().enumerate().take(ruler.count()) {
            let vp = ruler.target(size, i);
            let p = ruler.handle(size, i);
            let center = [size[0] * 0.5, size[1] * 0.5];
            let direction = match vp {
                AxisTarget::Parallel(d) => d,
                _ => [p[0] - center[0], p[1] - center[1]],
            };
            let horizontal = direction[0].abs() >= direction[1].abs();
            for j in 0..=6 {
                if !ruler.auto && i != active && j % 2 != 0 {
                    continue;
                }
                let mut q = [0.; 2];
                let axis = usize::from(!horizontal);
                q[axis] = if direction[axis] < 0. { size[axis] } else { 0. };
                q[1 - axis] = size[1 - axis] * j as f32 / 6.;
                let other = match vp {
                    AxisTarget::Point(v) => v,
                    AxisTarget::Parallel(d) => [q[0] + 1024. * d[0], q[1] + 1024. * d[1]],
                };
                if let Some(segment) = clip(q, other, size) {
                    path(dc, proj, &segment, colour, PS_DOT);
                }
            }
        }
    }
    // Keep the selected axis last so overlapping markers stay legible.
    let mut handles = a.ruler_handles();
    handles.sort_by_key(|(k, _)| *k == RulerHandle::Axis(active));
    for (k, q) in handles {
        let (x, y) = proj.project(q);
        if !hit(proj.area, x, y) {
            continue;
        }
        let (glyph, fill, selected) = match k {
            RulerHandle::Center => ("+", 0x37434c, false),
            RulerHandle::Radius => ("R", 0x37434c, false),
            RulerHandle::Axis(i) => (["A", "B", "C"][i], colors[i], ruler.auto || i == active),
        };
        boxy(dc, rect(x - 10, y - 10, 21, 21), WHITE, 20);
        let badge = rect(x - 9, y - 9, 19, 19);
        boxy(dc, badge, fill, 18);
        label(dc, badge, glyph, WHITE, 12, true, true);
        if selected {
            ring(dc, rect(x - 12, y - 12, 25, 25), fill, 1);
        }
    }
}
