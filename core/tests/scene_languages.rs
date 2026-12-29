use irism_core::{
    Engine, Studio,
    coach::{Effect, Material, Request, Stage, Study},
    reference::*,
};
use std::sync::atomic::AtomicBool;

#[test]
fn female_bust_is_independent_of_cut_style_and_body_measurements() {
    for text in [
        "女體，寬肩，二次元，長袖上衣，胸部 65%",
        "女体，宽肩，二次元，长袖上衣，胸部 65％",
        "女性、肩幅が広い、アニメ風、長袖シャツ、バスト 65%",
        "여성, 넓은 어깨, 애니 스타일, 긴팔 셔츠, 가슴 크기 65%",
        "female anime figure, broad shoulders, long sleeve shirt, bust size 65%",
    ] {
        let scene = compose_scenes(text).unwrap().remove(0);
        let f = &scene.figures[0];
        assert_eq!(f.base, BodyBase::Female, "{text}");
        assert!(f.shape().shoulders > 1.);
        assert_eq!(f.style, ModelStyle::Anime);
        assert_eq!(f.garment.kind, GarmentKind::LongSleeve);
        assert_eq!(f.bust, 0.65, "{text}");
        let edit = interpret_edit(&scene, "胸部調成 25%").unwrap();
        let mut expected = scene.clone();
        expected.figures[0].bust = 0.25;
        assert_eq!(edit.preview, expected);
        let male = interpret_edit(&scene, "改成男體").unwrap().preview;
        assert_eq!(male.figures[0].base, BodyBase::Male);
        assert!(interpret_edit(&male, "胸部 80%").is_err());
        let female = interpret_edit(&male, "改成女體").unwrap().preview;
        assert_eq!(female.figures[0].base, BodyBase::Female);
        assert_eq!(female.figures[0].bust, 0.65);
        assert_eq!(female.figures[0].style, f.style);
        assert_eq!(female.figures[0].garment, f.garment);
    }
    let mut pair = compose_scenes("兩人，左邊男性腿很長，右邊女性寬肩")
        .unwrap()
        .remove(0);
    assert_eq!(pair.figures[0].base, BodyBase::Male);
    let update = interpret_edit(&pair, "女生胸部較小").unwrap();
    assert_eq!(update.preview.figures[0], pair.figures[0]);
    assert_eq!(update.preview.figures[1].shape(), pair.figures[1].shape());
    assert_eq!(update.preview.figures[1].bust, 0.2);
    assert!(matches!(
        interpret_edit(&pair, "保留胸部，右邊胸部 30%"),
        Err(EditIssue::Protected)
    ));
    pair.locks.pose = true;
    assert!(matches!(
        interpret_edit(&pair, "右邊胸部 50%"),
        Err(EditIssue::Locked)
    ));
    assert!(interpret_scene("女體胸部 101%").is_err());
    assert!(interpret_scene("男體胸部 50%").is_err());
}
#[test]
fn appearance_is_scoped_per_actor_in_five_languages() {
    for text in [
        "兩人，左邊男體真人比例、完整五官，右邊女體二次元風格、簡化五官",
        "两人，左边男体真人比例、完整五官，右边女体二次元风格、简化五官",
        "二人、左の人は男性でリアル、通常の顔。右の人は女性でアニメ風、シンプルな顔",
        "두 사람, 왼쪽은 남성 실사 비율 기본 얼굴, 오른쪽은 여성 애니 스타일 단순한 얼굴",
        "two figures, left figure realistic man with detailed face, right figure anime woman with simple face",
    ] {
        let scene = compose_scenes(text).unwrap().remove(0);
        let [a, b] = &scene.figures[..] else {
            panic!("{text}")
        };
        assert_eq!(a.shape(), BodyShape::MALE, "{text}");
        assert_eq!(b.shape(), BodyShape::FEMALE, "{text}");
        assert_eq!(a.style, ModelStyle::Natural, "{text}");
        assert_eq!(b.style, ModelStyle::Anime, "{text}");
        assert!(!a.simple_face && b.simple_face, "{text}");
        assert_eq!(scene.description, text);
    }
}

#[test]
fn style_edits_select_one_actor_even_when_targeting_the_default() {
    let scene = compose_scenes("兩人，左邊男體二次元穿長袖，右邊女體真人")
        .unwrap()
        .remove(0);
    for text in [
        "左邊改成真人比例",
        "左边改成写实风格",
        "左の人をリアルに変更",
        "왼쪽을 실사로 바꿔줘",
        "change left figure to realistic style",
    ] {
        let edit = interpret_edit(&scene, text).unwrap();
        let mut expected = scene.clone();
        expected.figures[0].style = ModelStyle::Natural;
        assert_eq!(edit.preview, expected, "{text}");
    }
    for text in [
        "女生改成二次元",
        "女性改成动漫风",
        "女性をアニメ風に変更",
        "여성을 애니 스타일로 바꿔줘",
        "change the woman to anime style",
    ] {
        let edit = interpret_edit(&scene, text).unwrap();
        assert_eq!(edit.preview.figures[0], scene.figures[0], "{text}");
        assert_eq!(edit.preview.figures[1].style, ModelStyle::Anime, "{text}");
        assert_eq!(edit.preview.figures[1].shape(), BodyShape::FEMALE, "{text}");
    }
    let both = compose_scenes("兩位女性").unwrap().remove(0);
    assert!(matches!(
        interpret_edit(&both, "女生改成二次元"),
        Err(EditIssue::Figure)
    ));
    let mut locked = scene.clone();
    locked.locks.pose = true;
    assert!(matches!(
        interpret_edit(&locked, "右邊改成二次元"),
        Err(EditIssue::Locked)
    ));
    assert!(matches!(
        interpret_edit(&locked, "左邊完整五官"),
        Err(EditIssue::Locked)
    ));
    assert!(matches!(
        interpret_edit(&scene, "保留模型風格，右邊改成二次元"),
        Err(EditIssue::Protected)
    ));
    assert!(interpret_scene("同一個人同時二次元和真人").is_err());
    let face = interpret_edit(&scene, "保留模型風格，右邊改成簡化五官").unwrap();
    assert!(face.preview.figures[1].simple_face);
    assert_eq!(face.preview.figures[1].style, ModelStyle::Natural);
    assert_eq!(face.preview.figures[0], scene.figures[0]);
    assert_eq!(
        compose_scenes("真人，不要二次元").unwrap()[0].figures[0].style,
        ModelStyle::Natural
    );
}

#[test]
fn bus_stop_in_five_languages_keeps_the_source_caption() {
    for text in [
        "雨夜，一個人坐在候車亭的長椅上等末班車，雙手捧杯",
        "雨夜，一个人坐在公交站的长椅上等末班车，双手捧杯",
        "雨の夜、一人がバス停のベンチに座って終バスを待っている。両手でカップを持つ",
        "비 오는 밤, 한 사람이 버스 정류장 벤치에 앉아 막차를 기다리며 두 손으로 컵을 들고 있다",
        "one person sitting on a bench at a bus stop waiting for the last bus on a rainy night holding a cup",
    ] {
        let study = interpret_scene(text).unwrap();
        assert!(study.waiting, "{text}");
        for scene in &study.scenes {
            assert_eq!(scene.description, text);
            assert_eq!(scene.environment, Environment::Night, "{text}");
            assert!(scene.rain);
            assert_eq!(scene.figures.len(), 1);
            assert_eq!(scene.figures[0].pose, Pose::Sit, "{text}");
            assert_eq!(scene.figures[0].gesture, Gesture3::Cup, "{text}");
            for kind in [PropKind::Shelter, PropKind::Bench, PropKind::Cup] {
                assert!(
                    scene.props.iter().any(|p| p.kind == kind),
                    "{text} {kind:?}"
                );
            }
        }
    }
}

#[test]
fn translated_actor_assignments_camera_and_clothing_are_independent() {
    for text in [
        "两人，左边高挑修长穿宽松长袖和长裙坐在椅子上，右边娇小穿披风站着，侧面，俯视，全身，逆光，冷光，平静",
        "두 사람, 왼쪽 사람은 키가 크고 날씬한 체형에 헐렁한 긴팔과 긴 치마를 입고 의자에 앉아 있고, 오른쪽은 아담한 체형에 망토를 입고 서 있다. 측면 하이 앵글 전신 역광 차가운 빛 고요한 분위기",
    ] {
        let study = interpret_scene(text).unwrap();
        assert!(study.moods.contains(&Mood::Calm));
        assert!(
            !study.free_direction
                && !study.free_elevation
                && !study.free_distance
                && !study.free_light
                && !study.free_warmth
        );
        let s = &study.scenes[0];
        let [a, b] = &s.figures[..] else {
            panic!("{text}")
        };
        assert_eq!((a.pose, b.pose), (Pose::Sit, Pose::Stand));
        assert!(a.scale > b.scale && a.build < b.build);
        assert_eq!(
            a.garment.pieces(),
            (GarmentKind::LongSleeve, Bottom::Skirt, false)
        );
        assert_eq!(a.garment.cut.sleeve_length, 0.);
        assert_eq!(a.garment.cut.lower_length, 0.);
        assert_eq!(b.garment.kind, GarmentKind::Cape);
        assert!(!a.garment.short_bottom() && a.garment.looseness > 0.7);
        assert_eq!(s.camera.yaw, 90.);
        assert!(s.camera.pitch > 0. && s.light.warmth < 0.);
    }
}

#[test]
fn translated_edits_preserve_camera_locks_and_other_properties() {
    let s = compose_scenes("站立，順光").unwrap().remove(0);
    for text in [
        "保持镜头，只改成逆光",
        "카메라는 그대로 두고 역광으로 바꿔줘",
    ] {
        let edit = interpret_edit(&s, text).unwrap();
        assert_eq!(edit.preview.camera, s.camera);
        assert_eq!(edit.preview.figures, s.figures);
        assert_ne!(edit.preview.light, s.light);
        assert!(text.contains(edit.preserved[0].as_str()));
    }
    for text in ["亮一点", "더 밝게"] {
        assert!(interpret_edit(&s, text).unwrap().preview.light.power > s.light.power);
    }
    for text in ["锁定姿势", "자세 잠금"] {
        let edited = interpret_edit(&s, text).unwrap().preview;
        assert!(edited.locks.pose);
        assert!(matches!(
            interpret_edit(&edited, "긴팔 셔츠"),
            Err(EditIssue::Locked)
        ));
    }
}

#[test]
fn korean_unknown_words_and_negation_do_not_turn_into_rain() {
    let study = interpret_scene("비밀 정원, 비 없이 달리기").unwrap();
    assert!(study.unsupported.iter().any(|s| s == "비밀"));
    assert!(!study.scenes[0].rain);
    assert_eq!(study.scenes[0].figures[0].pose, Pose::Run);
}

#[test]
fn measured_heights_override_the_base_preset() {
    for text in [
        "男生身高182公分",
        "男人身高182厘米",
        "男性、身長182cm",
        "남성 키 182cm",
        "man 182 cm tall",
    ] {
        let scene = compose_scenes(text).unwrap().remove(0);
        let f = &scene.figures[0];
        assert_eq!(f.shape(), BodyShape::MALE);
        assert!((f.scale * 177. - 182.).abs() < 0.001, "{text}");
    }
}

#[test]
fn body_presets_allow_overrides_and_independent_fabric_properties() {
    for text in [
        "高挑的男生肩膀較寬，穿厚而柔軟的長袖上衣",
        "高挑的男人肩膀较宽，穿厚实柔软的长袖上衣",
        "長身で肩幅が広い男性、厚手の柔らかい長袖シャツ",
        "키가 큰 남자, 넓은 어깨, 두껍고 부드러운 긴팔 셔츠",
        "tall man with broad shoulders wearing a thick and soft long-sleeved shirt",
    ] {
        let scene = compose_scenes(text).unwrap().remove(0);
        let f = &scene.figures[0];
        assert_eq!(f.shape().hips, BodyShape::MALE.hips, "{text}");
        assert!(
            f.scale > 1. && f.shape().shoulders > BodyShape::MALE.shoulders,
            "{text}"
        );
        assert!(
            f.garment.thickness > 0.7 && f.garment.stiffness < 0.3,
            "{text}"
        );
        let edit = interpret_edit(&scene, "布料薄一點").unwrap();
        let next = &edit.preview.figures[0];
        assert!(next.garment.thickness < f.garment.thickness);
        assert_eq!(next.garment.stiffness, f.garment.stiffness);
        assert_eq!(next.shape(), f.shape());
    }
    for text in [
        "女性穿薄而硬挺的披風",
        "女生穿轻薄硬挺的披风",
        "女性、薄手の硬いマント",
        "여성, 얇고 뻣뻣한 망토",
        "woman in a thin and stiff cape",
    ] {
        let scene = compose_scenes(text).unwrap().remove(0);
        let f = &scene.figures[0];
        assert_eq!(f.shape(), BodyShape::FEMALE, "{text}");
        assert!(
            f.garment.thickness < 0.1 && f.garment.stiffness > 0.7,
            "{text}"
        );
    }
}

#[test]
fn brush_search_understands_hans_and_korean_without_changing_request() {
    let studio = Studio::new(Engine::new(128, 128, 1).unwrap());
    let study =
        Study::capture(studio.doc(), studio.e.selection(), &AtomicBool::new(false)).unwrap();
    for (phrase, material, effect, stage) in [
        (
            "蓬松的头发细节",
            Material::Hair,
            Effect::Volume,
            Stage::Detail,
        ),
        (
            "풍성한 머리카락 디테일",
            Material::Hair,
            Effect::Volume,
            Stage::Detail,
        ),
        ("金属光泽铺色", Material::Metal, Effect::Glint, Stage::Block),
        (
            "금속 광택 밑색",
            Material::Metal,
            Effect::Glint,
            Stage::Block,
        ),
        (
            "柔和的皮肤明暗分组",
            Material::Skin,
            Effect::Soft,
            Stage::Model,
        ),
        (
            "부드러운 피부 명암",
            Material::Skin,
            Effect::Soft,
            Stage::Model,
        ),
    ] {
        let req = Request {
            phrase: phrase.into(),
            ..Request::default()
        };
        let advice = study.recommend(&req);
        assert_eq!(
            (advice.material, advice.effect, advice.stage),
            (material, effect, stage),
            "{phrase}"
        );
        assert_eq!(req.phrase, phrase);
    }
}
