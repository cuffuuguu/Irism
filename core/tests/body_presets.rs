use Joint::*;
use irism_core::reference::*;
const CUSTOM: BodyShape = BodyShape {
    heads: 7.5,
    shoulders: 1.,
    hips: 1.,
    legs: 1.,
};

#[test]
fn presets_preserve_custom_build_gesture_and_clothing() {
    let mut f = Figure::new(Pose::Sit, Gesture3::Cup);
    f.build = 1.08;
    f.garment.kind = GarmentKind::LongSleeve;
    let seat = f[Pelvis];
    let grip = f[HandL] - f[HandR];
    for shape in [BodyShape::MALE, BodyShape::FEMALE, CUSTOM] {
        assert!(f.set_shape(shape));
        assert_eq!(f.shape(), shape);
        assert_eq!(f.gesture, Gesture3::Cup);
        assert_eq!(f[Pelvis], seat);
        assert!((f[HandL] - f[HandR]).distance(grip) < 0.0001);
        assert_eq!(f.build, 1.08);
        assert_eq!(f.garment.kind, GarmentKind::LongSleeve);
        let json = serde_json::to_string(&f).unwrap();
        assert_eq!(serde_json::from_str::<Figure>(&json).unwrap(), f);
    }
}
#[test]
fn shoulder_and_hip_widths_vary_continuously_after_a_preset() {
    let mut f = Figure::new(Pose::Stand, Gesture3::Relax);
    let mut ratio = 0.;
    assert!(f.set_shape(BodyShape::MALE));
    for shape in [BodyShape::FEMALE, CUSTOM, BodyShape::MALE] {
        assert!(f.set_shape(shape));
        let next = f[ShoulderL].distance(f[ShoulderR]) / f[HipL].distance(f[HipR]);
        assert!(next > ratio);
        ratio = next;
        let edited = BodyShape {
            legs: 1.08,
            ..shape
        };
        assert!(f.set_shape(edited));
        f.set_pose(Pose::Kneel, Gesture3::Wave);
        assert_eq!(f.shape(), edited);
        assert!(
            (f[ShoulderL].distance(f[ShoulderR]) / f[HipL].distance(f[HipR]) - ratio).abs()
                < 0.0001
        );
    }
}

#[test]
fn female_base_is_the_default_and_chest_edits_are_local() {
    let mut scene = Scene::default();
    assert_eq!(scene.figures[0].base, BodyBase::Female);
    assert_eq!(scene.figures[0].shape(), BodyShape::FEMALE);
    assert!(scene.apply(SceneEdit::Body(0, CUSTOM)));
    assert!(scene.apply(SceneEdit::Pose(0, Pose::Sit)));
    assert!(scene.apply(SceneEdit::Arms(0, Gesture3::Read)));
    assert_eq!(scene.figures[0].base, BodyBase::Female);
    scene.figures[0].garment.kind = GarmentKind::LongDress;
    let original = scene.clone();
    for bad in [-0.1, 1.1, f32::INFINITY, f32::NAN] {
        assert!(!scene.apply(SceneEdit::Bust(0, bad)));
        assert_eq!(scene, original);
    }
    scene.locks.pose = true;
    assert!(!scene.apply(SceneEdit::Bust(0, 0.75)));
    scene.locks.pose = false;
    assert!(scene.apply(SceneEdit::Bust(0, 0.75)));
    let mut expected = original;
    expected.figures[0].bust = 0.75;
    assert_eq!(scene, expected);
    assert!(scene.apply(SceneEdit::Body(0, BodyShape::MALE)));
    assert!(scene.apply(SceneEdit::Body(0, CUSTOM)));
    assert_eq!(scene.figures[0].base, BodyBase::Male);
    assert!(!scene.apply(SceneEdit::Bust(0, 1.)));
    assert!(scene.apply(SceneEdit::Body(0, BodyShape::FEMALE)));
    assert_eq!(scene.figures[0].bust, 0.75);
}

#[test]
fn previous_documents_keep_custom_proportions_and_joint_positions() {
    for shape in [CUSTOM, BodyShape::MALE, BodyShape::FEMALE] {
        let mut figure = Figure::new(Pose::Walk, Gesture3::Wave);
        figure.set_shape(shape);
        let mut json = serde_json::to_value(&figure).unwrap();
        let object = json.as_object_mut().unwrap();
        object.remove("base");
        object.remove("bust");
        if shape == CUSTOM {
            object.remove("shape");
        }
        let loaded: Figure = serde_json::from_value(json).unwrap();
        assert_eq!(loaded.shape(), shape);
        assert_eq!(loaded.base, figure.base);
        for j in Joint::ALL {
            assert_eq!(loaded[j], figure[j]);
        }
        assert_eq!(
            loaded.bust,
            if figure.base == BodyBase::Female {
                0.
            } else {
                0.5
            }
        );
    }
}

#[test]
fn a_fitted_shirt_follows_the_adjusted_front() {
    let mut scene = Scene {
        grid: false,
        ..Scene::default()
    };
    scene.figures[0].garment = Garment {
        kind: GarmentKind::ShortSleeve,
        looseness: 0.05,
        ..Default::default()
    };
    let camera = Camera {
        yaw: 66.,
        pitch: 0.,
        distance: 0.92,
        focus: vec3(0., 1.31, 0.065),
        ..scene.camera
    };
    assert!(scene.apply(SceneEdit::Bust(0, 0.)));
    let before = scene.render(camera, 180, 180, Quality::Fine);
    assert!(scene.apply(SceneEdit::Bust(0, 1.)));
    let after = scene.render(camera, 180, 180, Quality::Fine);
    let changed = before
        .as_chunks::<4>()
        .0
        .iter()
        .zip(after.as_chunks::<4>().0)
        .filter(|(a, b)| a[2].abs_diff(b[2]) > 3)
        .count();
    assert!(changed > 150, "only {changed} pixels changed");
    assert_eq!(scene.figures[0].garment.kind, GarmentKind::ShortSleeve);
}
