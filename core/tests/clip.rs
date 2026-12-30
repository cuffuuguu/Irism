use irism_core::*;
#[test]
fn csp_native_uses_a_real_sqlite_layer_tree_and_cache() {
    let mut e = Engine::new(387, 268, 1).unwrap();
    e.rename("素描");
    e.select_rect([1, 5, 295, 261], true, Combine::Replace);
    e.fill([13, 65, 90, 174]);
    e.deselect();
    e.group("人物");
    e.add_layer("反光");
    e.fill([255, 187, 52, 239]);
    e.opacity(180);
    e.blend(Blend::Multiply);
    e.clipping(true);
    e.select_rect([0, 0, 290, 180], true, Combine::Replace);
    e.add_mask(false);
    e.deselect();
    e.add_layer("非輸出");
    e.role(Role::Practice);
    e.fill([0, 0, 0, 255]);
    e.add_layer("test");
    e.toggle();
    let before = e.doc().encode();
    let data = e.doc().clip_bytes().unwrap();
    assert!(data.starts_with(b"CSFCHUNK"));
    assert!(data.windows(15).any(|x| x == b"SQLite format 3"));
    let file = csp_format::ClipFile::from_bytes(data.clone()).unwrap();
    let active = file.canvas.row.int("CanvasCurrentLayer");
    assert!(file.layers.get(active).unwrap().visible);
    assert!(file.preview().unwrap().is_some());
    let loaded = Engine::decode_clip(data).unwrap();
    let d = loaded.doc();
    assert_eq!(d.layer_count(), 4);
    assert_eq!(d.info(3).unwrap().kind, Kind::Group);
    assert!(d.info(1).unwrap().clip && d.info(1).unwrap().mask);
    assert_eq!(d.info(1).unwrap().opacity, 180);
    assert!(d.info(2).unwrap().hidden);
    assert_eq!(d.info(0).unwrap().name, "素描");
    assert_eq!(d.info(1).unwrap().parent, Some(d.info(3).unwrap().id));
    assert_eq!(d.mask_at(1, 74, 50), 255);
    assert_eq!(d.mask_at(1, 334, 61), 0);
    let a = e.doc().rgba(false);
    let b = d.rgba(false);
    if let Some(j) = a.iter().zip(&b).position(|(x, y)| x != y) {
        panic!("byte {j} differs {} from {}", a[j], b[j])
    }
    assert_eq!(e.doc().encode(), before);
}
#[test]
#[ignore = "requires the optional external interchange fixtures"]
fn csp_readback_of_verified_swatch() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../verification/interchange/Irism-swatch.clip");
    let e = Engine::open(&path).unwrap();
    assert_eq!(
        (e.doc().width(), e.doc().height(), e.doc().settings().dpi),
        (384, 256, 350)
    );
    assert_eq!(e.doc().layer_count(), 5);
    assert!(e.doc().info(2).unwrap().clip);
    assert_eq!(e.doc().info(1).unwrap().blend, Blend::Multiply);
    assert_eq!(e.doc().info(1).unwrap().opacity, 180);
    let expected = Engine::open(&path.with_file_name("layered.png")).unwrap();
    assert!(e.doc().rgba(false) == expected.doc().rgba(false));
}
