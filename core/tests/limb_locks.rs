use Joint::*;
use irism_core::{Engine, reference::*};
const CHAINS: [[Joint; 4]; 4] = [
    [ShoulderR, ElbowR, WristR, HandR],
    [ShoulderL, ElbowL, WristL, HandL],
    [HipR, KneeR, AnkleR, ToeR],
    [HipL, KneeL, AnkleL, ToeL],
];
fn lengths(f: &Figure, [root, bend, pivot, tip]: [Joint; 4]) -> [f32; 3] {
    [
        f[root].distance(f[bend]),
        f[bend].distance(f[pivot]),
        f[pivot].distance(f[tip]),
    ]
}

#[test]
fn adjust_each_free_chain_without_touching_other_actors_or_limbs() {
    for (i, chain) in CHAINS.into_iter().enumerate() {
        let mut s = Scene::default();
        s.figures.push(Figure::new(Pose::Walk, Gesture3::Relax));
        let mut mask = [true; 4];
        mask[i] = false;
        assert!(s.apply(SceneEdit::LimbLocks(1, mask)));
        let source = s.clone();
        let delta = vec3(0.01, 0.034, -0.008);
        assert!(s.apply(SceneEdit::AdjustLimb(1, i, delta, vec3(5., -6., 8.))));
        assert_eq!(s.figures[0], source.figures[0]);
        let old = &source.figures[1];
        let f = &s.figures[1];
        assert_eq!(old.shape(), f.shape());
        assert!(f.respects_limb_locks(old));
        assert_eq!(f.limb_roll[i], 8.);
        for j in Joint::ALL {
            if !chain[1..].contains(&j) {
                assert_eq!(
                    f[j].to_array().map(f32::to_bits),
                    old[j].to_array().map(f32::to_bits)
                );
            }
        }
        for (a, b) in lengths(f, chain).into_iter().zip(lengths(old, chain)) {
            assert!((a - b).abs() < 1e-5);
        }
        assert!(f[chain[2]].distance(old[chain[2]]) > 0.01);
        let saved = s.clone();
        let locked = (i + 1) % 4;
        assert!(!s.apply(SceneEdit::AdjustLimb(1, locked, delta, Vec3::ZERO)));
        assert!(!s.apply(SceneEdit::Joint(1, CHAINS[locked][2], delta)));
        assert!(!s.apply(SceneEdit::Joint(1, Pelvis, delta)));
        assert!(!s.apply(SceneEdit::Pose(1, Pose::Sit)));
        assert_eq!(s, saved);
    }
}

#[test]
fn rotation_changes_only_the_target_tip_and_palm_direction() {
    for (index, [_, _, pivot, tip]) in CHAINS.into_iter().enumerate() {
        let mut f = Figure::new(Pose::Stand, Gesture3::Relax);
        f.peace = [Some(Vec3::Z), Some(Vec3::Z)];
        let old = f.clone();
        assert!(f.adjust_limb(index, Vec3::ZERO, vec3(12., 4., 0.)));
        for j in Joint::ALL {
            if j != tip {
                assert_eq!(old[j], f[j]);
            }
        }
        assert_ne!(f[tip], old[tip]);
        assert!((old[tip].distance(old[pivot]) - f[tip].distance(f[pivot])).abs() < 1e-5);
        if index < 2 {
            assert_eq!(old.peace[1 - index], f.peace[1 - index]);
            assert!((f.peace[index].unwrap().length() - 1.).abs() < 1e-5);
        } else {
            assert_eq!(f.peace, old.peace);
        }
        let bent = f.clone();
        assert!(f.adjust_limb(index, Vec3::ZERO, vec3(0., 0., 190.)));
        assert_eq!(f.limb_roll[index], -170.);
        for j in Joint::ALL {
            assert_eq!(f[j], bent[j]);
        }
        let saved = f.clone();
        assert!(!f.adjust_limb(index, vec3(f32::NAN, 0., 0.), Vec3::ZERO));
        assert!(!f.adjust_limb(4, Vec3::ZERO, Vec3::X));
        assert_eq!(f, saved);
    }
}

#[test]
fn model_updates_and_pose_presets_cannot_bypass_locked_joints() {
    let mut s = Scene::default();
    assert!(s.apply(SceneEdit::LimbLocks(0, [true, false, false, false])));
    let before = s.clone();
    let f = Figure::new(Pose::Squat, Gesture3::Wave);
    let joints = Joint::ALL.map(|j| f[j].to_array());
    assert!(!s.apply_model_pose(joints));
    assert!(!s.apply(SceneEdit::Estimate(0, joints, Pose::Squat)));
    s.figures[0].set_pose(Pose::Squat, Gesture3::Wave);
    s.figures[0].set_reach(ReachGrip {
        left: true,
        paired: true,
    });
    assert_eq!(s, before);
}

#[test]
fn defaults_read_legacy_rigs_and_new_controls_survive_irsp_and_undo() {
    let mut s = Scene::default();
    let legacy = serde_json::to_value(&s.figures[0]).unwrap();
    assert!(legacy.get("limb_locks").is_none() && legacy.get("limb_roll").is_none());
    let f: Figure = serde_json::from_value(legacy).unwrap();
    assert_eq!(f, s.figures[0]);
    s.figures[0].peace[1] = Some(Vec3::Z);
    let mut e = Engine::new(96, 96, 1).unwrap();
    let id = e.add_scene("rig", s.clone(), 128).unwrap();
    let locks = [true, false, true, true];
    assert!(e.edit_scene(id, SceneEdit::LimbLocks(0, locks)));
    assert!(e.edit_scene(
        id,
        SceneEdit::AdjustLimb(0, 1, Vec3::ZERO, vec3(12., 0., 22.))
    ));
    let next = e.doc().scene(id).unwrap().clone();
    assert!(e.undo());
    assert_eq!(e.doc().scene(id).unwrap().figures[0].limb_locks, locks);
    assert!(e.undo());
    assert_eq!(e.doc().scene(id), Some(&s));
    assert!(e.redo() && e.redo());
    assert_eq!(
        Engine::decode(&e.doc().encode()).unwrap().doc().scene(id),
        Some(&next)
    );
}
