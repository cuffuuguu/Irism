use irism_core::reference::*;

fn initial() -> Scene {
    let mut s = interpret_scene("兩個人並肩走路").unwrap().scenes.remove(0);
    s.camera.yaw = 0.;
    s
}
fn changed(s: &Scene, text: &str) -> Scene {
    let mut out = s.clone();
    for e in group_adjustments(s, text)
        .unwrap_or_else(|| panic!("{text}"))
        .unwrap()
    {
        assert!(out.apply(e), "{text} {e:?}");
    }
    assert_eq!(s.camera, out.camera);
    assert_eq!(s.light, out.light);
    out
}
#[test]
fn distance_is_between_people_not_the_lens() {
    let s = initial();
    let span = |s: &Scene| s.figures[0].position.distance(s.figures[1].position);
    let near = changed(&s, "兩個人再靠近一點");
    assert!(span(&near) < span(&s));
    assert!(span(&near) > 0.5);
    assert!(span(&changed(&s, "兩人站開一點")) > span(&s));
    for key in [
        "鏡頭再靠近一點",
        "靠近一點",
        "拉開鏡頭",
        "turn the camera around",
        "主光往左",
    ] {
        assert!(group_adjustments(&s, key).is_none(), "{key}");
    }
}
#[test]
fn directions_follow_the_view_without_moving_the_other_actor() {
    let mut s = initial();
    let shift = changed(&s, "左邊的人往前一點");
    assert_eq!(shift.figures[1], s.figures[1]);
    assert!(shift.figures[0].position.z > s.figures[0].position.z);
    let turn = changed(&s, "右邊的人轉身");
    assert_eq!(turn.figures[0], s.figures[0]);
    assert_eq!(turn.figures[1].yaw.abs(), 180.);
    s.camera.yaw = 180.;
    let shift = changed(&s, "左邊的人往前一點");
    assert_eq!(shift.figures[0], s.figures[0]);
    assert!(shift.figures[1].position.z < s.figures[1].position.z);
}
#[test]
fn face_and_back_are_relative_to_the_other_actor() {
    let s = initial();
    for (text, angle) in [("兩人面對面", 90.), ("兩人背對背", -90.)] {
        let edited = changed(&s, text);
        assert_eq!(edited.figures[0].yaw, angle);
        assert_eq!(edited.figures[1].yaw, -angle);
    }
}
#[test]
fn protect_locked_poses_and_held_objects() {
    let mut s = initial();
    assert!(s.apply(SceneEdit::Arms(0, Gesture3::Cup)));
    assert!(s.props.is_empty());
    s.props.push(Prop::handheld(&s.figures[0]).unwrap());
    let moved = changed(&s, "左邊的人往前一點");
    assert_ne!(s.props, moved.props);
    s.locks.objects = true;
    assert_eq!(
        group_adjustments(&s, "左邊的人往前一點"),
        Some(Err(EditIssue::Locked))
    );
    s.locks.pose = true;
    assert_eq!(
        group_adjustments(&s, "兩人站開一點"),
        Some(Err(EditIssue::Locked))
    );
}
