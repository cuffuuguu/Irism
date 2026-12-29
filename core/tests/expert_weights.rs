//! Exercise normalized priors without repeatedly running the parser or renderer.
use irism_core::reference::*;

fn mass<T: PartialEq>(rows: &[(T, f32)], value: T) -> f32 {
    rows.iter()
        .find(|(item, _)| *item == value)
        .map_or(0., |r| r.1)
}
fn distribution<T: PartialEq>(rows: &[(T, f32)]) {
    assert!((rows.iter().map(|r| r.1).sum::<f32>() - 1.).abs() < 1e-5);
    for (i, (v, p)) in rows.iter().enumerate() {
        assert!(p.is_finite() && *p > 0. && *p <= 1.);
        assert!(rows[..i].iter().all(|r| r.0 != *v));
    }
}

#[test]
fn mood_street_and_pose_change_the_proposal_distribution() {
    let quiet = interpret_scene("一個人，安靜等車").unwrap();
    let motion = interpret_scene("一個人，動態構圖").unwrap();
    let street = pose_weights("one person on the street", 0).unwrap();
    let neutral = pose_weights("one person", 0).unwrap();
    let waiting = quiet.pose_weights(0);
    let dynamic = motion.pose_weights(0);
    for rows in [&waiting, &dynamic, &street, &neutral] {
        distribution(rows);
    }
    assert!(mass(&waiting, Pose::Stand) + mass(&waiting, Pose::Balance) > 0.6);
    assert!(mass(&waiting, Pose::Balance) > mass(&dynamic, Pose::Balance));
    assert!(mass(&dynamic, Pose::Run) > mass(&waiting, Pose::Run));
    assert!(mass(&street, Pose::Walk) > mass(&neutral, Pose::Walk));
    assert!(mass(&dynamic, Pose::Stand) > 0.);
    let hands = quiet.gesture_weights(0, Pose::Balance);
    let sprint = motion.gesture_weights(0, Pose::Run);
    distribution(&hands);
    distribution(&sprint);
    assert!(mass(&hands, Gesture3::Relax) > mass(&sprint, Gesture3::Relax));
    assert!(
        mass(&sprint, Gesture3::Open)
            > mass(&motion.gesture_weights(0, Pose::Stand), Gesture3::Open)
    );
    let front = quiet.light_weights(Some(Pose::Balance));
    let dramatic = motion.light_weights(Some(Pose::Run));
    distribution(&front);
    distribution(&dramatic);
    assert_ne!(front, dramatic);
    assert!(quiet.pose_weights(9).is_empty());
    assert_eq!(pose_weights("one person", 9), Err(CompositionIssue::Count));
}

#[test]
fn fixed_roles_exclusions_and_prop_registration_are_hard_constraints() {
    let text = "兩人，左邊坐著看書，右邊站著抱胸，逆光，暖光";
    let study = interpret_scene(text).unwrap();
    assert_eq!(study.pose_weights(0), vec![(Pose::Sit, 1.)]);
    assert_eq!(study.pose_weights(1), vec![(Pose::Stand, 1.)]);
    assert_eq!(
        study.gesture_weights(0, Pose::Sit),
        vec![(Gesture3::Read, 1.)]
    );
    assert_eq!(
        study.gesture_weights(1, Pose::Stand),
        vec![(Gesture3::Fold, 1.)]
    );
    let base = &study.scenes[0];
    for seed in [0, u32::MAX] {
        let ideas = explore_scene(text, seed).unwrap();
        assert!(!ideas.scenes.is_empty());
        for scene in ideas.scenes {
            assert_eq!(scene.figures, base.figures);
            assert_eq!(scene.props, base.props);
            assert_eq!(scene.light.warmth, base.light.warmth);
            let horizontal = (scene.camera.eye() - scene.camera.focus).with_y(0.);
            assert!((scene.light.position - scene.light.aim).dot(horizontal) < 0.);
        }
    }
    let forbidden =
        interpret_scene("one person, dynamic, no running, no jumping, no waving").unwrap();
    let poses = forbidden.pose_weights(0);
    distribution(&poses);
    for pose in [Pose::Run, Pose::Leap] {
        assert_eq!(mass(&poses, pose), 0.);
    }
    for &(p, _) in &poses {
        let gs = forbidden.gesture_weights(0, p);
        distribution(&gs);
        for g in [Gesture3::Wave, Gesture3::WaveLeft] {
            assert_eq!(mass(&gs, g), 0.);
        }
    }
    for seed in 0..128 {
        let (p, g) = forbidden.sample_actions(seed)[0];
        assert!(!matches!(p, Pose::Run | Pose::Leap));
        assert!(!matches!(g, Gesture3::Wave | Gesture3::WaveLeft));
    }
}

#[test]
fn empirical_prior_frequencies_follow_the_displayed_probabilities() {
    let study = interpret_scene("one quiet person waiting").unwrap();
    let poses = study.pose_weights(0);
    let hands = study.gesture_weights(0, Pose::Balance);
    let mut counts = [0_u32; Pose::ALL.len()];
    let mut waves = [0_u32; Gesture3::ALL.len()];
    const N: u32 = 4096;
    for seed in 0..N {
        let (p, g) = study.sample_actions(seed)[0];
        counts[p as usize] += 1;
        if p == Pose::Balance {
            waves[g as usize] += 1;
        }
    }
    for (p, chance) in poses {
        let observed = counts[p as usize] as f32 / N as f32;
        assert!(
            (observed - chance).abs() < 0.035,
            "{p:?} {observed} vs {chance}"
        );
    }
    let total = counts[Pose::Balance as usize];
    assert!(total > 500);
    for (g, chance) in hands {
        let observed = waves[g as usize] as f32 / total as f32;
        assert!(
            (observed - chance).abs() < 0.055,
            "{g:?} {observed} vs {chance}"
        );
    }
}

#[test]
fn varied_group_replays_without_replacement_and_keeps_left_to_right_order() {
    let prompt = "三個人，各自擺不同姿勢，動態構圖";
    let original = interpret_scene(prompt).unwrap();
    let mut changed = false;
    for seed in [0, 1, u32::MAX] {
        let group = explore_scene(prompt, seed).unwrap().scenes;
        assert!(group == explore_scene(prompt, seed).unwrap().scenes);
        assert!(!group.is_empty() && group.len() <= 3);
        for (index, s) in group.iter().enumerate() {
            assert!(!group[..index].contains(s));
            assert!(s.valid());
            assert_eq!(s.figures.len(), 3);
            assert!(
                s.figures
                    .windows(2)
                    .all(|p| p[0].position.x < p[1].position.x)
            );
            for (i, f) in s.figures.iter().enumerate() {
                assert!(s.figures[..i].iter().all(|prev| prev.pose != f.pose));
                let base = &original.scenes[0].figures[i];
                changed |= base.position.z != f.position.z || base.yaw != f.yaw;
            }
        }
    }
    assert!(changed, "No depth or turn proposal across three batches");
}
