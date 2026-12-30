use super::*;
use serde_json::json;
#[test]
fn evaluate_unseen() {
    let Some(folder) = std::env::var_os("IRISM_EVAL").map(PathBuf::from) else {
        return;
    };
    let dir = PathBuf::from(std::env::var_os("IRISM_TEST_POSE").unwrap());
    let source = std::fs::read_to_string(folder.join("novel.jsonl")).unwrap();
    let mut file = std::fs::File::create(folder.join("predictions.jsonl")).unwrap();
    for line in source.lines() {
        let row: serde_json::Value =
            serde_json::from_str(line.trim_start_matches('\u{feff}')).unwrap();
        let text = row["text"].as_str().unwrap();
        let start = Instant::now();
        let mut record = json!({"text":text,"baseline":[],"raw":[],"final":[],"used":[]});
        let names = |s: &Scene| {
            s.figures
                .iter()
                .map(|f| format!("{:?}", closest_body(f)))
                .collect::<Vec<_>>()
        };
        let input = interpret_scene(text);
        if let Ok(study) = &input {
            record["baseline"] = json!(names(&study.scenes[0]));
        }
        let mut study = match cast::parse(text) {
            Ok(s) => Some(s),
            Err(e) => {
                record["parse_error"] = json!(format!("{e:?}"));
                None
            }
        };
        if let Some(ref mut study) = study {
            let count = study.scenes[0].figures.len();
            record["prompts"] = json!(inputs(text, count));
            if count > 0 {
                let (raw, used) = run_on(&dir, text, study).expect("V5 CPU batch");
                record["raw"] = json!(
                    raw.iter()
                        .map(|p| format!("{:?}", closest_body(&predicted_figure(&p[0]).unwrap())))
                        .collect::<Vec<_>>()
                );
                record["used"] = json!(used);
            }
            let s = &study.scenes[0];
            assert!(s.valid() && s.props.is_empty());
            record["final"] = json!(names(s));
        }
        record["elapsed_ms"] = json!(start.elapsed().as_secs_f64() * 1000.);
        writeln!(file, "{record}").unwrap();
    }
}
#[test]
fn v5_retargeting_is_per_person_and_preserves_constraints() {
    let Some(dir) = std::env::var_os("IRISM_TEST_POSE").map(PathBuf::from) else {
        return;
    };
    for text in [
        "兩個學生放學時走在一起",
        "一人站立，舉起雙手",
        "三個人在街角擺出不同的姿勢",
        "一個人坐在椅子上，雙手捧杯",
    ] {
        let mut plan = interpret_scene(text).unwrap();
        let orig = plan.scenes[0].clone();
        let (_, used) = run_on(&dir, text, &mut plan).unwrap();
        assert!(
            !used.is_empty() && used.iter().all(|v| *v),
            "{text}: {used:?}"
        );
        let s = &mut plan.scenes[0];
        assert!(s.props.is_empty() && s.valid());
        assert_eq!((s.camera, s.light), (orig.camera, orig.light));
        for (a, b) in s.figures.iter().zip(&orig.figures) {
            assert_eq!(
                (a.position, a.yaw, a.shape(), a.garment),
                (b.position, b.yaw, b.shape(), b.garment)
            );
            assert_ne!(a, b);
        }
        if s.figures.len() == 2 {
            let before = s.clone();
            let i = pose_targets(s, "右邊的人揮手")[0];
            let edit = SceneEdit::Arms(i, Gesture3::Wave);
            assert!(s.apply(edit));
            let manual = s.figures[i].clone();
            assert_eq!(refine(&dir, s, "右邊的人揮手", &[edit]).len(), 1);
            assert_eq!(s.figures[1 - i], before.figures[1 - i]);
            assert_ne!(s.figures[i], manual);
            for j in [Joint::AnkleL, Joint::AnkleR, Joint::Pelvis] {
                assert_eq!(s.figures[i][j], before.figures[i][j]);
            }
            let locked = s.clone();
            assert!(refine(&dir, s, "鏡頭再低一點", &[SceneEdit::Camera(s.camera)]).is_empty());
            assert_eq!(s, &locked);
        }
    }
}

#[test]
fn local_seated_pair_keeps_both_supports() {
    let Some(dir) = std::env::var_os("IRISM_TEST_POSE").map(PathBuf::from) else {
        return;
    };
    let text = "兩個人並肩坐著，全身";
    let mut plan = cast::parse(text).unwrap();
    let (_, used) = run_on(&dir, text, &mut plan).unwrap();
    assert_eq!(used, [true, true]);
    let mut s = plan.scenes.remove(0);
    s.begin_character_study();
    assert!(s.figures.iter().all(|f| f.pose == Pose::Sit));
    assert!(!s.grid && s.seat_guides && s.props.is_empty());
    for f in &s.figures {
        let mut one = s.clone();
        one.figures = vec![f.clone()];
        let seated = one.render(one.camera, 224, 224, Quality::Preview);
        one.seat_guides = false;
        assert!(seated != one.render(one.camera, 224, 224, Quality::Preview));
    }
    if let Some(out) = std::env::var_os("IRISM_SEAT_PROOF").map(PathBuf::from) {
        std::fs::create_dir_all(&out).unwrap();
        let pixels = s.render(s.camera, 800, 800, Quality::Fine);
        irism_core::Engine::from_rgba(800, 800, &pixels)
            .unwrap()
            .doc()
            .export(&out.join("v5.png"), true)
            .unwrap();
        let mut work = irism_core::Engine::new(800, 800, 1).unwrap();
        work.add_scene("V5", s, 220).unwrap();
        work.doc().save(&out.join("v5.irsp")).unwrap();
    }
}

#[test]
fn inspect_requested_pose() {
    let Some(out) = std::env::var_os("IRISM_HAND_STUDY").map(PathBuf::from) else {
        return;
    };
    let dir = PathBuf::from(std::env::var_os("IRISM_TEST_POSE").unwrap());
    std::fs::create_dir_all(&out).unwrap();
    let input = std::env::var("IRISM_HAND_PROMPT")
        .unwrap_or_else(|_| "人物用很誇張的鏡頭和姿勢向鏡頭比ya".into());
    for (idx, text) in input.split('|').enumerate() {
        let Ok(mut s) = cast::parse(text) else {
            println!("parse failed {idx} {text}");
            continue;
        };
        let (_, used) = run_on(&dir, text, &mut s).unwrap();
        let mut scene = s.scenes.remove(0);
        scene.begin_character_study();
        println!(
            "case {idx} {text:?} used={used:?} {:?} camera {:?} missed {:?}",
            scene
                .figures
                .iter()
                .map(|f| (f.gesture, f.pose, f.yaw))
                .collect::<Vec<_>>(),
            scene.camera,
            s.unsupported
        );
        std::fs::write(
            out.join(format!("case-{idx}.json")),
            serde_json::to_vec_pretty(&scene).unwrap(),
        )
        .unwrap();
        let pixels = scene.render(scene.camera, 800, 800, Quality::Fine);
        irism_core::Engine::from_rgba(800, 800, &pixels)
            .unwrap()
            .doc()
            .export(&out.join(format!("case-{idx}.png")), true)
            .unwrap();
        let mut work = irism_core::Engine::new(800, 800, 1).unwrap();
        work.add_scene("V5", scene, 215).unwrap();
        work.doc()
            .save(&out.join(format!("case-{idx}.irsp")))
            .unwrap();
    }
}

#[test]
fn holdout_with_production_cpu() {
    let Some(path) = std::env::var_os("IRISM_SIGN_HOLDOUT").map(PathBuf::from) else {
        return;
    };
    let out = PathBuf::from(std::env::var_os("IRISM_SIGN_OUTPUT").unwrap());
    std::fs::create_dir_all(&out).unwrap();
    let test = std::fs::read_to_string(&path).unwrap();
    let dir = PathBuf::from(std::env::var_os("IRISM_TEST_POSE").unwrap());
    let prompts: Vec<serde_json::Value> =
        serde_json::from_str(test.trim_start_matches('\u{feff}')).unwrap();
    let mut result = vec![];
    for row in &prompts {
        let t = row["text"].as_str().unwrap();
        let Ok(mut study) = cast::parse(t) else {
            result.push(json!({"query":row,"ok":false,"error":"parse"}));
            continue;
        };
        let Some((_, used)) = run_on(&dir, t, &mut study) else {
            result.push(json!({"query":row,"ok":false,"error":"model"}));
            continue;
        };
        let s = &study.scenes[0];
        let c = s.camera;
        let n = s.figures.len();
        let count = n == row["people"].as_u64().unwrap() as usize;
        let mut signed = s
            .figures
            .iter()
            .map(|f| {
                let x = c
                    .project(f.world(f.joint(Joint::Chest)), 512, 512)
                    .map_or(0., |p| p[0]);
                (x, f.peace.map(|p| p.is_some()))
            })
            .collect::<Vec<_>>();
        signed.sort_by(|a, b| a.0.total_cmp(&b.0));
        let flags = signed.iter().map(|p| p.1).collect::<Vec<_>>();
        let any = |p: &[bool; 2]| p[0] || p[1];
        let who = flags
            .iter()
            .enumerate()
            .filter_map(|(i, t)| any(t).then_some(i))
            .collect::<Vec<_>>();
        let sign = match row["sign"].as_str().unwrap() {
            "none" => who.is_empty(),
            "right" => flags.contains(&[true, false]),
            "left" => flags.contains(&[false, true]),
            "both" => flags.contains(&[true, true]),
            "any" => !who.is_empty(),
            "all" => n > 0 && who.len() == n,
            "left_actor" => who == [0],
            "right_actor" => n > 0 && who == [n - 1],
            _ => panic!(),
        };
        let camera = match row["camera"].as_str().unwrap() {
            "any" => true,
            "low" => c.pitch < -1.,
            "high" => c.pitch > 1.,
            "wide" => c.fov >= 55.,
            _ => panic!(),
        };
        let poses = s
            .figures
            .iter()
            .map(|f| format!("{:?}", f.pose).to_lowercase())
            .collect::<Vec<_>>();
        let expected = row["body"].as_str().unwrap();
        let body = expected == "any" || n > 0 && poses.iter().all(|p| p == expected);
        let nearest = s
            .figures
            .iter()
            .map(|f| format!("{:?}", closest_body(f)).to_lowercase())
            .collect::<Vec<_>>();
        let ok = count && sign && camera && body && s.props.is_empty();
        result.push(json!({"query":row,"ok":ok,"count":count,"sign":sign,"camera":camera,"body":body,"used":used,"actual":flags,"fov":c.fov,"pitch":c.pitch,"poses":poses,"nearest":nearest,"unparsed":study.unsupported}));
        let pix = s.render(c, 384, 384, Quality::Preview);
        irism_core::Engine::from_rgba(384, 384, &pix)
            .unwrap()
            .doc()
            .export(&out.join(format!("{}.png", row["id"])), true)
            .unwrap();
        std::fs::write(
            out.join("results.json"),
            serde_json::to_vec_pretty(&result).unwrap(),
        )
        .unwrap();
    }
    assert_eq!(result.len(), prompts.len());
    for metric in ["ok", "count", "sign", "camera", "body"] {
        println!(
            "{metric} {}/{}",
            result.iter().filter(|p| p[metric] == true).count(),
            result.len()
        );
    }
}

#[test]
fn proposals_can_switch_skeletons_and_restore_original() {
    let Some(dir) = std::env::var_os("IRISM_TEST_POSE").map(PathBuf::from) else {
        return;
    };
    let inputs = [
        "人物用很誇張的鏡頭和姿勢向鏡頭比ya",
        "夕陽下兩個人並肩走在河堤，左邊的人用左手比耶",
        "兩個人坐在一起聊天，從斜前方拍",
        "A dancer running with both arms out, low angle",
        "カメラに向かって左手でピース、ローアングル",
    ];
    for (k, text) in inputs.iter().enumerate() {
        let mut study = cast::parse(text).unwrap();
        let (note, variants) = propose_with(Some(&dir), text, &mut study, Lang::Zh);
        let mut source = study.scenes[0].clone();
        source.begin_character_study();
        assert!(source.props.is_empty());
        assert_eq!(variants.len(), 3, "{text} {note}");
        let mut e = irism_core::Engine::new(360, 480, 1).unwrap();
        let id = e.add_scene("test", source.clone(), 205).unwrap();
        let mut sheet =
            irism_core::ValueSheet::compositions_with_poses(e.doc(), id, &[], false, &variants)
                .unwrap();
        let mut observed = vec![];
        for j in [0, 1, 2, 3, 0] {
            assert!(sheet.switch_view(&mut e, j));
            let s = e.doc().scene(id).unwrap();
            assert_eq!(s.props.len(), 0);
            for (a, f) in source.figures.iter().zip(&s.figures) {
                assert_eq!(a.pose, f.pose);
                assert_eq!(a.peace, f.peace);
            }
            observed.push(s.clone());
            if let Some(out) = std::env::var_os("IRISM_TRIO_CASES").map(PathBuf::from) {
                std::fs::create_dir_all(&out).unwrap();
                let [w, h] = sheet.size();
                irism_core::Engine::from_rgba(w, h, sheet.card(j).original())
                    .unwrap()
                    .doc()
                    .export(&out.join(format!("{}-{}.png", k, j)), true)
                    .unwrap();
            }
        }
        let movement = |a: &Scene, b: &Scene| {
            a.figures
                .iter()
                .zip(&b.figures)
                .map(|(p, q)| {
                    Joint::ALL
                        .map(|j| p.joint(j).distance(q.joint(j)))
                        .into_iter()
                        .fold(0., f32::max)
                })
                .fold(0., f32::max)
        };
        let gaps = [
            movement(&observed[0], &observed[1]),
            movement(&observed[0], &observed[2]),
            movement(&observed[1], &observed[2]),
        ];
        println!("{text} {note}: {gaps:?}");
        assert_eq!(observed[0], observed[4]);
        if k == 0 || k == 3 {
            for i in 0..3 {
                assert!(movement(&observed[3], &observed[i]) > 0.001);
            }
        }
        if k == 0 || k == 3 {
            assert!(gaps.iter().all(|&x| x > 0.001));
        }
    }
}
