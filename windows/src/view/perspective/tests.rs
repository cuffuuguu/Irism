use super::*;

fn app() -> App {
    let mut a =
        App::init(std::env::temp_dir().join(format!("irism-perspective-{}", blank().doc().id())));
    a.w = 1400;
    a.h = 900;
    a.dpi = 144;
    a.work = Studio::new(Engine::new(512, 384, 1).unwrap());
    a.work.prefs.assists = false;
    a.work.choose(Tool::Ink);
    a.screen.resize(512 * 384 * 4, 255);
    a
}

#[test]
fn guide_only_is_visible_and_draggable_without_snapping() {
    let mut a = app();
    let p = a.projection();
    let [one, _] = a.work.view.perspective.points(p.size);
    let (x, y) = p.project(one);
    assert_eq!(a.perspective_hit(x, y), None);
    a.apply_view_command("view.perspective.show", "").unwrap();
    assert_eq!(a.perspective_hit(x, y), Some(RulerHandle::Axis(0)));
    assert!(!a.work.view.perspective.enabled);
    assert!(a.work.begin(Sample::new(120., 130., 1.), false, None));
    a.work.update(Sample::new(199., 175., 1.));
    assert!(a.work.perspective_contact().is_none());
    a.work.cancel();
    a.apply_view_command("view.perspective.enable", "").unwrap();
    a.apply_view_command("view.perspective.enable", "").unwrap();
    assert_eq!(a.perspective_hit(x, y), Some(RulerHandle::Axis(0)));
    a.apply_view_command("view.perspective.show", "").unwrap();
    assert_eq!(a.perspective_hit(x, y), None);
    assert!(!a.work.e.can_undo());
}

#[test]
fn perspective_native_brush_keeps_one_canvas_vp_when_screen_axes_change() {
    let mut a = app();
    a.apply_view_command("view.perspective.set_a", "-200 72")
        .unwrap();
    for (angle, mx, my) in [
        (0., false, false),
        (36., true, false),
        (-83., false, true),
        (90., true, true),
    ] {
        a.work.angle = angle;
        a.work.mirror_x = mx;
        a.work.view.mirror_y = my;
        a.pan = (11, -19);
        let proj = a.projection();
        let (x, y) = proj.project([228., 232.]);
        unsafe {
            a.down(null_mut(), x as f32, y as f32, 0.4, false, Source::Ink);
        }
        assert!(a.drag == Drag::Draw);
        for p in [[120., 180.], [319., 115.], [345., 307.]] {
            let (x, y) = proj.project(p);
            a.motion(x as f32, y as f32, 0.8);
        }
        a.finish(false);
        let path = &a.work.doc().traces(0).unwrap()[0].path;
        assert!(path.len() >= 3);
        for p in &path[1..] {
            let u = path[0].x + 200.;
            let v = path[0].y - 72.;
            let residual = ((p.x + 200.) * v - (p.y - 72.) * u).abs() / u.hypot(v);
            assert!(residual < 0.001, "angle={angle} residual={residual}");
        }
        assert!(a.work.e.undo());
    }
    unsafe {
        a.invoke(null_mut(), "view.perspective.enable");
    }
    let (x, y) = a.project([228., 232.]);
    unsafe {
        a.down(null_mut(), x as f32, y as f32, 1., false, Source::Ink);
    }
    let (x, y) = a.project([321., 87.]);
    a.motion(x as f32, y as f32, 0.6);
    let free = a.projection().unproject(x as f32, y as f32);
    assert_eq!(a.work.gesture().unwrap().2, free);
    a.finish(true);
}

#[test]
fn perspective_handle_click_drag_level_and_cancel_are_non_destructive() {
    for guide in [false, true] {
        let mut a = app();
        if guide {
            assert!(a.work.e.init_workflow(WorkflowKind::Illustration));
        }
        assert_eq!(a.guide_height() > 0, guide);
        let before = a.work.doc().encode();
        for (mx, my) in [(false, false), (true, false), (false, true), (true, true)] {
            a.apply_view_command("view.perspective.reset", "").unwrap();
            a.apply_view_command("view.perspective.a", "").unwrap();
            a.work.angle = 32.;
            a.work.mirror_x = mx;
            a.work.view.mirror_y = my;
            let p = a.projection();
            let old = a.work.view.perspective;
            let [one, two] = old.points(p.size);
            let (x, y) = p.project(two);
            let (u, v) = p.project([362., 281.]);
            assert_eq!(a.perspective_hit(x, y), Some(RulerHandle::Axis(1)));
            // motion() polls the live keyboard. Explicitly test each Shift
            // state so typing in another window cannot change this gesture.
            for (ox, oy) in [(0, 0), (4, -3)] {
                assert_eq!(
                    a.perspective_hit(x + ox, y + oy),
                    Some(RulerHandle::Axis(1))
                );
                a.start_point_drag(RulerHandle::Axis(1), x + ox, y + oy);
                let Drag::Vanishing(d) = a.drag else { panic!() };
                a.move_point(d, (u + ox) as f32, (v + oy) as f32, false);
                let moved = a.work.view.perspective.points(p.size)[1];
                assert_eq!(
                    p.project(moved),
                    (u, v),
                    "guide={guide}, mirror={mx}/{my}, offset={ox}/{oy}"
                );
                assert!(
                    (moved[0] - 362.).abs() < 1.5 && (moved[1] - 281.).abs() < 1.5,
                    "{moved:?}"
                );
                a.finish(true);
                assert_eq!(a.work.view.perspective, old);
            }
            a.start_point_drag(RulerHandle::Axis(1), x, y);
            let Drag::Vanishing(d) = a.drag else { panic!() };
            a.move_point(d, u as f32, v as f32, true);
            a.finish(false);
            assert!(a.work.view.perspective.second);
            let [first, second] = a.work.view.perspective.points(p.size);
            assert_eq!(first, one);
            assert_eq!(second[1], one[1]);
            assert!((second[0] - 362.).abs() < 1.5);
            assert_eq!(before, a.work.doc().encode());
            assert!(!a.work.e.can_undo());
        }
    }
}

#[test]
fn perspective_commands_are_reachable_from_the_view_menu() {
    let mut a = app();
    let menus = a.all_menus();
    assert!(
        menus
            .iter()
            .find(|m| m.key == "view")
            .unwrap()
            .items
            .iter()
            .any(|i| i.key == "menu.view.perspective")
    );
    let options = &menus
        .iter()
        .find(|m| m.key == "view.perspective")
        .unwrap()
        .items;
    for id in ["view.perspective.set_a", "view.perspective.set_b"] {
        assert!(options.iter().any(|i| i.key == id && i.value.is_some()));
    }
    unsafe {
        a.invoke(null_mut(), "view.perspective.b");
    }
    assert!(a.work.view.snaps() && a.work.view.perspective.second);
    unsafe {
        a.invoke(null_mut(), "view.snap");
    }
    assert!(!a.work.view.snaps());
}

#[test]
fn third_axis_and_curved_ruler_handles_work_when_the_canvas_is_flipped() {
    let mut a = app();
    let before = a.work.doc().encode();
    a.work.angle = -21.;
    a.work.mirror_x = true;
    a.apply_view_command("view.perspective.three", "").unwrap();
    a.apply_view_command("view.perspective.set_c", "256 -800")
        .unwrap();
    let p = a.projection();
    let check = |a: &mut App, grip| {
        let old = a.work.view.perspective;
        let q = a
            .ruler_handles()
            .into_iter()
            .find(|v| v.0 == grip)
            .unwrap()
            .1;
        let (x, y) = p.project(q);
        assert_eq!(a.perspective_hit(x, y), Some(grip));
        a.start_point_drag(grip, x, y);
        let Drag::Vanishing(d) = a.drag else { panic!() };
        a.move_point(d, (x + 41) as f32, (y + 12) as f32, false);
        assert_ne!(a.work.view.perspective, old);
        a.finish(true);
        assert_eq!(a.work.view.perspective, old);
    };
    check(&mut a, RulerHandle::Axis(2));
    a.apply_view_command("view.perspective.fish", "").unwrap();
    for grip in [
        RulerHandle::Axis(2),
        RulerHandle::Center,
        RulerHandle::Radius,
    ] {
        check(&mut a, grip);
    }
    assert!(a.work.doc().encode() == before);
}
