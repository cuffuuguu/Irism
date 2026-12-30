use irism_core::*;

fn studio() -> Studio {
    let mut s = Studio::new(Engine::new(512, 384, 1).unwrap());
    s.choose(Tool::Ink);
    s.brush.diameter = 8.;
    s
}

fn error(a: [f32; 2], b: [f32; 2], p: [f32; 2]) -> f32 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    ((p[0] - a[0]) * dy - (p[1] - a[1]) * dx).abs() / dx.hypot(dy)
}

#[test]
fn perspective_converges_on_each_selected_point_preserving_packets_and_undo() {
    let mut s = studio();
    let before = s.doc().encode();
    assert!(s.action("view.perspective.set_a", "-200 72").unwrap());
    assert!(s.action("view.perspective.set_b", "740 82").unwrap());
    assert_eq!(before, s.doc().encode());
    assert!(!s.e.can_undo());
    for (id, vp) in [
        ("view.perspective.a", [-200., 72.]),
        ("view.perspective.b", [740., 82.]),
    ] {
        assert!(s.action(id, "").unwrap());
        let start = [228., 232.];
        assert!(s.begin(Sample::new(start[0], start[1], 0.25), false, None));
        for (i, (x, y)) in [(135., 187.), (99., 329.), (309., 184.), (342., 311.)]
            .into_iter()
            .enumerate()
        {
            s.update(Sample::new(x, y, 0.4 + i as f32 * 0.125).pen(13., -4., i as u32 + 1));
            assert!(error(start, vp, s.perspective_contact().unwrap()) < 0.0001);
        }
        assert!(s.finish());
        assert!(s.perspective_contact().is_none());
        let trace = s.doc().traces(0).unwrap().last().unwrap();
        assert_eq!(trace.path.len(), 5);
        for p in &trace.path[1..] {
            assert!(error(start, vp, [p.x, p.y]) < 0.0001);
            assert_eq!((p.tilt_x, p.tilt_y), (13., -4.));
            assert_eq!(p.pressure, 0.4 + (p.ms - 1) as f32 * 0.125);
        }
        assert!(s.e.undo());
        assert_eq!(s.doc().tile_count(), 0);
    }
}

#[test]
fn perspective_disable_or_global_suspend_restores_freehand_without_moving_handles() {
    let mut s = studio();
    s.action("view.perspective.set_b", "490 123").unwrap();
    let points = s.view.perspective.points([512., 384.]);
    for id in ["view.snap", "view.perspective.enable"] {
        s.action(id, "").unwrap();
        assert!(s.begin(Sample::new(93., 132., 1.), false, None));
        s.update(Sample::new(142., 234., 0.42));
        assert_eq!(s.gesture().unwrap().2, [142., 234.]);
        assert!(s.perspective_contact().is_none());
        s.update(Sample::new(345., 96., 0.75));
        assert!(s.finish());
        let path = &s.doc().traces(0).unwrap().last().unwrap().path;
        assert_eq!([path[1].x, path[1].y], [142., 234.]);
        assert!(s.e.undo());
        s.action(id, "").unwrap();
        assert_eq!(s.view.perspective.points([512., 384.]), points);
    }
    let old = s.view.perspective;
    for bad in ["NaN 12", "1000001 43", "74", "490 123"] {
        assert!(s.action("view.perspective.set_a", bad).is_err());
        assert_eq!(s.view.perspective, old);
    }
}

#[test]
fn perspective_zero_length_anchor_and_selection_boundaries() {
    let mut s = studio();
    s.action("view.perspective.set_a", "160 100").unwrap();
    s.action("view.perspective.show", "").unwrap();
    assert!(!s.view.perspective.visible);
    s.choose(Tool::Line);
    assert!(s.begin(Sample::new(160., 100., 1.), false, None));
    s.update(Sample::new(160., 100., 1.));
    s.update(Sample::new(200., 180., 1.));
    s.update(Sample::new(342., 241., 1.));
    assert!(error([160., 100.], [200., 180.], s.gesture().unwrap().2) < 0.0001);
    s.cancel();
    assert!(!s.e.can_undo());
    s.choose(Tool::Rect);
    assert!(s.begin(Sample::new(25., 55., 1.), false, None));
    s.update(Sample::new(183., 286., 1.));
    assert_eq!(s.gesture().unwrap().2, [183., 286.]);
    assert!(s.finish());
    assert_eq!(s.e.selection().unwrap().bounds(), [25, 55, 183, 286]);
}
