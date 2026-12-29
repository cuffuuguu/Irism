use super::*;

#[test]
fn native_overlays_match_hits_and_leave_document_and_display_pixels_unchanged() {
    let mut a = App::init(std::env::temp_dir().join(format!("irism-gdi-{}", blank().doc().id())));
    a.work = Studio::new(Engine::new(800, 1800, 1).unwrap());
    a.work
        .e
        .select_rect([260, 580, 538, 868], false, Combine::Replace);
    a.screen.resize(800 * 1800 * 4, 255);
    a.w = 1320;
    a.h = 920;
    let encoded = a.work.doc().encode();
    for key in [
        "view.rulers",
        "view.grid",
        "view.trim",
        "view.safety",
        "view.webtoon",
    ] {
        assert!(a.apply_view_command(key, "").unwrap());
    }
    a.apply_view_command("view.guide_x", "280").unwrap();
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    info.bmiHeader.biCompression = BI_RGB;
    info.bmiHeader.biWidth = a.w;
    info.bmiHeader.biHeight = -a.h;
    let mut bits = null_mut();
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        assert!(!dc.is_null());
        let image = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        assert!(!image.is_null() && !bits.is_null());
        let old = SelectObject(dc, image);
        SetBkMode(dc, TRANSPARENT as _);
        for (dark, angle) in [(true, 0.), (false, 90.), (true, 22.)] {
            a.work.prefs.painter = dark;
            a.work.angle = angle;
            let proj = a.projection();
            let area = proj.area;
            fill(
                dc,
                rect(0, 0, a.w, a.h),
                if dark { 0x4a4b4d } else { SPACE },
            );
            draw_rotated(&a, dc);
            let saved = SaveDC(dc);
            IntersectClipRect(dc, area.left, area.top, area.right, area.bottom);
            marks(&a, dc, &proj);
            overlay(&a, dc);
            launcher(&a, dc);
            RestoreDC(dc, saved);
            rails(&a, dc, &proj);
            let at = |p| {
                let (x, y) = proj.project(p);
                GetPixel(dc, x, y)
            };
            if angle == 0. {
                assert_eq!(at([280., 1050.]), cr(0x00adcc));
                assert_ne!(at([413., 1737.]), cr(WHITE));
                assert_eq!(at([413., 1337.]), cr(WHITE));
            }
            let button = a.selection_launcher().first().unwrap().0;
            assert_eq!(
                a.launcher_hit(button.left + 3, button.top + 3),
                Some("sel.none")
            );
            assert_eq!(
                GetPixel(dc, button.left, button.top),
                cr(if dark { 0x424447 } else { PAPER })
            );
            let thumb = a.scrollbar(&proj, 0).thumb;
            let x = (thumb.left + thumb.right) / 2;
            let y = (thumb.top + thumb.bottom) / 2;
            assert_eq!(
                GetPixel(dc, x, y),
                cr(if dark { 0x727579 } else { 0x9ca5b8 })
            );
            if std::env::var_os("IRISM_VIEW_DEBUG_BMP").is_some() {
                GdiFlush();
                let rgb = std::slice::from_raw_parts(bits.cast::<u8>(), (a.w * a.h * 4) as usize);
                let mut bmp = vec![0u8; 54];
                bmp[..2].copy_from_slice(b"BM");
                for (i, v) in [
                    (2, rgb.len() as i32 + 54),
                    (10, 54),
                    (14, 40),
                    (18, a.w),
                    (22, -a.h),
                    (26, 1 + 32 * 65536),
                ] {
                    bmp[i..i + 4].copy_from_slice(&v.to_le_bytes())
                }
                bmp.extend_from_slice(rgb);
                let dest = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../target")
                    .join(format!("view-{angle}.bmp"));
                std::fs::write(dest, bmp).unwrap()
            }
        }
        SelectObject(dc, old);
        DeleteObject(image);
        DeleteDC(dc);
    }
    assert_eq!(encoded, a.work.doc().encode());
    assert!(a.screen.iter().all(|&b| b == 255));
}
