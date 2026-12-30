use irism_core::reference::*;

fn pair() -> Scene {
    let mut scene = Scene::default();
    scene.figures = vec![Figure::new(Pose::Stand, Gesture3::Relax); 2];
    scene.figures[0].position.x = -0.4;
    scene.figures[1].position.x = 0.4;
    scene.camera.yaw = 0.;
    scene
}

#[test]
fn each_actor_receives_only_their_own_action() {
    for (raw, left, right) in [
        (
            "兩個學生，左邊的人揮手，右邊的人蹲下，鏡頭拉遠",
            "揮手",
            "蹲下",
        ),
        ("兩人一人揮手另一人蹲下", "揮手", "蹲下"),
        ("一个人挥手，另一个人蹲下，低视角", "挥手", "蹲下"),
        ("右の人はしゃがむ、左の人は手を振る", "手を振る", "しゃがむ"),
        ("二人目が座り、一人目は走る", "走る", "座り"),
        ("One waves, the other kneels, low angle", "waves", "kneels"),
        (
            "The second person crouches while the first person waves",
            "waves",
            "crouches",
        ),
        (
            "왼쪽 사람은 손을 흔들고 오른쪽 사람은 앉는다",
            "흔들",
            "앉는다",
        ),
        ("두 번째는 앉는다, 첫 번째는 손을 흔들어", "흔들", "앉는다"),
    ] {
        let parts = actor_prompts(raw, 2);
        assert!(
            parts[0].contains(left) && !parts[0].contains(right),
            "{raw} {parts:?}"
        );
        assert!(
            parts[1].contains(right) && !parts[1].contains(left),
            "{raw} {parts:?}"
        );
        assert!(
            parts
                .iter()
                .all(|part| !part.contains("鏡頭") && !part.contains("angle"))
        );
    }
}

#[test]
fn shared_new_or_unmarked_motion_is_not_lost() {
    assert!(actor_prompts("walking", 0).is_empty());
    let six = actor_prompts("兩個學生放學時走在一起", 9);
    assert_eq!(six.len(), 6);
    assert!(six.iter().all(|part| part.contains("走在一起")));
    let parts = actor_prompts("兩人一起散步，左邊揮手，右邊抱胸，逆光", 2);
    assert!(
        parts
            .iter()
            .all(|part| part.contains("散步") && !part.contains("逆光"))
    );
    assert!(parts[0].contains("揮手") && !parts[1].contains("揮手"));
    assert!(parts[1].contains("抱胸") && !parts[0].contains("抱胸"));
    let raw = "側身做一個陌生的旋踢";
    assert_eq!(actor_prompts(raw, 1), vec![raw]);
    let raw = "在吊環上做十字支撐";
    assert_eq!(actor_prompts(raw, 2), vec![raw, raw]);
    let parts = actor_prompts("三人，第一位站著，第二位坐著，第三位奔跑", 3);
    assert!(parts[0].contains("站著") && parts[1].contains("坐著") && parts[2].contains("奔跑"));
}

#[test]
fn targeted_pose_edits_are_distinct_from_composition_changes() {
    let mut scene = pair();
    for text in [
        "兩人靠近一點",
        "左邊的人往前一點",
        "右邊換成短袖",
        "鏡頭從後面拍",
        "光線從左側照過來",
        "低角度仰拍",
        "保持原來的跑步姿勢",
        "鏡頭更低，逆光",
        "カメラを近づけて",
        "move the left person forward",
        "camera from behind",
        "오른쪽 사람의 옷을 바꿔줘",
    ] {
        assert_eq!(pose_targets(&scene, text), Vec::<usize>::new(), "{text}");
    }
    assert_eq!(pose_targets(&scene, "第二位坐下"), vec![1]);
    assert_eq!(pose_targets(&scene, "兩人都舉起雙手"), vec![0, 1]);
    assert_eq!(pose_targets(&scene, "肩並肩的走"), vec![0, 1]);
    assert_eq!(pose_targets(&scene, "左邊揮手，右邊改衣服"), vec![0]);
    assert_eq!(pose_targets(&scene, "right person jumps"), vec![1]);
    assert_eq!(pose_targets(&scene, "左の人がしゃがむ"), vec![0]);
    assert_eq!(pose_targets(&scene, "오른쪽 사람은 손을 흔들어"), vec![1]);
    scene.camera.yaw = 180.;
    assert_eq!(pose_targets(&scene, "左邊的人跑步"), vec![1]);
    assert_eq!(pose_targets(&scene, "第一位跑步"), vec![0]);
    scene.locks.pose = true;
    assert!(pose_targets(&scene, "所有人蹲下").is_empty());
}
