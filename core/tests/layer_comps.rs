use irism_core::*;
use std::{fs, io};

fn editions() -> Engine {
    let mut e = Engine::new(8, 8, 1).unwrap();
    assert!(e.place_rgba("Title", 1, 1, &[255, 0, 0, 255], 0, 0));
    assert!(e.add_page(false));
    // Deliberately use a different local ID and layer count on page two.
    assert!(e.add_layer("Underlay"));
    assert!(e.place_rgba("Title", 1, 1, &[0, 255, 0, 255], 0, 0));
    e.save_layer_comp(&[0, 1], "有字").unwrap();
    assert!(e.toggle());
    assert!(e.switch_page(0));
    assert!(e.toggle());
    e.save_layer_comp(&[0, 1], "無字").unwrap();
    e
}

#[test]
fn per_page_visibility_survives_reorder_reload_and_single_undo() {
    let mut e = editions();
    assert!(e.rename("Title copy"));
    assert!(e.reorder(0));
    assert!(e.move_page(1));
    let bytes = e.doc().encode();
    assert_eq!(&bytes[..5], b"IRSP3");
    let mut e = Engine::decode(&bytes).unwrap();
    assert_eq!(e.doc().page_index(), 1);
    assert!(e.doc().sheets().all(|p| p.current().hidden));
    e.apply_layer_comp(&[0, 1], "有字").unwrap();
    assert!(e.doc().sheets().all(|p| !p.current().hidden));
    assert!(e.undo());
    assert!(e.doc().sheets().all(|p| p.current().hidden));
    assert!(e.redo());
    e.apply_layer_comp(&[0], "無字").unwrap();
    assert!(e.doc().sheet(0).unwrap().current().hidden);
    assert!(!e.doc().current().hidden);
    assert_eq!(e.doc().current().name, "Title copy");
    e.apply_layer_comp(&[1], "無字").unwrap();
    assert!(e.doc().info(0).unwrap().hidden);
    assert!(!e.doc().info(1).unwrap().hidden);
}

#[test]
fn two_pages_two_comps_cancel_conflict_and_export_leave_artwork_intact() {
    let e = editions();
    let original = e.doc().encode();
    let dir = std::env::temp_dir().join(format!("irism-comps-{}", e.doc().id()));
    fs::create_dir(&dir).unwrap();
    let base = dir.join("story.png");
    let plan = e
        .doc()
        .plan_layer_comps(&[1, 0], &["有字", "無字"])
        .unwrap();
    assert_eq!(plan.file_count(), 4);
    let paths = plan.output_paths(&base).unwrap();
    assert_eq!(paths[0], dir.join("story_01_有字_002.png"));
    assert_eq!(paths[3], dir.join("story_02_無字_001.png"));
    let error = plan.publish(&base, |n, total| n < total - 1).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::Interrupted);
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    assert_eq!(original, e.doc().encode());
    fs::write(&paths[3], b"existing").unwrap();
    assert_eq!(
        plan.publish(&base, |_, _| true).unwrap_err().kind(),
        io::ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read(&paths[3]).unwrap(), b"existing");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    fs::remove_file(&paths[3]).unwrap();
    assert_eq!(plan.publish(&base, |_, _| true).unwrap(), paths);
    let sample = |i: usize| image::open(&paths[i]).unwrap().to_rgba8().get_pixel(0, 0).0;
    assert_eq!(sample(0), [0, 255, 0, 255]);
    assert_eq!(sample(1), [255, 0, 0, 255]);
    assert_eq!(sample(2)[3], 0);
    assert_eq!(sample(3)[3], 0);
    assert_eq!(original, e.doc().encode());
    for path in paths {
        fs::remove_file(path).unwrap();
    }
    fs::remove_dir(dir).unwrap();
}

#[test]
fn missing_or_changed_page_blocks_the_entire_operation() {
    let mut e = editions();
    e.remove_layer_comp(&[1], "有字").unwrap();
    let before = e.doc().encode();
    let missing = LayerCompError::Missing {
        page: 1,
        name: "有字".into(),
    };
    assert_eq!(e.apply_layer_comp(&[0, 1], "有字"), Err(missing.clone()));
    assert_eq!(
        e.doc().plan_layer_comps(&[0, 1], &["無字", "有字"]).err(),
        Some(missing)
    );
    assert_eq!(before, e.doc().encode());
    assert!(e.undo());
    assert!(e.switch_page(1));
    assert!(e.add_layer("Private notes"));
    assert!(matches!(
        e.doc().plan_layer_comps(&[0, 1], &["無字"]),
        Err(LayerCompError::LayersChanged { page: 1, .. })
    ));
    assert!(matches!(
        e.apply_layer_comp(&[0, 1], "有字"),
        Err(LayerCompError::LayersChanged { page: 1, .. })
    ));
    assert!(e.doc().sheet(0).unwrap().current().hidden);
    e.save_layer_comp(&[1], "無字").unwrap();
    assert!(e.doc().plan_layer_comps(&[0, 1], &["無字"]).is_ok());
}

#[test]
fn empty_comp_metadata_preserves_the_legacy_format() {
    let mut e = Engine::new(8, 8, 1).unwrap();
    for invalid in ["", " x", "a/b", "a\\b", "x:", "x.", "a\nb"] {
        assert_eq!(e.save_layer_comp(&[0], invalid), Err(LayerCompError::Names));
    }
    assert_eq!(e.save_layer_comp(&[0, 0], "x"), Err(LayerCompError::Pages));
    assert_eq!(&e.doc().encode()[..5], b"IRSP2");
    e.save_layer_comp(&[0], "A").unwrap();
    assert!(e.add_page(true));
    assert_eq!(e.doc().layer_comp_names().collect::<Vec<_>>(), ["A"]);
    e.remove_layer_comp(&[0, 1], "A").unwrap();
    let bytes = e.doc().encode();
    assert_eq!(&bytes[..5], b"IRSP2");
    assert!(
        Engine::decode(&bytes)
            .unwrap()
            .doc()
            .layer_comp_names()
            .next()
            .is_none()
    );
}
