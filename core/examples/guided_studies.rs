//! Apply a relative instruction to the selected candidate from each raw prompt.
//! All numeric results are read from the same parser and document path as F2.
use irism_core::{Engine, reference::*};
use serde_json::{Value, json};
use std::{env, fs, path::PathBuf};

fn main() {
    let root = PathBuf::from(env::args_os().nth(1).expect("survey result directory"));
    let dir = root.join("guides");
    fs::create_dir_all(&dir).unwrap();
    let report: Vec<Value> =
        serde_json::from_slice(&fs::read(root.join("report.json")).unwrap()).unwrap();
    let mut reviews = json!({});
    let guides = [
        (
            "six-01",
            2,
            "鏡頭再靠近一些",
            "鏡頭在後座，前座、頭枕與前擋框以幾何體搭出。車內細節可自行替換。",
        ),
        (
            "six-02",
            0,
            "多留一點留白",
            "三人的站位錯開，分別叉腰、跨步和揮手。街角以路面、街燈和建築量體定位。",
        ),
        (
            "six-03",
            0,
            "把鏡頭往左移一點",
            "人物抬頭，月光落在側臉。月亮是可移動的參考球，孤獨感由留白和冷光表現。",
        ),
        (
            "six-04",
            1,
            "鏡頭再靠近一些",
            "正面平視的頭肩構圖，保留基本臉部結構。可在捏臉分頁調五官。",
        ),
        (
            "six-05",
            1,
            "動態效果更大一點",
            "兩人相向出拳，錯開深度。這是動作草稿，拳距和接觸位置仍可手調。",
        ),
        (
            "six-06",
            0,
            "透視更誇張一點",
            "視線接近路面，前後腳有透視差。街道標線和建築物可獨立移動。",
        ),
    ];
    for (id, pick, guide, note) in guides {
        let row = report.iter().find(|r| r["id"] == id).unwrap();
        let raw = row["text"].as_str().unwrap();
        let s = interpret_scene(raw).unwrap().scenes.remove(pick);
        let before = s.camera;
        let cur = &row["candidates"][pick];
        let mut engine = Engine::open(&root.join(cur["irsp"].as_str().unwrap())).unwrap();
        let layer = engine.doc().reference_id().unwrap();
        assert_eq!(engine.doc().scene(layer), Some(&s));
        let change = interpret_edit(&s, guide).unwrap_or_else(|e| panic!("{guide} {e:?}"));
        assert!(change.unsupported.is_empty());
        let mut only = s.clone();
        only.camera = change.preview.camera;
        assert_eq!(only, change.preview);
        assert_ne!(before, only.camera);
        assert!(engine.edit_scene(layer, change.edit));
        assert_eq!(engine.doc().scene(layer), Some(&only));
        assert!(engine.undo());
        assert_eq!(engine.doc().scene(layer), Some(&s));
        assert!(engine.redo());
        assert_eq!(engine.doc().scene(layer), Some(&only));
        let file = format!("guides/{id}.irsp");
        engine.doc().save(&root.join(&file)).unwrap();
        assert_eq!(
            Engine::open(&root.join(&file)).unwrap().doc().scene(layer),
            Some(&only)
        );
        let after = format!("guides/{id}.png");
        let (w, h) = (engine.doc().width(), engine.doc().height());
        let pixels = only.render(only.camera, w, h, Quality::Fine);
        image::save_buffer(
            root.join(&after),
            &pixels,
            w as u32,
            h as u32,
            image::ColorType::Rgba8,
        )
        .unwrap();
        let c = only.camera;
        let effect = if id == "six-05" {
            format!(
                "傾斜角由 {:.1}° 調成 {:.1}°，人物和光源保持原位。",
                before.roll, c.roll
            )
        } else if id == "six-06" {
            format!(
                "視角由 {:.0}° 加寬至 {:.0}°，鏡頭同時前移，保留焦點。",
                before.fov, c.fov
            )
        } else if id == "six-03" {
            format!(
                "鏡頭往左平移 {:.1} 公分，角色和月亮保持原位。",
                100. * before.focus.distance(c.focus)
            )
        } else {
            format!(
                "鏡頭與焦點的距離由 {:.2} 公尺變成 {:.2} 公尺。",
                before.distance, c.distance
            )
        };
        println!("{id} · {guide} · {effect}");
        reviews[id] = json!({"pick":pick,"guide":guide,"effect":effect,"after":after,"file":file,"note":note});
    }
    fs::write(
        root.join("review.json"),
        serde_json::to_vec_pretty(&reviews).unwrap(),
    )
    .unwrap();
}
