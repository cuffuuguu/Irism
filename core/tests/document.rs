use irism_core::*;
fn brush(c: Rgb, d: f32) -> Brush {
    Brush {
        rgb: c,
        diameter: d,
        ..Brush::default()
    }
}
fn dot(e: &mut Engine, c: Rgb, x: f32, y: f32) {
    assert!(e.begin(brush(c, 14.), Sample::new(x, y, 1.)));
    assert!(e.end())
}
fn check(e: &Engine) {
    let bytes = e.doc().try_encode().unwrap();
    let d = Engine::decode(&bytes).unwrap();
    assert_eq!(d.doc().encode(), bytes);
    assert_eq!(d.doc().rgba(false), e.doc().rgba(false));
    assert_eq!(d.doc().preview(false), e.doc().preview(false))
}
#[test]
fn old_fixture_can_be_saved_as_v2_without_editing_original() {
    let bytes = include_bytes!("fixtures/m1-smoke.bin");
    let e = Engine::decode(bytes).unwrap();
    assert_eq!(e.doc().layer_count(), 30);
    assert!(e.doc().tile_count() > 0);
    assert!(!e.doc().encode().starts_with(&bytes[..8]));
    check(&e)
}
#[test]
fn isolated_groups_move_and_duplicate_whole_subtrees() {
    let mut e = Engine::new(72, 68, 1).unwrap();
    dot(&mut e, [254, 8, 9], 12., 12.);
    assert!(e.group("輪郭"));
    let id = e.doc().current().id;
    assert!(e.add_layer("光"));
    dot(&mut e, [32, 60, 255], 12., 12.);
    assert_eq!(e.doc().current().parent, Some(id));
    assert_eq!(e.doc().depth(0), 1);
    assert!(e.select(2));
    assert!(e.opacity(128));
    assert_eq!(e.doc().eyedropper(12, 12, usize::MAX), [32, 60, 255, 128]);
    assert!(e.toggle());
    assert!(!e.doc().visible(0));
    assert!(e.undo());
    assert!(e.duplicate());
    assert_eq!(e.doc().layer_count(), 6);
    assert_ne!(e.doc().info(3).unwrap().parent, Some(id));
    assert!(e.move_layer(false));
    assert_eq!(e.doc().active(), 2);
    assert!(e.remove_layer());
    assert_eq!(e.doc().layer_count(), 3);
    assert!(e.undo());
    assert!(e.redo());
    assert!(e.select(1));
    assert!(e.move_out());
    assert_eq!(e.doc().depth(2), 0);
    assert!(e.move_into(id));
    assert_eq!(e.doc().active(), 1);
    assert!(e.select(2));
    assert!(e.ungroup());
    assert_eq!(e.doc().layer_count(), 2);
    check(&e)
}
#[test]
fn masks_clipping_alpha_locks_and_blends() {
    let mut e = Engine::new(80, 82, 1).unwrap();
    let base = Brush {
        opacity: 110,
        ..brush([220, 70, 21], 10.)
    };
    assert!(e.begin(base, Sample::new(22., 23., 1.)));
    assert!(e.end());
    assert!(e.alpha_lock(true));
    dot(&mut e, [54, 75, 206], 22., 23.);
    assert_eq!(e.doc().pixel(0, 22, 23), [54, 75, 206, 110]);
    assert_eq!(e.doc().pixel(0, 28, 23), [0; 4]);
    assert!(e.add_layer("陰影"));
    dot(&mut e, [0, 150, 255], 22., 23.);
    assert!(e.clipping(true));
    assert!(e.blend(Blend::Multiply));
    assert_eq!(e.doc().eyedropper(22, 23, 1), [0, 44, 206, 110]);
    assert_eq!(e.doc().eyedropper(28, 23, 1), [0; 4]);
    assert!(e.add_mask(false));
    dot(&mut e, [0; 3], 22., 23.);
    assert_eq!(e.doc().eyedropper(22, 23, 1), [54, 75, 206, 110]);
    assert!(e.mask_enabled(false));
    assert_eq!(e.doc().eyedropper(22, 23, 1), [0, 44, 206, 110]);
    assert!(e.mask_enabled(true));
    check(&e);
    assert!(e.remove_mask(true));
    assert_eq!(e.doc().pixel(1, 22, 23), [0; 4]);
    assert!(e.undo());
    assert!(e.doc().current().mask);
    for b in Blend::ALL {
        e.blend(b);
        let _ = e.doc().rgba(true);
    }
}
#[test]
fn helpers_are_excluded_and_recovery_interleaves_pages() {
    let mut e = Engine::new(65, 65, 1).unwrap();
    dot(&mut e, [54, 76, 12], 64., 64.);
    let art = e.doc().rgba(false);
    assert!(e.add_layer("helper"));
    assert!(e.role(Role::Reference));
    dot(&mut e, [16, 44, 255], 64., 64.);
    assert_ne!(e.doc().preview(false), art);
    assert_eq!(e.doc().rgba(false), art);
    assert!(e.add_page(true));
    assert_eq!(e.doc().page_count(), 2);
    assert!(e.rename_page("扉頁"));
    assert!(e.move_page(0));
    assert_eq!(e.doc().sheet(1).unwrap().label(), "1");
    assert!(e.add_page(false));
    assert!(e.rename_page("middle"));
    assert!(e.switch_page(2));
    check(&e);
    assert!(e.select(0));
    dot(&mut e, [64, 50, 23], 20., 12.);
    let mut surface = vec![0; 65 * 65 * 4];
    e.render(&mut surface, false);
    e.switch_page(1);
    e.render(&mut surface, false);
    assert!(e.undo());
    e.render(&mut surface, false);
    assert_eq!(surface, e.doc().preview(true));
    assert!(e.redo());
    e.render(&mut surface, false);
    assert_eq!(surface, e.doc().preview(true));
    assert!(e.remove_page());
    check(&e)
}
#[test]
fn selection_traces_smoothing_and_masks_preserve_pressure() {
    let mut e = Engine::new(112, 79, 1).unwrap();
    assert!(e.select_rect([30, 12, 107, 52], false, Combine::Replace));
    assert!(e.select_lasso(
        &[[40., 12.], [50., 12.], [50., 52.], [40., 52.]],
        Combine::Subtract
    ));
    assert!(e.begin_with(
        brush([17, 33, 57], 6.),
        Dynamics {
            stabilizer: 0.96,
            ..Dynamics::default()
        },
        Sample::new(1., 30., 0.4)
    ));
    e.push(Sample::new(95., 30., 1.).pen(-17., 32., 25));
    assert!(e.end());
    assert_eq!(e.doc().pixel(0, 20, 30), [0; 4]);
    assert_eq!(e.doc().pixel(0, 46, 30), [0; 4]);
    assert_eq!(e.doc().pixel(0, 95, 30), [17, 33, 57, 255]);
    let path = &e.doc().traces(0).unwrap()[0].path;
    assert_eq!(path.last().unwrap().tilt_y, 32.);
    assert_eq!(path.last().unwrap().ms, 25);
    assert!(e.feather(3));
    let sel = e.selection().unwrap();
    assert!((1..255).contains(&sel.sample(30, 30)));
    assert!(e.add_mask(false));
    assert!(e.doc().mask_at(0, 30, 30) < 255);
    assert!(e.invert_selection());
    assert_eq!(e.selection().unwrap().sample(20, 30), 255);
    check(&e)
}
#[test]
fn divergent_devices_keep_both_edits_and_backup() {
    let mut a = Engine::new(96, 100, 1).unwrap();
    let dir = std::env::temp_dir().join(format!("gw-check-{}", a.doc().id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("新しい原稿.gwh");
    let initial = a.doc().save_checked(&path, None).unwrap();
    assert!(!initial.conflict);
    let mut b = Engine::open(&path).unwrap();
    dot(&mut a, [1, 2, 3], 20., 20.);
    dot(&mut b, [1, 2, 4], 20., 20.);
    let a_save = a.doc().save_checked(&path, Some(initial.revision)).unwrap();
    assert!(!a_save.conflict);
    let b_save = b.doc().save_checked(&path, Some(initial.revision)).unwrap();
    assert!(b_save.conflict);
    assert_eq!(
        Engine::open(&path).unwrap().doc().encode(),
        a.doc().encode()
    );
    assert_eq!(
        Engine::open(&b_save.path).unwrap().doc().encode(),
        b.doc().encode()
    );
    assert_eq!(
        Revision::read(&backup(&path)).unwrap(),
        Some(initial.revision)
    );
    for p in [b_save.path, backup(&path), path] {
        std::fs::remove_file(p).unwrap()
    }
    std::fs::remove_dir(dir).unwrap();
}
#[test]
fn interactive_gesture_cancel_and_undo() {
    for nib in Nib::ALL {
        let mut e = Engine::new(128, 128, 1).unwrap();
        dot(&mut e, [220, 0, 70], 24., 80.);
        let original = e.doc().rgba(false);
        let start = || {
            assert!(e.begin_with(
                brush([28, 255, 21], 9.),
                Dynamics::preset(nib),
                Sample::new(25., 80., 0.8)
            ));
            e.push(Sample::new(115., 66., 0.6));
            e
        };
        let mut e = start();
        e.cancel();
        assert_eq!(e.doc().rgba(false), original);
        assert!(e.begin_with(
            brush([28, 255, 21], 9.),
            Dynamics::preset(nib),
            Sample::new(25., 80., 0.8)
        ));
        e.push(Sample::new(115., 66., 0.6));
        assert!(e.end(), "{nib:?}");
        check(&e);
        assert!(e.undo());
        assert_eq!(e.doc().rgba(false), original)
    }
}
