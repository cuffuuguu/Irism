//! Hidden native fixture. These tests never inspect the desktop or write to
//! the system clipboard. Only a test-owned compatible bitmap is sampled.
use super::*;

#[test]
fn observer_preview_respects_pixel_density_with_a_bounded_working_set() {
    for (w, h) in [(860, 572), (1290, 858), (1720, 1144), (2150, 1430)] {
        let (x, y) = Picture::resolution(w, h, 2304);
        assert!(x >= w && y >= h);
        assert!(x.abs_diff((y * w + h / 2) / h) <= 1);
    }
    for (w, h) in [(3840, 2160), (5120, 5120), (100, 9000), (0, 0)] {
        let (x, y) = Picture::resolution(w, h, 2304);
        assert!(x > 0 && y > 0 && x.max(y) <= 2304 && x * y <= MAX_RENDER_PIXELS);
        let (x, y) = Picture::resolution(w, h, 416);
        assert!(x.max(y) <= 416);
    }
}

const EXAMPLE: &str = "雨夜，一個人坐在候車亭的長椅上等末班車，雙手捧杯";
unsafe fn app() -> App {
    let mut a = App::init(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../target/reference-tests")
            .join(blank().doc().id().to_string()),
    );
    a.work.install(Engine::new(192, 147, 1).unwrap());
    a.screen = vec![255; 192 * 147 * 4];
    a.hwnd = CreateWindowExW(
        0,
        wide("STATIC").as_ptr(),
        wide("Irism reference test").as_ptr(),
        WS_OVERLAPPED,
        0,
        0,
        900,
        760,
        null_mut(),
        null_mut(),
        GetModuleHandleW(null_mut()),
        null_mut(),
    );
    assert!(!a.hwnd.is_null());
    a
}
unsafe fn sample(a: &mut App, label: &str, w: i32, h: i32) {
    let hdc = GetDC(a.hwnd);
    let frame = pointer_preview::Frame::allocate(hdc, w, h).unwrap();
    ReleaseDC(a.hwnd, hdc);
    let p = Panel::layout(a, w, h);
    let dc = frame.dc;
    SetBkMode(dc, TRANSPARENT as i32);
    panel::render(a, dc, p);
    if let Some(img) = a.observer.image.as_ref() {
        let req = img.req.clone();
        a.observer.image = Some(Picture::make(req, Quality::Fine, 1600));
        panel::render(a, dc, Panel::layout(a, w, h));
    }
    SelectObject(dc, frame.previous);
    let mut bmi = BITMAPINFO::default();
    bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as _;
    bmi.bmiHeader.biWidth = w;
    bmi.bmiHeader.biHeight = -h;
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB;
    let mut pixels = vec![0u8; w as usize * h as usize * 4];
    assert!(
        GetDIBits(
            dc,
            frame.bitmap,
            0,
            h as u32,
            pixels.as_mut_ptr().cast(),
            &mut bmi,
            DIB_RGB_COLORS
        ) > 0
    );
    for p in pixels.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
        p[3] = 255
    }
    assert!(pixels.iter().any(|n| *n < 80));
    if std::env::var_os("IRISM_SCENE_CAPTURE").is_some() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/reference-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let bitmap = Engine::from_rgba(w as usize, h as usize, &pixels).unwrap();
        bitmap
            .doc()
            .export(&dir.join(format!("{label}.png")), true)
            .unwrap()
    }
}
unsafe fn action(a: &mut App, k: &str) {
    a.observer_action(a.observer.hwnd, k).unwrap();
}

fn check_controls(p: &Panel) {
    for (i, b) in p.buttons.iter().enumerate() {
        assert!(
            b.r.left >= 0 && b.r.right <= p.w && b.r.top >= 0 && b.r.bottom <= p.h,
            "{}",
            b.id
        );
        assert!(b.r.right > b.r.left && b.r.bottom > b.r.top);
        assert!(
            b.r.bottom <= p.view.top || b.r.top >= p.view.bottom,
            "{}",
            b.id
        );
        for other in &p.buttons[..i] {
            assert!(
                b.r.left >= other.r.right
                    || b.r.right <= other.r.left
                    || b.r.top >= other.r.bottom
                    || b.r.bottom <= other.r.top,
                "{} overlaps {}",
                b.id,
                other.id
            );
        }
    }
}

#[test]
fn seated_contact_guides_are_independent_in_both_tabs_and_on_transparency() {
    unsafe {
        let mut a = app();
        let scene = Scene {
            figures: vec![
                Figure::new(Pose::Stand, Gesture3::Relax),
                Figure::new(Pose::Sit, Gesture3::Relax),
            ],
            figures_only: false,
            grid: true,
            seat_guides: true,
            ..Scene::default()
        };
        let id = a
            .work
            .e
            .add_scene("Seated pair", scene.clone(), 128)
            .unwrap();
        a.observer.choose(a.work.doc(), id);
        for (lang, title) in [
            (Lang::Zh, "坐姿接觸面"),
            (Lang::ZhHans, "坐姿接触面"),
            (Lang::Ja, "座面ガイド"),
            (Lang::En, "Seat guide"),
            (Lang::Ko, "좌면"),
        ] {
            a.work.prefs.lang = lang;
            for tab in [Tab::Camera, Tab::Pose] {
                a.observer.tab = tab;
                for (w, h) in [(296, 245), (370, 336), (393, 388), (472, 418), (645, 730)] {
                    let p = Panel::layout(&a, w, h);
                    check_controls(&p);
                    let seat = p.buttons.iter().find(|b| b.id == "seat_guides");
                    if p.compact {
                        assert!(seat.is_none());
                        assert!(p.buttons.iter().any(|b| b.id == "compact"));
                        continue;
                    }
                    let seat = seat.unwrap();
                    let grid = p.buttons.iter().find(|b| b.id == "grid").unwrap();
                    assert!(grid.active && seat.active && seat.enabled);
                    assert_eq!(seat.r.top, grid.r.top);
                    assert!(seat.r.right - seat.r.left >= 85);
                    assert!(seat.title.starts_with('✓') && seat.title.contains(title));
                }
            }
        }
        action(&mut a, "seat_guides");
        let mut expected = scene.clone();
        expected.seat_guides = false;
        assert_eq!(a.work.doc().scene(id), Some(&expected));
        assert!(a.work.e.undo());
        assert_eq!(a.work.doc().scene(id), Some(&scene));
        action(&mut a, "solo");
        let s = a.work.doc().scene(id).unwrap();
        assert!(s.figures_only && !s.grid && !s.seat_guides);
        action(&mut a, "seat_guides");
        let s = a.work.doc().scene(id).unwrap();
        assert!(s.figures_only && !s.grid && s.seat_guides);
        action(&mut a, "grid");
        let s = a.work.doc().scene(id).unwrap();
        assert!(s.figures_only && s.grid && s.seat_guides);
        action(&mut a, "lockpose");
        assert!(
            Panel::layout(&a, 370, 336)
                .buttons
                .iter()
                .any(|b| b.id == "seat_guides" && b.enabled)
        );
        action(&mut a, "lockprop");
        for tab in [Tab::Camera, Tab::Pose] {
            a.observer.tab = tab;
            let p = Panel::layout(&a, 370, 336);
            for key in ["grid", "seat_guides"] {
                let b = p.buttons.iter().find(|b| b.id == key).unwrap();
                assert!(!b.enabled && b.active);
            }
        }
        let before = a.work.doc().version();
        assert!(a.observer_action(a.observer.hwnd, "seat_guides").is_err());
        assert_eq!(a.work.doc().version(), before);
        DestroyWindow(a.hwnd);
    }
}

#[test]
fn automatic_ideas_are_default_replayable_and_restore_the_first_seed() {
    use view_history::Change;
    assert!(
        irism_core::Preferences::parse(b"{}")
            .unwrap()
            .automatic_ideas
    );
    assert!(
        !irism_core::Preferences::parse(br#"{"automatic_ideas":false}"#)
            .unwrap()
            .automatic_ideas
    );
    unsafe {
        let mut a = app();
        assert!(a.work.prefs.automatic_ideas);
        let prompt = "一人，夕陽";
        let standard = interpret_scene(prompt).unwrap().scenes;
        let version = a.work.doc().version();
        a.scene_text(a.hwnd, "scene.compose", prompt).unwrap();
        let history = a.observer.view_history().unwrap();
        let seed = history
            .seed()
            .expect("first composition has an automatic seed");
        assert_eq!(history.recent_seed(true), Some(seed));
        assert!(!history.can_return());
        let label = format!("Auto idea seed {seed}");
        assert!(history.seed_summary(Lang::En).unwrap().contains(&label));
        let first = a.observer.study.as_ref().unwrap().slides.clone();
        assert_ne!(first, standard);
        assert_eq!(first, explore_scene(prompt, seed).unwrap().scenes);
        let selection = first.len() - 1;
        action(&mut a, ["slide0", "slide1", "slide2"][selection]);
        action(&mut a, "next_views");
        assert_eq!(
            a.observer.view_history().unwrap().previous_seed(),
            Some(seed)
        );
        action(&mut a, "prev_views");
        let restored = a.observer.study.as_ref().unwrap();
        assert_eq!(restored.text, prompt);
        assert_eq!(restored.slides, first);
        assert_eq!(restored.index, selection);
        assert_eq!(a.observer.camera, first[selection].camera);
        let history = a.observer.view_history().unwrap();
        assert_eq!(history.seed(), Some(seed));
        assert!(!history.can_return());
        assert!(history.seed_summary(Lang::En).unwrap().contains(&label));
        a.observer
            .change_views(a.work.doc(), Change::Standard, Lang::En);
        assert_eq!(a.observer.study.as_ref().unwrap().slides, standard);
        assert_eq!(a.observer.view_history().unwrap().seed(), None);
        a.observer
            .change_views(a.work.doc(), Change::Explore(Some(seed)), Lang::En);
        assert_eq!(a.observer.study.as_ref().unwrap().slides, first);
        assert!(
            a.observer
                .view_history()
                .unwrap()
                .seed_summary(Lang::En)
                .unwrap()
                .starts_with("Idea seed ")
        );
        assert_eq!(a.work.doc().version(), version);
        DestroyWindow(a.hwnd);
    }
}

#[test]
fn candidate_views_keep_selected_lighting_and_restore_the_original_selection() {
    unsafe {
        let mut a = app();
        a.work.prefs.automatic_ideas = false;
        a.scene_text(a.hwnd, "scene.compose", EXAMPLE).unwrap();
        let version = a.work.doc().version();
        action(&mut a, "slide1");
        let initial = a.observer.study.as_ref().unwrap().slides.clone();
        let base = &initial[1];
        let buttons = Panel::layout(&a, 645, 749).buttons;
        assert!(buttons.iter().any(|b| b.id == "next_views" && b.enabled));
        assert!(buttons.iter().any(|b| b.id == "seed_views" && b.enabled));
        assert!(buttons.iter().any(|b| b.id == "prev_views" && !b.enabled));
        assert_eq!(a.observer.view_history().unwrap().seed(), None);
        action(&mut a, "next_views");
        let b = a.observer.study.as_ref().unwrap();
        assert_eq!(b.index, 0);
        assert!(b.slides.iter().any(|s| s.camera != base.camera));
        for alternative in &b.slides {
            let mut expected = base.clone();
            expected.camera = alternative.camera;
            assert_eq!(alternative, &expected);
        }
        assert_eq!(a.observer.camera, b.slides[0].camera);
        let next = b.slides.clone();
        let seed = a.observer.view_history().unwrap().seed().unwrap();
        assert_eq!(b.text, EXAMPLE);
        assert_eq!(b.slides[0].description, EXAMPLE);
        action(&mut a, "next_views");
        let history = a.observer.view_history().unwrap();
        assert_ne!(history.seed(), Some(seed));
        assert_eq!(history.previous_seed(), Some(seed));
        let summary = history.seed_summary(Lang::Zh).unwrap();
        assert!(summary.contains(&seed.to_string()));
        assert!(summary.contains(&history.seed().unwrap().to_string()));
        let alternatives = &a.observer.study.as_ref().unwrap().slides;
        assert_ne!(alternatives, &next);
        for s in alternatives {
            assert_eq!(s.figures, base.figures);
            assert_eq!(s.props, base.props);
            assert_eq!(s.light, base.light);
        }
        action(&mut a, "prev_views");
        assert_eq!(a.observer.view_history().unwrap().seed(), Some(seed));
        assert_eq!(a.observer.study.as_ref().unwrap().slides, next);
        action(&mut a, "prev_views");
        let restored = a.observer.study.as_ref().unwrap();
        assert_eq!(restored.slides, initial);
        assert_eq!(restored.index, 1);
        assert_eq!(a.observer.camera, base.camera);
        assert_eq!(restored.thumbs.len(), initial.len());
        for (thumb, scene) in restored.thumbs.iter().zip(&initial) {
            assert_eq!(&thumb.req.scene, scene);
        }
        assert_eq!(a.work.doc().version(), version);
        a.scene_text(a.hwnd, "scene.compose", EXAMPLE).unwrap();
        assert_eq!(a.observer.study.as_ref().unwrap().slides, initial);
        action(&mut a, "slide1");
        a.observer.change_views(
            a.work.doc(),
            view_history::Change::Seed(seed),
            a.work.lang(),
        );
        assert_eq!(a.observer.study.as_ref().unwrap().slides, next);
        assert_eq!(a.observer.view_history().unwrap().seed(), Some(seed));
        assert_eq!(a.observer.study.as_ref().unwrap().text, EXAMPLE);
        action(&mut a, "accept");
        let id = a.observer.linked(a.work.doc()).unwrap();
        assert_eq!(a.work.doc().scene(id), Some(&next[0]));
        assert!(a.observer.views.is_none());
        DestroyWindow(a.hwnd);
    }
}

#[test]
fn idea_seed_replays_the_original_text_after_camera_changes_and_restores_both_batches() {
    use view_history::Change;
    unsafe {
        let mut a = app();
        a.work.prefs.automatic_ideas = false;
        let prompt = "一人，公園，夕陽";
        a.scene_text(a.hwnd, "scene.compose", prompt).unwrap();
        let version = a.work.doc().version();
        let initial = a.observer.study.as_ref().unwrap().slides.clone();
        action(&mut a, "slide1");
        let l = a.work.lang();
        let seed = 4294967295;
        let expected = explore_scene(prompt, seed).unwrap().scenes;
        assert_ne!(expected, initial);
        a.observer
            .change_views(a.work.doc(), Change::Explore(Some(seed)), l);
        let ideas = a.observer.study.as_ref().unwrap();
        assert_eq!(ideas.text, prompt);
        assert_eq!(ideas.slides, expected);
        let info = ideas.info(l);
        let history = a.observer.view_history().unwrap();
        assert!(history.is_idea());
        assert_eq!(history.recent_seed(true), Some(seed));
        assert_eq!(history.recent_seed(false), None);
        assert!(
            history
                .seed_summary(Lang::En)
                .unwrap()
                .contains("Idea seed 4294967295")
        );
        let index = ideas.slides.len() - 1;
        action(&mut a, ["slide0", "slide1", "slide2"][index]);
        let selected = a.observer.study.as_ref().unwrap().info(l);
        a.observer.change_views(a.work.doc(), Change::Seed(71), l);
        let history = a.observer.view_history().unwrap();
        let summary = history.seed_summary(Lang::En).unwrap();
        assert!(summary.contains("Camera seed 71") && summary.contains("Idea seed 4294967295"));
        assert_eq!(history.recent_seed(false), Some(71));
        assert_eq!(history.recent_seed(true), Some(seed));
        let cameras = a.observer.study.as_ref().unwrap().slides.clone();
        assert_eq!(cameras[0].figures, expected[index].figures);
        assert_eq!(cameras[0].light, expected[index].light);
        a.observer
            .change_views(a.work.doc(), Change::Explore(Some(seed)), l);
        let repeated = a.observer.study.as_ref().unwrap();
        assert_eq!(repeated.slides, expected);
        assert_eq!(repeated.text, prompt);
        assert!(!info.is_empty());
        for lang in [Lang::Zh, Lang::ZhHans, Lang::Ja, Lang::Ko, Lang::En] {
            a.work.prefs.lang = lang;
            for (width, height) in [(263, 224), (375, 340), (499, 399), (500, 400), (640, 700)] {
                let panel = Panel::layout(&a, width, height);
                check_controls(&panel);
                for id in [
                    "explore_menu",
                    "prev_views",
                    "next_views",
                    "seed_views",
                    "accept",
                    "details",
                ] {
                    assert!(panel.buttons.iter().any(|b| b.id == id && b.enabled));
                }
            }
        }
        a.work.prefs.lang = l;
        action(&mut a, "prev_views");
        assert_eq!(a.observer.study.as_ref().unwrap().slides, cameras);
        action(&mut a, "prev_views");
        let restored = a.observer.study.as_ref().unwrap();
        assert_eq!(restored.slides, expected);
        assert_eq!(restored.index, index);
        assert_eq!(restored.info(l), selected);
        assert_eq!(a.observer.camera, expected[index].camera);
        action(&mut a, "prev_views");
        let original = a.observer.study.as_ref().unwrap();
        assert_eq!(original.slides, initial);
        assert_eq!(original.index, 1);
        assert_eq!(a.observer.view_history().unwrap().seed(), None);
        a.observer
            .change_views(a.work.doc(), Change::Explore(None), l);
        let random_seed = a.observer.view_history().unwrap().seed().unwrap();
        assert_eq!(
            a.observer.study.as_ref().unwrap().slides,
            explore_scene(prompt, random_seed).unwrap().scenes
        );
        assert_eq!(a.work.doc().version(), version);
        DestroyWindow(a.hwnd);
    }
}

#[test]
fn fully_specified_ideas_leave_the_selection_and_document_unchanged() {
    unsafe {
        let mut a = app();
        let prompt = "一人，站立，抱胸，正面，平視，全身，逆光";
        a.scene_text(a.hwnd, "scene.compose", prompt).unwrap();
        let initial = a.observer.study.as_ref().unwrap().slides.clone();
        assert_eq!(initial, interpret_scene(prompt).unwrap().scenes);
        assert_eq!(a.observer.view_history().unwrap().seed(), None);
        let version = a.work.doc().version();
        a.observer.change_views(
            a.work.doc(),
            view_history::Change::Explore(Some(0)),
            Lang::En,
        );
        let history = a.observer.view_history().unwrap();
        assert!(!history.can_return());
        assert_eq!(history.seed(), None);
        assert!(
            history
                .seed_summary(Lang::En)
                .unwrap()
                .contains("No other compositions")
        );
        assert_eq!(a.observer.study.as_ref().unwrap().slides, initial);
        assert_eq!(a.work.doc().version(), version);
        DestroyWindow(a.hwnd);
    }
}

#[test]
fn fixed_or_existing_compositions_do_not_offer_automatic_reframing() {
    unsafe {
        let mut a = app();
        a.work.prefs.automatic_ideas = false;
        a.scene_text(a.hwnd, "scene.compose", "一人站立，正面，平視，全身")
            .unwrap();
        let fixed = a.observer.study.as_ref().unwrap().slides.clone();
        let p = Panel::layout(&a, 375, 340);
        check_controls(&p);
        assert!(p.buttons.iter().any(|b| b.id == "next_views" && !b.enabled));
        assert!(p.buttons.iter().any(|b| b.id == "seed_views" && !b.enabled));
        action(&mut a, "seed_views");
        action(&mut a, "next_views");
        assert_eq!(a.observer.study.as_ref().unwrap().slides, fixed);
        action(&mut a, "accept");
        a.scene_text(a.hwnd, "scene.modify", "亮一點").unwrap();
        assert!(a.observer.view_history().is_none());
        let p = Panel::layout(&a, 580, 704);
        assert!(!p.buttons.iter().any(|b| matches!(
            b.id,
            "prev_views" | "next_views" | "seed_views" | "explore_menu"
        )));
        DestroyWindow(a.hwnd);
    }
}

#[test]
fn narrow_face_and_outfit_panels_remain_clickable_at_monitor_scale() {
    unsafe {
        let mut a = app();
        a.scene_text(a.hwnd, "scene.new", "").unwrap();
        for lang in [Lang::Zh, Lang::ZhHans, Lang::Ja, Lang::Ko, Lang::En] {
            a.work.prefs.lang = lang;
            for dpi in [96, 120, 144, 192, 240] {
                for (w, h) in [(370, 336), (435, 365), (465, 380), (563, 525)] {
                    let width = (w * dpi + 95) / 96;
                    let height = (h * dpi + 95) / 96;
                    for tab in [Tab::Face, Tab::Clothes] {
                        a.observer.tab = tab;
                        let p = Panel::layout(&a, width * 96 / dpi, height * 96 / dpi);
                        assert!(!p.compact);
                        check_controls(&p);
                        let primary = if tab == Tab::Face {
                            "face_width"
                        } else {
                            "outfit"
                        };
                        let b = p.buttons.iter().find(|b| b.id == primary).unwrap();
                        let px = (b.r.left + b.r.right) * dpi / 192;
                        let py = (b.r.top + b.r.bottom) * dpi / 192;
                        assert!(b.enabled && hit(b.r, px * 96 / dpi, py * 96 / dpi));
                    }
                }
            }
        }
        DestroyWindow(a.hwnd);
    }
}

#[test]
fn observer_native_study_order_preview_and_text_edit() {
    unsafe {
        let mut a = app();
        a.work.prefs.automatic_ideas = false;
        let v = a.work.doc().version();
        a.scene_text(a.hwnd, "scene.compose", EXAMPLE).unwrap();
        let hw = a.observer.hwnd;
        assert!(IsWindow(hw) != 0 && IsWindowVisible(hw) == 0);
        assert!(GetWindowLongW(hw, GWL_STYLE) as u32 & WS_THICKFRAME != 0);
        assert_eq!(a.observer.study.as_ref().unwrap().slides.len(), 3);
        sample(&mut a, "compose-zh", 645, 749);
        for lang in [Lang::Zh, Lang::ZhHans, Lang::Ja, Lang::Ko, Lang::En] {
            a.work.prefs.lang = lang;
            for (w, h) in [(263, 224), (464, 375), (465, 380), (622, 710), (1250, 900)] {
                let panel = Panel::layout(&a, w, h);
                check_controls(&panel);
                assert_eq!(panel.w, w);
                assert_eq!(panel.h, h);
                for b in &panel.buttons {
                    assert!(b.r.top >= 0 && b.r.bottom <= h && b.r.right <= w && b.r.left >= 0);
                    assert!(b.r.top >= panel.view.bottom || b.r.bottom <= panel.view.top);
                }
            }
        }
        action(&mut a, "slide1");
        assert_eq!(v, a.work.doc().version());
        action(&mut a, "accept");
        assert_eq!(a.observer.tab, Tab::Pose);
        let id = a.observer.linked(a.work.doc()).unwrap();
        assert_eq!(a.work.doc().layer_count(), 2);
        assert_eq!(a.work.doc().current().kind, Kind::Paint);
        let s = a.work.doc().scene(id).unwrap().clone();
        assert_eq!(s.camera, a.observer.camera);
        a.scene_text(
            hw,
            "scene.modify",
            "Change only to backlight, keep the hands and cup still",
        )
        .unwrap();
        assert_eq!(a.work.doc().scene(id), Some(&s));
        sample(&mut a, "edit-en", 645, 749);
        action(&mut a, "accept");
        let changed = a.work.doc().scene(id).unwrap();
        assert_ne!(changed.light, s.light);
        assert_eq!(changed.camera, s.camera);
        assert_eq!(changed.props, s.props);
        assert_eq!(changed.figures, s.figures);
        assert!(a.work.e.undo());
        assert_eq!(a.work.doc().scene(id), Some(&s));
        assert!(a.work.e.redo());
        assert_eq!(a.work.doc().rgba(false), vec![0u8; 192 * 147 * 4]);
        assert_ne!(a.work.doc().preview(false), a.work.doc().rgba(false));
        DestroyWindow(a.hwnd);
    }
}
#[test]
fn face_controls_preview_history_locks_and_camera_restore() {
    unsafe {
        let mut a = app();
        a.scene_text(a.hwnd, "scene.new", "").unwrap();
        action(&mut a, "addfig");
        let h = a.observer.hwnd;
        let id = a.observer.linked(a.work.doc()).unwrap();
        let old = a.work.doc().scene(id).unwrap().clone();
        let prior = a.observer.camera;
        action(&mut a, "face");
        let front = a.observer.camera;
        assert_eq!(a.observer.tab, Tab::Face);
        assert_eq!(front.focus, old.joint_world(1, Joint::Head).unwrap());
        assert!(front.valid());
        action(&mut a, "face_side");
        assert_ne!(front.yaw, a.observer.camera.yaw);
        action(&mut a, "face_front");
        assert_eq!(front, a.observer.camera);
        let mut seen = [false; FaceShape::LEN];
        for group in ["face_shape", "face_features", "face_eyes"] {
            action(&mut a, group);
            let p = Panel::layout(&a, 475, 396);
            for b in p.buttons {
                if let Some(i) = face_ui::index(b.id) {
                    assert!(b.enabled && !seen[i]);
                    assert!(b.r.top > p.view.bottom && b.r.bottom <= p.h);
                    seen[i] = true;
                }
            }
        }
        assert!(seen.into_iter().all(|v| v));
        let control = |a: &App, id: &str| {
            Panel::build(a, h)
                .buttons
                .into_iter()
                .find(|b| b.id == id)
                .unwrap()
        };
        let slider = control(&a, "face_tilt");
        let x = (slider.r.left + slider.r.right) / 2;
        let y = slider.r.top + 12;
        let version = a.work.doc().version();
        a.observer_down(h, x, y, false);
        a.observer_move(h, x - 35, y);
        assert!(
            a.observer.scene(a.work.doc()).unwrap().figures[1]
                .face
                .eye_tilt
                < 0.
        );
        a.observer_move(h, x + 45, y);
        assert_eq!(a.work.doc().version(), version);
        a.observer_finish(false);
        assert_eq!(a.work.doc().version(), version + 1);
        let changed = a.work.doc().scene(id).unwrap().clone();
        assert_eq!(changed.camera, old.camera);
        assert_eq!(changed.figures[0], old.figures[0]);
        assert!(changed.figures[1].face.eye_tilt > 0.);
        sample(&mut a, "face-eyes-zh", 650, 745);
        action(&mut a, "undo");
        assert_eq!(a.work.doc().scene(id), Some(&old));
        action(&mut a, "redo");
        assert_eq!(a.work.doc().scene(id), Some(&changed));
        action(&mut a, "simple_face");
        assert!(!control(&a, "face_tilt").enabled);
        action(&mut a, "face_features");
        assert!(control(&a, "face_nose_y").enabled);
        assert!(!control(&a, "face_mouth_y").enabled);
        action(&mut a, "lockpose");
        assert!(!control(&a, "face_reset").enabled);
        assert!(!control(&a, "face_load").enabled);
        assert!(!control(&a, "face_nose_y").enabled);
        action(&mut a, "lockpose");
        action(&mut a, "face_reset");
        let f = &a.work.doc().scene(id).unwrap().figures[1];
        assert_eq!(f.face, FaceShape::default());
        assert!(f.simple_face);
        action(&mut a, "pose");
        assert_eq!(a.observer.camera, prior);
        DestroyWindow(a.hwnd);
    }
}

#[test]
fn face_presets_are_bounded_and_closeups_follow_gaze() {
    let mut f = Figure::new(Pose::Stand, Gesture3::Relax);
    f.face.chin = -0.45;
    f.face.nose_y = 0.21;
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/reference-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("face-{}.json", blank().doc().id()));
    std::fs::write(&path, f.face.to_json().unwrap()).unwrap();
    assert_eq!(face_ui::read(&path, Lang::En).unwrap(), f.face);
    std::fs::write(&path, vec![b' '; 16385]).unwrap();
    assert!(face_ui::read(&path, Lang::En).is_err());
    std::fs::remove_file(path).unwrap();
    for pose in Pose::ALL {
        let mut f = Figure::new(pose, Gesture3::Relax);
        f.gaze = 63.;
        f.yaw = 153.;
        for side in [false, true] {
            let cam = face_ui::close_up(&f, side);
            assert!(cam.valid());
            let [x, y, _] = cam.project(f.world(f[Joint::Head]), 480, 510).unwrap();
            assert!((x - 240.).abs() < 1. && (y - 255.).abs() < 1.);
        }
    }
}

#[test]
fn female_bust_drag_is_one_edit_and_disabled_on_male_base() {
    unsafe {
        let mut a = app();
        a.scene_text(a.hwnd, "scene.new", "").unwrap();
        let h = a.observer.hwnd;
        let id = a.observer.linked(a.work.doc()).unwrap();
        let slider = |a: &App| {
            Panel::build(a, h)
                .buttons
                .into_iter()
                .find(|b| b.id == "bust")
                .unwrap()
        };
        let original = a.work.doc().scene(id).unwrap().clone();
        assert_eq!(original.figures[0].base, BodyBase::Female);
        let b = slider(&a);
        assert!(b.enabled);
        let (x, y) = ((b.r.left + b.r.right) / 2, b.r.top + 12);
        let v = a.work.doc().version();
        a.observer_down(h, x, y, false);
        a.observer_move(h, x + 19, y);
        a.observer_move(h, x + 43, y);
        assert_eq!(a.work.doc().version(), v);
        a.observer_finish(false);
        assert_eq!(a.work.doc().version(), v + 1);
        let value = a.work.doc().scene(id).unwrap().figures[0].bust;
        assert!(value > original.figures[0].bust);
        assert!(a.work.e.undo());
        assert_eq!(a.work.doc().scene(id).unwrap(), &original);
        assert!(a.work.e.redo());
        action(&mut a, "male_shape");
        assert!(!slider(&a).enabled);
        action(&mut a, "female_shape");
        assert!(slider(&a).enabled);
        assert_eq!(a.work.doc().scene(id).unwrap().figures[0].bust, value);
        action(&mut a, "lockpose");
        assert!(!slider(&a).enabled);
        DestroyWindow(a.hwnd);
    }
}
#[test]
fn style_and_face_controls_keep_actor_and_body_choices_independent() {
    unsafe {
        let mut a = app();
        a.scene_text(a.hwnd, "scene.new", "").unwrap();
        let id = a.observer.linked(a.work.doc()).unwrap();
        action(&mut a, "addfig");
        action(&mut a, "female_shape");
        let old = a.work.doc().scene(id).unwrap().clone();
        action(&mut a, "anime_style");
        action(&mut a, "simple_face");
        let changed = a.work.doc().scene(id).unwrap();
        assert_eq!(changed.figures[0], old.figures[0]);
        let f = &changed.figures[1];
        assert_eq!(f.style, ModelStyle::Anime);
        assert!(f.simple_face);
        assert_eq!(f.shape(), BodyShape::FEMALE);
        for l in [Lang::Zh, Lang::ZhHans, Lang::Ja, Lang::Ko, Lang::En] {
            for compact in [true, false] {
                for (key, title, active, enabled) in model::choices(Some(f), l, false, compact) {
                    assert!(!enabled);
                    assert_eq!(
                        active,
                        matches!(key, "female_shape" | "anime_style" | "simple_face")
                    );
                    assert_eq!(title.starts_with('✓'), active);
                }
            }
        }
        assert!(a.work.e.undo());
        let f = &a.work.doc().scene(id).unwrap().figures[1];
        assert_eq!(f.style, ModelStyle::Anime);
        assert!(!f.simple_face);
        action(&mut a, "natural_style");
        assert_eq!(a.work.doc().scene(id).unwrap(), &old);
        action(&mut a, "lockpose");
        let p = Panel::layout(&a, 472, 418);
        for key in [
            "female_shape",
            "anime_style",
            "natural_style",
            "simple_face",
        ] {
            assert!(!p.buttons.iter().find(|b| b.id == key).unwrap().enabled);
        }
        DestroyWindow(a.hwnd);
    }
}
#[test]
fn pattern_choices_preserve_separates_and_roundtrip_only_clothes() {
    let mut g = Garment::default();
    for (i, expected) in [
        (0, Bottom::Off),
        (1, Bottom::Skirt),
        (2, Bottom::Skirt),
        (3, Bottom::Trousers),
        (4, Bottom::Trousers),
    ] {
        g = pattern_ui::choose(g, false, i).unwrap();
        assert_eq!(g.pieces().1, expected);
        assert_eq!(g.short_bottom(), matches!(i, 2 | 4));
    }
    g.cut[8] = -0.62;
    for (i, kind) in [
        (1, GarmentKind::ShortSleeve),
        (2, GarmentKind::LongSleeve),
        (0, GarmentKind::Off),
    ] {
        g = pattern_ui::choose(g, true, i).unwrap();
        assert_eq!(g.pieces(), (kind, Bottom::Trousers, false));
        assert_eq!(g.cut[8], -0.62);
    }
    assert!(pattern_ui::choose(g, true, 3).is_none());
    assert!(pattern_ui::choose(g, false, 5).is_none());
    assert!(pattern_ui::available(g, 10));
    assert!(!pattern_ui::available(g, 2));
    let skirt = pattern_ui::choose(g, false, 1).unwrap();
    assert!(!pattern_ui::available(skirt, 10));
    assert!(pattern_ui::available(skirt, 8));
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/reference-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("outfit-{}.json", blank().doc().id()));
    let json = g.to_json().unwrap();
    assert!(!json.contains("pose") && !json.contains("face"));
    std::fs::write(&path, json).unwrap();
    assert_eq!(pattern_ui::read(&path, Lang::En).unwrap(), g);
    std::fs::write(&path, FaceShape::default().to_json().unwrap()).unwrap();
    assert!(pattern_ui::read(&path, Lang::En).is_err());
    std::fs::remove_file(path).unwrap();
}

#[test]
fn pattern_sliders_undo_reset_and_lock_on_selected_actor() {
    unsafe {
        let mut a = app();
        a.scene_text(a.hwnd, "scene.new", "").unwrap();
        let id = a.observer.linked(a.work.doc()).unwrap();
        let h = a.observer.hwnd;
        action(&mut a, "addfig");
        action(&mut a, "clothes");
        let mut g =
            Garment::default().with_clothes(GarmentKind::LongSleeve, Bottom::Trousers, true);
        g.stiffness = 0.81;
        assert!(a.work.e.edit_scene(id, SceneEdit::Garment(1, g)));
        let mut seen = [false; GarmentCut::LEN];
        for group in ["cut_top", "cut_sleeves", "cut_lower"] {
            action(&mut a, group);
            let p = Panel::layout(&a, 468, 389);
            for b in &p.buttons {
                if let Some(i) = pattern_ui::index(b.id) {
                    assert!(b.enabled && !seen[i]);
                    seen[i] = true;
                    let reset = p
                        .buttons
                        .iter()
                        .find(|other| pattern_ui::reset_index(other.id) == Some(i))
                        .unwrap();
                    assert!(reset.r.left > b.r.right && reset.r.right <= p.w);
                    assert_eq!(reset.enabled, g.cut[i] != 0.);
                }
            }
        }
        assert!(seen.into_iter().all(|v| v));
        let button = |a: &App, id: &str| {
            Panel::build(a, h)
                .buttons
                .into_iter()
                .find(|b| b.id == id)
                .unwrap()
        };
        let slider = button(&a, "cut_leg_width");
        let x = (slider.r.left + slider.r.right) / 2;
        let y = slider.r.top + 12;
        let version = a.work.doc().version();
        a.observer_down(h, x, y, false);
        a.observer_move(h, x - 31, y);
        assert!(
            a.observer.scene(a.work.doc()).unwrap().figures[1]
                .garment
                .cut[10]
                < 0.
        );
        a.observer_move(h, x + 46, y);
        assert_eq!(a.work.doc().version(), version);
        a.observer_finish(false);
        assert_eq!(a.work.doc().version(), version + 1);
        let edited = a.work.doc().scene(id).unwrap().figures[1].garment;
        assert!(edited.cut[10] > 0.);
        assert_eq!(
            a.work.doc().scene(id).unwrap().figures[0].garment,
            Garment::default()
        );
        assert!(button(&a, "zero_leg_width").enabled);
        action(&mut a, "zero_leg_width");
        assert_eq!(a.work.doc().scene(id).unwrap().figures[1].garment, g);
        action(&mut a, "undo");
        assert_eq!(a.work.doc().scene(id).unwrap().figures[1].garment, edited);
        action(&mut a, "redo");
        assert_eq!(a.work.doc().scene(id).unwrap().figures[1].garment, g);
        action(&mut a, "cut_reset");
        let reset = a.work.doc().scene(id).unwrap().figures[1].garment;
        assert_eq!(reset.cut, GarmentCut::default());
        assert_eq!(reset.pieces(), g.pieces());
        assert_eq!(reset.stiffness, g.stiffness);
        action(&mut a, "lockpose");
        for key in [
            "outfit",
            "bottom",
            "outfit_load",
            "cut_leg_width",
            "zero_leg_width",
            "cut_reset",
        ] {
            assert!(!button(&a, key).enabled);
        }
        DestroyWindow(a.hwnd);
    }
}

#[test]
fn clothes_preview_undo_and_pose_lock() {
    unsafe {
        let mut a = app();
        a.scene_text(a.hwnd, "scene.new", "").unwrap();
        let h = a.observer.hwnd;
        let id = a.observer.linked(a.work.doc()).unwrap();
        action(&mut a, "clothes");
        assert_eq!(a.observer.tab, Tab::Clothes);
        let slider = |a: &App| {
            Panel::build(a, h)
                .buttons
                .into_iter()
                .find(|b| b.id == "stiffness")
                .unwrap()
        };
        assert!(!slider(&a).enabled);
        let g = Garment::default().with_clothes(GarmentKind::ShortSleeve, Bottom::Skirt, false);
        assert!(a.work.e.edit_scene(id, SceneEdit::Garment(0, g)));
        let b = slider(&a);
        assert!(b.enabled);
        let (x, y) = ((b.r.left + b.r.right) / 2, b.r.top + 12);
        let version = a.work.doc().version();
        a.observer_down(h, x, y, false);
        a.observer_move(h, x + 24, y);
        a.observer_move(h, x + 45, y);
        assert_eq!(a.work.doc().version(), version);
        assert!(
            a.observer.scene(a.work.doc()).unwrap().figures[0]
                .garment
                .stiffness
                > g.stiffness
        );
        a.observer_finish(false);
        assert_eq!(a.work.doc().version(), version + 1);
        sample(&mut a, "clothes-zh", 630, 705);
        assert!(a.work.e.undo());
        assert_eq!(a.work.doc().scene(id).unwrap().figures[0].garment, g);
        let thick = Panel::build(&a, h)
            .buttons
            .into_iter()
            .find(|b| b.id == "thickness")
            .unwrap();
        let x = (thick.r.left + thick.r.right) / 2;
        a.observer_down(h, x, thick.r.top + 12, false);
        a.observer_move(h, x + 50, thick.r.top + 12);
        a.observer_finish(false);
        let changed = a.work.doc().scene(id).unwrap().figures[0].garment;
        assert!(changed.thickness > g.thickness);
        assert_eq!(changed.stiffness, g.stiffness);
        action(&mut a, "pose");
        for (key, expected) in [
            ("male_shape", BodyShape::MALE),
            ("female_shape", BodyShape::FEMALE),
        ] {
            action(&mut a, key);
            let f = &a.work.doc().scene(id).unwrap().figures[0];
            assert_eq!(f.shape(), expected);
            assert_eq!(f.garment, changed);
        }
        action(&mut a, "clothes");
        action(&mut a, "lockpose");
        assert!(!slider(&a).enabled);
        DestroyWindow(a.hwnd);
    }
}
#[test]
fn observer_native_drag_sync_cancel_locks_and_independent_camera() {
    unsafe {
        let mut a = app();
        a.scene_text(a.hwnd, "scene.new", "").unwrap();
        let h = a.observer.hwnd;
        assert!(!h.is_null());
        let id = a.observer.linked(a.work.doc()).unwrap();
        let d = GetDpiForWindow(h).max(96) as i32;
        SetWindowPos(
            h,
            null_mut(),
            0,
            0,
            608 * d / 96,
            720 * d / 96,
            SWP_NOACTIVATE | SWP_NOZORDER,
        );
        let panel = Panel::build(&a, h);
        let s = a.work.doc().scene(id).unwrap();
        let camera = s.camera;
        let hand = s.joint_world(0, Joint::WristR).unwrap();
        let (x, y) = project(camera, hand, panel.view).unwrap();
        let before = a.work.doc().version();
        a.observer_down(h, x, y, false);
        assert!(matches!(
            a.observer.gesture.as_ref().unwrap().kind,
            Handle::Joint(0, Joint::WristR)
        ));
        a.observer_move(h, x - 42, y - 25);
        assert!(a.observer.gesture.as_ref().unwrap().edit.is_some());
        let (serial, pixels) = a.observer.canvas.take().unwrap().join().unwrap();
        assert_eq!(serial, a.observer.serial);
        assert!(pixels.is_some());
        assert_eq!(a.work.doc().version(), before);
        a.observer_finish(true);
        assert_eq!(a.work.doc().version(), before);
        a.observer_down(h, x, y, false);
        a.observer_move(h, x - 42, y - 25);
        a.observer_finish(false);
        let posed = a.work.doc().scene(id).unwrap().clone();
        assert_ne!(posed.joint_world(0, Joint::WristR).unwrap(), hand);
        assert_eq!(posed.camera, camera);
        a.work.prefs.lang = Lang::Ja;
        sample(&mut a, "pose-ja", 645, 749);
        action(&mut a, "lockall");
        let frozen = a.work.doc().scene(id).unwrap().clone();
        assert!(frozen.locks.locked());
        a.observer_down(h, x, y, false);
        a.observer_move(h, x - 98, y - 71);
        a.observer_finish(false);
        assert_ne!(a.observer.camera, camera);
        assert_eq!(a.work.doc().scene(id), Some(&frozen));
        action(&mut a, "light");
        action(&mut a, "locklight");
        a.work.prefs.lang = Lang::En;
        a.work.prefs.painter = false;
        a.observer.values = ValueMode::Three;
        sample(&mut a, "lighting-en", 646, 680);
        let old = a.work.doc().preview(true);
        a.observer_down(h, x, y, false);
        a.observer_move(h, x + 86, y - 42);
        a.observer_finish(false);
        let lamp = a.work.doc().scene(id).unwrap();
        assert_ne!(lamp.light, frozen.light);
        assert_eq!(lamp.figures, frozen.figures);
        assert_eq!(lamp.props, frozen.props);
        assert_eq!(lamp.camera, camera);
        assert_ne!(old, a.work.doc().preview(true));
        let previous = lamp.light;
        let controls = Panel::build(&a, h);
        let slider = controls
            .buttons
            .iter()
            .find(|b| b.id == "warmth")
            .unwrap()
            .r;
        let sx = (slider.left + slider.right) / 2;
        let sy = (slider.top + slider.bottom) / 2;
        let v = a.work.doc().version();
        a.observer_down(h, sx, sy, false);
        a.observer_move(h, sx + 37, sy);
        assert_eq!(a.work.doc().version(), v);
        assert!(a.observer.scene(a.work.doc()).unwrap().light.warmth > previous.warmth);
        a.observer_finish(false);
        assert_eq!(a.work.doc().version(), v + 1);
        assert!(a.work.doc().scene(id).unwrap().light.warmth > previous.warmth);
        assert!(a.work.e.undo());
        assert_eq!(a.work.doc().scene(id).unwrap().light, previous);
        action(&mut a, "compact");
        assert!(Panel::build(&a, h).compact);
        a.observer_down(h, x, y, false);
        assert_eq!(a.observer.gesture.as_ref().unwrap().kind, Handle::Orbit);
        a.observer_finish(true);
        action(&mut a, "reset");
        assert_eq!(a.observer.camera, camera);
        a.scene_text(a.hwnd, "scene.open", "").unwrap();
        assert_eq!(a.observer.hwnd, h);
        DestroyWindow(a.hwnd);
    }
}

#[test]
fn observer_menus_and_disabled_assistance_in_three_languages() {
    unsafe {
        let mut a = app();
        a.work.prefs.assists = false;
        let version = a.work.doc().version();
        assert!(a.scene_text(a.hwnd, "scene.compose", EXAMPLE).is_err());
        assert_eq!(a.work.doc().version(), version);
        a.scene_text(a.hwnd, "scene.new", "").unwrap();
        assert_eq!(a.work.doc().layer_count(), 2);
        for l in [Lang::Zh, Lang::ZhHans, Lang::Ja, Lang::Ko, Lang::En] {
            a.work.prefs.lang = l;
            let all = a.all_menus();
            let choices = all.iter().find(|m| m.key == "scene").unwrap();
            assert!(
                choices
                    .items
                    .iter()
                    .any(|i| i.key == "scene.open" && i.enabled)
            );
            assert!(
                choices
                    .items
                    .iter()
                    .any(|i| i.key == "scene.modify" && !i.enabled)
            );
            for group in ["settings", "layer"] {
                assert!(
                    all.iter()
                        .find(|m| m.key == group)
                        .unwrap()
                        .items
                        .iter()
                        .any(|i| i.key == "menu.scene")
                );
            }
            for tab in [
                Tab::Camera,
                Tab::Light,
                Tab::Props,
                Tab::Pose,
                Tab::Face,
                Tab::Clothes,
            ] {
                a.observer.tab = tab;
                for (w, h) in [(280, 243), (472, 418), (645, 730), (1040, 948)] {
                    let p = Panel::layout(&a, w, h);
                    for b in p.buttons {
                        assert!(b.r.right <= w && b.r.left >= 0);
                        assert!(b.r.top >= 0 && b.r.bottom <= h);
                        assert!(b.r.top >= p.view.bottom || b.r.bottom <= p.view.top);
                    }
                }
            }
        }
        DestroyWindow(a.hwnd);
    }
}

#[test]
fn observer_native_static_mesh_import_rotation_and_proxy_restore() {
    unsafe {
        let mut a = app();
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/reference-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("fixture.obj");
        std::fs::write(&path,b"v -2 0 2\nv 2 0 2\nv 2 0 -2\nv -2 0 -2\nv 0 4 0\nf 1 2 5\nf 2 3 5\nf 3 4 5\nf 4 1 5\nf 4 3 2 1\n").unwrap();
        let mesh = assets::read_mesh(&path, Lang::En).unwrap();
        a.load_scene_asset(None, None, mesh.clone()).unwrap();
        assert_eq!(a.observer.tab, Tab::Props);
        let id = a.observer.linked(a.work.doc()).unwrap();
        a.scene_text(a.hwnd, "scene.open", "").unwrap();
        let h = a.observer.hwnd;
        assert!(!h.is_null());
        let d = GetDpiForWindow(h).max(96) as i32;
        SetWindowPos(
            h,
            null_mut(),
            0,
            0,
            582 * d / 96,
            676 * d / 96,
            SWP_NOACTIVATE | SWP_NOZORDER,
        );
        let panel = Panel::build(&a, h);
        let button = panel.buttons.iter().find(|b| b.id == "rotate").unwrap().r;
        let (x, y) = (button.left + 10, button.top + 10);
        a.observer_down(h, x, y, false);
        a.observer_move(h, x + 45, y);
        a.observer_finish(false);
        let p = &a.work.doc().scene(id).unwrap().props[0];
        assert!(p.yaw > 1.);
        assert_eq!(p.asset.as_ref(), Some(&mesh));
        let expected = a.work.doc().preview(true);
        sample(&mut a, "import-zh", 620, 720);
        action(&mut a, "unmesh");
        assert_eq!(a.work.doc().scene(id).unwrap().mesh_triangles(), 0);
        assert_ne!(a.work.doc().preview(true), expected);
        a.load_scene_asset(Some(id), Some(0), mesh).unwrap();
        assert_eq!(a.work.doc().preview(true), expected);
        DestroyWindow(a.hwnd);
    }
}
