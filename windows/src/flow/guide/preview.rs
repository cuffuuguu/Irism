//! Opt-in illustrations of the real Win32 controls on synthetic documents.
//! The only pixel sources are a private DIB and Irism's own backbuffer.
use super::*;
use crate::flow::scene_picker;

pub(crate) unsafe fn export_dib(path: &Path, w: i32, h: i32, paint: impl FnOnce(HDC)) {
    assert!(w > 0 && h > 0);
    let dc = CreateCompatibleDC(null_mut());
    assert!(!dc.is_null());
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biWidth = w;
    info.bmiHeader.biHeight = -h;
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    info.bmiHeader.biCompression = BI_RGB;
    let mut bits = null_mut();
    let image = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    assert!(!image.is_null() && !bits.is_null());
    let old = SelectObject(dc, image);
    SetBkMode(dc, TRANSPARENT as i32);
    paint(dc);
    GdiFlush();
    let mut pixels = std::slice::from_raw_parts(bits.cast::<u8>(), (w * h * 4) as usize).to_vec();
    SelectObject(dc, old);
    DeleteObject(image);
    DeleteDC(dc);
    for px in pixels.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
        px[3] = 255;
    }
    assert!(pixels.as_chunks::<4>().0.iter().any(|px| px[0] < 95));
    assert!(pixels.as_chunks::<4>().0.iter().any(|px| px[0] > 165));
    Engine::from_rgba(w as usize, h as usize, &pixels)
        .unwrap()
        .doc()
        .export(path, true)
        .unwrap();
}

pub(crate) unsafe fn workspace(a: &mut App, path: &Path, w: i32, h: i32) {
    let handle = CreateWindowExW(
        0,
        wide("STATIC").as_ptr(),
        wide("Irism guide fixture").as_ptr(),
        WS_POPUP,
        0,
        0,
        w,
        h,
        null_mut(),
        null_mut(),
        GetModuleHandleW(null_mut()),
        null_mut(),
    );
    assert!(!handle.is_null() && IsWindowVisible(handle) == 0);
    a.hwnd = handle;
    a.w = w;
    a.h = h;
    a.dpi = 96;
    a.hover = None;
    a.show_active();
    let version = a.work.doc().version();
    export_dib(path, w, h, |dc| {
        a.tip.frame = pointer_preview::Frame::allocate(dc, w, h);
        InvalidateRect(handle, null_mut(), 0);
        paint::draw(a, handle);
        let frame = a.tip.frame.take().unwrap();
        assert_eq!((frame.w, frame.h), (w, h));
        assert_ne!(BitBlt(dc, 0, 0, w, h, frame.dc, 0, 0, SRCCOPY), 0);
    });
    assert_eq!(a.work.doc().version(), version);
    DestroyWindow(handle);
    a.hwnd = null_mut();
}

unsafe fn gallery(path: &Path, pose: bool) {
    scene_picker::gallery_preview(Lang::Zh, pose, |h| {
        assert_eq!(IsWindowVisible(h), 0);
        let mut r = RECT::default();
        GetClientRect(h, &mut r);
        export_dib(path, r.right, r.bottom, |dc| {
            paint::fill(dc, r, 0x383838);
            scene_picker::paint_gallery_cards(h, dc);
        });
    });
}

fn line(a: &mut App, points: &[(f32, f32)], width: f32) {
    let pen = Brush {
        tip: Tip::Ink,
        diameter: width,
        rgb: [36, 59, 87],
        ..Brush::default()
    };
    let sample = |(x, y)| Sample::new(x, y, 1.);
    assert!(a.work.e.begin(pen, sample(points[0])));
    for &p in &points[1..] {
        a.work.e.push(sample(p));
    }
    assert!(a.work.e.end());
}
fn paper_plane(a: &mut App) {
    // Three closed regions and a dotted flight path exercise both the
    // non-destructive cleanup pass and the source-linked flats bucket.
    let tip = (436., 58.);
    let fold = (196., 172.);
    let tail = (205., 264.);
    let inside = (232., 190.);
    line(
        a,
        &[
            (69., 127.),
            tip,
            (339., 251.),
            inside,
            tail,
            fold,
            (69., 127.),
        ],
        4.5,
    );
    line(a, &[fold, tip, inside], 4.5);
    for i in 0..10 {
        let arc = |t: f32| (43. + t * 15., 240. + (t * 0.44).sin() * 31.);
        line(a, &[arc(i as f32), arc(i as f32 + 0.53)], 3.);
    }
}

#[test]
fn illustration_guide_private_previews() {
    let Some(dir) = std::env::var_os("IRISM_GUIDE_PREVIEW")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
    else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    let mut a =
        App::init(std::env::temp_dir().join(format!("irism-guide-preview-{}", blank().doc().id())));
    a.work = Studio::new(Engine::new(500, 320, 1).unwrap());
    assert!(a.work.e.init_workflow(WorkflowKind::Illustration));
    a.work.prefs.lang = Lang::Zh;
    a.work.prefs.painter = true;
    a.screen = vec![255; 500 * 320 * 4];
    unsafe {
        workspace(&mut a, &dir.join("guide-01-new.png"), 1440, 900);
        gallery(&dir.join("guide-02-scenes.png"), false);
        gallery(&dir.join("guide-03-poses.png"), true);
        let mut p = a.flow.guide.resolve(a.work.doc());
        assert!(a.guide_scene(Scene::default(), false, &mut p).unwrap());
        p.next = 1;
        a.flow.guide.store(p);
        workspace(&mut a, &dir.join("guide-04-reference.png"), 900, 700);
        a.work.helpers = false;
        a.guide_command(null_mut(), ILLUSTRATION[1]).unwrap();
        paper_plane(&mut a);
        let source = a.work.doc().current().id;
        let original = a.work.doc().layer_rgba(a.work.doc().active()).unwrap();
        a.guide_command(null_mut(), ILLUSTRATION[2]).unwrap();
        assert_eq!(a.work.doc().current().kind, Kind::Cleanup);
        workspace(&mut a, &dir.join("guide-05-cleanup.png"), 1440, 900);
        a.guide_command(null_mut(), ILLUSTRATION[3]).unwrap();
        assert!(a.work.e.flat_bucket(224, 118, [119, 203, 226, 255]));
        assert!(a.work.e.flat_bucket(330, 181, [242, 175, 82, 255]));
        assert!(a.work.e.flat_bucket(211, 195, [60, 121, 174, 255]));
        assert_eq!(
            a.work
                .doc()
                .layer_rgba(a.work.doc().find(source).unwrap())
                .unwrap(),
            original
        );
        workspace(&mut a, &dir.join("guide-06-flats.png"), 1440, 900);
        let mut comic = Engine::new(500, 320, 1).unwrap();
        assert!(comic.init_workflow_with_pages(WorkflowKind::Comic, 3));
        a.work = Studio::new(comic);
        a.work.prefs.lang = Lang::Zh;
        a.work.prefs.painter = true;
        a.status.clear();
        a.guide_command(null_mut(), COMIC[1]).unwrap();
        let mut border = ComicFrame::new([16., 16.], [484., 304.], [16, 25, 33], 4., 10.);
        assert!(border.split([235., 20.], [180., 295.]));
        assert!(
            a.work
                .e
                .put_lettering(None, "分格", ComicObject::Frame(border), None)
        );
        workspace(&mut a, &dir.join("guide-07-comic.png"), 1440, 900);
        a.work = Studio::new(Engine::new(500, 320, 1).unwrap());
        a.work.prefs.lang = Lang::Zh;
        a.work.prefs.painter = true;
        a.status.clear();
        assert!(a.guide_elements().is_empty());
        workspace(&mut a, &dir.join("guide-08-blank.png"), 1440, 900);
    }
}
