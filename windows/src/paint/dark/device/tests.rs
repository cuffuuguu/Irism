use super::*;

#[test]
fn dpi_raster_coverage_and_hsv() {
    let disc = Disc::new(rect(0, 0, 240, 240));
    assert_eq!(disc.sample(120., 120.), BG);
    assert_eq!(disc.sample(230., 120.), hex(hsv_rgb(150., 0.99, 1.)));
    assert_eq!(disc.sample(120., 10.), hex(hsv_rgb(60., 0.99, 1.)));
    assert_eq!(
        disc.sample(240., 120.),
        blend(BG, hex(hsv_rgb(150., 0.99, 1.)), 0.5)
    );
    assert_eq!(
        disc.sample(120. + 120. * 0.828, 120.),
        blend(BG, hex(hsv_rgb(150., 0.99, 1.)), 0.5)
    );
    for hue in [0., 57., 120., 183., 270., 359.] {
        assert_eq!(sv(hue, 0, 0, 317, 204), WHITE);
        assert_eq!(sv(hue, 316, 0, 317, 204), hex(hsv_rgb(hue, 1., 1.)));
        assert_eq!(sv(hue, 100, 203, 317, 204), 0);
    }
}

// Reproduce the previous 96-DPI source and hard edges only when exporting
// visual comparisons. Both sides pass through the same mapped Windows DIB.
unsafe fn before(a: &App, dc: HDC, r: RECT) {
    let n = r.right - r.left;
    if n < 16 {
        return;
    }
    let center = n as f32 * 0.5;
    let mut colors = vec![BG; (n * n) as usize];
    for y in 0..n {
        for x in 0..n {
            let dx = x as f32 + 0.5 - center;
            let dy = y as f32 + 0.5 - center;
            let f = dx.hypot(dy) / center;
            if (0.828..=1.).contains(&f) {
                let angle = (dy.atan2(dx).to_degrees() + 150.).rem_euclid(360.);
                colors[(y * n + x) as usize] = hex(hsv_rgb(angle, 0.99, 1.))
            }
        }
    }
    dib(dc, r, n, n, colors.as_ptr().cast(), false);
    let (s, c) = (a.hue - 150.).to_radians().sin_cos();
    let pt = |x: f32, y: f32| {
        (
            (r.left as f32 + center + x * c - y * s).round() as i32,
            (r.top as f32 + center + x * s + y * c).round() as i32,
        )
    };
    let r0 = center * 0.83;
    let pts = [pt(r0, -3.), pt(center, -3.), pt(center, 3.), pt(r0, 3.)];
    for stroke in [3, 1] {
        for i in 0..4 {
            let (x, y) = pts[i];
            let (u, v) = pts[(i + 1) % 4];
            line(
                dc,
                x,
                y,
                u,
                v,
                if stroke == 1 { WHITE } else { 0x141416 },
                stroke,
            )
        }
    }
    let area = a.gradient_area();
    let w = area.right - area.left;
    let h = area.bottom - area.top;
    let pixels: Vec<_> = (0..w * h).map(|i| sv(a.hue, i % w, i / w, w, h)).collect();
    dib(dc, area, w, h, pixels.as_ptr().cast(), false);
    let [_, sat, val] = rgb_hsv(a.work.brush.rgb);
    let x = area.left + (sat * (w - 1) as f32).round() as i32;
    let y = area.top + ((1. - val) * (h - 1) as f32).round() as i32;
    ring(dc, rect(x - 6, y - 6, 13, 13), TEXT, 3);
    ring(dc, rect(x - 5, y - 5, 11, 11), WHITE, 2);
    stroke_rect(dc, area, STROKE);
}

const WIDTH: i32 = 280;
const HEIGHT: i32 = 240;

unsafe fn render(a: &App, percent: i32, legacy: bool) -> Vec<u32> {
    let (w, h) = (WIDTH * percent / 100, HEIGHT * percent / 100);
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = w;
    info.bmiHeader.biHeight = -h;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let dc = CreateCompatibleDC(null_mut());
    assert!(!dc.is_null());
    let mut bits = null_mut();
    let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    assert!(!bitmap.is_null() && !bits.is_null());
    let old = SelectObject(dc, bitmap);
    fill(dc, rect(0, 0, w, h), BG);
    SetMapMode(dc, MM_ANISOTROPIC);
    SetWindowExtEx(dc, 100, 100, null_mut());
    SetViewportExtEx(dc, percent, percent, null_mut());
    let r = a.dock().wheel();
    let (ox, oy) = (r.left - 8, r.top - 8);
    SetWindowOrgEx(dc, ox, oy, null_mut());
    let target = bounds(dc, r).unwrap();
    let icons = ["ink", "eye", "file.open", "view.reset", "lasso", "rotate"];
    if legacy {
        before(a, dc, r);
    } else {
        super::wheel(a, dc, r);
    }
    for (i, id) in icons.into_iter().enumerate() {
        let slot = rect(ox + 248, oy + 8 + i as i32 * 40, 24, 24);
        if legacy {
            let data = crate::icons::raster(id, 24, INK, BG);
            dib(dc, slot, 24, 24, data.as_ptr().cast(), false);
        } else {
            crate::icons::icon(dc, slot, id, INK, BG, 24);
        }
    }
    let restored = bounds(dc, r).unwrap();
    assert_eq!(
        [restored.left, restored.top, restored.right, restored.bottom],
        [target.left, target.top, target.right, target.bottom]
    );
    GdiFlush();
    let pixels = std::slice::from_raw_parts(bits.cast::<u32>(), (w * h) as usize).to_vec();
    if !legacy {
        // The compact layout uses the same SV raster without the wheel.
        // Use a non-square extent and a normal (main window) origin.
        SetWindowOrgEx(dc, 0, 0, null_mut());
        let sv_rect = rect(12, 12, 222, 126);
        let strip = rect(244, 12, 21, 126);
        super::field(a, dc, sv_rect, false);
        super::field(a, dc, strip, true);
        let area = bounds(dc, sv_rect).unwrap();
        let hue = bounds(dc, strip).unwrap();
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        GdiFlush();
        let compact = std::slice::from_raw_parts(bits.cast::<u32>(), (w * h) as usize);
        let read = |x: i32, y: i32| compact[(y * w + x) as usize] & 0xffffff;
        for x in 0..width {
            assert_eq!(
                read(area.left + x, area.top),
                sv(a.hue, x, 0, width, height)
            );
            assert_eq!(read(area.left + x, area.bottom - 1), 0);
        }
        assert_eq!(read(hue.left, hue.top), 0xff0000);
        assert_eq!(read(hue.left, hue.bottom - 1), 0xff0000);
    }
    SelectObject(dc, old);
    DeleteObject(bitmap);
    DeleteDC(dc);
    if !legacy {
        // Check device-pixel samples at both AA boundaries away from the marker,
        // including after a negative (floating palette) window origin.
        let disc = Disc::new(target);
        let mut partial = 0;
        for y in target.top..target.bottom {
            for x in target.left..disc.cx as i32 {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let dist = (px - disc.cx).hypot(py - disc.cy);
                if (disc.radius - dist).abs() < 0.45 || (disc.radius * 0.828 - dist).abs() < 0.45 {
                    let got = pixels[(y * w + x) as usize] & 0xffffff;
                    assert_eq!(got, disc.sample(px, py), "wheel {percent}% at {x}/{y}");
                    assert_ne!(got, BG);
                    partial += 1;
                }
            }
        }
        assert!(partial > 100);
        // A full exact match rules out a second scaling pass over the icon.
        let n = 24 * percent / 100;
        let expected = crate::icons::raster("ink", n, INK, BG);
        for row in 0..n {
            let start = ((8 * percent / 100 + row) * w + 248 * percent / 100) as usize;
            for col in 0..n {
                assert_eq!(
                    pixels[start + col as usize] & 0xffffff,
                    expected[(row * n + col) as usize]
                );
            }
        }
    }
    pixels
}

fn compare(dir: &Path, percent: i32, left: &[u32], right: &[u32]) {
    let (w, h) = (WIDTH * percent / 100, HEIGHT * percent / 100);
    let total = 54 + 2 * w * h * 4;
    let mut bmp = Vec::with_capacity(total as usize);
    bmp.extend(b"BM");
    for n in [
        total,
        0,
        54,
        40,
        2 * w,
        -h,
        1 | (32 << 16),
        0,
        total - 54,
        0,
        0,
        0,
        0,
    ] {
        bmp.extend(n.to_le_bytes());
    }
    for (a, b) in left
        .chunks_exact(w as usize)
        .zip(right.chunks_exact(w as usize))
    {
        for &pixel in a.iter().chain(b) {
            bmp.extend((pixel | 0xff000000).to_le_bytes());
        }
    }
    assert_eq!(bmp.len(), total as usize);
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join(format!("wheel-icons-{percent}.bmp")), bmp).unwrap();
}

#[test]
fn dpi_raster_mapped_dib_and_floating_origin() {
    let mut a = App::init(std::env::temp_dir().join(format!("irism-dpi-{}", blank().doc().id())));
    a.work.prefs.painter = true;
    a.spaces.current.float(Pane::Wheel, 0, 0);
    let panel = a
        .spaces
        .current
        .floating
        .iter_mut()
        .find(|p| p.pane == Pane::Wheel)
        .unwrap();
    panel.width = 235;
    panel.height = 275;
    a.hue = 122.;
    a.work.brush.rgb = hsv_rgb(a.hue, 0.63, 0.73);
    let before = a.work.brush.rgb;
    for percent in [125, 150, 200, 250] {
        unsafe {
            let image = render(&a, percent, false);
            if let Some(dir) = std::env::var_os("IRISM_DPI_COMPARE_DIR") {
                compare(Path::new(&dir), percent, &render(&a, percent, true), &image);
            }
        }
    }
    assert_eq!(a.work.brush.rgb, before);
}
