use irism_core::reference::*;

#[test]
fn staggered_stride_repeats_across_cameras_without_retargeting_limbs() {
    use Joint::*;
    for prompt in [
        "兩個學生放學時走在一起",
        "三個學生一同散步",
        "two students walking side by side",
    ] {
        let studies = interpret_scene(prompt).unwrap().scenes;
        assert_eq!(studies, interpret_scene(prompt).unwrap().scenes);
        for scene in &studies {
            assert_eq!(scene.figures, studies[0].figures);
            let mut replay = scene.clone();
            assert!(!arrange_walking_group(&mut replay));
            assert_eq!(&replay, scene);
            let stride = |f: &Figure| f[AnkleR].z - f[AnkleL].z;
            for pair in scene.figures.windows(2) {
                assert!(stride(&pair[0]) * stride(&pair[1]) < 0.);
                assert!((stride(&pair[0]).abs() - stride(&pair[1]).abs()).abs() > 0.01);
            }
            for f in &scene.figures {
                let baseline = Figure::new(Pose::Walk, Gesture3::Relax);
                assert!(stride(f) * (f[WristR].z - f[WristL].z) < 0.);
                let floor = |body: &Figure| body[ToeR].y.min(body[ToeL].y);
                assert!((floor(f) - floor(&baseline)).abs() < 0.001);
                for (j, k) in [
                    (HipL, KneeL),
                    (KneeL, AnkleL),
                    (AnkleL, ToeL),
                    (HipR, KneeR),
                    (KneeR, AnkleR),
                    (AnkleR, ToeR),
                    (ShoulderL, ElbowL),
                    (ElbowL, WristL),
                    (ShoulderR, ElbowR),
                    (ElbowR, WristR),
                ] {
                    assert!(
                        (f[j].distance(f[k]) - baseline[j].distance(baseline[k])).abs() < 0.001
                    );
                }
            }
        }
    }
}

#[test]
fn group_phase_respects_edited_limbs_gestures_locks_and_in_step_cue() {
    use Joint::*;
    let mut s = Scene::default();
    s.figures = vec![
        Figure::new(Pose::Walk, Gesture3::Relax),
        Figure::new(Pose::Walk, Gesture3::Cup),
    ];
    s.locks.pose = true;
    let before = s.clone();
    assert!(!arrange_walking_group(&mut s));
    assert_eq!(s, before);
    s.locks.pose = false;
    let mut manual = s.clone();
    let mut synced = s.clone();
    synced.description = "兩人肩並肩走，步伐一致".into();
    assert!(arrange_walking_group(&mut synced));
    assert_eq!(synced.figures[1][AnkleR], synced.figures[0][AnkleR]);
    let target = manual.figures[1][AnkleR] + vec3(0., 0.05, -0.07);
    assert!(manual.figures[1].move_joint(AnkleR, target));
    let ankle = manual.figures[1][AnkleR];
    assert!(arrange_walking_group(&mut manual));
    assert_eq!(manual.figures[1][AnkleR], ankle);
    assert!(arrange_walking_group(&mut s));
    assert_eq!(s.figures[1].gesture, Gesture3::Cup);
    for j in [
        ShoulderL, ElbowL, WristL, HandL, ShoulderR, ElbowR, WristR, HandR,
    ] {
        assert_eq!(s.figures[1][j], before.figures[1][j]);
    }
}

#[test]
fn students_walk_in_a_shared_direction() {
    for (text, n) in [
        ("兩個學生放學時走在一起", 2),
        ("兩個學生肩並肩的走", 2),
        ("两个同学并排走路", 2),
        ("三個學生一同散步", 3),
        ("二人の学生が並んで歩く", 2),
        ("two students walk side by side after school", 2),
        ("두 학생이 나란히 걷는다", 2),
    ] {
        assert!(side_by_side_walk(text), "{text}");
        let parsed = interpret_scene(text).unwrap_or_else(|e| panic!("{text} {e:?}"));
        for s in parsed.scenes {
            assert!(s.props.is_empty(), "{text}");
            let cast = &s.figures;
            assert_eq!(cast.len(), n, "{text}");
            for f in cast {
                assert_eq!(f.pose, Pose::Walk, "{text}");
            }
            for pair in cast.windows(2) {
                let (a, b) = (&pair[0], &pair[1]);
                assert_eq!(a.yaw, b.yaw, "{text}");
                assert!((a.position.z - b.position.z).abs() < 0.10, "{text}");
                assert!(
                    (0.53..0.97).contains(&(b.position.x - a.position.x)),
                    "{text}"
                );
            }
        }
    }
}
#[test]
fn preserve_facing_poses() {
    for text in [
        "兩個人迎面走來",
        "兩人並排坐著",
        "walking towards each other",
        "面對面走在一起",
        "不要肩並肩走",
        "一前一後一起走",
    ] {
        assert!(!side_by_side_walk(text), "{text}");
    }
    let s = &interpret_scene("兩個人面對面走路").unwrap().scenes[0];
    assert_ne!(s.figures[0].yaw, s.figures[1].yaw);
    for text in ["兩個人相向而行", "two people walking towards each other"] {
        let scene = interpret_scene(text).unwrap().scenes.remove(0);
        assert!(scene.figures.iter().all(|f| f.pose == Pose::Walk));
        assert!(scene.figures[0].yaw > 0. && scene.figures[1].yaw < 0.);
    }
}
