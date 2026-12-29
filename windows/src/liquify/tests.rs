use super::*;

fn painted() -> App {
    let mut a =
        App::init(std::env::temp_dir().join(format!("irism-liquify-{}", blank().doc().id())));
    a.w = 1360;
    a.h = 900;
    a.zoom = 2.;
    let mut engine = Engine::new(128, 128, 1).unwrap();
    assert!(engine.select_rect([30, 30, 64, 96], false, Combine::Replace));
    assert!(engine.fill([240, 40, 60, 255]));
    engine.deselect();
    a.work = Studio::new(engine);
    a.screen = vec![0; 128 * 128 * 4];
    a.liquify_or_live_render().unwrap();
    a.liquify_brush.diameter = 54.;
    a
}
fn command(a: &mut App, id: &str) {
    unsafe { a.invoke(null_mut(), id) }
}
fn press(a: &mut App, k: u16) {
    unsafe { a.key(null_mut(), k) }
}
fn stroke(a: &mut App, y: f32, cancel: bool) {
    let (x0, y0) = a.project([62., y]);
    let (x1, y1) = a.project([81., y]);
    unsafe { a.down(null_mut(), x0 as f32, y0 as f32, 1., false, Source::Mouse) }
    assert!(a.drag == Drag::Liquify);
    a.motion(x1 as f32, y1 as f32, 1.);
    assert!(a.liquify_dirty_bounds().is_some());
    a.finish(cancel);
}
#[test]
fn live_preview_before_history_and_single_commit() {
    let mut a = painted();
    let version = a.work.doc().version();
    let history = a.work.e.history_position();
    let original = a.screen.clone();
    command(&mut a, "liquify.open");
    stroke(&mut a, 50., false);
    a.liquify_or_live_render().unwrap();
    let first = a.screen.clone();
    assert!(first != original);
    stroke(&mut a, 78., false);
    a.liquify_or_live_render().unwrap();
    let last = a.screen.clone();
    assert!(last != first);
    press(&mut a, VK_B);
    a.liquify_or_live_render().unwrap();
    assert!(a.screen == original);
    command(&mut a, "undo");
    a.liquify_or_live_render().unwrap();
    assert!(a.screen == first);
    command(&mut a, "redo");
    a.liquify_or_live_render().unwrap();
    assert!(a.screen == last);
    assert_eq!(a.work.doc().version(), version);
    assert_eq!(a.work.e.history_position(), history);
    press(&mut a, VK_RETURN);
    assert!(a.liquify.is_none());
    a.liquify_or_live_render().unwrap();
    assert!(a.screen == last);
    assert_eq!(a.work.e.history_position().0, history.0 + 1);
    assert!(a.work.e.undo());
    a.liquify_or_live_render().unwrap();
    assert!(a.screen == original);
}
#[test]
fn cancelled_input_reset_and_modal_commands_preserve_document() {
    let mut a = painted();
    let version = a.work.doc().version();
    let original = a.screen.clone();
    command(&mut a, "liquify.open");
    command(&mut a, "transform");
    assert!(a.transform_ui.is_none());
    stroke(&mut a, 62., true);
    assert!(!a.liquify.as_ref().unwrap().session.can_undo());
    stroke(&mut a, 62., false);
    command(&mut a, "liquify.reset");
    a.liquify_or_live_render().unwrap();
    assert!(a.screen == original);
    command(&mut a, "undo");
    a.liquify_or_live_render().unwrap();
    assert!(a.screen != original);
    press(&mut a, VK_ESCAPE);
    assert!(a.liquify.is_none());
    a.liquify_or_live_render().unwrap();
    assert!(a.screen == original);
    assert_eq!(a.work.doc().version(), version);
    a.work = Studio::new(Engine::new(128, 128, 1).unwrap());
    command(&mut a, "liquify.open");
    assert!(a.liquify.is_none());
}
#[test]
fn localized_entry_points_modes_and_controls() {
    let mut a = painted();
    command(&mut a, "liquify.open");
    for lang in [Lang::Zh, Lang::Ja, Lang::En] {
        a.work.prefs.lang = lang;
        for (i, (mode, _)) in MODES.iter().enumerate() {
            press(&mut a, VK_1 + i as u16);
            assert_eq!(a.liquify_brush.mode, *mode);
            let menus = a.all_menus();
            for key in ["edit", "fx.warp"] {
                let m = menus.iter().find(|m| m.key == key).unwrap();
                assert!(
                    m.items
                        .iter()
                        .any(|item| item.key == "liquify.open" && !item.title.is_empty())
                );
            }
            let m = menus.iter().find(|m| m.key == "liquify").unwrap();
            assert_eq!(m.items.iter().take(6).filter(|it| it.checked).count(), 1);
            assert_eq!(m.items[i].title, title(*mode, lang));
        }
    }
    let pressure = a.liquify_brush.pressure;
    press(&mut a, VK_P);
    assert_ne!(pressure, a.liquify_brush.pressure);
    let area = a.view_area();
    let x = (area.left + area.right) / 2;
    let y = area.top + 7 + 6 + 28 + 12;
    let (r, key) = a.liquify_hit(x - 30, y).unwrap();
    assert_eq!(key, "size");
    assert!(!a.liquify_cursor(x - 30, y));
    unsafe {
        a.down(
            null_mut(),
            (x - 30) as f32,
            y as f32,
            1.,
            false,
            Source::Mouse,
        )
    }
    assert!(a.drag == Drag::LiquifySlider(true));
    a.motion(r.left as f32, y as f32, 1.);
    assert_eq!(a.liquify_brush.diameter, 6.);
    a.motion(r.right as f32, y as f32, 1.);
    assert_eq!(a.liquify_brush.diameter, 1024.);
    a.finish(false);
    command(&mut a, "liquify.move");
    assert!(a.liquify_hit(x - 30, y).is_none());
}

#[test]
fn stationary_twirl_uses_timer_and_lost_capture_restores_the_preview() {
    let mut a = painted();
    let original = a.screen.clone();
    command(&mut a, "liquify.open");
    command(&mut a, "liquify.clockwise");
    let (x, y) = a.project([63., 64.]);
    let (x, y) = (x as f32, y as f32);
    unsafe { a.down(null_mut(), x, y, 0.7, false, Source::Ink) }
    assert!(a.drag == Drag::Liquify);
    a.liquify_or_live_render().unwrap();
    let first = a.screen.clone();
    assert!(first != original);
    a.liquify.as_mut().unwrap().motion = Instant::now() - std::time::Duration::from_millis(250);
    assert!(a.liquify_hold());
    a.liquify_or_live_render().unwrap();
    assert!(a.screen != first);
    a.finish(true);
    assert!(!a.liquify_hold());
    a.liquify_or_live_render().unwrap();
    assert!(a.screen == original);
}
