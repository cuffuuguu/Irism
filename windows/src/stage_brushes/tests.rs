use super::*;

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "irism-stage-brushes-{}",
            Engine::new(1, 1, 1).unwrap().doc().id()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        for name in [
            FILE,
            "brushes.sqlite3",
            "brushes.sqlite3-shm",
            "brushes.sqlite3-wal",
        ] {
            let _ = fs::remove_file(self.0.join(name));
        }
        let _ = fs::remove_dir(&self.0);
    }
}

fn synthetic_tip() -> BrushPack {
    let mut rgba = vec![0u8; 40 * 40 * 4];
    for (i, p) in rgba.chunks_exact_mut(4).enumerate() {
        if i % 40 < 16 && i / 40 > 5 {
            p[3] = 255;
        }
    }
    let bytes = Engine::from_rgba(40, 40, &rgba)
        .unwrap()
        .doc()
        .raster_bytes(Raster::Png, false)
        .unwrap();
    decode_brushes(Path::new("stage tip.png"), &bytes).unwrap()
}

#[test]
fn imported_stage_brush_survives_restart_and_restores_stroke_without_changing_the_art() {
    let dir = Temp::new();
    let path = dir.0.join(FILE);
    let mut app = App::init(dir.0.clone());
    app.work.install(Engine::new(160, 100, 1).unwrap());
    let id = app
        .work
        .brush_library()
        .unwrap()
        .add_pack(&synthetic_tip())
        .unwrap()[0];
    app.work.select_library_brush(id).unwrap();
    app.work.brush.diameter = 39.75;
    app.work.brush.opacity = 153;
    app.work.dynamics.opacity_pressure = 0.41;
    app.work.dynamics.gamma = 1.62;
    app.work.dynamics.min_size = 0.23;
    let imported = app.work.brush_snapshot().unwrap();
    assert!(imported.tip_controls.is_some());
    app.stage_brushes.load(&path).unwrap();
    app.stage_brushes
        .update(ART[1].0, Change::Add(imported.clone()))
        .unwrap();
    app.stage_brushes
        .update(ART[4].0, Change::Add(imported.clone()))
        .unwrap();
    let draw = |app: &mut App| {
        assert!(
            app.work
                .begin(Sample::new(39., 52., 0.28).pen(0., 0., 50), false, None)
        );
        app.work
            .update(Sample::new(115., 45., 0.91).pen(0., 0., 88));
        assert!(app.work.finish());
        app.work.doc().rgba(false)
    };
    app.work.brush.rgb = [16, 119, 38];
    let pixels = draw(&mut app);
    assert!(pixels.chunks_exact(4).any(|p| p[3] > 0));
    drop(app);
    // Recreate the app before opening the shelf. No document or artwork
    // is read by this test; the workspace is empty except for the presets.
    let mut app = App::init(dir.0.clone());
    app.work.install(Engine::new(160, 100, 1).unwrap());
    app.work.choose(Tool::Pencil);
    app.work.brush.rgb = [16, 119, 38];
    let before = app.work.doc().encode();
    app.stage_brushes.load(&path).unwrap();
    assert_eq!(app.work.tool, Tool::Pencil);
    assert!(app.stage_brushes.list(COMIC[2].0).is_empty());
    let stored = app.stage_brushes.list(ART[1].0)[0].clone();
    app.use_stage_brush(&stored).unwrap();
    assert_eq!(app.work.imported_id(), Some(id));
    assert!(same(&imported, &app.work.brush_snapshot().unwrap()));
    assert_eq!(app.work.brush.rgb, [16, 119, 38]);
    assert_eq!(app.work.doc().encode(), before);
    assert!(!app.work.e.can_undo());
    assert_eq!(draw(&mut app), pixels);
    app.stage_brushes
        .update(ART[1].0, Change::Remove(0))
        .unwrap();
    assert!(app.work.brush_library().unwrap().get(id).is_ok());
    let mut shelf = Shelf::default();
    shelf.load(&path).unwrap();
    assert!(shelf.list(ART[1].0).is_empty());
    assert_eq!(shelf.list(ART[4].0).len(), 1);
    app.work.remove_library_brush(id).unwrap();
    app.work.choose(Tool::Chalk);
    let old = app.work.brush_snapshot().unwrap();
    assert!(app.use_stage_brush(&stored).is_err());
    assert!(same(&old, &app.work.brush_snapshot().unwrap()));
}

#[test]
fn stage_order_and_variants_are_manual_and_independent_of_brush_suggestions() {
    let dir = Temp::new();
    let path = dir.0.join(FILE);
    let mut app = App::init(dir.0.clone());
    let mut shelf = Shelf::default();
    shelf.load(&path).unwrap();
    assert!(!path.exists());
    let key = ART[2].0;
    app.work.choose(Tool::Ink);
    app.work.brush.diameter = 4.;
    let ink = app.work.brush_snapshot().unwrap();
    shelf.update(key, Change::Add(ink.clone())).unwrap();
    assert!(shelf.update(key, Change::Add(ink.clone())).is_err());
    app.work.brush.diameter = 8.;
    let thick = app.work.brush_snapshot().unwrap();
    shelf.update(key, Change::Add(thick.clone())).unwrap();
    app.work.choose(Tool::Pencil);
    shelf
        .update(key, Change::Add(app.work.brush_snapshot().unwrap()))
        .unwrap();
    shelf.update(key, Change::Pin(1)).unwrap();
    assert_eq!(app.work.tool, Tool::Pencil);
    assert!(app.work.prefs.favorites.is_empty());
    let mut shelf = Shelf::default();
    shelf.load(&path).unwrap();
    let saved = shelf.list(key);
    assert_eq!(saved.len(), 3);
    assert!(same(&saved[0], &thick) && same(&saved[1], &ink));
    assert_eq!(saved[2].tool, Tool::Pencil);
    assert!(shelf.list(COMIC[3].0).is_empty());
    assert!(stages(WorkflowKind::Blank).is_empty());
    for l in [Lang::Zh, Lang::ZhHans, Lang::Ja, Lang::En, Lang::Ko] {
        let m = menu(l, tr(l, ART[2].1), saved, Some(&ink), false);
        assert!(!m.items[0].enabled);
        assert_eq!(m.items[1].key, "pick.0");
        assert!(m.items[2].checked && m.items[2].enabled);
        assert!(
            !m.items
                .iter()
                .find(|item| item.key == "add")
                .unwrap()
                .enabled
        );
        let last = m.items.last().unwrap();
        assert!(!last.enabled && last.divider && last.key == "teach");
        assert!(m.items.iter().all(|item| !item.title.is_empty()));
    }
    app.use_stage_brush(&saved[0]).unwrap();
    assert_eq!(app.work.tool, Tool::Ink);
    assert_eq!(app.work.brush.diameter, 8.);
    app.work
        .select_brush(synthetic_tip().brushes.remove(0))
        .unwrap();
    assert!(app.work.brush_snapshot().is_none());
    app.work.choose(Tool::Lasso);
    assert!(app.work.brush_snapshot().is_none());
}

#[test]
fn invalid_storage_is_never_overwritten_or_applied() {
    let dir = Temp::new();
    let path = dir.0.join(FILE);
    for bytes in [b"{".as_slice(), br#"{"art.unknown":[]}"#.as_slice()] {
        fs::write(&path, bytes).unwrap();
        let mut shelf = Shelf::default();
        assert!(shelf.load(&path).is_err());
        assert!(shelf.file.is_none());
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }
}
