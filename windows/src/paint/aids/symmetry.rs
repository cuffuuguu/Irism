//! Draw the ruler and transformed shape previews only on the window DC.
use super::*;

const AXIS: u32 = 0x9262cf;
const GRIP: u32 = 0x663eab;

fn end(center: [f32; 2], direction: [f32; 2], size: [f32; 2]) -> [f32; 2] {
    let mut t = f32::INFINITY;
    for axis in 0..2 {
        let d = direction[axis];
        if d.abs() > 1e-6 {
            let edge = if d > 0. { size[axis] } else { 0. };
            t = t.min((edge - center[axis]) / d)
        }
    }
    std::array::from_fn(|i| (center[i] + t * direction[i]).clamp(0., size[i]))
}

unsafe fn shape_preview(a: &App, dc: HDC, proj: &Projection, ruler: Symmetry) {
    let Some((tool, start, end, _)) = a.work.gesture() else {
        return;
    };
    let [x, y] = start;
    let [u, v] = end;
    let points: Vec<_> = match tool {
        Tool::Line => vec![start, end],
        Tool::Box => vec![start, [u, y], end, [x, v], start],
        Tool::Oval => (0..=96)
            .map(|i| {
                let (s, c) = (std::f32::consts::TAU * i as f32 / 96.).sin_cos();
                [x + (u - x) * (1. + c) * 0.5, y + (v - y) * (1. + s) * 0.5]
            })
            .collect(),
        _ => return,
    };
    let (width, color) = if tool == Tool::Line {
        (
            (a.work.brush.diameter * proj.scale).round().clamp(1., 32.) as i32,
            hex(a.work.brush.rgb),
        )
    } else {
        (2, GRIP)
    };
    let pen = CreatePen(PS_SOLID, width, cr(color));
    let old = SelectObject(dc, pen);
    for m in ruler.copies(proj.size) {
        for (i, &p) in points.iter().enumerate() {
            let (x, y) = proj.project(m.point(p));
            if i == 0 {
                MoveToEx(dc, x, y, null_mut());
            } else {
                LineTo(dc, x, y);
            }
        }
    }
    SelectObject(dc, old);
    DeleteObject(pen);
}

pub(super) unsafe fn draw(a: &App, dc: HDC, proj: &Projection) {
    let ruler = a.work.view.symmetry;
    if !ruler.enabled {
        return;
    }
    shape_preview(a, dc, proj, ruler);
    if !ruler.show_axes {
        return;
    }
    let center = ruler.origin(proj.size);
    let n = ruler.count();
    for i in 0..n {
        let (s, c) = (ruler.angle + i as f32 * 360. / n as f32)
            .to_radians()
            .sin_cos();
        let tip = end(center, [c, s], proj.size);
        let style = if ruler.mode == SymmetryMode::Radial && i > 0 {
            PS_DOT
        } else {
            PS_DASH
        };
        path(dc, proj, &[center, tip], AXIS, style)
    }
    let [(x, y), (u, v)] = a.symmetry_handles(proj);
    ring(dc, rect(x - 6, y - 6, 13, 13), WHITE, 3);
    ring(dc, rect(x - 6, y - 6, 13, 13), GRIP, 1);
    fill(dc, rect(x - 1, y - 1, 3, 3), GRIP);
    let diamond = [
        POINT { x: u, y: v - 5 },
        POINT { x: u + 5, y: v },
        POINT { x: u, y: v + 5 },
        POINT { x: u - 5, y: v },
    ];
    let brush = CreateSolidBrush(cr(GRIP));
    let old = SelectObject(dc, brush);
    let prev = SelectObject(dc, GetStockObject(WHITE_PEN));
    Polygon(dc, diamond.as_ptr(), 4);
    SelectObject(dc, prev);
    SelectObject(dc, old);
    DeleteObject(brush);
    if matches!(a.drag, Drag::Axis(_))
        && let Some((x, y)) = a.hover
    {
        let r = proj.area;
        let left = (x + 14).clamp(r.left, (r.right - 176).max(r.left));
        let top = (y + 14).clamp(r.top, (r.bottom - 25).max(r.top));
        let tag = rect(left, top, 174, 23);
        boxy(dc, tag, GRIP, 5);
        label(
            dc,
            tag,
            &format!(
                "{:.1}, {:.1} px   {:.1}°",
                center[0], center[1], ruler.angle
            ),
            WHITE,
            12,
            false,
            true,
        );
    }
}

#[cfg(test)]
#[test]
fn native_symmetry_guides_are_only_in_the_display_dc() {
    let mut a = App::init(std::env::temp_dir().join(format!("irism-axes-{}", blank().doc().id())));
    a.work = Studio::new(Engine::new(200, 200, 1).unwrap());
    a.screen.resize(200 * 200 * 4, 255);
    let before = a.work.doc().encode();
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = a.w;
    info.bmiHeader.biHeight = -a.h;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        let mut bits = null_mut();
        let image = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        assert!(!dc.is_null() && !image.is_null());
        let old = SelectObject(dc, image);
        SetBkMode(dc, TRANSPARENT as _);
        a.apply_view_command("view.sym.kaleido", "8").unwrap();
        a.work.angle = 35.;
        let proj = a.projection();
        let [(x, y), (u, v)] = a.symmetry_handles(&proj);
        fill(dc, proj.area, WHITE);
        draw(&a, dc, &proj);
        assert_eq!(GetPixel(dc, x, y), cr(GRIP));
        assert_eq!(GetPixel(dc, u, v), cr(GRIP));
        a.apply_view_command("view.sym.axes", "").unwrap();
        fill(dc, proj.area, WHITE);
        draw(&a, dc, &proj);
        assert_eq!(GetPixel(dc, x, y), cr(WHITE));
        assert_eq!(GetPixel(dc, u, v), cr(WHITE));
        SelectObject(dc, old);
        DeleteObject(image);
        DeleteDC(dc);
    }
    assert!(a.screen.iter().all(|&v| v == 255));
    assert_eq!(a.work.doc().encode(), before)
}
