use irism_core::reference::*;

#[test]
fn a_role_or_outfit_name_never_assigns_a_preset() {
    for prompt in [
        "兩個穿著學生服的學生放學時走在一起，夕陽逆光",
        "兩個學生都穿著學生服，放學時走在一起",
        "兩個學生一起散步",
        "兩人穿水手服一起散步",
        "两个人穿校服一起散步",
        "二人、セーラー服で並んで歩く",
        "two students in school uniforms walking together",
        "두 사람, 교복을 입고 함께 걷기",
    ] {
        for s in compose_scenes(prompt).unwrap_or_else(|e| panic!("{prompt}: {e:?}")) {
            assert_eq!(s.figures.len(), 2, "{prompt}");
            for f in &s.figures {
                assert_eq!(f.garment, Garment::default(), "{prompt}");
            }
        }
    }
}

#[test]
fn collective_modifier_applies_before_walking_is_staged() {
    for (text, count) in [
        ("兩個穿著襯衫和百褶裙的學生放學時走在一起，夕陽逆光", 2),
        ("兩個學生都穿著襯衫和百褶裙，放學時走在一起", 2),
        ("三个穿着衬衫和百褶裙的学生放学时走在一起", 3),
        ("穿著襯衫和百褶裙的學生放學時走在一起", 2),
    ] {
        for scene in compose_scenes(text).unwrap_or_else(|e| panic!("{text}: {e:?}")) {
            assert_eq!(scene.figures.len(), count, "{text}");
            for f in &scene.figures {
                assert_eq!(
                    f.garment.pieces(),
                    (GarmentKind::LongSleeve, Bottom::Skirt, false),
                    "{text}"
                );
                assert_eq!(f.garment.pleats, 16, "{text}");
                assert_eq!(f.pose, Pose::Walk, "{text}");
            }
        }
    }
}

#[test]
fn collective_walk_does_not_spread_scoped_clothes() {
    for text in [
        "兩個學生，左邊穿襯衫和長百褶裙，右邊穿 T 恤和長褲，放學時走在一起",
        "兩個學生，左邊穿襯衫和長百褶裙，放學時走在一起",
    ] {
        for scene in compose_scenes(text).unwrap_or_else(|e| panic!("{text}: {e:?}")) {
            assert_eq!(scene.figures.len(), 2);
            assert_eq!(scene.figures[0].garment.pleats, 16);
            assert_eq!(scene.figures[1].garment.pleats, 0);
            if text.contains("長褲") {
                assert_eq!(scene.figures[1].garment.pieces().1, Bottom::Trousers);
            } else {
                assert_eq!(scene.figures[1].garment, Garment::default());
            }
        }
    }
}

fn outfit(prompt: &str) -> Garment {
    let study = interpret_scene(prompt).unwrap_or_else(|e| panic!("{prompt}: {e:?}"));
    assert!(
        study.unsupported.is_empty(),
        "{prompt}: {:?}",
        study.unsupported
    );
    let g = study.scenes[0].figures[0].garment;
    assert!(
        study
            .scenes
            .iter()
            .all(|s| s.valid() && s.figures[0].garment == g)
    );
    g
}

#[test]
fn explicit_shirt_and_skirt_length_across_languages() {
    for (name, long, short) in [
        ("襯衫", "長百褶裙", "短百褶裙"),
        ("衬衫", "长百褶裙", "短百褶裙"),
        ("シャツ", "ロングプリーツスカート", "ミニプリーツスカート"),
        ("shirt", "long pleated skirt", "short pleated skirt"),
        ("셔츠", "긴 주름치마", "짧은 플리츠 스커트"),
    ] {
        assert_eq!(
            outfit(name).pieces(),
            (GarmentKind::LongSleeve, Bottom::Off, false)
        );
        for (skirt, is_short) in [(long, false), (short, true)] {
            let prompt = format!("{name} + {skirt}");
            let g = outfit(&prompt);
            assert_eq!(
                g.pieces(),
                (GarmentKind::LongSleeve, Bottom::Skirt, false),
                "{prompt}"
            );
            assert_eq!(g.pleats, 16, "{prompt}");
            assert_eq!(g.short_bottom(), is_short, "{prompt}");
        }
    }
    assert_eq!(
        outfit("百褶裙").pieces(),
        (GarmentKind::Off, Bottom::Skirt, false)
    );
    assert_eq!(outfit("襯衫和長裙").pleats, 0);
}

#[test]
fn pleated_skirt_edits_respect_the_other_actor_and_keep_constraints() {
    let s = compose_scenes("兩人，左邊 T 恤配長褲，右邊襯衫和短裙")
        .unwrap()
        .remove(0);
    for text in [
        "右邊改成短百褶裙",
        "右边改成短百褶裙",
        "右の人はミニプリーツスカート",
        "right figure change to a short pleated skirt",
        "오른쪽 사람은 짧은 플리츠 스커트로 바꿔줘",
    ] {
        let next = interpret_edit(&s, text)
            .unwrap_or_else(|e| panic!("{text}: {e:?}"))
            .preview;
        assert_eq!(next.figures[0], s.figures[0], "{text}");
        let g = next.figures[1].garment;
        assert_eq!(g.pieces().0, GarmentKind::LongSleeve);
        assert!(g.short_bottom() && g.pleats == 16, "{text}");
    }
    assert!(matches!(
        interpret_edit(&s, "保留短裙，右邊改成短百褶裙"),
        Err(EditIssue::Protected)
    ));
    let next = interpret_edit(&s, "右邊改成長百褶裙").unwrap().preview;
    let g = next.figures[1].garment;
    assert!(!g.short_bottom() && g.pleats == 16);
    let next = interpret_edit(&next, "右邊換成襯衫與長裙").unwrap().preview;
    assert_eq!(next.figures[1].garment.pleats, 0);
}
