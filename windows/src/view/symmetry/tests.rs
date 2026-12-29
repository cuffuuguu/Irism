use super::*;

fn app() -> App {
    let mut a = App::init(std::env::temp_dir().join(format!("irism-ruler-{}", blank().doc().id())));
    a.w = 1400;
    a.h = 900;
    a.dpi = 144;
    a.work = Studio::new(Engine::new(384, 384, 1).unwrap());
    a.screen.resize(384 * 384 * 4, 255);
    a
}

#[test]
fn handles_track_the_canvas_and_cancel_without_touching_art() {
    let mut a = app();
    let before = a.work.doc().encode();
    a.apply_view_command("view.sym.vertical", "").unwrap();
    assert!(a.status.contains("Ctrl"));
    for angle in [0., 90., 32.] {
        a.work.angle = angle;
        a.work.mirror_x = angle > 0.;
        a.pan = (25, -13);
        let proj = a.projection();
        let [(x, y), (u, v)] = a.symmetry_handles(&proj);
        assert_eq!(a.symmetry_hit(x, y), Some(Grip::Center));
        assert_eq!(a.symmetry_hit(u, v), Some(Grip::Angle));
        a.start_axis_drag(Grip::Center, x, y);
        let (to_x, to_y) = proj.project([233., 125.]);
        a.motion(to_x as f32, to_y as f32, 0.4);
        let [cx, cy] = a.work.view.symmetry.center.unwrap();
        assert!((cx - 233.).abs() < 1. && (cy - 125.).abs() < 1.);
        a.finish(true);
        assert_eq!(a.work.view.symmetry.center, None);
        a.start_axis_drag(Grip::Angle, u, v);
        let (end_x, end_y) = proj.project([265., 194.]);
        let Drag::Axis(drag) = a.drag else { panic!() };
        a.move_axis(drag, end_x as f32, end_y as f32, true);
        assert_eq!(a.work.view.symmetry.angle, 0.);
        a.finish(true);
        assert_eq!(a.work.view.symmetry.angle, 90.);
    }
    a.apply_view_command("view.sym.axes", "").unwrap();
    let (x, y) = a.center();
    assert!(a.symmetry_hit(x, y).is_none());
    assert_eq!(before, a.work.doc().encode());
    assert!(!a.work.e.can_undo());
}

#[test]
fn real_input_routes_a_symmetric_stroke_with_one_pressure_stream() {
    let mut a = app();
    a.work.prefs.assists = false;
    a.apply_view_command("view.sym.radial", "4").unwrap();
    a.work.brush.diameter = 42.;
    let (x, y) = a.project([288., 192.]);
    let (u, v) = a.project([314., 212.]);
    unsafe {
        a.down(null_mut(), x as f32, y as f32, 0.25, false, Source::Ink);
    }
    assert!(a.drag == Drag::Draw);
    a.motion(u as f32, v as f32, 0.90);
    assert_eq!(a.meter.count, 2);
    for [x, y] in [[314, 212], [172, 314], [70, 172], [212, 70]] {
        assert!(a.work.doc().pixel(0, x, y)[3] > 0);
    }
    a.finish(false);
    assert_eq!(a.work.e.history_position(), (1, 1));
    assert!(a.work.e.undo());
    assert_eq!(a.work.doc().tile_count(), 0)
}

#[test]
fn repositioning_center_obeys_grid_snapping_and_manual_coordinates() {
    let mut a = app();
    a.apply_view_command("view.sym.enable", "").unwrap();
    a.apply_view_command("view.snap_grid", "").unwrap();
    let (x, y) = a.center();
    a.start_axis_drag(Grip::Center, x, y);
    let (u, v) = a.project([102., 152.]);
    a.motion(u as f32, v as f32, 1.);
    a.finish(false);
    assert_eq!(a.work.view.symmetry.center, Some([100., 150.]));
    a.apply_view_command("view.sym.center", "129.5 32").unwrap();
    assert_eq!(a.work.view.symmetry.center, Some([129.5, 32.]));
    a.apply_view_command("view.sym.reset", "").unwrap();
    assert_eq!(a.work.view.symmetry.center, None);
}
