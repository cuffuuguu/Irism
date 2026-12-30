use irism_core::reference::*;
fn scene(s: &str) -> Scene {
    interpret_scene(s)
        .unwrap_or_else(|e| panic!("{s} {e:?}"))
        .scenes
        .remove(0)
}
fn revise(s: &mut Scene, text: &str) {
    let edits = interpret_revision(s, text).unwrap_or_else(|e| panic!("{text} {e:?}"));
    for v in edits {
        assert!(s.apply(v));
    }
}
fn hands(s: &Scene) -> Vec<[bool; 2]> {
    s.figures
        .iter()
        .map(|f| f.peace.map(|p| p.is_some()))
        .collect()
}

#[test]
fn follow_ups_leave_lens_other_actor_and_lower_body_intact() {
    let mut s = scene("兩個人坐著，左邊的人對鏡頭比耶");
    let old = s.clone();
    let id = s.figures.iter().position(|f| f.peace[0].is_some()).unwrap();
    revise(&mut s, "鏡頭不變，換左手");
    assert_eq!(hands(&s)[id], [false, true]);
    let wrist = s.figures[id].joint(Joint::WristL);
    revise(&mut s, "手再靠近鏡頭一點");
    assert_ne!(s.figures[id].joint(Joint::WristL), wrist);
    assert_eq!(hands(&s)[id], [false, true]);
    revise(&mut s, "取消手勢");
    assert_eq!(hands(&s), vec![[false; 2]; 2]);
    assert_eq!(s.camera, old.camera);
    assert_eq!(s.light, old.light);
    assert_eq!(s.figures[1 - id], old.figures[1 - id]);
    for j in [
        Joint::Pelvis,
        Joint::KneeL,
        Joint::KneeR,
        Joint::ToeL,
        Joint::ToeR,
    ] {
        assert_eq!(s.figures[id].joint(j), old.figures[id].joint(j));
    }
}
#[test]
fn signed_hand_is_distinct_from_side_of_frame_and_respects_locks() {
    let mut s = scene("正面兩人站著，右邊的人用左手比 YA");
    let mut order: Vec<_> = (0..2).collect();
    let x = |i: usize| {
        let f = &s.figures[i];
        s.camera
            .project(f.world(f.joint(Joint::Chest)), 640, 480)
            .unwrap()[0]
    };
    order.sort_by(|&a, &b| x(a).total_cmp(&x(b)));
    assert_eq!(hands(&s)[order[0]], [false, false]);
    assert_eq!(hands(&s)[order[1]], [false, true]);
    assert!(s.apply(SceneEdit::LimbLocks(order[1], [false, true, false, false])));
    assert!(matches!(
        interpret_revision(&s, "換右手"),
        Err((_, EditIssue::Locked))
    ));
    assert!(interpret_revision(&s, "不要動手，換成右手").is_err());
}
#[test]
fn negation_does_not_leak_into_another_clause_or_a_v_neck() {
    let s = scene("一個人站著，不要背景，左手向鏡頭比個耶");
    assert_eq!(hands(&s), vec![[false, true]]);
    for text in [
        "一個人穿V領毛衣，雙手開成大V字",
        "一個人坐著，不要比YA",
        "a person standing, arms form a V overhead, no peace sign",
        "ひとりでワンピースを着て立っている",
        "한 사람이 브이 하지 말고 걷는 자세",
    ] {
        let s = scene(text);
        assert_eq!(hands(&s), vec![[false; 2]], "{text}");
    }
}
#[test]
fn focal_length_and_camera_height_are_independent() {
    for text in [
        "廣角近拍一位站著的人",
        "用广角拍站着的一个人",
        "한 명이 서 있어요, 광각",
        "a wide lens, one person standing",
        "広角で一人立っている",
    ] {
        let s = scene(text);
        assert!(s.camera.fov >= 55., "{text} {:?}", s.camera);
    }
    let s = scene("從地板高度往上拍，三個朋友一起坐著");
    assert!(s.camera.pitch < -1.);
    assert_eq!(s.figures.len(), 3);
    assert!(s.figures.iter().all(|f| f.pose == Pose::Sit));
    assert!(s.props.is_empty());
}
#[test]
fn body_range_follows_explicit_description() {
    for (term, v) in [("平胸", 0.), ("胸部中等", 0.5), ("胸部最大", 1.)] {
        let s = scene(&format!("一位成年女性站立，二次元，{term}"));
        assert_eq!(s.figures[0].bust, v);
    }
}
