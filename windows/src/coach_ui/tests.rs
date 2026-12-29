use super::*;

fn fresh() -> App {
    let dir = std::env::temp_dir().join(format!("irism-coach-{}", blank().doc().id()));
    let mut a = App::init(dir);
    a.work = Studio::new(Engine::new(340, 211, 1).unwrap());
    a.work.e.fill([46, 66, 98, 255]);
    a.work
        .e
        .select_rect([58, 17, 272, 190], true, Combine::Replace);
    a.work.e.gradient(
        [60., 100.],
        [244., 100.],
        [198, 127, 136, 255],
        [239, 216, 131, 255],
        false,
    );
    a.work.choose(Tool::Lasso);
    a.work.prefs.gamma = 1.65;
    a.work.brush.rgb = [79, 176, 132];
    a.work.prefs.lang = Lang::En;
    a.w = 880;
    a.h = 600;
    a
}
fn ready(a: &mut App) {
    let t = Instant::now();
    while a.coach.as_ref().unwrap().worker.is_some() {
        a.poll_coach();
        assert!(t.elapsed().as_secs() < 20);
        thread::yield_now();
    }
    assert!(a.coach.as_ref().unwrap().study.is_some());
}
fn find(a: &App, action: Action) -> RECT {
    let panel = a.coach.as_ref().unwrap();
    panel
        .controls(a.w, a.h)
        .iter()
        .find(|(k, _)| *k == action)
        .unwrap_or_else(|| panic!("{action:?}"))
        .1
}
fn centre(r: RECT) -> (f32, f32) {
    (
        (r.left + r.right) as f32 * 0.5,
        (r.top + r.bottom) as f32 * 0.5,
    )
}
fn click(a: &mut App, action: Action) {
    let (x, y) = centre(find(a, action));
    unsafe {
        a.down(null_mut(), x, y, 1., false, Source::Mouse);
    }
    a.finish(false);
}
fn stroke(a: &mut App) {
    let (x, y) = centre(find(a, Action::Draw));
    unsafe {
        a.tilt = (20., -38.);
        a.down(null_mut(), x - 50., y, 1., false, Source::Mouse);
        assert!(a.wintab_sample(null_mut(), x - 50., y, 0.24, false));
        assert!(a.wintab_sample(null_mut(), x, y, 0.93, false));
        assert!(a.wintab_sample(null_mut(), x + 50., y, 0.55, false));
        assert!(a.wintab_sample(null_mut(), x + 51., y, 0., false));
    }
}

#[test]
fn coach_mouse_and_wintab_share_one_trial_undo_and_explicit_accept() {
    let mut a = fresh();
    let data = a.work.doc().encode();
    let history = a.work.e.history_position();
    let original_colour = a.work.brush.rgb;
    unsafe {
        a.invoke(null_mut(), "coach.brush");
    }
    assert!(a.coach.as_ref().unwrap().worker.is_none());
    a.coach.as_mut().unwrap().req.phrase = "fluffy hair".into();
    click(&mut a, Action::Suggest);
    ready(&mut a);
    click(&mut a, Action::Offer(0));
    assert_eq!(a.work.tool, Tool::Lasso);
    let panel = a.coach.as_ref().unwrap();
    assert_eq!(panel.pad.tool, Tool::Flat);
    assert_eq!(panel.pad.prefs.gamma, a.work.prefs.gamma);
    stroke(&mut a);
    assert_eq!(a.meter.source, Source::WinTab);
    assert_eq!(a.coach.as_ref().unwrap().pad.e.history_position(), (1, 1));
    click(&mut a, Action::Undo);
    assert_eq!(a.coach.as_ref().unwrap().pad.e.history_position(), (0, 1));
    click(&mut a, Action::Redo);
    click(&mut a, Action::Pad(true));
    assert_eq!(a.coach.as_ref().unwrap().pad.e.history_position(), (0, 0));
    click(&mut a, Action::Pad(false));
    assert_eq!(a.coach.as_ref().unwrap().pad.e.history_position(), (1, 1));
    click(&mut a, Action::Accept(true, false));
    assert!(a.coach.is_none());
    assert_eq!(a.work.tool, Tool::Flat);
    assert_eq!(a.work.brush.rgb, original_colour);
    assert_eq!(a.work.doc().encode(), data);
    assert_eq!(a.work.e.history_position(), history);
}

#[test]
fn coach_opt_in_palette_analysis_and_close_without_edits() {
    let mut a = fresh();
    let data = a.work.doc().encode();
    let rgb = a.work.brush.rgb;
    let area = a.work.e.selection().unwrap().bounds();
    unsafe {
        a.invoke(null_mut(), "coach.colour");
    }
    ready(&mut a);
    assert_eq!(a.coach.as_ref().unwrap().hints, Aids::default());
    click(&mut a, Action::Teach);
    assert!(!a.coach.as_ref().unwrap().guessed);
    click(&mut a, Action::Guess);
    click(&mut a, Action::Palette);
    assert!(!a.coach.as_ref().unwrap().hints.analysis);
    click(&mut a, Action::Analyse);
    click(&mut a, Action::Teach);
    assert!(!a.coach.as_ref().unwrap().hints.lesson);
    click(&mut a, Action::Lock);
    click(&mut a, Action::Channel(0));
    assert!(grey(a.coach.as_ref().unwrap().pad.brush.rgb).abs_diff(grey(rgb)) <= 1);
    click(&mut a, Action::Glaze);
    stroke(&mut a);
    let panel = a.coach.as_ref().unwrap();
    assert_ne!(panel.before.bgra, panel.after.bgra);
    assert!(panel.reading.is_some());
    click(&mut a, Action::Preview(Preview::Greyscale));
    let panel = a.coach.as_ref().unwrap();
    assert!(
        panel
            .before
            .bgra
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| p[0] == p[1] && p[1] == p[2])
    );
    click(&mut a, Action::Undo);
    let panel = a.coach.as_ref().unwrap();
    assert_eq!(panel.before.bgra, panel.after.bgra);
    click(&mut a, Action::Hide);
    assert_eq!(a.coach.as_ref().unwrap().hints, Aids::default());
    unsafe {
        a.key(null_mut(), VK_ESCAPE);
    }
    assert!(a.coach.is_none());
    assert_eq!(a.work.preview, Preview::Normal);
    assert_eq!(a.work.tool, Tool::Lasso);
    assert_eq!(a.work.brush.rgb, rgb);
    assert_eq!(a.work.doc().encode(), data);
    assert_eq!(a.work.e.selection().unwrap().bounds(), area);
}

#[test]
fn coach_disabled_aids_and_cancelled_samples_do_not_mutate_art() {
    let mut a = fresh();
    a.work.prefs.assists = false;
    a.open_coach(false);
    let data = a.work.doc().encode();
    let p = a.coach.as_ref().unwrap();
    assert!(!p.controls(a.w, a.h).iter().any(|(k, _)| matches!(
        k,
        Action::Suggest | Action::Teach | Action::Palette | Action::Analyse
    )));
    let (x, y) = centre(find(&a, Action::Draw));
    unsafe {
        a.down(null_mut(), x, y, 0.61, false, Source::Ink);
    }
    assert!(a.coach.as_ref().unwrap().pad.busy());
    a.finish(true);
    assert!(!a.coach.as_ref().unwrap().pad.e.can_undo());
    click(&mut a, Action::Close);
    assert_eq!(a.work.doc().encode(), data);
}

#[test]
fn coach_explicit_expert_handoff_and_eyedropper_deduplication() {
    let mut a = fresh();
    a.suggest_brushes("  ふわっとした髪  ");
    ready(&mut a);
    let panel = a.coach.as_ref().unwrap();
    assert_eq!(panel.req.phrase, "ふわっとした髪");
    assert!(panel.hints.brushes);
    assert_eq!(a.work.tool, Tool::Lasso);
    click(&mut a, Action::Tab(true));
    click(&mut a, Action::Sample);
    let original = a.work.brush.rgb;
    let (x, y) = centre(find(&a, Action::Draw));
    unsafe {
        a.down(null_mut(), x, y, 1., false, Source::Mouse);
        assert!(a.wintab_sample(null_mut(), x, y, 0.25, false));
        assert!(a.wintab_sample(null_mut(), x, y, 0., false));
    }
    let panel = a.coach.as_ref().unwrap();
    assert!(!panel.sample && !panel.pad.e.can_undo());
    assert_ne!(panel.pad.brush.rgb, original);
    let picked = panel.pad.brush.rgb;
    click(&mut a, Action::Accept(false, true));
    assert_eq!(a.work.brush.rgb, picked);
    assert_eq!(a.work.tool, Tool::Lasso);
}

#[test]
fn coach_m26_hover_uses_the_trial_brush_only_over_the_pad() {
    let mut a = fresh();
    a.dpi = 144;
    a.work.angle = 45.;
    a.work.mirror_x = true;
    a.work.view.mirror_y = true;
    a.open_coach(false);
    let p = a.coach.as_mut().unwrap();
    p.pad.choose(Tool::Flat);
    p.pad.dynamics.angle = 0.;
    p.pad.dynamics.aspect = 0.25;
    p.pad.brush.diameter = 100.;
    let r = find(&a, Action::Draw);
    let (x, y) = centre(r);
    a.tip.position = Some((x, y));
    let tip = a.tip_outline().unwrap();
    assert!(tip.bounds.right - tip.bounds.left > 2 * (tip.bounds.bottom - tip.bounds.top));
    assert_eq!(tip.clip.left, (r.left as f32 * 1.5).round() as i32);
    assert_eq!(tip.clip.bottom, (r.bottom as f32 * 1.5).round() as i32);
    a.flow.cursor = pointer_preview::Style::Round;
    let round = a.tip_outline().unwrap().bounds;
    assert_eq!(round.right - round.left, round.bottom - round.top);
    a.flow.cursor = pointer_preview::Style::Cross;
    assert!(a.tip_outline().is_none());
    a.flow.cursor = pointer_preview::Style::Shape;
    a.tip.position = Some(centre(find(&a, Action::Close)));
    assert!(a.tip_outline().is_none());
    assert!(!unsafe { a.sync_pointer_icon(null_mut()) });
    click(&mut a, Action::Close);
    assert!(a.tip.old.is_none() && a.tip.position.is_none() && a.tip.frame.is_none());
    assert_eq!(a.work.tool, Tool::Lasso);
    assert_eq!(a.work.angle, 45.);
}

#[test]
fn coach_native_menu_is_opt_in_and_no_canvas_commands_leak() {
    let mut a = fresh();
    for l in [Lang::Zh, Lang::Ja, Lang::En] {
        a.work.prefs.lang = l;
        let menus = a.all_menus();
        let window = menus.iter().find(|g| g.key == "settings").unwrap();
        assert!(window.items.iter().any(|i| i.key == "menu.coach"));
        let group = menus.iter().find(|g| g.key == "coach").unwrap();
        assert!(group.items.iter().all(|i| !i.title.is_empty()));
    }
    let initial = a.work.doc().encode();
    let history = a.work.e.history_position();
    unsafe {
        a.invoke(null_mut(), "assist");
        assert!(!a.work.prefs.assists);
        a.invoke(null_mut(), "coach.brush");
        a.invoke(null_mut(), "layer.add");
        a.invoke(null_mut(), "undo");
        a.key(null_mut(), VK_DELETE);
        a.key(null_mut(), VK_ESCAPE);
    }
    assert_eq!(a.work.e.history_position(), history);
    assert_eq!(a.work.doc().encode(), initial);
    assert!(!a.work.prefs.assists);
}

// A private 32-bit DIB, no desktop capture, user workspace or visible HWND.
unsafe fn render(panel: &mut Panel, w: i32, h: i32, dark: bool) -> Vec<u8> {
    let dc = CreateCompatibleDC(null_mut());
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
    panel.paint(dc, w, h, dark);
    GdiFlush();
    let mut pixels = std::slice::from_raw_parts(bits.cast::<u8>(), (w * h * 4) as usize).to_vec();
    SelectObject(dc, old);
    DeleteObject(image);
    DeleteDC(dc);
    for p in pixels.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
        p[3] = 255;
    }
    pixels
}

#[test]
fn coach_native_layout_in_all_locales() {
    let mut a = fresh();
    a.open_coach(true);
    ready(&mut a);
    click(&mut a, Action::Teach);
    click(&mut a, Action::Guess);
    click(&mut a, Action::Palette);
    click(&mut a, Action::Analyse);
    click(&mut a, Action::Glaze);
    stroke(&mut a);
    let p = a.coach.as_mut().unwrap();
    p.hints.brushes = true;
    p.lesson = Lesson::Light;
    for lang in [Lang::Zh, Lang::Ja, Lang::En] {
        p.language = lang;
        p.pad.prefs.lang = lang;
        p.req.phrase = lang
            .text("蓬鬆的頭髮", "ふわっとした髪", "Fluffy hair")
            .into();
        for colour in [true, false] {
            p.colour = colour;
            for (w, h) in [(864, 596), (1120, 810), (1920, 1040)] {
                let controls = p.controls(w, h);
                for &(key, r) in &controls {
                    assert!(r.left >= 0 && r.top >= 0 && r.right <= w && r.bottom <= h);
                    let (x, y) = centre(r);
                    assert_eq!(p.locate(w, h, x as i32, y as i32).unwrap().0, key);
                }
            }
            let pixels = unsafe { render(p, 880, 600, lang != Lang::Ja) };
            assert!(
                pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|c| c[0] > 150 && c[1] < 145)
            );
            if std::env::var_os("IRISM_TEST_COACH_LAYOUT").is_some() {
                let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../target")
                    .join(format!("coach-{}-{colour}.png", lang.id()));
                Engine::from_rgba(880, 600, &pixels)
                    .unwrap()
                    .doc()
                    .export(&path, true)
                    .unwrap();
            }
        }
    }
}
