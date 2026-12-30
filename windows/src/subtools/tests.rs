use super::*;
use std::{fs, time::Duration};

fn dir() -> PathBuf {
    let path = std::env::temp_dir().join(format!("irism-subtools-{}", blank().doc().id()));
    fs::create_dir_all(&path).unwrap();
    path
}
fn brush(i: usize, tool: Tool, name: &str) -> ImportedBrush {
    let mut data = vec![0u8; 40 * 40 * 4];
    for (n, pixel) in data.chunks_exact_mut(4).enumerate() {
        let x = (n % 40) as f32 - 19.5;
        let y = (n / 40) as f32 - 19.5;
        let r = match i % 5 {
            0 => x.hypot(y),
            1 => x.abs().max(y.abs() * 1.45),
            2 => (x * 0.94 - y * 0.33).hypot((x * 0.33 + y * 0.94) * 2.3),
            3 => x.hypot(y) * 0.96 + ((n * 31) % 13) as f32 * 0.48,
            _ => x.hypot(y) + if (n / 40) % 6 < 2 { 14. } else { 0. },
        };
        pixel[3] = ((19. - r) * if i % 3 == 0 { 20. } else { 120. }).clamp(0., 255.) as u8;
    }
    let bytes = Engine::from_rgba(40, 40, &data)
        .unwrap()
        .doc()
        .raster_bytes(Raster::Png, false)
        .unwrap();
    let mut b = decode_brushes(Path::new("Synthetic.png"), &bytes)
        .unwrap()
        .brushes
        .remove(0);
    b.preset.tool = tool;
    b.preset.name = name.to_owned();
    b.preset.size = 50.;
    b.preset.dynamics = Dynamics::preset(match tool {
        Tool::Water => Nib::Water,
        Tool::Flat => Nib::Flat,
        Tool::Airbrush => Nib::Airbrush,
        _ => Nib::Round,
    });
    b.preset.dynamics.spacing = [0.08, 0.12, 0.2, 0.29, 0.36][i % 5];
    b
}
fn wait_for(a: &mut App, done: impl Fn(&Shelf) -> bool) {
    let start = Instant::now();
    loop {
        a.poll_subtools();
        if done(&a.shelf) {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(15),
            "subtool worker timeout"
        );
        thread::sleep(Duration::from_millis(2));
    }
}
fn close(a: App, dir: PathBuf) {
    drop(a);
    let path = dir.join("brushes.sqlite3");
    for _ in 0..50 {
        if fs::remove_file(&path).is_ok() {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    let _ = fs::remove_file(dir.join("flows.json"));
    let _ = fs::remove_dir(dir);
}
#[test]
fn subtools_existing_113_single_and_batch_imports_follow_category_and_keys() {
    let dir = dir();
    let mut db = BrushLibrary::open(&dir.join("brushes.sqlite3")).unwrap();
    let mut pack = BrushPack::default();
    let sample = brush(1, Tool::Ink, "Imported");
    for i in 0..113 {
        let mut b = sample.clone();
        b.preset.name = format!("筆尖 {i}");
        pack.brushes.push(b);
    }
    let ids = db.add_pack(&pack).unwrap();
    let mut a = App::init(dir.clone());
    a.work.install(Engine::new(96, 96, 1).unwrap());
    a.work.prefs.painter = true;
    wait_for(&mut a, |s| s.entries.len() == 113);
    assert_eq!(a.shelf.count(Tool::Ink), 114);
    assert_eq!(a.shelf.count(Tool::Water), 1);
    let mut single = BrushPack::default();
    single.brushes.push(brush(
        3,
        Tool::Water,
        "主線も水彩も厚塗りも一本でやる怠けものブラシ",
    ));
    let water = db.add_pack(&single).unwrap()[0];
    a.reload_subtools();
    wait_for(&mut a, |s| s.entries.len() == 114);
    assert_eq!(a.shelf.entry(water).unwrap().category(), Tool::Water);
    let mut batch = BrushBatch::default();
    assert!(batch.stage(brush(2, Tool::Flat, "Flat brush")).unwrap());
    assert!(batch.stage(brush(4, Tool::Airbrush, "Airbrush")).unwrap());
    assert_eq!(batch.commit(&mut db).unwrap(), 2);
    drop(db);
    a.reload_subtools();
    wait_for(&mut a, |s| s.entries.len() == 116);
    assert_eq!(a.shelf.count(Tool::Airbrush), 2);
    assert_eq!(a.shelf.count(Tool::Flat), 2);
    let original = a.work.doc().encode();
    assert!(a.select_tip(water));
    a.work.prefs.ps = false;
    let water_key = a.work.prefs.shortcut("B").unwrap();
    assert_eq!(water_key, "tool.water");
    assert!(a.select_tip(ids[109]));
    assert!(a.sub_scroll > 0);
    unsafe {
        a.invoke(null_mut(), &water_key);
    }
    assert_eq!(a.work.imported_id(), Some(water));
    assert_eq!(a.brush_group(), Tool::Water);
    assert!(
        a.layout()
            .iter()
            .any(|(_, c)| matches!(c,Click::LibraryBrush(id) if *id==water))
    );
    for (r, c) in a.layout() {
        match c {
            Click::LibraryBrush(id) => {
                assert_eq!(id, water);
                assert!(r.right > r.left);
            }
            Click::SubTool(t) => assert_eq!(t, Tool::Water),
            _ => {}
        }
    }
    a.choose_group(Tool::Ink, true);
    assert_eq!(a.work.imported_id(), Some(ids[109]));
    a.spaces.current.float(Pane::Brush, 180, 120);
    let r = a.dock().area(Pane::Brush);
    assert!(r.left < 0);
    a.dock_scroll(r.left + 20, 80, 120);
    assert!(a.panel_track(Pane::Brush, &a.dock()).is_some());
    let (button, id) = a
        .layout()
        .into_iter()
        .find_map(|(r, c)| match c {
            Click::LibraryBrush(id) if r.left < 0 => Some((r, id)),
            _ => None,
        })
        .unwrap();
    unsafe {
        a.down(
            null_mut(),
            (button.left + button.right) as f32 * 0.5,
            (button.top + button.bottom) as f32 * 0.5,
            1.,
            false,
            Source::Mouse,
        );
    }
    assert_eq!(a.work.imported_id(), Some(id));
    a.choose_group(Tool::Ink, false);
    assert_eq!(a.work.imported_id(), None);
    assert_eq!(a.work.doc().encode(), original);
    a.flow.save(&dir).unwrap();
    assert_eq!(
        flow::FlowBook::open(&dir).last_brush[group(Tool::Water)],
        Some(water)
    );
    close(a, dir);
}

#[test]
fn subtools_promo_brushes() {
    let Some(out) = std::env::var_os("IRISM_BRUSH_PREVIEW").filter(|s| !s.is_empty()) else {
        return;
    };
    let target = PathBuf::from(out);
    fs::create_dir_all(&target).unwrap();
    let dir = dir();
    let mut pack = BrushPack::default();
    for (i, name) in [
        "薄透水彩",
        "水彩平筆",
        "濃彩細筆",
        "水彩紙紋",
        "水彩乾刷",
        "柔邊水彩",
        "水彩疊色",
        "水彩斜筆",
        "水彩粒子",
        "水彩飛白",
    ]
    .into_iter()
    .enumerate()
    {
        pack.brushes.push(brush(i, Tool::Water, name));
    }
    let ids = BrushLibrary::open(&dir.join("brushes.sqlite3"))
        .unwrap()
        .add_pack(&pack)
        .unwrap();
    let mut a = App::init(dir.clone());
    a.work.install(Engine::new(800, 580, 1).unwrap());
    a.screen = vec![255; 800 * 580 * 4];
    a.work.prefs.painter = true;
    a.work.prefs.lang = Lang::Zh;
    a.spaces.current.columns[0].width = 280;
    wait_for(&mut a, |s| s.entries.len() == ids.len());
    for &id in &ids {
        a.shelf.request(id);
    }
    wait_for(&mut a, |s| s.stamps.len() == ids.len());
    for (n, rgb) in [
        [37, 81, 119],
        [37, 135, 158],
        [77, 171, 160],
        [225, 166, 70],
        [207, 97, 75],
    ]
    .into_iter()
    .enumerate()
    {
        assert!(a.select_tip(ids[n]));
        a.work.color(rgb);
        a.work.brush.diameter = 64.;
        let sample = |i: usize| {
            let t = i as f32 / 125.;
            let wave = t * std::f32::consts::TAU;
            Sample::new(
                95. + t * 610.,
                111. + n as f32 * 91. - wave.sin() * 32.,
                0.1 + 0.88 * (wave * 0.5).sin(),
            )
        };
        assert!(a.work.begin(sample(0), false, None));
        for i in 1..=125 {
            a.work.update(sample(i));
        }
        assert!(a.work.finish());
    }
    assert!(a.select_tip(ids[2]));
    a.sync_color();
    a.title = "水彩試筆".into();
    unsafe {
        flow::preview_workspace(&mut a, &target.join("brushes.png"), 1920, 1080);
    }
    close(a, dir);
}
