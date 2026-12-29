//! Run real F2 inputs, with a frozen set of independently stated checks.
//! The runner never edits a candidate, injects a camera or pre-poses a rig.
use irism_core::{Engine, Lang, reference::*};
use serde_json::{Value, json};
use std::{collections::BTreeSet, env, fs, path::Path};

fn crop_warnings(s: &Scene, w: usize, h: usize) -> Vec<String> {
    let mut result = vec![];
    let mut heads: Vec<(usize, f32, f32, f32)> = vec![];
    for (i, f) in s.figures.iter().enumerate() {
        let joint = |j| s.camera.project(f.world(f[j]), w, h);
        let inside = |p: Option<[f32; 3]>| {
            p.is_some_and(|[x, y, _]| x >= 0. && x < w as f32 && y >= 0. && y < h as f32)
        };
        if !inside(joint(Joint::Head)) {
            result.push(format!("人物 {} 頭部中心出框", i + 1));
        }
        let off = Joint::ALL
            .into_iter()
            .filter(|&j| !inside(joint(j)))
            .count();
        if off > 0 {
            result.push(format!("人物 {} 有 {off} 個關節出框", i + 1));
        }
        if let Some([x, y, z]) = joint(Joint::Head) {
            let r =
                0.093 * f.scale * (h as f32 * 0.5) / (s.camera.fov.to_radians() * 0.5).tan() / z;
            for &(j, u, v, rad) in &heads {
                if (x - u).hypot(y - v) < r + rad {
                    result.push(format!("人物 {} 和 {} 的頭部相鄰或重疊", j + 1, i + 1));
                }
            }
            heads.push((i, x, y, r));
        }
    }
    result
}
fn matches_field(s: &Scene, field: &str, w: usize, h: usize) -> bool {
    if let Some(name) = field.strip_prefix('!') {
        return !matches_field(s, name, w, h);
    }
    let (idx, field) = if let Some((a, b)) = field.split_once('.')
        && let Ok(k) = a.parse::<usize>()
    {
        (Some(k.saturating_sub(1)), b)
    } else {
        (None, field)
    };
    let (key, val) = field.split_once('=').unwrap_or((field, ""));
    let c = s.camera;
    let yaw = (c.yaw + 180.).rem_euclid(360.) - 180.;
    let a = c.yaw.to_radians();
    let rel = s.light.position - s.light.aim;
    let forward = rel.x * a.sin() + rel.z * a.cos();
    let side = rel.x * a.cos() - rel.z * a.sin();
    let found = |test: &dyn Fn(&Figure) -> bool| match idx {
        Some(k) => s.figures.get(k).is_some_and(test),
        None => s.figures.iter().any(test),
    };
    match key {
        "n" => s.figures.len().to_string() == val,
        "env" => format!("{:?}", s.environment) == val,
        "pose" => found(&|f| format!("{:?}", f.pose) == val),
        "arms" => found(&|f| format!("{:?}", f.gesture) == val),
        "base" => found(&|f| format!("{:?}", f.base) == val),
        "style" => found(&|f| format!("{:?}", f.style) == val),
        "top" => found(&|f| format!("{:?}", f.garment.pieces().0) == val),
        "bottom" => found(&|f| format!("{:?}", f.garment.pieces().1) == val),
        "short" => found(&|f| f.garment.short_bottom()),
        "prop" => s
            .props
            .iter()
            .any(|p| format!("{:?}", p.kind) == if val == "Cube" { "Box" } else { val }),
        "yaw" => match val {
            "front" => yaw.abs() < 12.,
            "side" => (yaw.abs() - 90.).abs() < 12.,
            "back" => yaw.abs() > 165.,
            "three" => yaw.abs() > 26. && yaw.abs() < 64.,
            _ => false,
        },
        "pitch" => match val {
            "up" => c.pitch < -1.,
            "down" => c.pitch > 1.,
            "level" => c.pitch.abs() < 1.,
            _ => false,
        },
        "dynamic" => c.roll.abs() >= 5. || c.fov >= 56.,
        "tilt" => c.roll.abs() > 4.,
        "wide" => c.fov >= 52.,
        "mono" => s.monochrome,
        "rain" => s.rain,
        "lines" => s.construction,
        "grid" => s.grid,
        "warm" => s.light.warmth > 0.3,
        "cool" => s.light.warmth < -0.3,
        "dark" => s.light.ambient < 0.22,
        "backlight" => forward < -0.55,
        "frontlight" => forward > 1.,
        "leftlight" => side < -0.8,
        "rightlight" => side > 0.8,
        "full" => {
            !s.figures.is_empty()
                && s.figures.iter().all(|f| {
                    Joint::ALL.into_iter().all(|j| {
                        c.project(f.world(f[j]), w, h).is_some_and(|[x, y, _]| {
                            x >= 0. && x < w as f32 && y >= 0. && y < h as f32
                        })
                    })
                })
        }
        "backlook" => found(&|f| f.gaze.abs() > 45.),
        "faceoff" => s.figures.len() == 2 && s.figures[0].yaw > 30. && s.figures[1].yaw < -30.,
        "rows" => {
            s.figures.len() >= 2 && (s.figures[0].position.z - s.figures[1].position.z).abs() > 0.50
        }
        "need" => match val {
            "車子前座" => {
                s.props.iter().filter(|p| p.kind == PropKind::Chair).count() == 2
                    && s.props.iter().filter(|p| p.kind == PropKind::Box).count() >= 12
                    && s.figures.iter().all(|f| {
                        s.props.iter().any(|p| {
                            p.kind == PropKind::Chair && (p.position.x - f.position.x).abs() < 0.05
                        })
                    })
            }
            "街道" | "街角" => {
                s.props
                    .iter()
                    .filter(|p| p.kind == PropKind::Box && p.scale.y > 4.)
                    .count()
                    >= 3
                    && s.props.iter().any(|p| p.kind == PropKind::Plane)
            }
            "三種姿勢" => {
                s.figures.len() == 3
                    && s.figures
                        .iter()
                        .enumerate()
                        .all(|(i, a)| s.figures.iter().take(i).all(|b| a.pose != b.pose))
            }
            "互相攻擊" => {
                s.figures.len() == 2
                    && s.figures.iter().all(|f| {
                        matches!(format!("{:?}", f.gesture).as_str(), "Strike" | "Counter")
                    })
            }
            "抬頭望月" => s.figures.first().is_some_and(|f| {
                f[Joint::Head].z < f[Joint::Neck].z - 0.01
                    && s.light.warmth < 0.
                    && s.light.position.y > f.world(f[Joint::Head]).y
            }),
            "牽手" => {
                s.figures.len() >= 2
                    && s.figures.windows(2).all(|a| {
                        let l = &a[0];
                        let r = &a[1];
                        l.world(l[Joint::HandL]).distance(r.world(r[Joint::HandR])) < 0.1
                    })
            }
            "左側留白" => s.figures.first().is_some_and(|f| {
                c.project(f.world(f[Joint::Chest]), w, h)
                    .is_some_and(|v| v[0] > w as f32 * 0.6)
            }),
            "貼地機位" => c.eye().y >= 0.0 && c.eye().y < 0.26,
            "特寫" | "大頭照" => s.figures.first().is_some_and(|f| {
                let head = c.project(f.world(f[Joint::Head]), w, h);
                let waist = c.project(f.world(f[Joint::Pelvis]), w, h);
                head.is_some_and(|[x, y, z]| {
                    (x / w as f32 - 0.5).abs() < 0.32
                        && (0.16..0.7).contains(&(y / h as f32))
                        && 0.21 * f.scale / (2. * z * (c.fov.to_radians() * 0.5).tan()) > 0.33
                        && waist.is_none_or(|p| p[1] > h as f32)
                })
            }),
            _ => false,
        },
        "reject" => false,
        _ => false,
    }
}
fn run_case(line: &str, root: &Path, images: bool, blind: bool, seed: Option<u32>) -> Value {
    let cols: Vec<_> = line.splitn(5, '\t').collect();
    let &[id, lang, group, raw, expect] = cols.as_slice() else {
        panic!("expected five fields {line:?}")
    };
    assert!(
        !id.is_empty()
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    );
    let text = raw.trim();
    let mut output = json!({"id":id,"lang":lang,"group":group,"text":text,"expect":expect,"blind":blind,
        "ok":false,"missing":[],"error":"","unknown":[],"candidates":[],"rejected":false,"repeatable":true});
    let evaluate = || {
        if let Some(seed) = seed {
            explore_scene(text, seed)
        } else {
            interpret_scene(text)
        }
    };
    output["seed"] = json!(seed);
    let started = std::time::Instant::now();
    let result = evaluate();
    output["micros"] = json!(started.elapsed().as_micros());
    for _ in 1..3 {
        let other = evaluate();
        match (&result, &other) {
            (Ok(first), Ok(second)) => {
                assert_eq!(first.scenes, second.scenes, "{id}");
                assert_eq!(first.unsupported, second.unsupported);
            }
            (Err(a), Err(b)) => assert_eq!(a, b),
            _ => panic!("inconsistent prompt {id}"),
        }
    }
    let study = match result {
        Ok(value) => value,
        Err(e) => {
            let reason = format!("{e:?}");
            output["error"] = json!(reason);
            output["rejected"] = json!(true);
            output["ok"] = json!(
                expect
                    .strip_prefix("reject=")
                    .is_some_and(|v| v == reason || v == "any")
            );
            return output;
        }
    };
    let mut missing = BTreeSet::new();
    let mut candidates = Vec::new();
    output["inferred"] = json!(study.inferred);
    output["unknown"] = json!(study.unsupported);
    output["notes"] = json!(study.notes(Lang::Zh));
    let (w, h) = (1024usize, 720usize);
    for (i, s) in study.scenes.iter().enumerate() {
        assert!(s.valid());
        let failed = expect
            .split(',')
            .filter(|e| !matches_field(s, e.trim(), w, h))
            .collect::<Vec<_>>();
        missing.extend(failed.clone());
        let c = s.camera;
        let mut image_file = String::new();
        let mut document = String::new();
        if images {
            let key = format!("{id}-{}", i + 1);
            image_file = format!("views/{key}.png");
            let high = id.starts_with("six-")
                || id == "draw-01"
                || id == "draw-02"
                || id == "draw-03"
                || id == "party-01";
            let (width, height) = if high { (1280, 900) } else { (512, 360) };
            let quality = if high {
                Quality::Fine
            } else {
                Quality::Preview
            };
            let bytes = s.render(c, width, height, quality);
            assert_eq!(bytes.len(), 4 * width * height);
            image::save_buffer(
                root.join(&image_file),
                &bytes,
                width as u32,
                height as u32,
                image::ColorType::Rgba8,
            )
            .unwrap();
            if high {
                let again = s.render(c, width, height, quality);
                assert_eq!(bytes, again, "nondeterministic render {id}");
                let mut engine = Engine::new(width, height, 1).unwrap();
                engine.rename("手繪草稿");
                let layer = engine
                    .add_scene(&format!("構圖 · {key}"), s.clone(), 218)
                    .unwrap();
                let dest = format!("studies/{key}.irsp");
                let file = root.join(&dest);
                engine.doc().save(&file).unwrap();
                assert_eq!(Engine::open(&file).unwrap().doc().scene(layer), Some(s));
                assert!(engine.doc().rgba(false).iter().all(|v| *v == 0));
                document = dest;
            }
        }
        candidates.push(
            json!({"file":image_file,"irsp":document,"summary":s.brief(Lang::Zh),
            "yaw":c.yaw,"pitch":c.pitch,"roll":c.roll,"fov":c.fov,"distance":c.distance,
            "framing":s.framing(Lang::Zh),"issues":crop_warnings(s,w,h),"missing":failed}),
        );
    }
    output["ok"] = json!(missing.is_empty() && !candidates.is_empty());
    output["missing"] = json!(missing);
    output["candidates"] = json!(candidates);
    output
}
fn main() {
    let args: Vec<_> = env::args().collect();
    let root = Path::new(args.get(1).expect("output folder"));
    let images = args.iter().any(|a| a == "--images");
    let seed = args
        .iter()
        .find_map(|s| s.strip_prefix("--seed="))
        .map(|s| s.parse::<u32>().unwrap());
    if let Some(path) = args.iter().find_map(|s| s.strip_prefix("--atlas=")) {
        let db = atlas::Catalog::open(Path::new(path)).unwrap();
        println!("Atlas {:?}, lighting {:?}", db.stats(), db.light_stats());
        atlas::activate(Some(db));
    }
    let focus = args.iter().find_map(|s| s.strip_prefix("--id="));
    fs::create_dir_all(root).unwrap();
    if images {
        for d in ["views", "studies"] {
            fs::create_dir_all(root.join(d)).unwrap();
        }
    }
    let mut results = Vec::new();
    for path in args.iter().skip(2).filter(|s| !s.starts_with("--")) {
        let lines = fs::read_to_string(path).unwrap();
        let blind = path.contains("blind");
        for line in lines
            .trim_start_matches('\u{feff}')
            .lines()
            .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        {
            if focus.is_some_and(|s| !line.starts_with(s)) {
                continue;
            }
            let row = run_case(line, root, images, blind, seed);
            if !blind {
                println!(
                    "{} {} {} missing={} unparsed={}",
                    row["id"], row["ok"], row["error"], row["missing"], row["unknown"]
                );
            }
            results.push(row);
        }
    }
    assert!(!results.is_empty());
    if let Some(db) = atlas::current() {
        let (reads, hits, faults) = db.usage();
        assert_eq!(faults, 0);
        println!(
            "Atlas {reads} blocks / {hits} cache hits / {} lighting lookups",
            db.light_reads()
        );
    }
    println!(
        "{} cases, {} met checks, {} rejected. Repeated three times.",
        results.len(),
        results.iter().filter(|v| v["ok"] == true).count(),
        results.iter().filter(|v| v["rejected"] == true).count()
    );
    fs::write(
        root.join("report.json"),
        serde_json::to_vec_pretty(&results).unwrap(),
    )
    .unwrap();
}
