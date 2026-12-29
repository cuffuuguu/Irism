use irism_core::*;

#[test]
fn preview_and_commit_agree_on_feathered_masks_and_opacity() {
    let mut e = sketch();
    assert!(e.add_cleanup("Test", false, 169));
    assert!(e.opacity(171));
    assert!(e.select_rect([61, 40, 68, 120], false, Combine::Replace));
    assert!(e.feather(5));
    assert!(e.add_mask(false));
    e.deselect();
    let preview = e.cleanup_preview(false).unwrap();
    let proof = preview.bgra(192, false);
    assert!(e.set_cleanup_strength(192));
    let actual = e.doc().preview(true);
    for (i, c) in proof.as_chunks::<4>().0.iter().enumerate() {
        let j = (i / preview.width * 384 + i % preview.width) * 4;
        assert_eq!(
            *c,
            [actual[j + 2], actual[j + 1], actual[j], 255],
            "sample {i}"
        );
    }
}

#[test]
fn regional_midpoint_and_stale_proof_after_undo() {
    let mut w = Studio::new(sketch());
    assert!(w.action("cleanup.full", "63").unwrap());
    assert!(w.e.select_rect([42, 22, 81, 80], false, Combine::Replace));
    let proof = w.e.cleanup_preview(true).unwrap();
    assert!(proof.is_current(&w.e));
    assert!(w.e.select_rect([42, 22, 81, 80], true, Combine::Replace));
    assert!(!proof.is_current(&w.e));
    assert!(w.e.select_rect([42, 22, 81, 80], false, Combine::Replace));
    assert!(proof.is_current(&w.e));
    assert_eq!(
        proof.bgra_percent(50., false),
        proof.bgra(CLEANUP_NEUTRAL, false)
    );
    let pos = w.e.history_position();
    assert!(!w.action("cleanup.local", "50").unwrap());
    assert_eq!(pos, w.e.history_position());
    assert!(w.action("cleanup.local", "85").unwrap());
    assert!(!proof.is_current(&w.e));
    assert!(w.e.undo());
    assert!(!proof.is_current(&w.e));
    assert_eq!(w.doc().cleanup_influence(1, 60, 45), Some(CLEANUP_NEUTRAL));
}

#[test]
fn armed_manual_tool_does_not_intercept_quick_mask_and_archived_effect_is_inactive() {
    let mut w = Studio::new(sketch());
    assert!(w.action("cleanup.thin", "").unwrap());
    assert!(w.action("sel.quick", "").unwrap());
    assert!(w.line_repair().is_none());
    assert!(w.begin(Sample::new(66., 35., 1.), false, None));
    assert!(w.finish());
    assert!(w.action("sel.quick", "").unwrap());
    assert!(w.e.selection().is_some());
    w.e.deselect();
    assert!(w.action("cleanup.full", "65").unwrap());
    assert!(w.action("cleanup.next", "").unwrap());
    assert!(!w.doc().visible(1));
    assert!(!w.doc().editable(1));
    assert!(w.choose_layer(1));
    assert!(!w.begin(Sample::new(66., 35., 1.), false, None));
}

#[test]
fn a_second_raster_pass_can_reduce_faint_shoulders_without_losing_the_core() {
    let mut e = sketch();
    let raw = e.doc().pixel(0, 60, 60)[3];
    assert!(e.add_cleanup("First", false, 150));
    let first = px(&e, 60, 60)[3];
    assert!(first > 0 && first < raw);
    assert!(e.next_cleanup_pass("First rendered"));
    assert!(e.doc().traces(2).unwrap().is_empty());
    assert!(e.select_rect([50, 40, 115, 80], false, Combine::Replace));
    assert!(e.add_cleanup("Second", true, 160));
    assert!(px(&e, 60, 60)[3] < first);
    assert_eq!(px(&e, 63, 60)[3], 255);
    assert_eq!(px(&e, 60, 100)[3], first);
    for x in 83..100 {
        assert_eq!(px(&e, x, 60), e.doc().pixel(0, x, 60));
    }
}

#[test]
fn repeated_passes_keep_previous_sources_and_undo_as_one_edit() {
    let mut w = Studio::new(sketch());
    let original = w.doc().layer_rgba(0).unwrap();
    assert!(w.action("cleanup.full", "60").unwrap());
    let first = w.doc().rgba(false);
    assert_ne!(first, original);
    let history = w.e.history_position();
    assert!(w.action("cleanup.next", "").unwrap());
    assert_eq!(w.e.history_position().0, history.0 + 1);
    assert_eq!(w.doc().active(), 2);
    assert_eq!(w.doc().current().kind, Kind::Paint);
    assert_eq!(w.doc().current().source, None);
    assert!(w.doc().info(0).unwrap().hidden);
    assert_eq!(w.doc().layer_rgba(0).unwrap(), original);
    assert_eq!(w.doc().layer_rgba(2).unwrap(), first);
    assert_eq!(w.doc().rgba(false), first);
    assert!(w.e.undo());
    assert_eq!(w.doc().layer_count(), 2);
    assert!(!w.doc().info(0).unwrap().hidden);
    assert!(w.e.redo());
    stroke(&mut w.e, 3., Tip::Ink, [65.5, 37.], [66.5, 83.]);
    assert!(w.e.select_rect([50, 30, 76, 90], false, Combine::Replace));
    assert!(w.action("cleanup.local", "82").unwrap());
    let mut restored = Engine::decode(&w.doc().encode()).unwrap();
    assert_eq!(restored.doc().layer_count(), 4);
    assert_eq!(restored.doc().layer_rgba(0).unwrap(), original);
    assert_eq!(restored.doc().layer_rgba(1).unwrap(), first);
    assert_eq!(restored.doc().cleanup_index(0), Some(1));
    assert_eq!(restored.doc().cleanup_index(2), Some(3));
    assert_eq!(restored.doc().cleanup_influence(3, 60, 105), Some(0));
    assert!(restored.select(2));
    assert!(!restored.can_remove_selected());
    assert!(restored.select(3));
    assert!(restored.remove_selected_layers());
    assert_eq!(restored.doc().layer_count(), 3);
}

#[test]
fn layered_exchange_bakes_the_visible_choice_once_without_mutating_irsp() {
    let mut e = sketch();
    assert!(e.add_cleanup("Cleanup", false, 166));
    for enabled in [true, false] {
        if !enabled {
            assert!(e.toggle_cleanup());
        }
        let expected = e.doc().rgba(false);
        let master = e.doc().encode();
        for format in [Photoshop::Psd, Photoshop::Psb, Photoshop::Parts] {
            let output = e.doc().photoshop(format).unwrap();
            let read = Engine::decode_photoshop(&output).unwrap();
            assert_eq!(read.doc().layer_count(), 1);
            let actual = read.doc().rgba(false);
            assert!(
                expected == actual,
                "{format:?} mismatch at {:?}",
                expected.iter().zip(&actual).position(|(a, b)| a != b)
            );
        }
        #[cfg(feature = "clip-interop")]
        {
            let read = Engine::decode_clip(e.doc().clip_bytes().unwrap()).unwrap();
            assert_eq!(read.doc().layer_count(), 1);
            let actual = read.doc().rgba(false);
            assert!(
                expected == actual,
                "CLIP mismatch at {:?}",
                expected.iter().zip(&actual).position(|(a, b)| a != b)
            );
        }
        assert_eq!(e.doc().encode(), master);
    }
}

#[test]
fn m26_multiselect_drag_duplicate_group_and_transform_preview_keep_pairs() {
    let mut e = sketch();
    assert!(e.add_cleanup("pass", false, 181));
    assert!(e.add_layer("Blank"));
    assert!(e.select_layer_rows(&[1]));
    assert_eq!(e.target(), Target::Influence);
    assert!(e.order_layers(LayerOrder::Up));
    assert_eq!(e.doc().cleanup_index(1), Some(2));
    assert!(e.drop_selected_layers(2, 0));
    assert_eq!(e.doc().cleanup_index(0), Some(1));
    assert!(e.duplicate_selected());
    assert_eq!(e.doc().cleanup_index(2), Some(3));
    assert_ne!(
        e.doc().info(3).unwrap().source,
        e.doc().info(1).unwrap().source
    );
    assert!(e.undo());
    assert!(e.group_selected("Pair"));
    assert_eq!(e.doc().depth(0), 1);
    assert_eq!(e.doc().depth(1), 1);
    assert!(e.select(0));
    let mut w = Studio::new(e);
    let motion = Transform::translate(128., 0.);
    let mut preview = TransformPreview::new(&w, [0, 0, 384, 192]).unwrap();
    preview.render(motion, true).unwrap();
    assert!(w.e.transform(motion, true));
    let mut actual = vec![0; 384 * 192 * 4];
    w.render(&mut actual, true).unwrap();
    assert!(preview.surface().0 == actual);
}

#[test]
fn cleanup_menu_wired_in_all_languages_and_quick_mask_stays_isolated() {
    let mut w = Studio::new(sketch());
    for lang in [Lang::Zh, Lang::Ja, Lang::En] {
        w.prefs.lang = lang;
        let menus = w.menus();
        for key in ["filter", "layer"] {
            assert!(
                menus
                    .iter()
                    .find(|g| g.key == key)
                    .unwrap()
                    .items
                    .iter()
                    .any(|i| i.key == "menu.cleanup")
            );
        }
    }
    assert!(w.action("sel.quick", "").unwrap());
    assert!(!w.action("cleanup.full", "70").unwrap());
    assert!(!w.action("cleanup.push", "").unwrap());
    assert_eq!(w.doc().layer_count(), 1);
}

#[test]
fn studio_menu_gestures_and_assist_switch() {
    let mut w = Studio::new(sketch());
    for lang in [Lang::En, Lang::Ja, Lang::Zh] {
        w.prefs.lang = lang;
        let menu = w.menus().into_iter().find(|g| g.key == "cleanup").unwrap();
        assert!(
            menu.items
                .iter()
                .any(|i| i.key == "cleanup.full" && i.enabled)
        );
        assert!(
            menu.items
                .iter()
                .any(|i| i.key == "cleanup.local" && !i.enabled)
        );
    }
    w.prefs.assists = false;
    assert!(!w.action("cleanup.full", "80").unwrap());
    assert!(w.action("cleanup.thicken", "").unwrap());
    assert_eq!(w.line_repair(), Some(LineRepair::Thicken));
    let initial = opacity_sum(&w.e);
    assert!(w.begin(Sample::new(63., 40., 1.), false, None));
    w.update(Sample::new(64., 55., 1.));
    assert!(w.finish());
    assert!(opacity_sum(&w.e) > initial);
    w.cancel();
    assert_eq!(w.line_repair(), None);
    w.prefs.assists = true;
    assert!(w.action("cleanup.full", "65").unwrap());
    assert!(w.action("cleanup.erase", "").unwrap());
    assert_eq!(w.e.target(), Target::Influence);
    assert_eq!(w.tool, Tool::Erase);
    assert!(w.action("cleanup.paint", "").unwrap());
    assert_eq!(w.tool, Tool::Ink);
    assert!(w.action("cleanup.strength", "85").unwrap());
    assert!(w.action("cleanup.source", "").unwrap());
    assert_eq!(w.e.target(), Target::Pixels);
    assert!(w.action("cleanup.show", "").unwrap());
    assert!(w.doc().info(1).unwrap().hidden);
    assert_eq!(w.doc().active(), 0);
}
#[test]
fn same_opaque_retrace_is_visible_and_has_no_phantom_undo() {
    let mut e = sketch();
    assert!(e.add_cleanup("pass", false, 255));
    assert!(e.select(0));
    let raw = e.doc().pixel(0, 60, 45);
    let prior = px(&e, 60, 45);
    assert_ne!(raw, prior);
    let history = e.history_position();
    let mut screen = vec![0; 384 * 192 * 4];
    e.render(&mut screen, false);
    let before = screen.clone();
    let b = Brush {
        diameter: 1.,
        ..Brush::default()
    };
    assert!(e.begin(b, Sample::new(60.5, 45.5, 1.)));
    assert_eq!(px(&e, 60, 45), raw);
    e.render(&mut screen, false);
    assert_ne!(screen, before);
    assert!(!e.end());
    e.render(&mut screen, false);
    assert_eq!(screen, before);
    assert_eq!(e.history_position(), history);
    let wide = Brush {
        diameter: 100.,
        ..Brush::default()
    };
    assert!(e.begin(wide, Sample::new(60.5, 45.5, 1.)));
    assert_eq!(px(&e, 60, 45), raw);
    e.cancel();
    assert_eq!(px(&e, 60, 45), prior);
}
#[test]
fn regional_preview_matches_commit_and_source_erase_keeps_guard_in_place() {
    let mut w = Studio::new(sketch());
    assert!(w.action("cleanup.full", "72").unwrap());
    assert!(w.e.select_rect([40, 20, 80, 60], false, Combine::Replace));
    let bytes = w.doc().encode();
    let preview = w.e.cleanup_preview(true).unwrap();
    assert_eq!((preview.width, preview.height), (40, 40));
    assert_eq!(preview.bgra(0, false), preview.bgra(0, true));
    assert_ne!(preview.bgra(255, false), preview.bgra(0, false));
    assert_eq!(bytes, w.doc().encode());
    assert!(w.action("cleanup.local", "0").unwrap());
    assert_eq!(w.doc().layer_count(), 2);
    assert_eq!(w.doc().cleanup_influence(0, 60, 45), Some(0));
    assert_eq!(w.doc().cleanup_influence(0, 60, 90), Some(CLEANUP_NEUTRAL));
    assert!(w.action("cleanup.source", "").unwrap());
    w.e.deselect();
    stroke(&mut w.e, 17., Tip::Eraser, [60., 31.], [60., 49.]);
    assert_eq!(px(&w.e, 60, 40)[3], 0);
    stroke(&mut w.e, 3., Tip::Ink, [60., 31.], [60., 49.]);
    assert_eq!(px(&w.e, 60, 40), w.doc().pixel(0, 60, 40));
    assert_eq!(w.doc().cleanup_influence(0, 60, 40), Some(0));
    assert_eq!(w.doc().cleanup_influence(0, 85, 40), Some(CLEANUP_NEUTRAL));
}

fn stroke(e: &mut Engine, diameter: f32, tip: Tip, start: [f32; 2], end: [f32; 2]) {
    let b = Brush {
        diameter,
        tip,
        ..Brush::default()
    };
    assert!(e.begin(b, Sample::new(start[0], start[1], 1.)));
    e.push(Sample::new(end[0], end[1], 1.));
    assert!(e.end());
}
fn sketch() -> Engine {
    let mut e = Engine::new(384, 192, 1).unwrap();
    for x in [61.5, 63.5, 65.5] {
        stroke(&mut e, 5., Tip::Ink, [x, 15.], [x, 175.]);
    }
    for x in [88.5, 94.5] {
        stroke(&mut e, 3., Tip::Ink, [x, 15.], [x, 175.]);
    }
    e
}
fn px(e: &Engine, x: usize, y: usize) -> Rgba {
    e.doc().eyedropper(x, y, usize::MAX)
}
fn opacity_sum(e: &Engine) -> usize {
    e.doc()
        .rgba(false)
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| p[3] as usize)
        .sum()
}
#[test]
fn readable_preview_and_non_destructive_curve_fit() {
    let mut e = sketch();
    let raw = e.doc().rgba(false);
    let mass = opacity_sum(&e);
    let preview = e.cleanup_preview(false).unwrap();
    assert_ne!(preview.bgra(255, true), preview.bgra(255, false));
    assert_eq!(e.doc().layer_count(), 1);
    assert!(e.add_cleanup("清稿", false, 180));
    assert_eq!(e.doc().current().kind, Kind::Cleanup);
    assert_eq!(e.target(), Target::Influence);
    assert_eq!(e.doc().current().source, Some(e.doc().info(0).unwrap().id));
    assert_eq!(e.doc().layer_rgba(0).unwrap(), raw);
    assert!(opacity_sum(&e) < mass * 9 / 10);
    for y in 0..192 {
        for x in 83..=100 {
            assert_eq!(e.doc().pixel(0, x, y), e.doc().pixel(1, x, y));
        }
    }
    assert_eq!(e.doc().resolved_cleanup().rgba(false), e.doc().rgba(false));
    assert_eq!(e.doc().resolved_cleanup().layer_count(), 1);
    assert!(e.toggle());
    assert_eq!(e.doc().rgba(false), raw);
    assert!(e.toggle());
    assert!(e.set_cleanup_strength(0));
    assert_eq!(e.doc().rgba(false), raw);
    assert!(e.select_uncertain_lines());
    assert_eq!(e.selection().unwrap().sample(88, 48), 255);
}
#[test]
fn local_selection_pressure_brush_storage_undo_and_transform() {
    let mut e = sketch();
    assert!(!e.add_cleanup("局部", true, 180));
    assert!(e.select_rect([40, 20, 80, 155], false, Combine::Replace));
    assert!(e.add_cleanup("局部", true, 145));
    assert_eq!(e.doc().cleanup_influence(0, 60, 30), Some(CLEANUP_NEUTRAL));
    assert_eq!(e.doc().cleanup_influence(0, 60, 165), Some(0));
    let before = px(&e, 60, 48);
    assert!(before[3] < e.doc().pixel(0, 60, 48)[3]);
    assert_eq!(px(&e, 60, 165), e.doc().pixel(0, 60, 165));
    e.deselect();
    let b = Brush {
        tip: Tip::Eraser,
        diameter: 20.,
        ..Brush::default()
    };
    assert!(e.begin(b, Sample::new(60., 48., 1.)));
    assert_eq!(px(&e, 60, 48), e.doc().pixel(0, 60, 48));
    assert!(e.end());
    assert_eq!(e.doc().cleanup_influence(0, 60, 48), Some(0));
    stroke(&mut e, 18., Tip::Ink, [60., 85.], [60., 90.]);
    assert_eq!(e.doc().cleanup_influence(0, 60, 85), Some(255));
    assert!(px(&e, 60, 85)[3] < before[3]);
    let encoded = e.doc().encode();
    let mut e2 = Engine::decode(&encoded).unwrap();
    assert_eq!(e2.doc().rgba(false), e.doc().rgba(false));
    assert_eq!(e2.target(), Target::Influence);
    assert!(e2.set_cleanup_strength(175));
    assert_eq!(px(&e2, 60, 48), e2.doc().pixel(0, 60, 48));
    assert!(e2.select(0));
    assert!(e2.transform(Transform::translate(110., 0.), true));
    assert_eq!(e2.doc().cleanup_influence(0, 170, 48), Some(0));
    assert_eq!(e2.doc().cleanup_influence(0, 170, 85), Some(255));
    assert_eq!(px(&e2, 170, 48), e2.doc().pixel(0, 170, 48));
    assert!(e2.undo());
    assert_eq!(e2.doc().cleanup_influence(0, 60, 85), Some(255));
    assert!(e2.redo());
    assert_eq!(e2.doc().cleanup_influence(0, 170, 85), Some(255));
}
#[test]
fn raw_stroke_preview_superseded_by_commit_or_undo() {
    let mut e = sketch();
    assert!(e.add_cleanup("Cleanup", false, 184));
    stroke(&mut e, 14., Tip::Eraser, [60., 48.], [60., 51.]);
    assert!(e.select(0));
    let mut screen = vec![0; 384 * 192 * 4];
    e.render(&mut screen, false);
    let raw = px(&e, 60, 48);
    let optimized = px(&e, 60, 95);
    stroke(&mut e, 4., Tip::Ink, [275., 30.], [275., 70.]);
    stroke(&mut e, 4., Tip::Ink, [277., 30.], [277., 70.]);
    let after_two = e.doc().rgba(false);
    let d = e.render(&mut screen, false);
    assert!(d <= 4, "{d} dirty tiles");
    let b = Brush {
        diameter: 4.,
        ..Brush::default()
    };
    assert!(e.begin(b, Sample::new(279., 30., 1.)));
    e.push(Sample::new(279., 70., 1.));
    assert_eq!(px(&e, 280, 51), e.doc().pixel(0, 280, 51));
    assert_eq!(px(&e, 60, 95), optimized);
    assert!(e.end());
    assert!(e.undo());
    assert_eq!(e.doc().rgba(false), after_two);
    assert!(e.begin(b, Sample::new(218., 110., 1.)));
    assert!(px(&e, 218, 110)[3] > 0);
    assert!(e.end());
    assert!(!e.redo());
    assert_eq!(px(&e, 280, 51)[3], 0);
    assert_eq!(px(&e, 60, 48), raw);
    assert_eq!(e.doc().cleanup_influence(0, 60, 48), Some(0));
    e.render(&mut screen, false);
    assert_eq!(screen, e.doc().preview(true));
    assert!(e.begin(b, Sample::new(305., 110., 1.)));
    assert!(e.undo());
    assert_eq!(px(&e, 305, 110), [0; 4]);
    assert!(e.clear_layer());
    assert_eq!(opacity_sum(&e), 0);
    assert!(e.undo());
    assert!(px(&e, 218, 110)[3] > 0);
}
#[test]
fn paired_stack_normalization_clipping_and_removal() {
    let mut e = sketch();
    assert!(e.opacity(140));
    let raw = e.doc().rgba(false);
    assert!(e.add_layer("clip"));
    assert!(e.clipping(true));
    assert!(e.fill([100, 120, 160, 255]));
    assert!(e.select(0));
    let clipped = e.doc().rgba(false);
    assert_ne!(clipped, raw);
    assert!(e.add_cleanup("effect", false, 210));
    let display = e.doc().rgba(false);
    assert_ne!(display, clipped);
    assert_eq!(display, e.doc().resolved_cleanup().rgba(false));
    assert!(e.toggle());
    assert_eq!(e.doc().rgba(false), clipped);
    assert!(e.toggle());
    assert!(e.select(0));
    assert!(e.add_layer("next"));
    assert_eq!(e.doc().active(), 2);
    assert_eq!(e.doc().cleanup_index(0), Some(1));
    assert!(e.select(0));
    assert!(e.move_layer(true));
    assert_eq!(e.doc().active(), 1);
    assert_eq!(e.doc().cleanup_index(1), Some(2));
    assert!(e.duplicate());
    let src = e.doc().active();
    assert_eq!(e.doc().cleanup_index(src), Some(src + 1));
    assert_eq!(
        e.doc().info(src + 1).unwrap().source,
        Some(e.doc().current().id)
    );
    assert!(e.group("Ink"));
    assert_eq!(e.doc().depth(src), 1);
    assert_eq!(e.doc().depth(src + 1), 1);
    assert!(e.select(src));
    let count = e.doc().layer_count();
    assert!(e.remove_layer());
    assert_eq!(e.doc().layer_count(), count - 2);
    assert!(e.undo());
    assert!(e.select(src + 1));
    assert!(e.remove_layer());
    assert_eq!(e.doc().layer_count(), count - 1);
}
#[test]
fn imported_raster_and_white_scan_fit_only_existing_ink() {
    for white in [false, true] {
        let mut bytes = vec![if white { 255 } else { 0 }; 128 * 128 * 4];
        for y in 10..118 {
            let x = 60 + (y * 13 % 3);
            for u in x..x + 6 {
                let j = (y * 128 + u) * 4;
                bytes[j..j + 4].copy_from_slice(&[14, 14, 14, 255]);
            }
        }
        let mut e = Engine::from_rgba(128, 128, &bytes).unwrap();
        assert!(e.add_cleanup("Repair", false, 255));
        let out = e.doc().rgba(false);
        assert_ne!(bytes, out);
        for (before, after) in bytes.as_chunks::<4>().0.iter().zip(out.as_chunks::<4>().0) {
            if before[3] == 0 || before[0] == 255 {
                assert_eq!(before, after);
            }
            assert!(after[3] <= before[3]);
            if white {
                assert_eq!(after[3], 255);
            }
        }
    }
}
#[test]
fn trim_intersection_push_and_local_line_width() {
    let mut e = Engine::new(128, 128, 1).unwrap();
    stroke(&mut e, 5., Tip::Ink, [10., 64.5], [116., 64.5]);
    let seed = Sample::new(92.5, 64.5, 1.);
    assert!(!e.repair_line(LineRepair::Trim, &[seed], 14.));
    stroke(&mut e, 5., Tip::Ink, [70.5, 10.], [70.5, 116.]);
    assert!(e.repair_line(LineRepair::Trim, &[seed], 14.));
    assert_eq!(px(&e, 95, 64), [0; 4]);
    assert_eq!(px(&e, 70, 64)[3], 255);
    assert_eq!(px(&e, 70, 33)[3], 255);
    assert_eq!(px(&e, 37, 64)[3], 255);
    let start = Sample::new(35.5, 64.5, 1.);
    let end = Sample::new(35.5, 76.5, 1.);
    assert!(e.repair_line(LineRepair::Push, &[start, end], 30.));
    assert_eq!(px(&e, 35, 76)[3], 255);
    assert_eq!(px(&e, 35, 64)[3], 0);
    assert!(e.undo());
    let before = opacity_sum(&e);
    assert!(e.repair_line(LineRepair::Thicken, &[start], 16.));
    assert!(opacity_sum(&e) > before);
    assert!(e.undo());
    assert!(e.repair_line(LineRepair::Thin, &[start], 16.));
    assert!(opacity_sum(&e) < before);
    assert!(e.lock(true));
    assert!(!e.repair_line(LineRepair::Thin, &[start], 16.));
}
