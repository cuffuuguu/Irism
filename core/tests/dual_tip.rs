use irism_core::*;
use std::{fs, io::Cursor, path::Path};

fn input(horizontal: bool) -> BrushPack {
    let mut bytes = Cursor::new(vec![]);
    image::RgbaImage::from_fn(48, 48, |x, y| {
        let axis = if horizontal { y } else { x };
        image::Rgba([0, 0, 0, if (12..36).contains(&axis) { 255 } else { 0 }])
    })
    .write_to(&mut bytes, image::ImageFormat::Png)
    .unwrap();
    decode_brushes(Path::new("stripe.png"), bytes.get_ref()).unwrap()
}

fn canvas(db: &Path) -> Studio {
    let mut s = Studio::new(Engine::new(BrushStudio::WIDTH, BrushStudio::HEIGHT, 1).unwrap());
    s.set_brush_library(db);
    s
}

fn stroke(s: &mut Studio) -> Vec<u8> {
    let path = [
        Sample::new(40., 80., 1.),
        Sample::new(145., 91., 0.35),
        Sample::new(282., 108., 0.72),
    ];
    let mut trial = BrushStudio::new(s, false).unwrap();
    trial.clear();
    assert!(trial.begin_trial(path[0], false));
    assert!(s.begin(path[0], false, None));
    for &p in &path[1..] {
        trial.push_trial(p);
        s.update(p);
    }
    trial.finish_trial(false);
    assert!(s.finish());
    let ink = s.doc().rgba(false);
    for (pixel, shown) in ink.chunks_exact(4).zip(trial.pixels().chunks_exact(4)) {
        let alpha = pixel[3] as u32;
        for (k, paper) in [247u32, 247, 249].into_iter().enumerate() {
            assert_eq!(
                shown[2 - k],
                ((pixel[k] as u32 * alpha + paper * (255 - alpha) + 127) / 255) as u8
            );
        }
    }
    ink
}

#[test]
fn dual_tip_masks_match_trial_library_and_reopened_strokes() {
    let path = std::env::temp_dir().join(format!(
        "dual-tip-{}.sqlite3",
        Engine::new(1, 1, 1).unwrap().doc().id()
    ));
    let mut db = BrushLibrary::open(&path).unwrap();
    let a = db.add_pack(&input(false)).unwrap()[0];
    let b = db.add_pack(&input(true)).unwrap()[0];
    let c = db.pair_tips(a, b, "Cross").unwrap();
    let brush = db.get(c).unwrap();
    assert!(brush.has_secondary());
    assert_eq!(brush.tip_count(), 1);
    assert_eq!(db.preview(c).unwrap(), brush.preview());
    assert_ne!(db.preview(c).unwrap(), db.preview(a).unwrap());
    db.remove(a).unwrap();
    db.remove(b).unwrap();
    drop(db);
    let mut s = canvas(&path);
    s.select_library_brush(c).unwrap();
    assert!(s.begin(Sample::new(80., 80., 1.), false, None));
    assert!(s.finish());
    assert!(s.doc().pixel(0, 80, 80)[3] > 0);
    for (x, y) in [(80, 62), (62, 80), (98, 80), (80, 98)] {
        assert_eq!(s.doc().pixel(0, x, y)[3], 0);
    }
    assert!(s.e.undo());
    assert!(s.action("brush.dual", "105 100 0").is_err());
    assert!(s.action("brush.dual", "68 81 29").unwrap());
    let prefs = s.settings_bytes();
    let original = stroke(&mut s);
    let mut reopened = canvas(&path);
    reopened.apply_prefs(Preferences::parse(&prefs).unwrap());
    assert_eq!(reopened.imported_id(), Some(c));
    assert_eq!(stroke(&mut reopened), original);
    assert!(reopened.e.undo());
    assert!(reopened.action("brush.dual", "0 100 0").unwrap());
    assert_ne!(stroke(&mut reopened), original);
    fs::remove_file(path).unwrap();
}

#[test]
fn older_material_controls_keep_original_values() {
    let mut old = serde_json::to_value(TipControls::default()).unwrap();
    old.as_object_mut()
        .unwrap()
        .retain(|k, _| !k.starts_with("dual_"));
    let restored: TipControls = serde_json::from_value(old).unwrap();
    assert_eq!(restored, TipControls::default());
}

// Synthetic v10 ABR: a vertical stripe plus a secondary-only horizontal
// stripe. There is just one preset, so the second sample must be resolved
// by UUID rather than offered as another user-facing brush.
fn stripes_abr(include_second: bool) -> Vec<u8> {
    let ids = [
        "00000000-1111-2222-3333-444444444444",
        "55555555-6666-7777-8888-999999999999",
    ];
    let mut samples = vec![];
    let frame = |bytes: &mut Vec<u8>, body: &[u8]| {
        bytes.extend((body.len() as u32).to_be_bytes());
        bytes.extend_from_slice(body);
        bytes.resize(bytes.len().next_multiple_of(4), 0);
    };
    for (index, id) in ids.iter().enumerate() {
        if index == 1 && !include_second {
            break;
        }
        let mut sample = format!("${id}").into_bytes();
        sample.resize(246, 0);
        sample.extend([0, 0, 0, 48, 0, 0, 0, 48, 0, 8, 0]);
        sample.extend((0..48 * 48).map(|i| {
            let axis = if index == 0 { i % 48 } else { i / 48 };
            if (12..36).contains(&axis) { 255u8 } else { 0 }
        }));
        frame(&mut samples, &sample);
    }
    let mut descriptor =
        b"\0\0\0\x10\0\0\0\x01\0\0\0\0\0\0null\0\0\0\x01\0\0\0\0BrshVlLs\0\0\0\x01".to_vec();
    let object = |data: &mut Vec<u8>, class: &str, n: u8| {
        data.extend_from_slice(b"Objc\0\0\0\x01\0\0");
        data.extend((class.len() as u32).to_be_bytes());
        data.extend_from_slice(class.as_bytes());
        data.extend([0, 0, 0, n]);
    };
    let reference = |data: &mut Vec<u8>, id: &str| {
        data.extend_from_slice(b"\0\0\0\x0bsampledDataTEXT\0\0\0\x25");
        data.extend(id.encode_utf16().chain([0]).flat_map(u16::to_be_bytes));
    };
    object(&mut descriptor, "brushPreset", 3);
    descriptor.extend_from_slice(b"\0\0\0\0Nm  TEXT\0\0\0\x02\0X\0\0");
    reference(&mut descriptor, ids[0]);
    descriptor.extend_from_slice(b"\0\0\0\x09dualBrush");
    object(&mut descriptor, "dualBrush", 2);
    descriptor.extend_from_slice(b"\0\0\0\x0cuseDualBrushbool\x01\0\0\0\0Brsh");
    object(&mut descriptor, "sampledBrush", 1);
    reference(&mut descriptor, ids[1]);
    let mut file = vec![0, 10, 0, 2];
    file.extend_from_slice(b"8BIMsamp");
    frame(&mut file, &samples);
    file.extend_from_slice(b"8BIMdesc");
    frame(&mut file, &descriptor);
    file
}

#[test]
fn dual_tip_v10_abr_with_and_without_referenced_sample() {
    for available in [true, false] {
        let pack = decode_brushes(Path::new("stripes.abr"), &stripes_abr(available)).unwrap();
        assert_eq!(pack.brushes.len(), 1);
        let b = &pack.brushes[0];
        assert_eq!(b.has_secondary(), available);
        assert!(b.notices().contains(&if available {
            BrushNotice::DualMultiply
        } else {
            BrushNotice::DualMissing
        }));
        let stamp = b.preview();
        assert!(stamp[24 * 224 + 23] > 0);
        assert_eq!(stamp[12 * 224 + 23] == 0, available);
    }
}
