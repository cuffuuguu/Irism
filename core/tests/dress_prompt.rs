use irism_core::reference::*;

#[test]
fn seated_sleeves_and_skirt_preserve_seat_and_handheld_prop() {
    for text in [
        "她穿寬鬆長袖和長裙，坐在椅上雙手捧杯",
        "坐在椅子上，穿寬鬆的長袖上衣和裙子，雙手捧杯",
        "seated on a chair wearing a loose long-sleeved shirt and a skirt holding a cup",
        "椅子に座ってゆったりした長袖シャツとスカート、両手でカップを持つ",
    ] {
        let study = interpret_scene(text).unwrap();
        assert!(
            study.unsupported.is_empty(),
            "{text} {:?}",
            study.unsupported
        );
        for s in &study.scenes {
            assert!(s.valid());
            assert_eq!(s.figures.len(), 1);
            let f = &s.figures[0];
            assert_eq!(f.pose, Pose::Sit);
            assert_eq!(f.gesture, Gesture3::Cup);
            assert_eq!(
                f.garment.pieces(),
                (GarmentKind::LongSleeve, Bottom::Skirt, false)
            );
            assert_eq!(f.garment.cut.sleeve_length, 0.);
            assert!(!f.garment.short_bottom());
            assert!(f.garment.looseness > Garment::default().looseness);
            if text.contains("長裙") {
                assert_eq!(f.garment.cut.lower_length, 0.);
            }
            for kind in [PropKind::Chair, PropKind::Cup] {
                assert_eq!(s.props.iter().filter(|p| p.kind == kind).count(), 1);
            }
        }
    }
}

#[test]
fn scoped_clothing_and_proportions_follow_people_not_mention_order() {
    for text in [
        "兩人，右邊嬌小穿短裙，左邊高挑修長、肩膀較寬、腿很長，穿披風",
        "two figures, right figure petite in a short skirt, left figure tall slim with broad shoulders and long legs wearing a cape",
        "二人、右の人は小柄でミニスカート、左の人は長身で細身、肩幅が広い、脚が長い、マント",
    ] {
        let s = &compose_scenes(text).unwrap()[0];
        assert!(s.valid());
        let [left, right] = &s.figures[..] else {
            panic!("{text}")
        };
        assert!(left.scale > 1. && right.scale < 1.);
        assert!(left.build < 1. && left.shape().legs > 1. && left.shape().shoulders > 1.);
        assert_eq!(left.garment.kind, GarmentKind::Cape);
        assert_eq!(right.garment.kind, GarmentKind::Skirt);
        assert!(right.garment.short_bottom());
        assert_eq!(right.garment.cut.lower_length, -0.86);
    }
}

#[test]
fn physique_preserves_seat_and_honors_conflicts() {
    let mut widths = vec![];
    let reference = Figure::new(Pose::Sit, Gesture3::Relax);
    for kind in ["瘦", "壯碩", "胖"] {
        let scene = &compose_scenes(&format!("嬌小、{kind}，坐在椅子上")).unwrap()[0];
        let f = &scene.figures[0];
        widths.push(f.build);
        assert!((f.world(f[Joint::Pelvis]).y - reference[Joint::Pelvis].y).abs() < 0.0001);
    }
    assert!(widths[0] < 1. && widths[1] > 1. && widths[1] < widths[2]);
    assert!(matches!(
        interpret_scene("高挑嬌小"),
        Err(CompositionIssue::Physique)
    ));
    assert!(matches!(
        interpret_scene("長袖短袖"),
        Err(CompositionIssue::Garment)
    ));
    assert_eq!(
        compose_scenes("站立，不要披風").unwrap()[0].figures[0]
            .garment
            .kind,
        GarmentKind::Off
    );
}

#[test]
fn garment_text_edits_obey_locks_and_leave_other_figures_alone() {
    let mut scene = compose_scenes("兩人，左邊穿長袖，右邊穿寬鬆短袖")
        .unwrap()
        .remove(0);
    let edit = interpret_edit(&scene, "右邊改成披風").unwrap();
    assert_eq!(edit.preview.figures[0], scene.figures[0]);
    assert_eq!(edit.preview.figures[1].garment.kind, GarmentKind::Cape);
    assert_eq!(
        edit.preview.figures[1].garment.looseness,
        scene.figures[1].garment.looseness
    );
    scene.locks.pose = true;
    assert!(matches!(
        interpret_edit(&scene, "右邊改成披風"),
        Err(EditIssue::Locked)
    ));
}
