//! End-to-end multilingual layout acceptance. No prearranged figures.
use irism_core::{Engine, Lang, reference::*};
use std::{env, fs, path::PathBuf, time::Instant};
fn main() {
    let root = PathBuf::from(
        env::args_os()
            .nth(1)
            .unwrap_or_else(|| "target/m3/ensemble".into()),
    );
    fs::create_dir_all(&root).unwrap();
    let cases = [
        (
            "pair",
            "雨夜，候車亭，兩人坐在長椅上。左邊男性真人穿 T 恤和長褲看書，右邊女性二次元穿寬鬆襯衫和長裙，雙手捧杯。",
            2,
            "右邊改成真人",
        ),
        (
            "trio",
            "黃昏，三人，左邊男性穿 T 恤和長褲站著抱胸，中間女性穿襯衫和長裙坐著看書，右邊女性穿 T 恤和短褲站著右手揮手。",
            3,
            "中間改成二次元",
        ),
        (
            "cast",
            "六人並排，正面全身。第一位男性穿 T 恤和長褲站立抱臂，第二位女性穿襯衫和長裙單腳站，第三位男性穿襯衫和短褲站立叉腰，第四位女性穿 T 恤和短裙坐著讀書，第五位男性穿 T 恤和短褲站立揮手，第六位女性穿襯衫和長褲站立雙手捧杯。",
            6,
            "第二位改成二次元",
        ),
    ];
    let mut failures = vec![];
    for (label, text, n, edit) in cases {
        let before = Instant::now();
        let study = match interpret_scene(text) {
            Ok(s) => s,
            Err(e) => {
                println!("FAIL {label} {e:?}");
                failures.push(label);
                continue;
            }
        };
        println!(
            "Case {label} · {text}\n{} candidates · {:?} · unparsed {:?}",
            study.scenes.len(),
            before.elapsed(),
            study.unsupported
        );
        let scene = &study.scenes[0];
        assert!(
            study.unsupported.is_empty(),
            "{label}: {:?}",
            study.unsupported
        );
        assert!(scene.figures.iter().all(
            |f| f.garment.pieces().0 != GarmentKind::Off && f.garment.pieces().1 != Bottom::Off
        ));
        for (i, f) in scene.figures.iter().enumerate() {
            println!(
                "{} {:?} {:?} {:?} {:?} {:?} x={:.2} z={:.2}",
                i + 1,
                f.base,
                f.style,
                f.pose,
                f.gesture,
                f.garment.kind,
                f.position.x,
                f.position.z
            )
        }
        if scene.figures.len() != n {
            failures.push(label);
            continue;
        }
        assert!(
            study
                .scenes
                .iter()
                .all(|s| s.figures == scene.figures && s.valid())
        );
        assert!(
            scene
                .figures
                .windows(2)
                .all(|f| f[0].position.x < f[1].position.x)
        );
        let mut doc = Engine::new(1200, 850, 1).unwrap();
        doc.rename("草稿 / Sketch");
        let id = doc
            .add_scene(&format!("{n}人 · 3D"), scene.clone(), 215)
            .unwrap();
        let file = root.join(format!("{label}.irsp"));
        doc.doc().save(&file).unwrap();
        fs::write(root.join(format!("{label}.txt")), text).unwrap();
        let stored = Engine::open(&file).unwrap();
        assert_eq!(stored.doc().scene(id), Some(scene));
        assert!(stored.doc().rgba(false).iter().all(|&v| v == 0));
        let mut panel = image::RgbaImage::new(1200, 850 + 280);
        for (i, s) in study.scenes.iter().enumerate() {
            let (w, h) = (400, 280);
            let thumb = image::RgbaImage::from_raw(
                w,
                h,
                s.render(s.camera, w as usize, h as usize, Quality::Preview),
            )
            .unwrap();
            image::imageops::replace(&mut panel, &thumb, i as i64 * 400, 850);
        }
        let main = image::RgbaImage::from_raw(
            1200,
            850,
            scene.render(scene.camera, 1200, 850, Quality::Fine),
        )
        .unwrap();
        image::imageops::replace(&mut panel, &main, 0, 0);
        panel.save(root.join(format!("{label}.png"))).unwrap();
        println!(
            "{} · {} · file and preview verified at {:?}",
            label,
            scene.brief(Lang::Zh),
            before.elapsed()
        );
        match interpret_edit(scene, edit) {
            Ok(change) => {
                let s = &change.preview;
                let changes: Vec<_> = s
                    .figures
                    .iter()
                    .zip(&scene.figures)
                    .enumerate()
                    .filter_map(|(i, (a, b))| (a != b).then_some(i))
                    .collect();
                if changes != [1]
                    || s.camera != scene.camera
                    || s.light != scene.light
                    || s.props != scene.props
                {
                    failures.push(label)
                }
                assert!(doc.edit_scene(id, change.edit));
                assert_eq!(doc.doc().scene(id), Some(s));
                assert!(doc.undo());
                assert_eq!(doc.doc().scene(id), Some(scene));
                assert!(doc.redo());
                assert_eq!(doc.doc().scene(id), Some(s));
                println!(
                    "Edit {edit} → changed indices {changes:?}; camera and other actors checked. Undo, redo, roundtrip OK"
                );
            }
            Err(e) => {
                println!("FAIL {label} edit: {e:?}");
                failures.push(label)
            }
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}
