//! Screen-only drafting marks. These are drawn onto the clipped window DC
//! after the display copy, never onto the bitmap or a document layer.
use super::*;
use crate::view::{Projection, RULER, SCROLL};
mod symmetry;
mod perspective;
#[cfg(test)]
mod tests;

unsafe fn path(dc: HDC, proj: &Projection, pts: &[[f32; 2]], colour: u32, style: PEN_STYLE) {
    let pen = CreatePen(style, 0, cr(colour));
    let old = SelectObject(dc, pen);
    for (i, &p) in pts.iter().enumerate() {
        let (x, y) = proj.project(p);
        if i == 0 {
            MoveToEx(dc, x, y, null_mut());
        } else {
            LineTo(dc, x, y);
        }
    }
    SelectObject(dc, old);
    DeleteObject(pen);
}

unsafe fn axis_line(dc: HDC, proj: &Projection, g: Guide, color: u32, style: PEN_STYLE) {
    if !(0.0..=proj.size[g.axis]).contains(&g.at) {
        return;
    }
    let mut from = [0.; 2];
    let mut to = proj.size;
    from[g.axis] = g.at;
    to[g.axis] = g.at;
    path(dc, proj, &[from, to], color, style)
}

unsafe fn grid(a: &App, dc: HDC, proj: &Projection) {
    let (step, divisions) = a.work.prefs.view.grid_step(proj.scale);
    for (axis, [min, max]) in proj.visible_bounds().into_iter().enumerate() {
        let origin = a.work.view.origin[axis];
        let lo = ((min - origin) / step).ceil() as i32;
        let hi = ((max - origin) / step).floor() as i32;
        for i in lo..=hi {
            let g = Guide {
                axis,
                at: origin + i as f32 * step,
            };
            if i % divisions == 0 {
                axis_line(dc, proj, g, 0xa2afc1, PS_SOLID)
            } else {
                axis_line(dc, proj, g, 0xbac3ce, PS_DOT)
            }
        }
    }
}

unsafe fn crop_marks(a: &App, dc: HDC, proj: &Projection) {
    let [w, h] = proj.size;
    let [trim, inner, safety] = a.work.frame_insets();
    let frame = |v: f32, colour, style| {
        path(
            dc,
            proj,
            &[[v, v], [w - v, v], [w - v, h - v], [v, h - v], [v, v]],
            colour,
            style,
        )
    };
    if a.work.view.trim {
        const MARK: u32 = 0x517ca3;
        frame(trim, MARK, PS_DASH);
        frame(inner, MARK, PS_SOLID);
        // Cut marks are in the bleed and outside the page. Keep their
        // screen lengths legible during the fit-to-window overview.
        let length = 14. / proj.scale;
        let gap = 3. / proj.scale;
        for (x, sx) in [(0., -1.), (w, 1.)] {
            for (y, sy) in [(0., -1.), (h, 1.)] {
                let tx = x - sx * trim;
                let ty = y - sy * trim;
                for (v, u) in [(x, y), (tx, ty)] {
                    path(
                        dc,
                        proj,
                        &[[v, y + sy * gap], [v, y + sy * length]],
                        MARK,
                        PS_SOLID,
                    );
                    path(
                        dc,
                        proj,
                        &[[x + sx * gap, u], [x + sx * length, u]],
                        MARK,
                        PS_SOLID,
                    );
                }
            }
        }
        for i in 0..2 {
            let mut c = [w * 0.5, h * 0.5];
            for (end, sign) in [(0., -1.), (proj.size[i], 1.)] {
                c[i] = end + sign * length * 0.5;
                for j in 0..2 {
                    let (mut start, mut finish) = (c, c);
                    start[j] -= length * 0.4;
                    finish[j] += length * 0.4;
                    path(dc, proj, &[start, finish], MARK, PS_SOLID);
                }
            }
        }
    }
    if a.work.view.safety {
        frame(safety, 0xd95e84, PS_DASH)
    }
}

unsafe fn webtoon(a: &App, dc: HDC, proj: &Projection) {
    let [top, bottom] = a.webtoon_bounds(proj);
    let [w, h] = proj.size;
    if top > 0. || bottom < h {
        // Clip to the two off-frame portions of the page, even on a
        // rotated or flipped canvas. AlphaBlend reads only a 1×1 swatch.
        let saved = SaveDC(dc);
        BeginPath(dc);
        for [t, b] in [[0., top], [bottom, h]] {
            if b > t {
                let pts = [[0., t], [w, t], [w, b], [0., b]].map(|p| {
                    let (x, y) = proj.project(p);
                    POINT { x, y }
                });
                Polygon(dc, pts.as_ptr(), 4);
            }
        }
        EndPath(dc);
        if SelectClipPath(dc, RGN_AND) != 0 {
            let source = CreateCompatibleDC(dc);
            let swatch = CreateCompatibleBitmap(dc, 1, 1);
            let old = SelectObject(source, swatch);
            SetPixel(source, 0, 0, cr(0x141925));
            let r = proj.area;
            GdiAlphaBlend(
                dc,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                source,
                0,
                0,
                1,
                1,
                BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 100,
                    AlphaFormat: 0,
                },
            );
            SelectObject(source, old);
            DeleteObject(swatch);
            DeleteDC(source);
        }
        RestoreDC(dc, saved);
    }
    path(
        dc,
        proj,
        &[[0., top], [w, top], [w, bottom], [0., bottom], [0., top]],
        0x16b89f,
        PS_SOLID,
    );
}

pub(super) unsafe fn marks(a: &App, dc: HDC, proj: &Projection) {
    let aids = &a.work.view;
    if aids.webtoon {
        webtoon(a, dc, proj)
    }
    if aids.grid {
        grid(a, dc, proj)
    }
    if aids.trim || aids.safety {
        crop_marks(a, dc, proj)
    }
    if aids.show_guides {
        for (i, &g) in aids.guides.iter().enumerate() {
            if !matches!(a.drag, Drag::Guide(_, Some(index)) if i == index) {
                axis_line(dc, proj, g, 0x00adcc, PS_SOLID)
            }
        }
    }
    symmetry::draw(a, dc, proj);
    perspective::draw(a, dc, proj);
    if let Some(g) = a.drag_guide() {
        axis_line(dc, proj, g, 0x00445a, PS_DASH);
        if let Some((x, y)) = a.hover {
            let r = rect(x + 12, y + 14, 94, 22);
            let units = if a.work.prefs.view.millimeters {
                "mm"
            } else {
                "px"
            };
            let text = format!(
                "{} {:.1} {units}",
                ["X", "Y"][g.axis],
                (g.at - aids.origin[g.axis]) / a.work.guide_units()
            );
            boxy(dc, r, 0x265b71, 4);
            label(dc, r, &text, WHITE, 12, false, true);
        }
    }
}

pub(super) unsafe fn launcher(a: &App, dc: HDC) {
    let buttons = a.selection_launcher();
    let Some((first, _)) = buttons.first() else {
        return;
    };
    let last = buttons.last().unwrap().0;
    let dark = a.painter();
    let area = rect(
        first.left - 2,
        first.top - 2,
        last.right - first.left + 4,
        first.bottom - first.top + 4,
    );
    boxy(dc, area, if dark { 0x24262a } else { 0x9da7ba }, 5);
    for (r, key) in buttons {
        let hover = a.hover.is_some_and(|(x, y)| hit(r, x, y));
        let bg = match (dark, hover) {
            (true, true) => 0x5c7595,
            (true, false) => 0x424447,
            (false, true) => LITE,
            (false, false) => PAPER,
        };
        let fg = if dark { 0xf1f3f6 } else { TEXT };
        fill(dc, r, bg);
        icon(dc, r, key, fg, bg, (r.right - r.left - 5).clamp(1, 20));
    }
}

/// Use 1/2/5 intervals so even long pages and millimetres get readable labels.
fn ruler_interval(minimum: f32) -> f32 {
    let decade = 10f32.powf(minimum.log10().floor());
    [1., 2., 5., 10.]
        .into_iter()
        .map(|d| d * decade)
        .find(|v| *v >= minimum)
        .unwrap_or(minimum)
}

unsafe fn ruler(a: &App, dc: HDC, proj: &Projection, side: usize, ink: u32, bg: u32) {
    let area = proj.area;
    let r = if side == 0 {
        rect(area.left, area.top - RULER, area.right - area.left, RULER)
    } else {
        rect(area.left - RULER, area.top, RULER, area.bottom - area.top)
    };
    let saved = SaveDC(dc);
    IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
    fill(dc, r, bg);
    let angle = if side == 0 { 0 } else { 900 };
    let font = CreateFontW(
        -11,
        0,
        angle,
        angle,
        400,
        0,
        0,
        0,
        DEFAULT_CHARSET as _,
        0,
        0,
        CLEARTYPE_QUALITY as _,
        0,
        wide("Segoe UI").as_ptr(),
    );
    let old = SelectObject(dc, font);
    SetTextColor(dc, cr(ink));
    let axis = proj.ruler_axis(side);
    let unit = a.work.guide_units();
    let origin = a.work.view.origin[axis];
    let x = area.left as f32;
    let y = area.top as f32;
    let len = [area.right - area.left, area.bottom - area.top][side] as f32;
    let start = (proj.unproject(x, y)[axis] - origin) / unit;
    let point = if side == 0 {
        proj.unproject(x + len, y)
    } else {
        proj.unproject(x, y + len)
    };
    let end = (point[axis] - origin) / unit;
    if start != end {
        let major = ruler_interval((end - start).abs() * 62. / len);
        let step = major / 10.;
        let lo = (start.min(end) / step).ceil() as i32;
        let hi = (start.max(end) / step).floor() as i32;
        for i in lo..=hi {
            let value = i as f32 * step;
            let offset = ((value - start) * len / (end - start)).round() as i32;
            let depth = if i % 10 == 0 {
                10
            } else if i % 5 == 0 {
                6
            } else {
                3
            };
            if side == 0 {
                fill(dc, rect(r.left + offset, r.bottom - depth, 1, depth), ink)
            } else {
                fill(dc, rect(r.right - depth, r.top + offset, depth, 1), ink)
            }
            if i % 10 == 0 {
                let decimals = (-major.log10().floor()).clamp(0., 4.) as usize;
                let number = wide(&format!("{value:.decimals$}"));
                // Keep a partial label from looking like a different value.
                let space = if side == 0 {
                    len as i32 - offset
                } else {
                    offset
                };
                if space < number.len() as i32 * 6 + 3 {
                    continue;
                }
                let (tx, ty) = if side == 0 {
                    (r.left + offset + 3, r.top + 1)
                } else {
                    (r.left + 1, r.top + offset - 3)
                };
                TextOutW(dc, tx, ty, number.as_ptr(), number.len() as i32 - 1);
            }
        }
    }
    SelectObject(dc, old);
    DeleteObject(font);
    RestoreDC(dc, saved);
}

pub(super) unsafe fn rails(a: &App, dc: HDC, proj: &Projection) {
    let area = proj.area;
    let (bg, ink, track, thumb) = if a.painter() {
        (0x383a3d, 0xc4c7cd, 0x303133, 0x727579)
    } else {
        (BAR, MUTED, 0xe0e3eb, 0x9ca5b8)
    };
    let prefs = &a.work.prefs.view;
    if prefs.rulers {
        let corner = rect(area.left - RULER, area.top - RULER, RULER, RULER);
        fill(dc, corner, track);
        label(
            dc,
            corner,
            if prefs.millimeters { "mm" } else { "px" },
            ink,
            10,
            false,
            true,
        );
        for side in 0..2 {
            ruler(a, dc, proj, side, ink, bg);
        }
    }
    if prefs.scrollbars {
        if prefs.rulers {
            fill(dc, rect(area.right, area.top - RULER, SCROLL, RULER), track);
            fill(
                dc,
                rect(area.left - RULER, area.bottom, RULER, SCROLL),
                track,
            );
        }
        for axis in 0..2 {
            let bar = a.scrollbar(proj, axis);
            let active = matches!(a.drag, Drag::Scrollbar(i,..) if i==axis);
            let hot = a.hover.is_some_and(|(x, y)| hit(bar.track, x, y));
            fill(
                dc,
                bar.track,
                if hot {
                    if a.painter() { 0x434c56 } else { 0xd3d9ef }
                } else {
                    track
                },
            );
            let c = if active {
                if a.painter() { 0x75d4e3 } else { 0x544fc9 }
            } else if hot {
                if a.painter() { 0xacc8e8 } else { 0x7885ba }
            } else {
                thumb
            };
            boxy(dc, bar.thumb, c, 6);
        }
        fill(dc, rect(area.right, area.bottom, SCROLL, SCROLL), track);
    }
}
