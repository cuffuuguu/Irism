use irism_core::reference::*;

#[test]
fn garment_is_validated_persistent_and_pose_locked() {
    let mut s = Scene::default();
    let mut legacy = serde_json::to_value(&s).unwrap();
    legacy["figures"][0]
        .as_object_mut()
        .unwrap()
        .remove("garment");
    assert_eq!(serde_json::from_value::<Scene>(legacy).unwrap(), s);
    let g = Garment {
        kind: GarmentKind::LongDress,
        wind: -0.8,
        ..Garment::default()
    };
    assert!(s.apply(SceneEdit::AddFigure));
    assert!(s.apply(SceneEdit::Garment(1, g)));
    assert!(s.apply(SceneEdit::Pose(1, Pose::Sit)));
    assert!(s.apply(SceneEdit::Arms(1, Gesture3::Cup)));
    assert_eq!(s.figures[0].garment, Garment::default());
    assert_eq!(s.figures[1].garment, g);
    assert_eq!(
        serde_json::from_str::<Scene>(&serde_json::to_string(&s).unwrap()).unwrap(),
        s
    );
    let stable = s.clone();
    for invalid in [
        Garment {
            wind: f32::NAN,
            ..g
        },
        Garment {
            stiffness: 1.1,
            ..g
        },
        Garment { length: -0.1, ..g },
        Garment {
            thickness: 1.1,
            ..g
        },
        Garment {
            thickness: f32::NAN,
            ..g
        },
        Garment {
            looseness: f32::INFINITY,
            ..g
        },
    ] {
        assert!(!s.apply(SceneEdit::Garment(1, invalid)));
        assert_eq!(s, stable);
    }
    s.locks.pose = true;
    assert!(!s.apply(SceneEdit::Garment(1, Garment::default())));
    assert_eq!(s.figures[1].garment, g);
}

#[test]
fn gauge_is_independent_of_fit_and_stiffness() {
    let mut scene = Scene::default();
    let g = Garment {
        kind: GarmentKind::LongSleeve,
        stiffness: 0.31,
        ..Garment::default()
    };
    let mut old = serde_json::to_value(g).unwrap();
    old.as_object_mut().unwrap().remove("thickness");
    assert_eq!(serde_json::from_value::<Garment>(old).unwrap(), g);
    let render = |s: &Scene| s.render(s.camera, 128, 160, Quality::Drag);
    scene.figures[0].garment = g;
    let before = render(&scene);
    assert!(scene.apply(SceneEdit::Garment(0, Garment { thickness: 1., ..g })));
    assert_ne!(before, render(&scene));
    assert!(scene.apply(SceneEdit::Garment(0, Garment { stiffness: 1., ..g })));
    assert_ne!(before, render(&scene));
    assert_eq!(scene.figures[0].garment.thickness, g.thickness);
    assert_eq!(scene.figures[0].garment.looseness, g.looseness);
}

#[test]
fn each_pattern_renders_and_can_be_removed() {
    let mut scene = Scene::default();
    let render = |s: &Scene| s.render(s.camera, 96, 120, Quality::Drag);
    let base = render(&scene);
    for kind in GarmentKind::ALL.into_iter().skip(1) {
        let g = Garment {
            kind,
            ..Garment::default()
        };
        assert!(scene.apply(SceneEdit::Garment(0, g)));
        let dressed = render(&scene);
        assert_ne!(dressed, base);
        assert_eq!(dressed, render(&scene));
        assert!(scene.apply(SceneEdit::Garment(0, Garment { wind: 1., ..g })));
        assert_ne!(dressed, render(&scene));
    }
    assert!(scene.apply(SceneEdit::Garment(0, Garment::default())));
    assert_eq!(render(&scene), base);
}
