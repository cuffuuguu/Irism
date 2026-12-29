use irism_core::*;

const TINT: Rgb = [117, 32, 206];

#[test]
fn tuning_preview_and_undo_never_overwrite_raw_strokes() {
    let mut s = Studio::new(cloth());
    assert!(s.action("glaze.add", "").unwrap());
    swipe(&mut s.e, true, 216, TINT);
    let raw = s.doc().glaze_pigment(1, 111, 12);
    let initial = s.doc().rgba(true);
    let bytes = s.doc().encode();
    let tune = GlazeTuning::from_values(&[75, 28, 66]).unwrap();
    let mut preview = GlazePreview::new(&s.e, 256).unwrap();
    let expected = preview.render(Some((tune, 148)));
    assert_ne!(expected, initial);
    assert!(preview.render(None) == initial);
    assert_eq!(s.doc().encode(), bytes);
    assert!(s.e.apply_glaze_settings(tune, 148));
    assert!(s.doc().rgba(true) == expected);
    assert_eq!(s.doc().glaze_pigment(1, 111, 12), raw);
    for x in [15, 80, 157] {
        assert!(gray(s.doc().eyedropper(x, 12, 1)).abs_diff(s.doc().pixel(0, x, 12)[0]) <= 1);
    }
    let loaded = Engine::decode(&s.doc().encode()).unwrap();
    assert_eq!(loaded.doc().glaze_tuning(1), Some(tune));
    assert!(s.e.undo());
    assert_eq!(s.doc().current().opacity, 255);
    assert_eq!(s.doc().glaze_tuning(1), Some(GlazeTuning::default()));
    assert!(s.doc().rgba(true) == initial);
    assert!(s.action("glaze.tune", "-63 72 28").unwrap());
    assert!(s.action("glaze.tune", "360 0 0").is_err());
    assert!(s.action("glaze.reset", "").unwrap());
    assert!(s.doc().rgba(true) == initial);
}

#[test]
fn viewport_moves_raw_colour_across_the_source_and_tracks_the_source_itself() {
    for (layer, sel) in [(1, true), (1, false), (0, true), (0, false)] {
        let mut s = Studio::new(cloth());
        s.e.add_glaze("blue", 1);
        swipe(&mut s.e, false, 194, TINT);
        s.e.select(layer);
        if sel {
            s.e.select_rect([13, 5, 48, 20], false, Combine::Replace);
        }
        let original = s.doc().encode();
        let mut preview = TransformPreview::new(&s, [12, 1, 187, 22]).unwrap();
        preview
            .render(Transform::translate(220., 0.), true)
            .unwrap();
        let tr = Transform::translate(89., 0.);
        preview.render(tr, true).unwrap();
        assert_eq!(s.doc().encode(), original);
        assert!(s.e.transform(tr, true));
        let mut rendered = vec![0; 192 * 24 * 4];
        s.render(&mut rendered, true).unwrap();
        for y in 1..22 {
            for x in 12..187 {
                let j = (y * 192 + x) * 4;
                assert_eq!(
                    preview.bgra(x, y),
                    Some(u32::from_le_bytes(rendered[j..j + 4].try_into().unwrap())),
                    "layer {layer}, selection {sel}, ({x}, {y})"
                );
            }
        }
    }
}

#[test]
fn real_adjustment_layers_above_are_excluded_but_inside_a_source_folder_are_live() {
    let mut e = cloth();
    e.add_layer("stroke");
    e.add_tone_layer(ToneAdjustment::Curves([0, 120, 180, 220, 255]), Lang::En);
    let tone = e.doc().current().id;
    assert!(!e.add_glaze("invalid", tone));
    e.select(1);
    swipe(&mut e, false, 255, TINT);
    assert_eq!(gray(e.doc().pixel(1, 111, 12)), 123);
    let mut e = cloth();
    e.group("folds");
    let group = e.doc().current().id;
    e.add_glaze("glaze", group);
    e.fill([95, 11, 151, 255]);
    e.select(0);
    assert!(e.add_tone_layer(ToneAdjustment::Invert, Lang::En));
    assert_eq!(gray(e.doc().pixel(3, 17, 12)), 50);
    let mut preview = TonePreview::new(&e, ToneAdjustment::Invert, true, 256).unwrap();
    let expected = preview.render(Some(ToneAdjustment::Greyscale));
    assert!(e.edit_tone_layer(ToneAdjustment::Greyscale));
    assert!(e.doc().rgba(true) == expected);
    assert_eq!(gray(e.doc().pixel(3, 17, 12)), 205);
    e.select(2);
    assert!(e.ungroup());
    assert!(e.doc().glaze_missing(2));
    assert_eq!(gray(e.doc().pixel(2, 17, 12)), 205);
}
fn gray(c: Rgba) -> u8 {
    grey([c[0], c[1], c[2]])
}
fn cloth() -> Engine {
    let mut bytes = Vec::with_capacity(192 * 24 * 4);
    for _ in 0..24 {
        for v in [205, 123, 47] {
            bytes.extend([v, v, v, 255].repeat(64));
        }
    }
    Engine::from_rgba(192, 24, &bytes).unwrap()
}
fn dab(e: &mut Engine, x: f32, color: Rgb, tip: Tip) {
    assert!(e.begin(
        Brush {
            tip,
            diameter: 9.,
            rgb: color,
            opacity: 255
        },
        Sample::new(x, 12., 1.)
    ));
    assert!(e.end());
}
fn swipe(e: &mut Engine, reverse: bool, opacity: u8, color: Rgb) {
    let (a, b) = if reverse { (184., 8.) } else { (8., 184.) };
    assert!(e.begin_with(
        Brush {
            opacity,
            diameter: 12.,
            rgb: color,
            ..Brush::default()
        },
        Dynamics::preset(Nib::Glaze),
        Sample::new(a, 12., 1.)
    ));
    e.push(Sample::new(b, 12., 1.));
    assert!(e.end());
}

#[test]
fn partial_glaze_preserves_value_in_both_directions_and_excludes_effects() {
    for opacity in [39, 128, 221, 255] {
        for reverse in [true, false] {
            let mut e = cloth();
            assert!(e.add_layer("guide"));
            e.fill([12, 16, 199, 255]);
            e.role(Role::Guide);
            e.add_layer("stroke");
            e.add_layer("mist");
            e.fill([255, 255, 255, 150]);
            e.add_layer("light");
            e.fill([200, 243, 255, 135]);
            e.blend(Blend::Screen);
            e.select(2);
            let mut plain = Engine::decode(&e.doc().encode()).unwrap();
            for i in [3, 4] {
                plain.select(i);
                plain.toggle();
            }
            plain.select(2);
            swipe(&mut plain, reverse, opacity, TINT);
            swipe(&mut e, reverse, opacity, TINT);
            assert_eq!(e.doc().layer_rgba(2), plain.doc().layer_rgba(2));
            let pixels = plain.doc().rgba(false);
            for y in 0..24 {
                for x in 0..192 {
                    let j = (y * 192 + x) * 4;
                    let c = pixels[j..j + 4].try_into().unwrap();
                    let base = e.doc().pixel(0, x, y);
                    assert!(
                        gray(c).abs_diff(base[0]) <= 1,
                        "{opacity} {reverse} {x} {y} {base:?} {c:?}"
                    );
                    if y == 0 || x == 0 {
                        assert_eq!(c, base);
                    }
                    if y == 12 && (12..180).contains(&x) {
                        assert!(c[2] > c[1]);
                    }
                }
            }
        }
    }
}

#[test]
fn saturated_bases_opaque_and_transparent_targets() {
    for bg in [
        [255, 0, 0],
        [0, 255, 0],
        [0, 0, 255],
        [255, 255, 0],
        [0, 255, 255],
        [89, 0, 147],
    ] {
        for on_base in [true, false] {
            let mut e = Engine::new(192, 24, 1).unwrap();
            e.fill([bg[0], bg[1], bg[2], 255]);
            if !on_base {
                e.add_layer("ink");
            }
            swipe(&mut e, true, 127, bg.map(|v| 255 - v));
            let raster = e.doc().rgba(false);
            for p in raster.as_chunks::<4>().0 {
                assert!(gray(*p).abs_diff(grey(bg)) <= 1, "{bg:?} to {p:?}");
            }
        }
    }
}

#[test]
fn linked_pigment_survives_source_strokes_cancel_and_undo_and_only_one_tile_repaints() {
    let mut e = cloth();
    assert!(e.add_glaze("cool", 1));
    assert!(e.begin(
        Brush {
            rgb: TINT,
            ..Brush::default()
        },
        Sample::new(12., 12., 1.)
    ));
    assert_eq!(e.doc().glaze_pigment(1, 12, 12).unwrap()[..3], TINT);
    assert_eq!(gray(e.doc().pixel(1, 12, 12)), 205);
    e.cancel();
    assert_eq!(e.doc().pixel(1, 12, 12), [0; 4]);
    assert_eq!(e.doc().glaze_pigment(1, 12, 12), Some([0; 4]));
    swipe(&mut e, false, 255, TINT);
    let before = e.doc().layer_rgba(1);
    let raw = e.doc().glaze_pigment(1, 91, 12);
    let mut rendered = vec![0; 192 * 24 * 4];
    assert_eq!(e.render(&mut rendered, false), 3);
    e.select(0);
    assert!(e.begin(
        Brush {
            rgb: [16; 3],
            ..Brush::default()
        },
        Sample::new(91., 12., 1.)
    ));
    assert_eq!(e.doc().layer_rgba(1), before);
    e.render(&mut rendered, false);
    assert!(e.end());
    assert_eq!(e.render(&mut rendered, false), 1);
    assert_eq!(rendered, e.doc().rgba(true));
    assert_eq!(e.doc().glaze_pigment(1, 91, 12), raw);
    assert_eq!(gray(e.doc().pixel(1, 91, 12)), 16);
    assert_eq!(gray(e.doc().pixel(1, 123, 12)), 123);
    let after = e.doc().layer_rgba(1);
    assert!(e.undo());
    assert_eq!(e.doc().layer_rgba(1), before);
    assert!(e.redo());
    assert_eq!(e.doc().layer_rgba(1), after);
    e.select(1);
    dab(&mut e, 91., [0; 3], Tip::Eraser);
    assert_eq!(e.doc().glaze_pigment(1, 91, 12), Some([0; 4]));
    e.select(0);
    dab(&mut e, 91., [111; 3], Tip::Ink);
    assert_eq!(e.doc().pixel(1, 91, 12), [0; 4]);
}

#[test]
fn missing_link_freezes_and_reconnects_after_native_roundtrip() {
    let mut e = cloth();
    assert!(e.add_glaze("涼", 1));
    assert!(e.fill([167, 32, 206, 255]));
    let id = e.doc().current().id;
    let frozen = e.doc().layer_rgba(1);
    e.select(0);
    assert!(e.remove_layer());
    assert!(e.doc().glaze_missing(0));
    assert_eq!(e.doc().layer_rgba(0), frozen);
    assert!(!e.fill([22; 4]));
    assert!(!e.begin(Brush::default(), Sample::new(4., 3., 1.)));
    assert!(e.undo());
    assert_eq!(e.doc().glaze_source(1), Some(0));
    assert!(e.redo());
    let bytes = e.doc().encode();
    let mut e = Engine::decode(&bytes).unwrap();
    assert_eq!(bytes, e.doc().encode());
    assert_eq!(e.doc().layer_rgba(0), frozen);
    assert!(e.add_layer("new"));
    let new = e.doc().current().id;
    e.fill([80, 80, 80, 255]);
    assert!(e.move_layer(false));
    e.select(e.doc().find(id).unwrap());
    assert!(e.doc().glaze_missing(1));
    assert!(e.set_glaze_source(new));
    assert_eq!(gray(e.doc().pixel(1, 4, 4)), 80);
    assert_eq!(e.doc().glaze_pigment(1, 4, 4), Some([167, 32, 206, 255]));
    let linked = e.doc().rgba(false);
    assert!(e.bake_glaze());
    assert_eq!(e.doc().current().kind, Kind::Paint);
    assert_eq!(linked, e.doc().rgba(false));
    assert_eq!(e.doc().glaze_pigment(1, 4, 4), None);
    e.undo();
    assert_eq!(e.doc().current().source, Some(new));
}

#[test]
fn group_sources_cycles_reorder_clipping_and_helper_exclusion() {
    let mut e = cloth();
    assert!(e.group("folder"));
    let g = e.doc().current().id;
    assert!(e.add_glaze("glaze", g));
    let first = e.doc().current().id;
    assert!(e.fill([126, 32, 142, 255]));
    assert!(!e.move_into(g));
    assert!(!e.set_glaze_source(first));
    assert!(e.add_glaze("second", first));
    let second = e.doc().current().id;
    e.fill([14, 154, 28, 255]);
    e.select(2);
    assert!(!e.set_glaze_source(second));
    assert!(e.move_layer(true));
    e.select(1);
    assert!(e.add_layer("guide"));
    e.role(Role::Reference);
    e.fill([0, 0, 0, 255]);
    let guide = e.doc().current().id;
    e.select(e.doc().find(first).unwrap());
    assert!(!e.set_glaze_source(guide));
    e.select(0);
    dab(&mut e, 72., [203; 3], Tip::Ink);
    for id in [first, second] {
        let i = e.doc().find(id).unwrap();
        assert_eq!(gray(e.doc().pixel(i, 72, 12)), 203);
        assert_eq!(gray(e.doc().pixel(i, 109, 12)), 123);
    }
    assert!(e.add_mask(true));
    assert_eq!(e.doc().pixel(e.doc().find(first).unwrap(), 72, 12), [0; 4]);
    assert!(e.mask_enabled(false));
    assert_eq!(
        gray(e.doc().pixel(e.doc().find(first).unwrap(), 72, 12)),
        203
    );
}

#[test]
fn duplicated_folder_remaps_links_and_transforms_pigment() {
    let mut e = cloth();
    e.group("compound");
    e.select(0);
    e.add_glaze("tint", 1);
    dab(&mut e, 42., TINT, Tip::Ink);
    e.select(2);
    assert!(e.duplicate());
    assert_eq!(e.doc().glaze_source(4), Some(3));
    assert_eq!(e.doc().glaze_source(1), Some(0));
    assert!(e.transform(Transform::translate(48., 0.), true));
    assert_eq!(e.doc().glaze_pigment(4, 90, 12).unwrap()[..3], TINT);
    assert_eq!(gray(e.doc().pixel(4, 90, 12)), 205);
    assert_eq!(e.doc().pixel(1, 90, 12), [0; 4]);
    e.select(4);
    assert!(e.select_rect([80, 1, 98, 22], false, Combine::Replace));
    assert!(e.transform(Transform::translate(54., 0.), true));
    assert_eq!(gray(e.doc().pixel(4, 144, 12)), 123);
    assert_eq!(e.doc().pixel(4, 90, 12), [0; 4]);
    e.deselect();
    assert!(e.resize_canvas(228, 38, 6, 3));
    assert_eq!(e.doc().glaze_pigment(4, 150, 15).unwrap()[..3], TINT);
    assert!(e.resample(456, 76, true));
    assert_eq!(e.doc().glaze_pigment(4, 300, 30).unwrap()[..3], TINT);
    assert!(e.clear_layer());
    assert_eq!(e.doc().pixel(4, 300, 30), [0; 4]);
}

#[test]
fn raw_tint_can_wait_for_paint_on_a_transparent_source() {
    let mut e = Engine::new(100, 30, 1).unwrap();
    e.add_glaze("hidden", 1);
    dab(&mut e, 44., TINT, Tip::Ink);
    assert_eq!(e.doc().pixel(1, 44, 12), [0; 4]);
    assert_eq!(e.doc().glaze_pigment(1, 44, 12).unwrap()[..3], TINT);
    e.select(0);
    dab(&mut e, 44., [61; 3], Tip::Ink);
    assert_eq!(gray(e.doc().pixel(1, 44, 12)), 61);
    e.clear_layer();
    assert_eq!(e.doc().pixel(1, 44, 12), [0; 4]);
    e.select(1);
    assert!(e.clear_layer());
    assert_eq!(e.doc().glaze_pigment(1, 44, 12), Some([0; 4]));
}

#[test]
fn native_keeps_raw_edits_and_layered_exports_contain_resolved_appearance() {
    let mut e = cloth();
    e.add_glaze("藏色", 1);
    swipe(&mut e, false, 129, TINT);
    let bytes = e.doc().encode();
    let mut fresh = Engine::decode(&bytes).unwrap();
    assert_eq!(fresh.doc().encode(), bytes);
    assert_eq!(fresh.doc().glaze_pigment(1, 28, 12).unwrap()[..3], TINT);
    for x in [18, 70, 166] {
        let c = e.doc().eyedropper(x, 12, 1);
        assert!(gray(c).abs_diff(e.doc().pixel(0, x, 12)[0]) <= 1);
    }
    let expected = e.doc().rgba(false);
    let psd = Engine::decode_photoshop(&e.doc().photoshop(Photoshop::Psd).unwrap()).unwrap();
    #[cfg(feature = "clip-interop")]
    let clip = Engine::decode_clip(e.doc().clip_bytes().unwrap()).unwrap();
    for result in [
        psd,
        #[cfg(feature = "clip-interop")]
        clip,
    ] {
        assert_eq!(result.doc().layer_count(), 2);
        assert_eq!(result.doc().current().kind, Kind::Paint);
        assert_eq!(result.doc().rgba(false), expected);
    }
    assert_eq!(e.doc().encode(), bytes);
    fresh.select(0);
    dab(&mut fresh, 28., [23; 3], Tip::Ink);
    assert_eq!(gray(fresh.doc().eyedropper(28, 12, 1)), 23);
}

#[test]
fn menu_reconnect_and_picker_anchor_are_stable() {
    let mut s = Studio::new(cloth());
    s.color([107; 3]);
    assert!(s.action("color.lock", "").unwrap());
    for n in 0..720 {
        s.color(hsv_rgb(n as f32, 0.96, 0.93));
        assert!(grey(s.brush.rgb).abs_diff(107) <= 1);
    }
    s.action("color.lock", "").unwrap();
    s.color(TINT);
    assert_eq!(s.brush.rgb, TINT);
    assert!(s.action("glaze.add", "").unwrap());
    s.e.fill([90, 120, 200, 255]);
    s.e.select(0);
    assert!(s.action("layer.remove", "").unwrap());
    assert_eq!(s.status, s.glaze_warning());
    s.e.add_layer("red");
    let source = s.doc().current().id;
    s.e.select(0);
    for lang in [Lang::Ja, Lang::Zh, Lang::En] {
        s.prefs.lang = lang;
        let m = s.glaze_menu();
        assert!(
            m.items
                .iter()
                .any(|item| item.key == format!("glaze.source.{source}") && item.enabled)
        );
    }
    assert!(s.action(&format!("glaze.source.{source}"), "").unwrap());
    assert!(s.status.is_empty());
}

#[test]
fn translucent_masks_and_clipped_runs_keep_their_original_controls() {
    let mut e = Engine::new(128, 24, 1).unwrap();
    let bg = [7, 240, 47, 255];
    e.fill(bg);
    e.add_layer("clipped");
    e.clipping(true);
    e.select(0);
    e.add_glaze("blue", 1);
    assert_eq!(e.doc().active(), 2);
    assert!(e.doc().info(1).unwrap().clip);
    assert!(e.fill([3, 5, 253, 255]));
    let original = e.doc().layer_rgba(2);
    assert!(e.add_mask(false));
    assert!(e.fill([114, 114, 114, 255]));
    assert_eq!(e.doc().mask_at(2, 12, 12), 114);
    assert_eq!(e.doc().pixel(2, 12, 12)[3], 255);
    for opacity in [255, 144, 31] {
        e.opacity(opacity);
        let result = e.doc().eyedropper(12, 12, 2);
        assert!(gray(result).abs_diff(gray(bg)) <= 1, "{opacity} {result:?}");
    }
    e.opacity(255);
    e.mask_enabled(false);
    assert_eq!(original, e.doc().layer_rgba(2));
}

#[test]
fn icc_value_and_conversion_follow_native_profile_across_pages() {
    fn y(space: RgbSpace, rgb: Rgb) -> f32 {
        let profile = moxcms::ColorProfile::new_from_slice(&space.icc().unwrap()).unwrap();
        let colorants = profile
            .transform_matrix(&moxcms::ColorProfile::new_srgb())
            .v;
        let linear = profile.red_trc.unwrap().make_linear_evaluator().unwrap();
        let rgb = rgb.map(|v| linear.evaluate_value(v as f32 / 255.) as f64);
        let [r, g, b] = colorants.map(|row| row[0] * rgb[0] + row[1] * rgb[1] + row[2] * rgb[2]);
        (r * 0.2126 + g * 0.7152 + b * 0.0722) as f32
    }
    let mut e = cloth();
    e.add_glaze("色", 1);
    e.fill([150, 35, 215, 255]);
    e.add_page(true);
    for space in [RgbSpace::P3, RgbSpace::Adobe, RgbSpace::Srgb] {
        e.working_space(space, true).unwrap();
        for i in 0..2 {
            e.switch_page(i);
            let p = e.doc();
            let tint = p.glaze_pigment(1, 42, 12).unwrap()[..3].try_into().unwrap();
            let src = p.pixel(0, 42, 12)[..3].try_into().unwrap();
            let result = p.glaze_color(tint, src);
            assert_eq!(p.pixel(1, 42, 12)[..3], result);
            assert!(
                (y(space, result) - y(space, src)).abs() < 0.005,
                "{space:?} {result:?} {src:?} y {} vs {} default {:?}",
                y(space, result),
                y(space, src),
                hold_value(tint, src)
            );
            for base in [[80, 200, 9], [91, 0, 205], [210, 34, 74]] {
                let c = p.glaze_color([18, 48, 250], base);
                assert!(
                    (y(space, c) - y(space, base)).abs() < 0.005,
                    "{space:?} {c:?} {base:?}"
                );
            }
        }
    }
}
