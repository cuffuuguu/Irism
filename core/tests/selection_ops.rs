use irism_core::*;

fn coverage(e: &Engine) -> Vec<u8> {
    let mut out = vec![];
    for y in 0..e.doc().height() {
        for x in 0..e.doc().width() {
            out.push(e.selection().map_or(0, |s| s.sample(x, y)));
        }
    }
    out
}

#[test]
fn circular_morphology_matches_brute_force_for_every_coverage_value() {
    for grow in [true, false] {
        for radius in [1usize, 2, 3, 5, 9] {
            let mut e = Engine::new(23, 19, 1).unwrap();
            e.select_rect([-3, 2, 22, 20], true, Combine::Replace);
            e.select_rect([4, 3, 11, 10], false, Combine::Subtract);
            e.feather(1);
            let before = e.selection().unwrap().clone();
            assert!(e.resize_selection(radius, grow));
            let mut expected = vec![];
            let r = radius as i32;
            for y in 0..19 {
                for x in 0..23 {
                    let mut v = if grow { 0 } else { 255 };
                    for dy in -r..=r {
                        for dx in -r..=r {
                            if dx * dx + dy * dy <= r * r {
                                let a = before.sample((x + dx) as usize, (y + dy) as usize);
                                v = if grow { v.max(a) } else { v.min(a) };
                            }
                        }
                    }
                    expected.push(v);
                }
            }
            assert_eq!(coverage(&e), expected, "grow={grow}, radius={r}");
        }
    }
}

#[test]
fn reselect_preserves_soft_edges_but_never_crosses_pages_or_dimensions() {
    let mut e = Engine::new(24, 16, 1).unwrap();
    e.select_rect([4, 4, 16, 11], true, Combine::Replace);
    e.feather(2);
    let original = coverage(&e);
    assert!(e.invert_selection());
    assert!(e.invert_selection());
    assert_eq!(coverage(&e), original);
    e.deselect();
    e.deselect();
    assert!(e.can_reselect() && e.reselect());
    assert_eq!(coverage(&e), original);
    assert!(!e.reselect());
    assert!(e.resize_selection(256, false));
    assert!(e.selection().is_none() && e.reselect());
    assert_eq!(coverage(&e), original);
    e.deselect();
    assert!(e.add_page(false));
    assert!(!e.can_reselect());
    e.select_all();
    e.deselect();
    assert!(e.switch_page(0));
    assert!(!e.reselect());
    e.select_all();
    e.deselect();
    assert!(e.resize_canvas(7, 7, 0, 0));
    assert!(!e.reselect());
}

#[test]
fn guide_selection_roundtrips_hidden_and_can_be_recalled_by_id() {
    let mut e = Engine::new(145, 79, 1).unwrap();
    e.fill([4, 12, 40, 255]);
    let art = e.doc().rgba(false);
    e.select_rect([23, 3, 141, 77], true, Combine::Replace);
    e.feather(1);
    let a = coverage(&e);
    assert!(e.save_selection("A"));
    let first = e.doc().saved_selection_id().unwrap();
    assert_eq!(e.doc().active(), 0);
    assert_eq!(e.doc().layer_count(), 2);
    assert_eq!(e.doc().info(1).unwrap().role, Role::Guide);
    assert!(!e.doc().visible(1));
    assert!(e.undo());
    assert!(e.doc().saved_selection_id().is_none());
    assert!(e.redo());
    e.select_rect([2, 2, 60, 41], false, Combine::Replace);
    let b = coverage(&e);
    assert!(e.save_selection("B"));
    let second = e.doc().saved_selection_id().unwrap();
    assert_ne!(first, second);
    let bytes = e.doc().encode();
    let mut restored = Engine::decode(&bytes).unwrap();
    assert_eq!(restored.doc().encode(), bytes);
    assert!(restored.restore_selection(second));
    assert_eq!(coverage(&restored), b);
    assert!(restored.select(1));
    assert_eq!(restored.doc().saved_selection_id(), Some(first));
    assert!(restored.restore_selection(first));
    assert_eq!(coverage(&restored), a);
    assert!(restored.toggle());
    assert_eq!(restored.doc().rgba(false), art);
    assert_ne!(restored.doc().preview(false), art);
    assert!(!restored.restore_selection(e.doc().info(0).unwrap().id));
}

#[test]
fn quick_mask_paints_erases_and_undoes_without_touching_the_document() {
    let mut s = Studio::new(Engine::new(73, 47, 1).unwrap());
    s.e.select_rect([1, 1, 31, 40], true, Combine::Replace);
    s.e.feather(2);
    let old = coverage(&s.e);
    let bytes = s.doc().encode();
    let mut pixels = vec![0; 73 * 47 * 4];
    s.render(&mut pixels, true).unwrap();
    s.choose(Tool::Rect);
    assert!(s.action("sel.quick", "").unwrap());
    assert_eq!(s.tool, Tool::Ink);
    assert!(s.e.quick_mask() && s.e.selection().is_none());
    assert!(!s.e.add_layer("no"));
    s.render(&mut pixels, true).unwrap();
    let i = (20 * 73 + 16) * 4;
    assert_eq!(pixels[i..i + 4], [127, 127, 255, 255]);
    assert!(s.action("sel.quick", "").unwrap());
    assert_eq!(coverage(&s.e), old);
    s.render(&mut pixels, true).unwrap();
    assert_eq!(pixels[i..i + 4], [255; 4]);
    assert!(s.action("sel.quick", "").unwrap());
    s.brush.diameter = 10.;
    assert!(s.begin(Sample::new(65.5, 23.5, 1.), false, None));
    s.render(&mut pixels, true).unwrap();
    assert!(s.finish());
    let j = (23 * 73 + 65) * 4;
    assert_eq!(pixels[j..j + 4], [127, 127, 255, 255]);
    assert!(s.e.can_undo() && s.e.undo());
    s.render(&mut pixels, true).unwrap();
    assert_eq!(pixels[j..j + 4], [255; 4]);
    assert!(s.e.redo());
    assert!(s.begin(Sample::new(16.5, 20.5, 1.), true, None));
    assert!(s.finish());
    s.preview_mode(Preview::Greyscale).unwrap();
    s.render(&mut pixels, false).unwrap();
    assert_eq!(pixels[i..i + 4], [255; 4]);
    assert_eq!(pixels[j..j + 4], [255, 127, 127, 255]);
    assert_eq!(s.doc().encode(), bytes);
    assert!(s.action("sel.quick", "").unwrap());
    assert_eq!(s.e.selection().unwrap().sample(16, 20), 0);
    assert_eq!(s.e.selection().unwrap().sample(65, 23), 255);
    assert!(!s.e.can_undo());
    assert_eq!(s.doc().encode(), bytes);
    let selected = coverage(&s.e);
    s.e.start_quick_mask();
    assert!(s.e.clear_layer());
    s.e.deselect(); // Escape cancels an active quick mask.
    assert_eq!(coverage(&s.e), selected);
    assert!(!s.e.quick_mask());
}

#[test]
fn outside_and_outline_commands_are_bounded_and_keep_selection_in_undo() {
    let mut e = Engine::new(20, 20, 1).unwrap();
    assert!(!e.fill_outside([255; 4]));
    e.select_all();
    assert!(!e.fill_outside([255; 4]));
    e.select_rect([4, 4, 16, 16], false, Combine::Replace);
    let sel = coverage(&e);
    assert!(e.fill_outside([10, 20, 30, 255]));
    assert_eq!(e.doc().pixel(0, 0, 0), [10, 20, 30, 255]);
    assert_eq!(e.doc().pixel(0, 5, 5), [0; 4]);
    assert!(e.stroke_selection(2, [255; 4]));
    assert_eq!(e.doc().pixel(0, 5, 5), [255; 4]);
    assert_eq!(e.doc().pixel(0, 6, 6), [0; 4]);
    assert!(e.clear_outside());
    assert_eq!(e.doc().pixel(0, 0, 0), [0; 4]);
    assert_eq!(e.doc().pixel(0, 5, 5), [255; 4]);
    e.deselect();
    assert!(e.undo());
    assert_eq!(coverage(&e), sel);
    assert_eq!(e.doc().pixel(0, 0, 0), [10, 20, 30, 255]);
    assert!(e.alpha_lock(true));
    assert!(!e.clear_outside());
    assert!(e.lock(true));
    assert!(!e.stroke_selection(4, [0, 0, 0, 255]));
    assert!(!e.fill_outside([255; 4]));
}

#[test]
fn active_layer_mask_and_alpha_lock_are_protected() {
    let mut e = Engine::new(20, 20, 1).unwrap();
    e.fill([80, 80, 80, 200]);
    e.add_mask(false);
    e.select_rect([2, 2, 18, 18], false, Combine::Replace);
    e.feather(2);
    let selected = coverage(&e);
    assert!(e.fill_outside([0, 0, 0, 255]));
    assert_eq!(e.doc().mask_at(0, 0, 0), selected[0]);
    assert_eq!(e.doc().mask_at(0, 3, 3), selected[63]);
    assert_eq!(e.doc().pixel(0, 3, 3), [80, 80, 80, 200]);
    assert!(!e.line_to_foreground([255, 0, 0]));
    assert!(!e.luminance_to_opacity());
    assert!(e.clear_outside());
    assert!(e.set_target(Target::Pixels));
    e.deselect();
    assert!(e.alpha_lock(true));
    assert!(!e.luminance_to_opacity());
    assert!(e.line_to_foreground([128; 3]));
    assert_eq!(e.doc().pixel(0, 3, 3), [128, 128, 128, 200]);
    assert!(e.alpha_lock(false));
    assert!(e.luminance_to_opacity());
    assert_eq!(e.doc().pixel(0, 3, 3), [0, 0, 0, 100]);
    assert!(e.undo());
    assert_eq!(e.doc().pixel(0, 3, 3), [128, 128, 128, 200]);
}

#[test]
fn color_range_matches_disconnected_pixels_with_opacity_and_source_mode() {
    let mut s = Studio::new(Engine::new(132, 12, 1).unwrap());
    for (x, c) in [
        (2, [100, 101, 99, 96]),
        (60, [255; 4]),
        (125, [100, 100, 100, 255]),
    ] {
        s.e.select_rect([x, 3, x + 1, 4], false, Combine::Replace);
        s.e.fill(c);
    }
    s.e.deselect();
    s.e.add_layer("empty");
    assert!(s.action("sel.range", "#646464 1").unwrap());
    let sel = s.e.selection().unwrap();
    assert_eq!(sel.sample(2, 3), 96);
    assert_eq!(sel.sample(60, 3), 0);
    assert_eq!(sel.sample(125, 3), 255);
    s.merged = false;
    assert!(s.action("sel.range", "#646464 1").unwrap());
    assert!(s.e.selection().is_none());
    s.e.select(0);
    assert!(s.action("sel.range", "#646464 0").unwrap());
    assert_eq!(s.e.selection().unwrap().bounds(), [125, 3, 126, 4]);
    assert!(s.action("sel.range", "#646464 256").is_err());
    assert!(s.action("sel.grow", "0").is_err());
    assert!(s.action("sel.shrink", "1.5").is_err());
}

#[test]
fn rectangular_growth_clips_round_corners_at_the_canvas_edges() {
    let mut e = Engine::new(30, 27, 1).unwrap();
    e.select_rect([2, 4, 19, 26], false, Combine::Replace);
    assert!(e.resize_selection(5, true));
    let s = e.selection().unwrap();
    assert_eq!(s.bounds(), [0, 0, 24, 27]);
    for y in 0usize..27 {
        for x in 0usize..30 {
            let d2 = x.abs_diff(x.clamp(2, 18)).pow(2) + y.abs_diff(y.clamp(4, 25)).pow(2);
            assert_eq!(s.sample(x, y), if d2 <= 25 { 255 } else { 0 });
        }
    }
    assert!(e.resize_selection(256, true));
    assert_eq!(e.selection().unwrap().bounds(), [0, 0, 30, 27]);
}

#[test]
fn quick_mask_survives_a_full_preview_redraw_after_a_one_tile_update() {
    let mut s = Studio::new(Engine::new(133, 70, 1).unwrap());
    s.e.select_all();
    assert!(s.e.start_quick_mask());
    s.preview_mode(Preview::Contrast).unwrap();
    let mut pixels = vec![0; 133 * 70 * 4];
    s.render(&mut pixels, false).unwrap();
    let before = pixels[..4].to_vec();
    assert!(s.begin(Sample::new(103., 20., 1.), true, None));
    assert!(s.finish());
    s.render(&mut pixels, false).unwrap();
    assert_eq!(pixels[..4], before);
    assert!(s.e.finish_quick_mask(true));
    assert_eq!(s.e.selection().unwrap().sample(0, 0), 255);
    assert_eq!(s.e.selection().unwrap().sample(103, 20), 0);
}

#[test]
fn brightness_conversion_removes_white_and_preserves_only_selected_black_ink() {
    let mut e = Engine::new(8, 8, 1).unwrap();
    e.fill([255; 4]);
    e.select_rect([2, 2, 5, 5], false, Combine::Replace);
    assert!(e.line_to_foreground([0; 3]));
    e.select_rect([1, 1, 6, 6], false, Combine::Replace);
    assert!(e.luminance_to_opacity());
    assert_eq!(e.doc().pixel(0, 2, 2), [0, 0, 0, 255]);
    assert_eq!(e.doc().pixel(0, 1, 1), [0; 4]);
    assert_eq!(e.doc().pixel(0, 0, 0), [255; 4]);
}

#[test]
fn menus_and_shortcuts_track_availability_in_each_language() {
    let mut s = Studio::new(Engine::new(20, 20, 1).unwrap());
    for lang in [Lang::Zh, Lang::Ja, Lang::En] {
        s.prefs.lang = lang;
        let items: Vec<Item> = s.menus().into_iter().flat_map(|m| m.items).collect();
        for key in [
            "sel.none",
            "sel.invert",
            "sel.reselect",
            "sel.grow",
            "sel.shrink",
            "sel.feather",
            "sel.save",
            "sel.restore",
            "clear.outside",
            "fill.outside",
            "sel.stroke",
        ] {
            assert!(!items.iter().find(|i| i.key == key).unwrap().enabled);
        }
        for (key, chord) in [
            ("sel.all", "CTRL+A"),
            ("sel.none", "CTRL+D"),
            ("sel.reselect", "CTRL+SHIFT+D"),
            ("sel.invert", "CTRL+SHIFT+I"),
            ("clear.outside", "SHIFT+DELETE"),
        ] {
            assert_eq!(s.prefs.shortcut(chord).as_deref(), Some(key));
            assert_eq!(items.iter().find(|i| i.key == key).unwrap().shortcut, chord);
        }
    }
    for (id, arg) in [
        ("sel.all", ""),
        ("sel.none", ""),
        ("sel.reselect", ""),
        ("sel.shrink", "2"),
        ("sel.save", ""),
        ("sel.none", ""),
        ("sel.restore", ""),
    ] {
        assert!(s.action(id, arg).unwrap());
    }
    assert_eq!(s.e.selection().unwrap().bounds(), [2, 2, 18, 18]);
}
