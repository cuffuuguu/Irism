//! All generated fixtures are tiny test patterns. No third-party tips are
//! embedded in tests, examples, documents or the product.
use irism_core::*;
use plist::{Dictionary, Uid, Value};
use std::{
    fs,
    io::{Cursor, Write},
    path::{Path, PathBuf},
};

fn png(n: u32, alpha: impl Fn(u32, u32) -> u8) -> Vec<u8> {
    let rgba = image::RgbaImage::from_fn(n, n, |x, y| image::Rgba([35, 10, 41, alpha(x, y)]));
    let mut mem = Cursor::new(vec![]);
    rgba.write_to(&mut mem, image::ImageFormat::Png).unwrap();
    mem.into_inner()
}
fn ink() -> Vec<u8> {
    png(48, |x, _| if x < 16 { 255 } else { 0 })
}
fn work() -> Studio {
    Studio::new(Engine::new(180, 120, 1).unwrap())
}
fn tap(s: &mut Studio, p: f32) {
    assert!(s.begin(Sample::new(66., 60., p), false, None));
    assert!(s.finish());
}
fn alpha(s: &Studio, x: usize, y: usize) -> u8 {
    s.doc().pixel(0, x, y)[3]
}
fn load(bytes: &[u8], filename: &str) -> ImportedBrush {
    let mut pack = decode_brushes(Path::new(filename), bytes).unwrap();
    assert_eq!(pack.brushes.len(), 1);
    pack.brushes.remove(0)
}
#[test]
fn painted_mask_preserves_corners_hole_rotation_pressure_and_history() {
    let tip = load(&ink(), "左側.PNG");
    let mut s = work();
    s.select_brush(tip.clone()).unwrap();
    assert_eq!(s.brush.diameter, 48.);
    assert_eq!(s.brush_title(), "左側");
    tap(&mut s, 1.);
    assert_eq!(alpha(&s, 43, 37), 255); // outside the default circular dab
    assert_eq!(alpha(&s, 66, 60), 0);
    let expected = s.doc().rgba(false);
    let encoded = s.doc().encode();
    let restored = Engine::decode(&encoded).unwrap();
    assert_eq!(restored.doc().rgba(false), expected);
    assert_eq!(
        restored.doc().traces(0).unwrap()[0]
            .imported_brush
            .as_deref(),
        Some("左側")
    );
    assert!(s.e.undo());
    assert_eq!(alpha(&s, 43, 37), 0);
    assert!(s.e.redo());
    assert_eq!(s.doc().rgba(false), expected);
    let mut rotated = work();
    rotated.select_brush(tip.clone()).unwrap();
    rotated.action("brush.aspect", "100 90").unwrap();
    tap(&mut rotated, 1.);
    assert_eq!(alpha(&rotated, 66, 38), 255);
    assert_eq!(alpha(&rotated, 43, 60), 0);
    let mut small = work();
    small.select_brush(tip).unwrap();
    small.action("brush.pressure", "100").unwrap();
    tap(&mut small, 0.5);
    assert_eq!(alpha(&small, 43, 37), 0);
    assert_eq!(alpha(&small, 57, 60), 128);
    let mut circle = work();
    circle.brush.diameter = 48.;
    tap(&mut circle, 1.);
    assert_eq!(alpha(&circle, 43, 37), 0);
    assert_eq!(alpha(&circle, 66, 60), 255);
}

#[test]
fn cursor_and_swatch_invalidate_on_tip_edits_switching_and_transparent_paint() {
    let mut s = work();
    let original = s.doc().encode();
    let mut cache = TipOutline::default();
    let mut stroke = BrushSwatch::default();
    s.select_brush(load(&ink(), "half.png")).unwrap();
    let left = s.footprint(&mut cache, None, [0., 0.], false);
    assert_eq!(left.paths.len(), 1);
    assert!(left.paths[0].iter().all(|p| p[0] < -0.2));
    let before = stroke.pixels(&s, false).to_vec();
    let repeat = s.footprint(&mut cache, None, [0., 0.], false);
    assert!(std::sync::Arc::ptr_eq(&left.paths, &repeat.paths));
    s.action("brush.mirror_x", "").unwrap();
    let right = s.footprint(&mut cache, None, [0., 0.], false);
    assert!(right.paths[0].iter().all(|p| p[0] > 0.2));
    assert_ne!(before, stroke.pixels(&s, false));
    assert!(
        s.footprint(&mut cache, None, [0., 0.], true)
            .paths
            .is_empty()
    );
    let hollow = png(48, |x, y| {
        if (6..42).contains(&x)
            && (6..42).contains(&y)
            && !((12..36).contains(&x) && (12..36).contains(&y))
        {
            255
        } else {
            0
        }
    });
    s.select_brush(load(&hollow, "hole.png")).unwrap();
    let ring = s.footprint(&mut cache, None, [0., 0.], false);
    assert_eq!(ring.paths.len(), 2);
    assert_ne!(before, stroke.pixels(&s, false));
    s.choose(Tool::Ink);
    assert!(
        s.footprint(&mut cache, None, [0., 0.], false)
            .paths
            .is_empty()
    );
    assert_eq!(original, s.doc().encode());
    assert!(!s.e.can_undo());
}
#[test]
fn slow_and_fast_packets_keep_equal_spacing() {
    let draw = |n| {
        let mut s = work();
        s.select_brush(load(&ink(), "block.png")).unwrap();
        s.action("brush.space", "100").unwrap();
        assert!(s.begin(Sample::new(30., 60., 1.), false, None));
        for i in 1..=n {
            s.update(Sample::new(30. + 96. * i as f32 / n as f32, 60., 1.));
        }
        s.finish();
        assert_eq!(alpha(&s, 10, 60), 255);
        assert_eq!(alpha(&s, 34, 60), 0);
        assert_eq!(alpha(&s, 60, 60), 255);
        s.doc().rgba(false)
    };
    assert_eq!(draw(1), draw(96));
}

#[test]
fn preferences_reopen_library_after_source_removed_and_art_survives_library_deletion() {
    let dir = std::env::temp_dir().join(format!(
        "irism-library-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("palette.db");
    let file = dir.join("試筆.png");
    fs::write(&file, ink()).unwrap();
    let mut s = work();
    s.set_brush_library(&path);
    let pack = import_brush_file(&file).unwrap();
    let id = s.brush_library().unwrap().add_pack(&pack).unwrap()[0];
    let preview = s.brush_library().unwrap().preview(id).unwrap();
    assert!(preview.iter().any(|x| *x > 0) && preview.contains(&0));
    s.select_library_brush(id).unwrap();
    s.rename_library_brush(id, "Lead").unwrap();
    s.action("brush.mirror_x", "").unwrap();
    s.action("brush.alpha", "60").unwrap();
    s.action("favorite.add", "testing").unwrap();
    tap(&mut s, 1.);
    assert_eq!(alpha(&s, 45, 60), 0);
    assert_eq!(alpha(&s, 84, 60), 153);
    let settings = s.settings_bytes();
    let image = s.doc().rgba(false);
    let art = s.doc().encode();
    assert!(settings.len() < 8192);
    drop(s);
    fs::remove_file(file).unwrap();
    let mut reopened = work();
    reopened.set_brush_library(&path);
    reopened.apply_prefs(Preferences::parse(&settings).unwrap());
    assert_eq!(reopened.imported_id(), Some(id));
    assert_eq!(reopened.brush_title(), "Lead");
    assert_eq!(reopened.brush.opacity, 153);
    reopened.choose(Tool::Ink);
    assert_eq!(reopened.imported_id(), None);
    assert_eq!(reopened.brush.diameter, 16.);
    reopened.action("favorite.0", "").unwrap();
    tap(&mut reopened, 1.);
    assert_eq!(reopened.doc().rgba(false), image);
    reopened.action("brush.reset", "").unwrap();
    assert_eq!(reopened.brush.opacity, 255);
    reopened.action("favorite.remove.0", "").unwrap();
    assert!(reopened.prefs.favorites.is_empty());
    reopened.action("favorite.add", "replacement").unwrap();
    reopened.remove_library_brush(id).unwrap();
    assert!(reopened.prefs.favorites.is_empty());
    assert!(reopened.brush_library().unwrap().list().unwrap().is_empty());
    assert_eq!(reopened.imported_id(), None);
    fs::remove_file(path).unwrap();
    fs::remove_dir(dir).unwrap();
    assert_eq!(Engine::decode(&art).unwrap().doc().rgba(false), image);
}

fn archive(name: &str) -> Vec<u8> {
    let mut obj = Dictionary::new();
    obj.insert("name".into(), Value::Uid(Uid::new(2)));
    obj.insert("brushSize".into(), Value::Real(46.));
    obj.insert("plotSpacing".into(), Value::Real(0.37));
    obj.insert("dynamicsPressureSize".into(), Value::Real(0.5));
    obj.insert("dynamicsPressureOpacity".into(), Value::Real(0.8));
    obj.insert("opacity".into(), Value::Real(0.6));
    let mut root = Dictionary::new();
    root.insert(
        "$objects".into(),
        Value::Array(vec![
            Value::String("$null".into()),
            Value::Dictionary(obj),
            Value::String(name.into()),
        ]),
    );
    root.insert("$archiver".into(), Value::String("NSKeyedArchiver".into()));
    let mut buf = vec![];
    Value::Dictionary(root).to_writer_binary(&mut buf).unwrap();
    buf
}
fn zip(files: Vec<(&str, Vec<u8>)>) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(Cursor::new(vec![]));
    for (path, contents) in files {
        z.start_file(path, zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(&contents).unwrap();
    }
    z.finish().unwrap().into_inner()
}
fn grey_png(f: impl Fn(u32) -> u8) -> Vec<u8> {
    let pixels = image::GrayImage::from_fn(16, 16, |x, _| image::Luma([f(x)]));
    let mut c = Cursor::new(vec![]);
    pixels.write_to(&mut c, image::ImageFormat::Png).unwrap();
    c.into_inner()
}
#[test]
fn procreate_binary_plist_order_texture_and_unavailable_reference() {
    let shape = grey_png(|_| 255);
    let grain = grey_png(|x| if x % 2 == 0 { 255 } else { 0 });
    let one = zip(vec![
        ("Brush.archive", archive("編み目")),
        ("Shape.png", shape.clone()),
        ("Grain.png", grain),
    ]);
    let b = load(&one, "A.brush");
    assert_eq!(b.preset.name, "編み目");
    assert_eq!(b.preset.size, 46.);
    assert_eq!(b.preset.opacity, 153);
    assert_eq!(b.preset.dynamics.min_size, 0.5);
    assert_eq!(b.preset.dynamics.opacity_pressure, 0.8);
    assert_eq!(b.preset.dynamics.spacing, 0.37);
    assert_eq!(b.grain_size(), Some([16, 16]));
    let mut s = work();
    s.select_brush(b).unwrap();
    tap(&mut s, 1.);
    assert_eq!(alpha(&s, 66, 60), 153);
    assert_eq!(alpha(&s, 67, 60), 0);
    assert!(s.e.undo());
    s.action("brush.grain_invert", "").unwrap();
    tap(&mut s, 1.);
    assert_eq!(alpha(&s, 66, 60), 0);
    assert_eq!(alpha(&s, 67, 60), 153);
    assert!(s.e.undo());
    s.action("brush.grain", "0 50 15").unwrap();
    tap(&mut s, 1.);
    assert_eq!(alpha(&s, 66, 60), 153);
    assert_eq!(alpha(&s, 67, 60), 153);
    assert!(s.action("brush.grain", "150 0 90").is_err());
    let mut order = vec![];
    let mut dict = Dictionary::new();
    dict.insert(
        "brushes".into(),
        Value::Array(["B", "A", "C"].map(|x| Value::String(x.into())).to_vec()),
    );
    Value::Dictionary(dict)
        .to_writer_binary(&mut order)
        .unwrap();
    let set = zip(vec![
        ("A/Brush.archive", archive("A")),
        ("A/Shape.png", shape.clone()),
        ("B/Brush.archive", archive("B")),
        ("B/Shape.png", shape.clone()),
        ("C/Brush.archive", archive("C")),
        ("B/Reset/Shape.png", shape),
        ("brushset.plist", order),
    ]);
    let p = decode_brushes(Path::new("pack.brushset"), &set).unwrap();
    assert_eq!(p.skipped, 1);
    assert_eq!(p.brushes.len(), 2);
    assert_eq!(p.brushes[0].preset.name, "B");
    assert_eq!(p.brushes[1].preset.name, "A");
    let mut memory = BrushLibrary::open(Path::new(":memory:")).unwrap();
    assert!(
        memory
            .add_pack_while(&p, |n, total| n < total)
            .unwrap()
            .is_none()
    );
    assert!(memory.list().unwrap().is_empty());
    let ids = memory.add_pack(&p).unwrap();
    assert_eq!(ids.len(), 2);
    assert_eq!(memory.get(ids[1]).unwrap().preset.name, "A");
    assert_eq!(memory.preview(ids[0]).unwrap(), p.brushes[0].preview());
}

#[test]
fn photoshop_legacy_sampled_tip_8_and_16_bit() {
    for depth in [8u16, 16] {
        let mut body = vec![0, 0, 0, 0, 0, 32];
        let name: Vec<_> = "Edge\0".encode_utf16().collect();
        body.extend((name.len() as u32).to_be_bytes());
        for c in name {
            body.extend(c.to_be_bytes());
        }
        body.push(1);
        body.extend([0; 8]);
        for side in [0i32, 0, 12, 12] {
            body.extend(side.to_be_bytes())
        }
        body.extend(depth.to_be_bytes());
        body.push(0);
        for i in 0..144 {
            body.push(if i % 12 < 4 { 255 } else { 0 });
            if depth == 16 {
                body.push(0)
            }
        }
        let mut abr = vec![0, 2, 0, 1, 0, 2];
        abr.extend((body.len() as u32).to_be_bytes());
        abr.extend(body);
        let tip = load(&abr, "legacy.abr");
        assert_eq!(tip.preset.name, "Edge");
        assert_eq!(tip.preset.size, 12.);
        assert!((tip.preset.dynamics.spacing - 0.32).abs() < 1e-5);
        let mut s = work();
        s.select_brush(tip).unwrap();
        tap(&mut s, 1.);
        assert_eq!(alpha(&s, 61, 60), 255);
        assert_eq!(alpha(&s, 70, 60), 0);
    }
}

#[test]
fn real_sut_external_fixture_when_available() {
    let path = std::env::var_os("IRISM_SUT_FIXTURE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/fixtures/sample.sut")
        });
    if !path.is_file() {
        eprintln!("External sample.sut unavailable");
        return;
    }
    let p = import_brush_file(&path).unwrap();
    assert_eq!(p.brushes.len(), 1); // NodeInitVariantID is the default, not a second brush
    let b = &p.brushes[0];
    assert_eq!(b.preset.size, 80.);
    assert_eq!(b.preset.dynamics.angle, 220.);
    assert!((b.preset.dynamics.flow - 0.91).abs() < 1e-5);
    assert!((b.preset.dynamics.min_size - 0.1).abs() < 1e-5);
    assert_eq!(b.tip_size(), Some([300, 300]));
    assert_eq!(b.grain_size(), Some([300, 300]));
    let preview = b.preview();
    let nonzero = preview.iter().filter(|v| **v > 0).count();
    let peak = preview.iter().max().unwrap();
    eprintln!(
        "SUT {:?}, {:?}, preview {nonzero} pixels, peak {peak}",
        b.tip_size(),
        b.grain_size()
    );
    assert!(nonzero > 12 && *peak > 5);
    let mut s = work();
    s.select_brush(b.clone()).unwrap();
    let preview = s.footprint(&mut TipOutline::default(), None, [0., 0.], false);
    assert!(!preview.paths.is_empty() && preview.paths.iter().all(|p| p.first() == p.last()));
    let mut sample = BrushSwatch::default();
    let pixels = sample.pixels(&s, false);
    assert!(pixels.as_chunks::<4>().0.iter().any(|p| p != &pixels[..4]));
    assert!(!s.e.can_undo());
    tap(&mut s, 1.);
    let after = s.doc().rgba(false);
    assert_eq!(
        Engine::decode(&s.doc().encode()).unwrap().doc().rgba(false),
        after
    );
}

fn material_tar(image: &[u8]) -> Vec<u8> {
    let mut data = vec![];
    for (name, body) in [
        (
            "icedata/layerData.xml",
            b"<data>BrushPattern</data>".as_slice(),
        ),
        ("data/pattern.png", image),
    ] {
        let mut header = [0u8; 512];
        header[..name.len()].copy_from_slice(name.as_bytes());
        header[124..135].copy_from_slice(format!("{:011o}", body.len()).as_bytes());
        header[148..156].fill(b' ');
        header[156] = b'0';
        let sum: u32 = header.iter().map(|v| *v as u32).sum();
        header[148..155].copy_from_slice(format!("{sum:06o}\0").as_bytes());
        data.extend(header);
        data.extend(body);
        data.resize(data.len().next_multiple_of(512), 0);
    }
    data.extend([0; 1024]);
    data
}
#[test]
fn sut_selected_node_material_order_and_opaque_round_variant() {
    let mut db = rusqlite::Connection::open_in_memory().unwrap();
    db.execute_batch(
        "CREATE TABLE Node(NodeVariantID INTEGER,NodeName TEXT);
        CREATE TABLE Variant(VariantID INTEGER, BrushSize REAL, BrushInterval REAL,
             BrushUsePatternImage INTEGER,BrushPatternImageArray BLOB, BrushSizeEffector BLOB);
        CREATE TABLE MaterialFile(OriginalPath TEXT,FileData BLOB);
        INSERT INTO Node VALUES(22,'左右'),(30,'Round');
        INSERT INTO Variant VALUES(10,180,10,0,NULL,NULL),(30,26,8,0,NULL,NULL);",
    )
    .unwrap();
    let mut refs = Vec::from([0, 0, 0, 8, 0, 0, 0, 2]);
    let right = png(48, |x, _| if x >= 32 { 255 } else { 0 });
    for (path, pixels) in [
        ("right-tip".to_owned(), right),
        ("left-tip".to_owned(), ink()),
    ] {
        db.execute(
            "INSERT INTO MaterialFile VALUES(?,?)",
            rusqlite::params![path, material_tar(&pixels)],
        )
        .unwrap();
    }
    for path in ["left-tip", "right-tip"] {
        let bytes: Vec<u8> = path.encode_utf16().flat_map(u16::to_le_bytes).collect();
        refs.extend((8 + bytes.len() as u32).to_be_bytes());
        refs.extend((bytes.len() as u32).to_be_bytes());
        refs.extend(bytes);
    }
    let mut pressure = vec![0u8; 44];
    pressure[3] = 44;
    pressure[11] = 0x10;
    pressure[15] = 25;
    db.execute(
        "INSERT INTO Variant VALUES(22,48,100,1,?,?)",
        rusqlite::params![refs, pressure],
    )
    .unwrap();
    let pack = decode_brushes(Path::new("set.sut"), &db.serialize("main").unwrap()).unwrap();
    assert_eq!(pack.brushes.len(), 2);
    let b = &pack.brushes[0];
    assert_eq!(b.tip_count(), 2);
    assert_eq!(b.preset.size, 48.);
    assert_eq!(b.preset.dynamics.min_size, 0.25);
    assert!(!b.partial);
    let mut s = work();
    s.select_brush(b.clone()).unwrap();
    assert!(s.begin(Sample::new(30., 60., 1.), false, None));
    s.update(Sample::new(78., 60., 1.));
    assert!(s.finish());
    assert_eq!(alpha(&s, 10, 60), 255);
    assert_eq!(alpha(&s, 50, 60), 0);
    assert_eq!(alpha(&s, 58, 60), 0);
    assert_eq!(alpha(&s, 95, 60), 255);
    let plain = &pack.brushes[1];
    assert_eq!(plain.tip_count(), 0);
    assert_eq!(plain.preset.size, 26.);
    assert!(plain.preview().contains(&255));
}
#[test]
fn missing_or_corrupt_tips_do_not_silently_turn_into_circles() {
    for ext in ["png", "sut", "abr", "brushset", "brush", "other"] {
        assert!(decode_brushes(Path::new(&format!("bad.{ext}")), b"bad").is_err())
    }
    let missing = zip(vec![
        ("Brush.archive", archive("Bundled")),
        ("QuickLook/Thumbnail.png", ink()),
    ]);
    assert_eq!(
        decode_brushes(Path::new("missing.brush"), &missing).unwrap_err(),
        BrushIssue::MissingTip
    );
    assert!(decode_brushes(Path::new("blank.png"), &png(24, |_, _| 0)).is_err())
}
