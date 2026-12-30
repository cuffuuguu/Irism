use irism_core::{reference::*, *};
fn sheet() -> Studio {
    let mut s = Studio::new(Engine::new(800, 600, 1).unwrap());
    s.choose(Tool::Ink);
    s
}
fn snapped(s: &mut Studio, a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    assert!(s.begin(Sample::new(a[0], a[1], 1.), false, None));
    s.update(Sample::new(b[0], b[1], 0.66).pen(15., -42., 100));
    let point = s.perspective_contact().unwrap();
    s.cancel();
    point
}
#[test]
fn third_point_converges_and_auto_selects_once() {
    let mut s = sheet();
    s.action("view.perspective.three", "").unwrap();
    s.action("view.perspective.set_c", "400 -160").unwrap();
    let t = snapped(&mut s, [400., 380.], [500., 60.]);
    assert_eq!(t, [400., 60.]);
    s.action("view.perspective.auto", "").unwrap();
    let p = snapped(&mut s, [400., 380.], [401., 358.]);
    assert!((p[0] - 400.).abs() < 1e-4);
    let before = s.view.perspective;
    assert!(s.action("view.perspective.set_a", "400 -160").is_err());
    assert_eq!(s.view.perspective, before);
    s.action("view.perspective.two", "").unwrap();
    assert!(s.action("view.perspective.c", "").is_err());
    assert!(!s.e.can_undo());
}
#[test]
fn camera_axes_match_real_projection_and_follow_undo_and_crop() {
    let mut s = sheet();
    let mut scene = Scene::default();
    scene.camera.yaw = 36.;
    scene.camera.pitch = -19.;
    scene.camera.roll = 14.;
    let id = s.e.add_scene("reference", scene.clone(), 130).unwrap();
    let raw = s.doc().encode();
    s.action("view.perspective.scene", "").unwrap();
    assert!(s.effective_ruler().linked());
    assert_eq!(raw, s.doc().encode());
    let shot = |q| {
        let [x, y, _] = scene.camera.project(q, 800, 600).unwrap();
        [x, y]
    };
    let a = shot(Vec3::Y);
    for (axis, key) in [(Vec3::X, "a"), (Vec3::Z, "b"), (Vec3::Y, "c")] {
        s.action(&format!("view.perspective.{key}"), "").unwrap();
        let b = shot(Vec3::Y + axis * 0.36);
        let p = snapped(&mut s, a, b);
        assert!(
            (p[0] - b[0]).hypot(p[1] - b[1]) < 0.002,
            "{key}: {p:?} {b:?}"
        );
    }
    let r = s.effective_ruler();
    let mut cam = scene.camera;
    cam.pitch = 0.;
    cam.roll = 0.;
    assert!(s.e.edit_scene(id, SceneEdit::Camera(cam)));
    assert!(matches!(
        s.effective_ruler().target([800., 600.], 2),
        AxisTarget::Parallel(_)
    ));
    assert_eq!(snapped(&mut s, [31., 40.], [90., 101.]), [31., 101.]);
    s.e.undo();
    assert_eq!(s.effective_ruler(), r);
    let initial = r.handle([800., 600.], 0);
    assert!(s.e.resize_canvas(640, 510, -71, -54));
    let now = s.effective_ruler().handle([640., 510.], 0);
    assert!((initial[0] - 71. - now[0]).abs() < 0.01 && (initial[1] - 54. - now[1]).abs() < 0.01);
}
#[test]
fn fish_uses_curves_inside_only_and_preserves_pressure() {
    let mut s = sheet();
    s.action("view.perspective.fish", "").unwrap();
    s.action("view.perspective.lens", "400 300 260 180")
        .unwrap();
    s.action("view.perspective.a", "").unwrap();
    let before = s.doc().encode();
    assert!(s.begin(Sample::new(212., 405., 0.25), false, None));
    s.update(Sample::new(605., 405., 0.96).pen(20., -25., 240));
    assert!(s.finish());
    let trace = s.doc().traces(0).unwrap().last().unwrap();
    assert!(trace.path.len() > 5);
    let last = trace.path.last().unwrap();
    assert_eq!((last.tilt_x, last.tilt_y, last.ms), (20., -25., 240));
    assert!(trace.path.iter().any(|p| p.y > 435.));
    let cy = 300. + (105. * 105. + 188. * 188. - 260. * 260.) / 210.;
    let radius = 260_f32.hypot(cy - 300.);
    for q in &trace.path {
        let d = (q.x - 400.).hypot(q.y - cy);
        assert!((d - radius).abs() < 0.004);
        assert!((q.x - 400.).hypot(q.y - 300.) <= 260.001);
    }
    assert!(s.e.undo());
    assert_eq!(s.doc().tile_count(), 0);
    assert!(s.begin(Sample::new(4., 4., 1.), false, None));
    s.update(Sample::new(20., 25., 0.8));
    assert!(s.perspective_contact().is_none());
    s.cancel();
    s.choose(Tool::Line);
    assert!(s.begin(Sample::new(212., 405., 0.25), false, None));
    s.update(Sample::new(605., 405., 0.96));
    assert!(s.gesture().unwrap().3.len() > 5);
    assert!(s.finish());
    assert_ne!(s.doc().encode(), before);
    assert!(s.e.undo());
    assert!(s.action("view.perspective.lens", "400 300 -1 180").is_err());
    assert!(s.action("view.perspective.set_b", "799 599").is_err());
}
#[test]
fn curved_guides_and_pen_share_one_path_even_at_smaller_field_of_view() {
    let mut s = sheet();
    for angle in [40, 95, 150, 180] {
        s.action("view.perspective.fish", "").unwrap();
        s.action("view.perspective.lens", &format!("400 300 260 {angle}"))
            .unwrap();
        for k in 0..3 {
            s.action(
                [
                    "view.perspective.a",
                    "view.perspective.b",
                    "view.perspective.c",
                ][k],
                "",
            )
            .unwrap();
            let paths = s.view.perspective.fisheye_guides([800., 600.], k);
            assert!(paths.len() >= 7);
            for path in paths {
                let a = path[path.len() / 2];
                let b = path[path.len() / 4];
                if (a[0] - b[0]).hypot(a[1] - b[1]) < 0.1 {
                    continue;
                }
                let q = snapped(&mut s, a, b);
                assert!(
                    (q[0] - b[0]).hypot(q[1] - b[1]) < 0.05,
                    "{angle}/{k}: {a:?} {b:?} {q:?}"
                );
            }
        }
    }
}
