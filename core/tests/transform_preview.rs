use irism_core::*;

fn artwork() -> Studio {
    let mut e = Engine::new(139, 105, 1).unwrap();
    assert!(e.fill([201, 185, 174, 255]));
    let mut rgba = Vec::new();
    for y in 0..53 {
        for x in 0..78 {
            rgba.extend_from_slice(&[x * 3, y * 4, 130, if x < 20 { 150 } else { 255 }]);
        }
    }
    assert!(e.place_rgba("Paint", 78, 53, &rgba, 11, 20));
    assert!(e.select_rect([13, 20, 65, 76], true, Combine::Replace));
    assert!(e.add_mask(false));
    e.deselect();
    assert!(e.set_target(Target::Pixels));
    assert!(e.blend(Blend::Multiply));
    assert!(e.opacity(173));
    Studio::new(e)
}
fn compare(s: &mut Studio, op: Transform, nearest: bool, area: [usize; 4]) {
    let before = s.doc().encode();
    let history = s.e.history_position();
    let sel = s.e.selection().map(Selection::bounds);
    let mut stage = TransformPreview::new(s, area).unwrap();
    // A new frame must derive directly from the original, never a prior preview.
    stage
        .render(Transform::translate(-200., 37.), true)
        .unwrap();
    stage.render(op, nearest).unwrap();
    assert_eq!(s.doc().encode(), before);
    assert_eq!(s.e.history_position(), history);
    assert_eq!(s.e.selection().map(Selection::bounds), sel);
    assert!(s.e.transform(op, nearest));
    assert_eq!(s.e.history_position().0, history.0 + 1);
    let w = s.doc().width();
    let mut actual = vec![0; w * s.doc().height() * 4];
    s.e.invalidate();
    s.render(&mut actual, true).unwrap();
    let [l, t, r, b] = area;
    for y in t..b {
        for x in l..r {
            let j = (y * w + x) * 4;
            let v = u32::from_le_bytes(actual[j..j + 4].try_into().unwrap());
            assert_eq!(stage.bgra(x, y), Some(v), "pixel {x}, {y}");
        }
    }
    assert_eq!(stage.bgra(r, t), None);
    assert!(s.e.undo());
    assert_eq!(s.e.selection().map(Selection::bounds), sel);
}
#[test]
fn clipped_masked_and_feathered_selection_matches_commit() {
    let mut s = artwork();
    assert!(s.e.add_layer("Clip"));
    assert!(s.e.fill([255, 119, 66, 102]));
    assert!(s.e.clipping(true));
    assert!(s.choose_layer(1));
    assert!(s.e.select_rect([8, 16, 70, 63], true, Combine::Replace));
    assert!(s.e.feather(3));
    let op = Transform::quad(
        s.active_bounds(),
        [[34., 10.], [104., 30.], [85., 98.], [18., 80.]],
    )
    .unwrap();
    compare(&mut s, op, false, [0, 0, 139, 105]);
    compare(
        &mut s,
        Transform::translate(15., -12.),
        true,
        [16, 18, 110, 96],
    );
    compare(
        &mut s,
        Transform::translate(-150., 0.),
        true,
        [0, 0, 139, 105],
    );
    assert!(s.e.alpha_lock(true));
    assert!(!s.e.can_transform());
    assert!(TransformPreview::new(&s, [0, 0, 139, 105]).is_none());
}
#[test]
fn group_bounds_mask_alpha_lock_and_locked_child() {
    let mut s = artwork();
    assert!(s.e.alpha_lock(true));
    assert!(s.e.group("Folder"));
    assert_eq!(s.active_bounds(), [11, 20, 89, 73]);
    assert!(s.e.can_transform());
    let op = Transform::around([50., 46.5], [25., 9.], [1.2, 0.9], 16.);
    compare(&mut s, op, false, [0, 0, 139, 105]);
    s.preview = Preview::Greyscale;
    compare(&mut s, Transform::translate(4., 7.), true, [12, 1, 123, 94]);
    assert!(s.choose_layer(1));
    assert!(s.e.lock(true));
    assert!(s.choose_layer(2));
    assert!(!s.e.can_transform());
    assert!(!s.e.transform(op, false));
}
#[test]
fn viewport_display_modes_and_numeric_fallback() {
    let mut s = artwork();
    s.checkers = true;
    for mode in [Preview::Mask, Preview::Normal, Preview::Contrast] {
        s.preview = mode;
        compare(
            &mut s,
            Transform::translate(45., 20.),
            true,
            [0, 0, 139, 105],
        );
    }
    assert!(s.action("transform.values", "10 5 100 100 0").unwrap());
    assert_eq!(s.active_bounds(), [21, 25, 99, 78]);
    assert!(s.action("transform.values", "0 0 0 100 0").is_err());
    assert_eq!(s.prefs.shortcut("CTRL+T").as_deref(), Some("transform"));
    assert_eq!(
        s.prefs.shortcut("CTRL+SHIFT+T").as_deref(),
        Some("transform.free")
    );
}
#[test]
fn projective_horizon_in_the_tile_padding_does_not_hide_valid_ink() {
    let mut e = Engine::new(128, 128, 1).unwrap();
    assert!(e.place_rgba("Small", 12, 12, &[255, 0, 0, 255].repeat(12 * 12), 26, 26));
    let op = Transform::quad(
        [26, 26, 38, 38],
        [[54., 30.], [74., 30.], [110., 90.], [18., 90.]],
    )
    .unwrap();
    assert!(e.transform(op, false));
    for (x, y) in [(64, 40), (64, 70), (64, 85)] {
        let pixel = e.doc().pixel(1, x, y);
        assert_eq!(&pixel[..3], &[255, 0, 0]);
        assert!(pixel[3] > 127); // Bilinear filtering at the enlarged lower edge.
    }
}

#[test]
fn bounded_large_page_and_zoomed_tile_crop_keep_the_source() {
    let mut e = Engine::new(9000, 7000, 1).unwrap();
    assert!(e.place_rgba(
        "Detail",
        100,
        110,
        &[82, 60, 19, 255].repeat(100 * 110),
        256,
        320
    ));
    let s = Studio::new(e);
    let before = s.e.history_position();
    let mut wide = TransformPreview::new(&s, [0, 0, 9000, 7000]).unwrap();
    let op = Transform::translate(76., 8.);
    wide.render(op, true).unwrap();
    let (pixels, w, h) = wide.surface();
    assert!(w * h < 1_055_000 && pixels.len() == 4 * w * h);
    assert_eq!(wide.bgra(400, 362), Some(0xff523c13));
    assert_eq!(wide.bgra(300, 362), Some(0xffffffff));
    let mut zoom = TransformPreview::new(&s, [256, 320, 448, 448]).unwrap();
    zoom.render(op, true).unwrap();
    assert_eq!(zoom.surface().0.len(), 192 * 128 * 4);
    assert_eq!(zoom.bgra(331, 328), Some(0xffffffff));
    assert_eq!(zoom.bgra(332, 328), Some(0xff523c13));
    zoom.render(Transform::translate(200., 0.), true).unwrap();
    assert_eq!(zoom.bgra(332, 328), Some(0xffffffff));
    assert_eq!(s.doc().pixel(1, 256, 320), [82, 60, 19, 255]);
    assert_eq!(s.e.history_position(), before);
}
