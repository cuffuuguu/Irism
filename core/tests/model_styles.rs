use irism_core::reference::*;
#[test]
fn style_edits_are_local_reversible_and_respect_pose_locks() {
    let mut scene = Scene::default();
    assert!(scene.apply(SceneEdit::AddFigure));
    let f = &mut scene.figures[0];
    f.set_pose(Pose::Sit, Gesture3::Read);
    f.garment.kind = GarmentKind::LongSleeve;
    f.set_shape(BodyShape {
        heads: 8.1,
        legs: 0.96,
        ..BodyShape::FEMALE
    });
    f.move_joint(Joint::WristR, f[Joint::WristR] + vec3(0.02, 0.015, 0.01));
    let original = scene.clone();
    let switch = SceneEdit::Style(0, ModelStyle::Anime);
    scene.locks.pose = true;
    assert!(!scene.apply(switch));
    scene.locks.pose = false;
    assert!(!scene.apply(SceneEdit::Style(9, ModelStyle::Anime)));
    assert!(scene.apply(switch));
    assert!(!scene.apply(switch));
    let mut expected = original.clone();
    expected.figures[0].style = ModelStyle::Anime;
    assert_eq!(scene, expected);
    assert!(scene.apply(SceneEdit::SimpleFace(0, true)));
    assert_eq!(scene.figures[0].style, ModelStyle::Anime);
    let json = serde_json::to_string(&scene.figures[0]).unwrap();
    assert_eq!(
        serde_json::from_str::<Figure>(&json).unwrap(),
        scene.figures[0]
    );
    assert!(scene.apply(SceneEdit::Style(0, ModelStyle::Natural)));
    assert!(scene.figures[0].simple_face);
    assert!(scene.apply(SceneEdit::SimpleFace(0, false)));
    assert_eq!(scene, original);
}

#[test]
fn scenes_from_before_the_style_selector_default_to_natural() {
    let figure = Figure::new(Pose::Stand, Gesture3::Relax);
    let mut json = serde_json::to_value(&figure).unwrap();
    json.as_object_mut().unwrap().remove("style");
    json.as_object_mut().unwrap().remove("simple_face");
    let legacy: Figure = serde_json::from_value(json).unwrap();
    assert_eq!(legacy.style, ModelStyle::Natural);
    assert_eq!(legacy, figure);
}
#[test]
fn styles_differ_below_the_head_and_preserve_dense_geometry() {
    for shape in [
        BodyShape::MALE,
        BodyShape::FEMALE,
        BodyShape {
            heads: 7.5,
            shoulders: 1.,
            hips: 1.,
            legs: 1.,
        },
    ] {
        let mut scene = Scene {
            grid: false,
            construction: false,
            ..Scene::default()
        };
        scene.figures[0].set_shape(shape);
        let camera = Camera {
            yaw: 0.,
            pitch: 0.,
            distance: 1.3,
            focus: vec3(0., 1.11, 0.),
            ..scene.camera
        };
        let natural = scene.render(camera, 160, 160, Quality::Fine);
        assert!(scene.apply(SceneEdit::Style(0, ModelStyle::Anime)));
        let anime = scene.render(camera, 160, 160, Quality::Fine);
        let changed = natural
            .as_chunks::<4>()
            .0
            .iter()
            .zip(anime.as_chunks::<4>().0)
            .filter(|(a, b)| a[0].abs_diff(b[0]) > 5)
            .count();
        assert!(changed > 600, "changed only {changed} pixels for {shape:?}");
        assert!(scene.figures[0].surface_triangles(Quality::Fine) > 60_000);
    }
}
