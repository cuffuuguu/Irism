use irism_core::*;
use plist::{Dictionary, Uid, Value};
use std::{
    io::{Cursor, Read, Write},
    path::PathBuf,
};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

fn dict<const N: usize>(entries: [(&str, Value); N]) -> Value {
    Value::Dictionary(Dictionary::from_iter(
        entries.into_iter().map(|(k, v)| (k.to_owned(), v)),
    ))
}
fn uid(id: u64) -> Value {
    Value::Uid(Uid::new(id))
}
fn binary(v: Value) -> Vec<u8> {
    let mut data = Vec::new();
    v.to_writer_binary(&mut data).unwrap();
    data
}
fn archive(objects: Vec<Value>) -> Vec<u8> {
    binary(dict([
        ("$top", dict([("root", uid(1))])),
        ("$objects", objects.into()),
        ("$archiver", "NSKeyedArchiver".into()),
    ]))
}
fn package(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut output = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        output
            .start_file(name, SimpleFileOptions::default())
            .unwrap();
        output.write_all(bytes).unwrap();
    }
    output.finish().unwrap().into_inner()
}
fn raw(bytes: &[u8]) -> Vec<u8> {
    [
        b"bv4-".as_slice(),
        &(bytes.len() as u32).to_le_bytes(),
        bytes,
        b"bv4$",
    ]
    .concat()
}

#[test]
fn layers_groups_masks_legacy_lzo_and_irsp_roundtrip() {
    let meta = archive(vec![
        "$null".into(),
        dict([
            ("size", uid(2)),
            ("tileSize", 2.into()),
            ("backgroundHidden", true.into()),
            (
                "backgroundColor",
                Value::Data(
                    [0.5f32, 1., 0., 1.]
                        .into_iter()
                        .flat_map(f32::to_le_bytes)
                        .collect(),
                ),
            ),
            ("SilicaDocumentArchiveDPIKey", 240.0.into()),
            ("selectedLayer", uid(7)),
            ("unwrappedLayers", uid(3)),
            ("layers", vec![uid(5), uid(6)].into()),
        ]),
        "{3, 2}".into(),
        dict([("NS.objects", vec![uid(4)].into())]),
        dict([
            ("name", "群組".into()),
            ("children", vec![uid(5), uid(6)].into()),
        ]),
        dict([
            ("name", "墨".into()),
            ("UUID", "Ink".into()),
            ("hidden", true.into()),
            ("clipped", true.into()),
            ("extendedBlend", 1.into()),
            ("blend", 0.into()),
            ("opacity", 0.5.into()),
            ("locked", true.into()),
        ]),
        dict([
            ("name", "色".into()),
            ("UUID", "Base".into()),
            ("mask", uid(7)),
            ("preserve", true.into()),
        ]),
        dict([("UUID", "Matte".into()), ("type", 3.into())]),
    ]);
    let data = package(&[
        ("Wrapped/Document.archive", &meta),
        (
            "Wrapped/Base/0~0.lz4",
            &raw(&[64, 32, 0, 128, 0, 0, 0, 0, 240, 10, 0, 255, 0, 0, 0, 0]),
        ),
        ("Wrapped/Matte/0~0.lz4", &raw(&[0, 255, 128, 255])),
        // Literal eight-byte LZO1X run followed by its end marker.
        (
            "Wrapped/Base/1~0.chunk",
            &[25, 9, 8, 7, 255, 6, 5, 4, 255, 17, 0, 0],
        ),
    ]);
    let engine = Engine::decode_procreate(&data).unwrap();
    assert!(engine.import.warnings.is_empty());
    assert_eq!(engine.target(), Target::Mask);
    let restored = Engine::decode(&engine.doc().encode()).unwrap();
    for doc in [engine.doc(), restored.doc()] {
        assert_eq!(doc.layer_count(), 4);
        assert_eq!(doc.settings().dpi, 240);
        assert_eq!(doc.pixel(0, 0, 0), [128, 255, 0, 255]);
        assert!(doc.info(0).unwrap().hidden);
        let group = doc.info(3).unwrap();
        assert_eq!(group.name, "群組");
        assert!(group.pass_through && group.kind == Kind::Group);
        let top = doc.info(2).unwrap();
        assert!(top.hidden && top.locked && top.clip);
        assert_eq!(top.opacity, 128);
        assert_eq!(top.blend, Blend::Multiply);
        assert_eq!(doc.active(), 1);
        assert_eq!(doc.current().parent, Some(group.id));
        assert!(doc.current().alpha_lock && doc.current().mask);
        assert_eq!(doc.mask_at(1, 0, 0), 128);
        assert_eq!(doc.mask_at(1, 0, 1), 0);
        assert_eq!(doc.mask_at(1, 2, 0), 255);
        assert_eq!(doc.pixel(1, 0, 1), [128, 64, 0, 128]);
        assert_eq!(doc.pixel(1, 2, 0), [6, 5, 4, 255]);
        assert_eq!(doc.eyedropper(0, 0, 3), [240, 10, 0, 128]);
        assert_eq!(doc.eyedropper(0, 1, 3), [0; 4]);
    }
}

fn simple(orientation: i32, flip_x: bool, flip_y: bool) -> Vec<u8> {
    archive(vec![
        "$null".into(),
        dict([
            ("size", "{3, 2}".into()),
            ("orientation", orientation.into()),
            ("flippedHorizontally", flip_x.into()),
            ("flippedVertically", flip_y.into()),
            ("layers", vec![uid(2)].into()),
            ("composite", uid(3)),
        ]),
        dict([("UUID", "L".into()), ("mask", uid(0))]),
        dict([("UUID", "C".into())]),
    ])
}
#[test]
fn all_orientations_and_flips() {
    let pixels: Vec<_> = (1u8..=6).flat_map(|c| [c, 0, 0, 255]).collect();
    for (o, w, expect) in [
        (1, 3, [4, 5, 6, 1, 2, 3]),
        (2, 3, [3, 2, 1, 6, 5, 4]),
        (3, 2, [6, 3, 5, 2, 4, 1]),
        (4, 2, [1, 4, 2, 5, 3, 6]),
    ] {
        for fx in [false, true] {
            for fy in [false, true] {
                let data = package(&[
                    ("Document.archive", &simple(o, fx, fy)),
                    ("L/0~0.lz4", &raw(&pixels)),
                ]);
                let e = Engine::decode_procreate(&data).unwrap();
                let d = e.doc();
                let h = 6 / w;
                assert_eq!((d.width(), d.height()), (w, h));
                for (i, c) in expect.iter().enumerate() {
                    let (x, y) = (i % w, i / w);
                    assert_eq!(
                        d.pixel(
                            0,
                            if fx { w - 1 - x } else { x },
                            if fy { h - 1 - y } else { y }
                        )[0],
                        *c
                    );
                }
            }
        }
    }
}

#[test]
fn apple_linked_blocks_and_bad_length() {
    let header = simple(1, false, false);
    // Copy an eight-byte match from the previous raw block, then 8 literals.
    let stream = [
        b"bv4-\x08\0\0\0".as_slice(),
        &[3, 2, 1, 255, 6, 5, 4, 255],
        b"bv41\x10\0\0\0\x0c\0\0\0\x04\x08\0\x80",
        &[7, 8, 9, 255, 10, 11, 12, 255],
        b"bv4$",
    ]
    .concat();
    let load = |bytes: &[u8]| {
        Engine::decode_procreate(&package(&[
            ("Document.archive", &header),
            ("L/0~0.lz4", bytes),
        ]))
    };
    let e = load(&stream).unwrap();
    assert_eq!(e.doc().pixel(0, 2, 1), [3, 2, 1, 255]);
    assert_eq!(e.doc().pixel(0, 0, 0), [6, 5, 4, 255]);
    assert!(load(&stream[..stream.len() - 1]).is_err());
    assert!(load(b"bv4-\xff\xff\xff\xffbv4$").is_err());
    assert!(load(&raw(&[0; 20])).is_err());
}

#[test]
fn composite_then_quicklook_are_explicit() {
    let header = simple(4, false, false);
    let img = Engine::from_rgba(1, 1, &[0, 255, 0, 255])
        .unwrap()
        .doc()
        .raster_bytes(Raster::Png, false)
        .unwrap();
    let mut items = vec![
        ("Document.archive", header.as_slice()),
        ("L/0~0.lz4", b"broken".as_slice()),
    ];
    assert!(Engine::decode_procreate(&package(&items)).is_err());
    items.push(("QuickLook/Thumbnail.png", &img));
    let e = Engine::decode_procreate(&package(&items)).unwrap();
    assert_eq!(e.import.warnings, [Warning::Thumbnail]);
    assert_eq!(e.doc().width(), 1);
    let composite = raw(&[255, 0, 0, 255].repeat(6));
    items.push(("C/0~0.lz4", &composite));
    let e = Engine::decode_procreate(&package(&items)).unwrap();
    assert_eq!(e.import.warnings, [Warning::Composite]);
    assert_eq!((e.doc().width(), e.doc().height()), (2, 3));
    assert_eq!(e.doc().pixel(0, 1, 2), [255, 0, 0, 255]);
    let recursive = archive(vec![
        "$null".into(),
        dict([("size", "{1, 1}".into()), ("layers", vec![uid(2)].into())]),
        dict([("children", vec![uid(2)].into())]),
    ]);
    assert!(Engine::decode_procreate(&package(&[("Document.archive", &recursive)])).is_err());
}

// These opt-in tests only read explicitly named public fixtures. They compare
// editable layers with the author's rendered pixels and oriented PNG preview.
fn fixture(file: &str, w: usize, h: usize, n: usize, groups: usize) {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/fixtures");
    let path = base.join(format!("{file}.procreate"));
    let engine = Engine::open(&path).unwrap();
    let d = engine.doc();
    println!(
        "{file}: {}x{}, {} layers, {:?}",
        d.width(),
        d.height(),
        d.layer_count(),
        engine.import.warnings
    );
    assert_eq!((d.width(), d.height(), d.layer_count()), (w, h, n));
    assert_eq!(
        (0..n)
            .filter(|&i| d.info(i).unwrap().kind == Kind::Group)
            .count(),
        groups
    );
    if groups > 0 {
        assert!(d.info(0).unwrap().hidden);
        assert_eq!(engine.import.warnings, [Warning::Blend]);
    } else {
        assert!(engine.import.warnings.is_empty());
    }
    if file == "parse-reference" {
        assert_eq!(d.settings().dpi, 64);
        assert_eq!(d.settings().profile_name, "Display P3");
        assert_eq!(d.info(3).unwrap().name, "Green bottom left");
        assert_eq!(d.pixel(1, 0, 0), [0, 0, 0, 255]);
    } else if file.starts_with("rgb") {
        assert_eq!(d.settings().dpi, 132);
        assert_eq!(d.info(1).unwrap().name, "Green");
        assert_eq!(d.info(2).unwrap().name, "Red");
        assert_eq!(d.info(3).unwrap().name, "Blue");
    } else if file == "Mask_Test_File" {
        assert!(d.info(1).unwrap().mask);
        assert_eq!(d.active(), 1);
        assert_eq!(engine.target(), Target::Mask);
    }
    let rgba = d.rgba(false);
    let restored = Engine::decode(&d.encode()).unwrap();
    assert!(restored.doc().rgba(false) == rgba);

    let mut z = ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
    let mut preview = Vec::new();
    z.by_name("QuickLook/Thumbnail.png")
        .unwrap()
        .read_to_end(&mut preview)
        .unwrap();
    let thumb = image::load_from_memory(&preview).unwrap().into_rgba8();
    let (tw, th) = (thumb.width() as usize, thumb.height() as usize);
    assert!((tw * h).abs_diff(th * w) <= w.max(h));
    let mut diff = 0u64;
    for (x, y, p) in thumb.enumerate_pixels() {
        let (u, v) = (
            (2 * x as usize + 1) * w / (tw * 2),
            (2 * y as usize + 1) * h / (th * 2),
        );
        let actual = &rgba[(u + v * w) * 4..][..4];
        diff += error(actual, &p.0);
    }
    let preview_error = diff as f64 / (tw * th * 4) as f64;
    let mut bytes = Vec::new();
    z.by_name("Document.archive")
        .unwrap()
        .read_to_end(&mut bytes)
        .unwrap();
    let mut plist = Value::from_reader(Cursor::new(bytes)).unwrap();
    let objects = plist
        .as_dictionary_mut()
        .unwrap()
        .get_mut("$objects")
        .unwrap()
        .as_array_mut()
        .unwrap();
    let root = objects[1].as_dictionary_mut().unwrap();
    root.remove("layers");
    root.remove("unwrappedLayers");
    let c = root["composite"].as_uid().unwrap().get() as usize;
    let id = objects[c].as_dictionary().unwrap()["UUID"]
        .as_uid()
        .unwrap()
        .get() as usize;
    let prefix = format!("{}/", objects[id].as_string().unwrap());
    let mut files = vec![("Document.archive".to_owned(), binary(plist))];
    for i in 0..z.len() {
        let mut f = z.by_index(i).unwrap();
        let name = f.name().unwrap().into_owned();
        if name.starts_with(&prefix) {
            let mut data = Vec::new();
            f.read_to_end(&mut data).unwrap();
            files.push((name, data));
        }
    }
    let entries: Vec<_> = files
        .iter()
        .map(|(name, data)| (name.as_str(), data.as_slice()))
        .collect();
    let flat = Engine::decode_procreate(&package(&entries)).unwrap();
    assert_eq!(flat.import.warnings, [Warning::Composite]);
    let original = flat.doc().layer_rgba(0).unwrap();
    let exact_error = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(original.as_chunks::<4>().0)
        .map(|(a, b)| error(a, b))
        .sum::<u64>() as f64
        / rgba.len() as f64;
    println!("{file}: composite MAE {exact_error:.4}, QuickLook MAE {preview_error:.4}");
    assert!(preview_error < if groups == 0 { 0.5 } else { 6. });
    assert!(exact_error < if groups == 0 { 0.01 } else { 1. });
}
fn error(a: &[u8], b: &[u8]) -> u64 {
    let mut delta = a[3].abs_diff(b[3]) as u64;
    for i in 0..3 {
        let x = a[i] as u64 * a[3] as u64;
        let y = b[i] as u64 * b[3] as u64;
        delta += (x.abs_diff(y) + 127) / 255;
    }
    delta
}

#[test]
#[ignore = "requires the five public parse-reference and rgb fixtures"]
fn public_colour_reference() {
    fixture("parse-reference", 768, 512, 4, 0);
    for file in [
        "rgb",
        "rgb-preference",
        "rgb-appearance",
        "rgb-preference-display-class",
    ] {
        fixture(file, 2048, 2048, 4, 0);
    }
}

#[test]
#[ignore = "requires Silicate's public demo_files"]
fn silicate_masks_and_groups() {
    fixture("Mask_Test_File", 2048, 2048, 2, 0);
    fixture("Reference_Blend_File", 2118, 1836, 80, 26);
    fixture("Reference_Blend_File 3", 2118, 1836, 83, 27);
}
