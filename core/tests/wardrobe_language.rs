//! Natural language wardrobe regression cases use the public scene API.
use GarmentKind::*;
use irism_core::reference::*;

fn outfit(text: &str) -> Garment {
    let plan = interpret_scene(text).unwrap_or_else(|e| panic!("{text}: {e:?}"));
    assert!(
        plan.unsupported.is_empty(),
        "{text}: {:?}",
        plan.unsupported
    );
    let outfit = plan.scenes[0].figures[0].garment;
    assert!(
        plan.scenes
            .iter()
            .all(|s| s.valid() && s.figures[0].garment == outfit)
    );
    outfit
}

#[test]
fn all_eight_combinations_use_separate_patterns_in_five_languages() {
    for (upper, lower) in [
        (["T 恤", "襯衫"], ["長裙", "短裙", "長褲", "短褲"]),
        (["Ｔ恤", "衬衫"], ["长裙", "短裙", "长裤", "短裤"]),
        (
            ["T-shirt", "shirt"],
            ["long skirt", "short skirt", "trousers", "shorts"],
        ),
        (
            ["Tシャツ", "シャツ"],
            [
                "ロングスカート",
                "ミニスカート",
                "長ズボン",
                "ショートパンツ",
            ],
        ),
        (
            ["티셔츠", "셔츠"],
            ["긴 치마", "짧은 치마", "긴 바지", "반바지"],
        ),
    ] {
        for (top, name) in upper.into_iter().enumerate() {
            for (bottom, leg) in lower.into_iter().enumerate() {
                let text = format!("{name} + {leg}");
                let g = outfit(&text);
                assert_eq!(
                    g.pieces(),
                    (
                        [ShortSleeve, LongSleeve][top],
                        if bottom < 2 {
                            Bottom::Skirt
                        } else {
                            Bottom::Trousers
                        },
                        false
                    ),
                    "{text}"
                );
                assert_eq!(g.short_bottom(), bottom % 2 != 0, "{text}");
                assert_eq!(g.cut.lower_length, if bottom % 2 != 0 { -0.86 } else { 0. });
                assert_eq!(g.cut.sleeve_length, 0.);
            }
        }
    }
}

#[test]
fn sleeve_length_and_top_style_are_independent() {
    for text in [
        "長袖 T   恤",
        "长袖T恤",
        "long-sleeved t-shirt",
        "long sleeve T shirt",
        "長袖Ｔシャツ",
        "긴팔 티셔츠",
    ] {
        let g = outfit(text);
        assert_eq!((g.kind, g.cut.sleeve_length), (ShortSleeve, 1.), "{text}");
    }
    for text in [
        "短袖襯衫",
        "短袖衬衫",
        "short-sleeve shirt",
        "半袖シャツ",
        "반팔 셔츠",
    ] {
        let g = outfit(text);
        assert_eq!((g.kind, g.cut.sleeve_length), (LongSleeve, -1.), "{text}");
    }
    assert_eq!(outfit("短袖").kind, ShortSleeve);
    assert_eq!(
        outfit("長袖 + 裙子").pieces(),
        (LongSleeve, Bottom::Skirt, false)
    );
    assert_eq!(outfit("長袖洋裝").kind, LongDress);
    assert_eq!(outfit("long-sleeved dress").kind, LongDress);
    assert_eq!(outfit("short-sleeved dress").kind, ShortDress);
    assert_eq!(outfit("披風").pieces(), (Off, Bottom::Off, true));
    for text in [
        "襯衫和T恤",
        "shorts and a skirt",
        "長袖短袖",
        "長褲短褲",
        "洋裝搭長裙",
    ] {
        assert!(
            matches!(interpret_scene(text), Err(CompositionIssue::Garment)),
            "{text}"
        );
    }
}

#[test]
fn editing_one_piece_keeps_the_other_person_and_the_other_measurements() {
    let mut s = compose_scenes("兩人，左邊穿寬鬆長袖 T 恤和長裙，右邊穿短袖襯衫與短褲")
        .unwrap()
        .remove(0);
    let g = &mut s.figures[1].garment;
    assert_eq!(g.pieces(), (LongSleeve, Bottom::Trousers, false));
    g.cut.cuff = 0.26;
    g.cut.neckline = -0.4;
    g.cut.lower_length = -0.63;
    g.cut.leg_width = 0.23;
    g.stiffness = 0.81;
    g.wind = -0.5;
    g.thickness = 0.18;
    let mut expected = s.clone();
    expected.figures[1].garment =
        expected.figures[1]
            .garment
            .with_clothes(LongSleeve, Bottom::Skirt, false);
    for text in [
        "保留上衣，右邊只改成長裙",
        "right figure change to a long skirt",
        "右の人はロングスカート",
        "오른쪽 사람은 긴 치마로 바꿔줘",
    ] {
        let edit = interpret_edit(&s, text).unwrap_or_else(|e| panic!("{text}: {e:?}"));
        assert_eq!(edit.preview, expected, "{text}");
    }
    let mut expected = s.clone();
    let g = &mut expected.figures[1].garment;
    g.kind = ShortSleeve;
    g.cut.sleeve_length = 1.;
    assert_eq!(
        interpret_edit(&s, "保留短褲，右邊換成長袖 T 恤")
            .unwrap()
            .preview,
        expected
    );
    assert!(matches!(
        interpret_edit(&s, "保留上衣，右邊換成 T 恤"),
        Err(EditIssue::Protected)
    ));
    s.locks.pose = true;
    assert!(matches!(
        interpret_edit(&s, "右邊改成長裙"),
        Err(EditIssue::Locked)
    ));
}

#[test]
fn fit_and_fabric_do_not_change_the_body() {
    let mut s = compose_scenes("穿 T 恤與長褲").unwrap().remove(0);
    let mut expected = s.clone();
    for (text, fit) in [("合身", 0.32), ("緊身", 0.12), ("寬鬆", 0.85)] {
        expected.figures[0].garment.looseness = fit;
        s = interpret_edit(&s, text).unwrap().preview;
        assert_eq!(s, expected);
    }
    let g = outfit("厚而柔軟的短袖襯衫與短裙");
    assert!(g.thickness > 0.7 && g.stiffness < 0.3);
    assert!(g.short_bottom());
}

#[test]
fn garment_fit_qualifiers_do_not_set_slim_build() {
    let scene = compose_scenes("female wearing a slim-fit dress shirt and trousers")
        .unwrap()
        .remove(0);
    let f = &scene.figures[0];
    assert_eq!(f.build, Figure::new(Pose::Stand, Gesture3::Relax).build);
    assert_eq!(f.garment.pieces(), (LongSleeve, Bottom::Trousers, false));
    assert_eq!(f.garment.looseness, 0.32);
}

#[test]
fn actor_scope_keeps_both_outfits_separate() {
    for prompt in [
        "兩人，左邊 T 恤配長褲，右邊襯衫和短裙",
        "两人，左边T恤和长裤，右边衬衫和短裙",
        "two figures, left figure wearing a T-shirt and pants, right figure wearing a shirt and short skirt",
        "二人、左の人はTシャツと長ズボン、右の人はシャツとミニスカート",
        "두 사람, 왼쪽은 티셔츠와 긴 바지, 오른쪽은 셔츠와 짧은 치마",
    ] {
        let scene = compose_scenes(prompt)
            .unwrap_or_else(|e| panic!("{prompt} {e:?}"))
            .remove(0);
        let [left, right] = &scene.figures[..] else {
            panic!("{prompt}")
        };
        assert_eq!(
            left.garment.pieces(),
            (ShortSleeve, Bottom::Trousers, false),
            "{prompt}"
        );
        assert!(!left.garment.short_bottom());
        assert_eq!(
            right.garment.pieces(),
            (LongSleeve, Bottom::Skirt, false),
            "{prompt}"
        );
        assert!(right.garment.short_bottom());
    }
}
