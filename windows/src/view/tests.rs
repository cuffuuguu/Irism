use super::*;

fn app(width: usize, height: usize) -> App {
    let mut a = App::init(std::env::temp_dir().join(format!("irism-view-{}", blank().doc().id())));
    a.work = Studio::new(Engine::new(width, height, 1).unwrap());
    a.screen.resize(width * height * 4, 255);
    a.w = 1420;
    a.h = 950;
    a
}
fn down(a: &mut App, x: i32, y: i32) {
    unsafe { a.down(null_mut(), x as f32, y as f32, 1., false, Source::Mouse) }
}
fn invoke(a: &mut App, id: &str) {
    unsafe { a.invoke(null_mut(), id) }
}

#[test]
fn actual_double_print_and_fit_use_device_pixels() {
    let mut a = app(953, 511);
    for dpi in [96, 120, 144, 192] {
        a.dpi = dpi;
        invoke(&mut a, "view.actual");
        let r = a.projection().frame(dpi as f32 / 96.);
        assert_eq!((r.right - r.left, r.bottom - r.top), (953, 511));
        invoke(&mut a, "view.rulers");
        invoke(&mut a, "view.scrollbars");
        assert!((a.scale() * dpi as f32 / 96. - 1.).abs() < 0.0001);
        invoke(&mut a, "view.double");
        assert!((a.scale() * dpi as f32 / 96. - 2.).abs() < 0.0001);
        a.apply_view_command("view.screen_dpi", "120").unwrap();
        invoke(&mut a, "view.print");
        assert!((a.scale() * dpi as f32 / 96. - 0.4).abs() < 0.0001);
        for angle in [0., 15., 45., 90., 174., -33.] {
            a.work.angle = angle;
            invoke(&mut a, "view.fit");
            let p = a.projection();
            for corner in [[0., 0.], [953., 0.], [953., 511.], [0., 511.]] {
                let (x, y) = p.project(corner);
                assert!(hit(p.area, x, y));
            }
            invoke(&mut a, "view.optimize");
            let z = a.scale() * dpi as f32 / 96.;
            assert!(z <= p.scale * dpi as f32 / 96. + 1e-5);
            let ratio = if z < 1. { 1. / z } else { z };
            assert!((ratio - ratio.round()).abs() < 1e-5)
        }
    }
}
#[test]
fn rotate_flip_zoom_preserve_focus_and_input_mapping() {
    let mut a = app(1443, 907);
    a.dpi = 144;
    a.zoom = 2.;
    a.pan = (77, -149);
    let (cx, cy) = a.center();
    for cmd in [
        "view.flip_y",
        "view.left90",
        "view.flip",
        "view.right",
        "view.left",
        "view.reset",
    ] {
        let p = a.center_point();
        invoke(&mut a, cmd);
        assert_eq!(a.project(p), (cx, cy));
        for (dx, dy) in [(0, 0), (100, -27), (-45, 86)] {
            let (x, y) = (cx + dx, cy + dy);
            let s = a.point(x as f32, y as f32, 0.76);
            assert_eq!(a.project([s.x, s.y]), (x, y));
            assert_eq!(s.pressure, 0.76);
        }
        let (x, y) = (cx + 55, cy - 33);
        let p = a.point(x as f32, y as f32, 1.);
        a.zoom_to(x, y, 1.15);
        assert_eq!(a.project([p.x, p.y]), (x, y))
    }
    invoke(&mut a, "view.center");
    assert_eq!(a.pan, (0, 0))
}
#[test]
fn dragging_a_ruler_and_a_scrollbar_never_draws() {
    let mut a = app(1300, 1600);
    let before = a.work.doc().encode();
    invoke(&mut a, "view.rulers");
    for angle in [0., 90., -136.] {
        a.work.angle = angle;
        let proj = a.projection();
        let (x, y) = a.center();
        down(&mut a, x, proj.area.top - 7);
        assert!(matches!(a.drag, Drag::Guide(..)));
        a.motion(x as f32, y as f32, 0.8);
        a.finish(false);
        let guide = a.work.view.guides[0];
        let axis = proj.ruler_axis(1);
        assert_eq!(
            guide,
            Guide {
                axis,
                at: proj.size[axis] * 0.5
            }
        );
        assert_eq!(a.guide_hit(x, y), Some(0));
        a.drag = Drag::Guide(axis, Some(0));
        a.motion(x as f32 + 15., y as f32 + 15., 0.8);
        a.finish(true);
        assert_eq!(a.work.view.guides[0], guide);
        a.drag = Drag::Guide(axis, Some(0));
        a.motion(x as f32, proj.area.top as f32 - 2., 0.8);
        a.finish(false);
        assert!(a.work.view.guides.is_empty());
    }
    for axis in 0..2 {
        let thumb = a.scrollbar(&a.projection(), axis).thumb;
        let (x, y) = (
            (thumb.left + thumb.right) / 2,
            (thumb.top + thumb.bottom) / 2,
        );
        down(&mut a, x, y);
        a.motion((x + 37) as f32, (y + 37) as f32, 1.);
        assert!([a.pan.0, a.pan.1][axis] < 0);
        a.finish(true);
        assert_eq!(a.pan, (0, 0));
    }
    assert_eq!(a.work.doc().encode(), before);
    assert!(!a.work.e.can_undo());
}
#[test]
fn launcher_clicks_are_actions_and_border_is_independent() {
    let mut a = app(360, 570);
    a.work.e.select_all();
    invoke(&mut a, "view.border");
    assert!(!a.selection_border());
    let button = |a: &App, key: &str| {
        a.selection_launcher()
            .into_iter()
            .find(|(_, id)| *id == key)
            .unwrap()
            .0
    };
    let fill = button(&a, "fill");
    down(&mut a, fill.left + 4, fill.top + 4);
    assert_eq!(a.work.doc().pixel(0, 0, 0)[3], 255);
    assert!(a.work.e.undo());
    invoke(&mut a, "view.quick.5");
    assert!(a.selection_launcher().iter().all(|(_, id)| *id != "fill"));
    invoke(&mut a, "view.launcher");
    assert!(a.selection_launcher().is_empty());
    invoke(&mut a, "view.launcher");
    invoke(&mut a, "view.left");
    let deselect = button(&a, "sel.none");
    down(&mut a, deselect.left + 3, deselect.top + 5);
    assert!(a.work.e.selection().is_none());
    assert!(a.selection_launcher().is_empty());
}
#[test]
fn webtoon_and_print_settings_supply_delivery_defaults() {
    let mut a = app(800, 5200);
    a.dpi = 144;
    assert_eq!(a.delivery_bleed_mm(), 0.);
    assert_eq!(a.delivery_webtoon_size(), (800, 1280));
    a.apply_view_command("view.trim_settings", "3 10 4")
        .unwrap();
    assert_eq!(a.delivery_bleed_mm(), 3.);
    a.apply_view_command("view.webtoon_settings", "400 900")
        .unwrap();
    assert_eq!(a.delivery_webtoon_size(), (400, 900));
    let [s, t] = a.webtoon_bounds(&a.projection());
    assert_eq!(t - s, 1800.);
    invoke(&mut a, "view.webtoon_fit");
    let proj = a.projection();
    assert_eq!(proj.project([0., 0.]).1, proj.area.top + 18);
    assert!((proj.extent[0] - (proj.area.right - proj.area.left - 40) as f32).abs() < 0.01);
    assert_eq!(a.webtoon_bounds(&proj), [0., 1800.]);
    invoke(&mut a, "view.trim");
    invoke(&mut a, "view.webtoon");
    assert_eq!(a.delivery_bleed_mm(), 0.);
    assert_eq!(a.delivery_webtoon_size(), (800, 1280));
}
#[test]
fn snapped_pen_coordinates_preserve_the_entire_sample() {
    let mut a = app(1000, 1000);
    a.zoom = 1.;
    let p = Sample::new(102., 97., 0.43).pen(20., -33., 197);
    let raw = a.snap_sample(p, true);
    assert_eq!([raw.x, raw.y], [102., 97.]);
    invoke(&mut a, "view.snap_grid");
    let snap = a.snap_sample(p, true);
    assert_eq!([snap.x, snap.y], [100., 100.]);
    assert_eq!(snap.pressure, p.pressure);
    assert_eq!(snap.tilt_x, p.tilt_x);
    assert_eq!(snap.tilt_y, p.tilt_y);
    assert_eq!(snap.ms, p.ms);
    a.work.choose(Tool::Pick);
    let pick = a.snap_sample(p, true);
    assert_eq!([pick.x, pick.y], [102., 97.])
}
