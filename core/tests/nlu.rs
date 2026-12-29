use irism_core::{Lang, reference::*};

#[test]
fn rainy_wait_in_three_languages() {
    for text in [
        "雨夜，一名少女獨自坐在候車亭的長椅上，雙手捧著一杯熱飲，低頭等末班車，孤獨但溫暖",
        "雨の夜、少女がひとりでバス停のベンチに座って、両手で温かい飲み物を持つ。うつむいて最終バスを待っている。孤独だけど温かみがある。",
        "On a rainy night, a girl sits alone on a bench at the bus stop, holding a hot drink in both hands, looking down while waiting for the last bus. Lonely yet warm.",
    ] {
        let study = interpret_scene(text).unwrap();
        assert!(study.waiting && study.generic_actor);
        assert_eq!(study.moods, [Mood::Quiet, Mood::Warm]);
        assert_eq!(study.scenes.len(), 3);
        assert_eq!(study.scenes, compose_scenes(text).unwrap());
        for s in &study.scenes {
            assert_eq!(s.description, text);
            assert!(s.valid() && s.rain);
            assert_eq!(s.environment, Environment::Night);
            assert_eq!(s.figures.len(), 1);
            assert_eq!(s.figures[0].gesture, Gesture3::Cup);
            assert_eq!(s.figures[0].pose, Pose::Sit);
            let f = &s.figures[0];
            let normal = Figure::new(Pose::Sit, Gesture3::Cup);
            assert!(f[Joint::Head].z > normal[Joint::Head].z);
            assert!(s.light.warmth > 0.);
            for kind in [PropKind::Cup, PropKind::Bench, PropKind::Shelter] {
                assert_eq!(s.props.iter().filter(|p| p.kind == kind).count(), 1);
            }
        }
    }
}

#[test]
fn each_role_binds_its_pose_and_gesture() {
    for text in [
        "三人，右邊站著撐傘，中間坐著捧杯，左邊站著抱胸",
        "三人、右の人は立って傘を差す、中央は座って両手でカップを持つ、左の人は立って腕を組む",
        "Three people, on the right standing holding an umbrella, in the middle sitting holding a cup, on the left standing arms crossed",
        "第三人站立撐傘，第二人坐著捧杯，第一人站立抱胸",
    ] {
        for s in compose_scenes(text).unwrap() {
            let f = &s.figures;
            assert_eq!(f.len(), 3);
            assert!(f[0].position.x < f[1].position.x && f[1].position.x < f[2].position.x);
            assert_eq!((f[0].pose, f[0].gesture), (Pose::Stand, Gesture3::Fold));
            assert_eq!((f[1].pose, f[1].gesture), (Pose::Sit, Gesture3::Cup));
            assert_eq!((f[2].pose, f[2].gesture), (Pose::Stand, Gesture3::Umbrella));
            assert!(s.props.contains(&Prop::handheld(&f[2]).unwrap()));
        }
    }
}

#[test]
fn ambiguity_and_conflicts_are_visible() {
    assert!(interpret_scene("也許是兩人站立").unwrap().uncertain);
    assert_eq!(
        compose_scenes("兩人，左邊坐著又站立，右邊站立"),
        Err(CompositionIssue::Pose)
    );
    assert_eq!(
        compose_scenes("no bench and a bench"),
        Err(CompositionIssue::Gesture)
    );
    assert_eq!(
        compose_scenes("背對背又面對面"),
        Err(CompositionIssue::Pose)
    );
    let s = interpret_scene("時間彷彿靜止").unwrap();
    assert!(s.estimated_mood && s.moods.contains(&Mood::Calm));
    for lang in [Lang::Zh, Lang::Ja, Lang::En] {
        assert!(!s.notes(lang).is_empty());
        let handoff = text_handoff("no rain", lang);
        assert!(handoff.ends_with("no rain") && !handoff.contains("時間"));
    }
}

#[test]
fn explicit_constraints_and_targeted_edits() {
    let s = compose_scenes("兩人相向而立，正面，平視，遠景，逆光，冷光，溫暖").unwrap();
    assert_eq!(s.len(), 1);
    let s = &s[0];
    assert!(s.light.warmth < 0.);
    assert!(s.figures[0].yaw > 0. && s.figures[1].yaw < 0.);
    assert_eq!(interpret_edit(s, "蹲").unwrap_err(), EditIssue::Figure);
    for text in [
        "右邊改成蹲，保留鏡頭",
        "右の人はしゃがむ、カメラはそのまま",
        "on the right crouch, keep camera",
    ] {
        let edit = interpret_edit(s, text).unwrap();
        assert_eq!(edit.preview.figures[1].pose, Pose::Squat);
        assert_eq!(edit.preview.figures[0], s.figures[0]);
        assert_eq!(edit.preview.camera, s.camera);
        assert_eq!(edit.preview.light, s.light);
        assert_eq!(edit.preview.props, s.props);
    }
}
#[test]
fn negative_constraints_filter_each_recipe() {
    for text in [
        "不要特寫，不要俯視，不要逆光，不要暖光，不要雨，不要長椅",
        "アップなし、俯瞰なし、逆光なし、暖かい光なし、雨なし、ベンチなし",
        "no close-up, no high angle, no backlight, no warm light, no rain, no bench",
    ] {
        let study = interpret_scene(text).unwrap();
        assert_eq!(study.exclusions.len(), 6, "{text} {:?}", study.exclusions);
        for s in &study.scenes {
            assert!(
                !s.rain && s.camera.pitch <= 0. && s.camera.distance >= 3. && s.light.warmth <= 0.
            );
            assert!(!s.props.iter().any(|p| p.kind == PropKind::Bench));
        }
    }
    assert_eq!(
        compose_scenes("no close-up, close-up"),
        Err(CompositionIssue::Camera)
    );
    assert_eq!(
        compose_scenes("不要逆光，但要背光"),
        Err(CompositionIssue::Lighting)
    );
    assert_eq!(
        compose_scenes("no night, midnight"),
        Err(CompositionIssue::Time)
    );
    assert_eq!(
        compose_scenes("不要揮手，右手揮"),
        Err(CompositionIssue::Gesture)
    );
}
#[test]
fn revisions_preserve_unrequested_fields() {
    let s = compose_scenes("雨夜，一個人坐在長椅上雙手捧杯")
        .unwrap()
        .remove(0);
    for text in [
        "低頭，保留手和杯子",
        "下を向く、カップはそのまま",
        "looking down, keep the hands and cup",
    ] {
        let e = interpret_edit(&s, text).unwrap();
        assert_ne!(e.preview.figures[0][Joint::Head], s.figures[0][Joint::Head]);
        assert_eq!(e.preview.props, s.props);
        assert_eq!(e.preview.camera, s.camera);
        assert_eq!(e.preview.light, s.light);
    }
    let e = interpret_edit(&s, "只改成夕陽").unwrap();
    assert_eq!(e.preview.environment, Environment::Sunset);
    assert_eq!(e.preview.light, s.light);
    assert!(e.preview.rain);
    assert_eq!(
        interpret_edit(&s, "逆光，光源不要動").unwrap_err(),
        EditIssue::Protected
    );
    assert_eq!(
        interpret_edit(&s, "不要雨，保留天氣").unwrap_err(),
        EditIssue::Protected
    );
    let mut locked = s.clone();
    locked.locks.objects = true;
    assert_eq!(
        interpret_edit(&locked, "舉起雙手").unwrap_err(),
        EditIssue::Locked
    );
}
#[test]
fn index_does_not_change_scene_source() {
    for text in [
        "少女垂眸，雙手握著馬克杯",
        "少女がうなだれて両手でカップを持つ",
        "a girl with her head lowered cradles a mug",
    ] {
        let s = compose_scenes(text).unwrap().remove(0);
        assert_eq!(s.description, text);
        assert_eq!(s.figures[0].gesture, Gesture3::Cup);
        assert_ne!(
            s.figures[0][Joint::Head],
            Figure::new(Pose::Stand, Gesture3::Cup)[Joint::Head]
        );
    }
}

#[test]
fn short_prompts_give_editable_starting_poses() {
    for (text, pose, gesture) in [
        ("坐著等車", Pose::Sit, Gesture3::Relax),
        ("靠在牆邊", Pose::Balance, Gesture3::Relax),
        ("跑步回頭", Pose::Run, Gesture3::Relax),
        ("蹲在地上看書", Pose::Squat, Gesture3::Read),
        ("猶豫要不要敲門", Pose::Stand, Gesture3::Point),
        ("leaning against a wall", Pose::Balance, Gesture3::Relax),
        ("走って振り返る", Pose::Run, Gesture3::Relax),
        (
            "hesitating whether to knock on the door",
            Pose::Stand,
            Gesture3::Point,
        ),
    ] {
        let study = interpret_scene(text).unwrap();
        assert!(!study.scenes.is_empty());
        for mut s in study.scenes.clone() {
            assert!(s.valid());
            let f = &s.figures[0];
            assert_eq!((f.pose, f.gesture), (pose, gesture), "{text}");
            if pose == Pose::Balance {
                assert!(
                    s.props
                        .iter()
                        .any(|p| p.kind == PropKind::Wall && p.position.z.abs() < 0.3)
                )
            }
            if pose == Pose::Run {
                assert!(f.gaze.abs() > 60.)
            }
            if gesture == Gesture3::Point {
                assert!(study.uncertain && study.knocking)
            }
            let wrist = f[Joint::WristL];
            assert!(s.apply(SceneEdit::Joint(
                0,
                Joint::WristL,
                wrist + vec3(0.03, 0.01, 0.02)
            )));
            assert!(s.valid());
        }
    }
}
#[test]
fn whether_is_not_a_prohibition() {
    let no = interpret_scene("不要敲門").unwrap();
    assert!(!no.knocking);
    assert_eq!(no.scenes[0].figures[0].gesture, Gesture3::Relax);
    let maybe = interpret_scene("要不要敲門").unwrap();
    assert!(maybe.uncertain && maybe.knocking && maybe.exclusions.is_empty());
    assert_eq!(maybe.scenes[0].figures[0].gesture, Gesture3::Point);
}
