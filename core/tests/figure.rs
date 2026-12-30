use Joint::*;
use irism_core::reference::*;
#[test]
fn proportions_preserve_lengths_and_handheld_contact() {
    for shape in [
        BodyShape {
            heads: 5.5,
            shoulders: 1.3,
            hips: 0.75,
            legs: 1.2,
        },
        BodyShape {
            heads: 9.,
            shoulders: 0.75,
            hips: 1.3,
            legs: 0.8,
        },
    ] {
        for pose in Pose::ALL {
            let mut f = Figure::new(pose, Gesture3::Cup);
            let grip = f[HandL] - f[HandR];
            assert!(f.set_shape(shape));
            assert!((f[HandL] - f[HandR]).distance(grip) < 0.0001);
            f.set_pose(pose, Gesture3::Cup);
            assert_eq!(f.shape(), shape);
            for [a, b, c] in [
                [HipR, KneeR, AnkleR],
                [HipL, KneeL, AnkleL],
                [ShoulderL, ElbowL, WristL],
                [ShoulderR, ElbowR, WristR],
            ] {
                let lengths = (f[a].distance(f[b]), f[b].distance(f[c]));
                assert!(f.move_joint(c, vec3(2., 2., 2.)));
                assert!((f[a].distance(f[b]) - lengths.0).abs() < 0.0001);
                assert!((f[b].distance(f[c]) - lengths.1).abs() < 0.0001);
            }
        }
    }
}
#[test]
fn shape_rejects_bad_input_and_loads_legacy_rig() {
    let mut f = Figure::new(Pose::Stand, Gesture3::Relax);
    let before = f.clone();
    for bad in [f32::NAN, f32::INFINITY, 0., 9.1] {
        assert!(!f.set_shape(BodyShape {
            heads: bad,
            ..BodyShape::default()
        }));
        assert_eq!(f, before);
    }
    let mut json = serde_json::to_value(&before).unwrap();
    json.as_object_mut().unwrap().remove("shape");
    assert_eq!(serde_json::from_value::<Figure>(json).unwrap(), before);
}

#[test]
fn body_edits_obey_locks_and_transport_the_mug() {
    let mut s = Scene::default();
    assert!(s.apply(SceneEdit::Pose(0, Pose::Sit)));
    assert!(s.apply(SceneEdit::Arms(0, Gesture3::Cup)));
    assert!(s.props.is_empty());
    s.props.push(Prop::handheld(&s.figures[0]).unwrap());
    let seat = s.figures[0][Pelvis];
    let body = BodyShape {
        heads: 8.5,
        shoulders: 1.19,
        hips: 1.13,
        legs: 1.17,
    };
    let edit = SceneEdit::Body(0, body);
    s.locks.pose = true;
    let snapshot = s.clone();
    assert!(!s.apply(edit));
    assert_eq!(s, snapshot);
    s.locks.pose = false;
    assert!(s.apply(edit));
    assert_eq!(s.figures[0][Pelvis], seat);
    assert_ne!(s.props, snapshot.props);
    assert_eq!(s.props, vec![Prop::handheld(&s.figures[0]).unwrap()]);
    assert!(!s.apply(edit));
    s.locks.objects = true;
    let changed = s.props.clone();
    assert!(s.apply(SceneEdit::Body(0, BodyShape::default())));
    assert_eq!(s.props, changed);
    for j in [AnkleR, AnkleL] {
        assert!((s.figures[0][j].y - 0.078).abs() < 0.001);
    }
}

#[test]
fn no_elbow_flip_when_dragging_past_full_reach() {
    let mut f = Figure::new(Pose::Stand, Gesture3::Open);
    let base = f[ShoulderL];
    let mut previous = Vec3::ZERO;
    for step in 0..27 {
        let a = 0.084 * step as f32;
        let heading = vec3(a.cos(), 0., a.sin());
        assert!(f.move_joint(WristL, base + heading * 1.6));
        let upper = f[ElbowL] - base;
        let pole = (upper - heading * upper.dot(heading)).normalize();
        if step > 0 {
            assert!(pole.dot(previous) > 0.97);
        }
        previous = pole;
    }
}

#[test]
fn standing_height_is_independent_of_head_count_and_leg_ratio() {
    for heads in [5.5, 7.5, 9.] {
        for legs in [0.8, 1., 1.2] {
            let mut f = Figure::new(Pose::Stand, Gesture3::Relax);
            f.set_shape(BodyShape {
                heads,
                legs,
                ..Default::default()
            });
            let height = f[Head].y + 0.119 * 7.5 / heads;
            assert!((height - 1.77).abs() < 0.01, "{height}");
        }
    }
}
