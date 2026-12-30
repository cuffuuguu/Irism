use irism_core::{Engine, reference::*};
#[test]
fn revise_an_existing_pair_without_reframing_or_replacing_the_layer() {
    let mut s = interpret_scene("兩個人面對面").unwrap().scenes.remove(0);
    assert_eq!(s.figures.len(), 2);
    s.figures[0].yaw = 90.;
    s.figures[1].yaw = -90.;
    let change = interpret_edit(&s, "肩並肩的走").unwrap();
    let result = &change.preview;
    assert_eq!(s.camera, result.camera);
    assert_eq!(s.light, result.light);
    assert_eq!(result.figures[0].yaw, result.figures[1].yaw);
    assert!(result.figures.iter().all(|f| f.pose == Pose::Walk));
    let mut e = Engine::new(96, 96, 1).unwrap();
    let id = e.add_scene("group", s.clone(), 128).unwrap();
    let frame = e
        .doc()
        .prepare_scene(id, change.edit, Quality::Fine)
        .unwrap();
    assert!(e.commit_scene(frame));
    assert_eq!(e.doc().scene(id), Some(result));
    assert!(e.undo());
    assert_eq!(e.doc().scene(id), Some(&s));
    s.locks.pose = true;
    assert!(matches!(
        interpret_edit(&s, "肩並肩的走"),
        Err(EditIssue::Locked)
    ));
}
#[test]
fn composite_follow_up_uses_current_rig_with_one_history_entry() {
    let s = interpret_scene("兩個學生放學時走在一起")
        .unwrap()
        .scenes
        .remove(0);
    let text = "兩人靠近一點，鏡頭再低一點，光更暖";
    let actions = interpret_revision(&s, text).unwrap();
    let mut e = Engine::new(110, 128, 1).unwrap();
    let id = e.add_scene("students", s.clone(), 128).unwrap();
    let result = e
        .doc()
        .prepare_scene_edits(id, &actions, Quality::Fine)
        .unwrap();
    assert!(e.commit_scene(result));
    let next = e.doc().scene(id).unwrap();
    let gap = |s: &Scene| s.figures[0].position.distance(s.figures[1].position);
    assert!(gap(next) < gap(&s));
    assert!(next.camera.pitch < s.camera.pitch);
    assert!(next.light.warmth > s.light.warmth);
    assert_eq!(next.props, s.props);
    assert!(e.undo());
    assert_eq!(e.doc().scene(id), Some(&s));
    let mut locked = s.clone();
    locked.locks.light = true;
    let err = interpret_revision(&locked, text).unwrap_err();
    assert_eq!(err.0, "光更暖");
    assert_eq!(err.1, EditIssue::Locked);
    assert!(interpret_revision(&s, "兩人靠近一點，zzzzqqqq").is_err());
}
#[test]
fn legacy_preference_only_retires_the_compact_layout() {
    let prefs: irism_core::Preferences =
        serde_json::from_str(r#"{"painter":false,"gamma":1.3}"#).unwrap();
    assert!(prefs.painter);
    assert_eq!(prefs.gamma, 1.3);
}
