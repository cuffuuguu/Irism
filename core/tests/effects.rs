use irism_core::*;
use std::sync::atomic::AtomicBool;

fn ramp() -> Studio {
    let mut e = Engine::new(137, 91, 1).unwrap();
    assert!(e.gradient(
        [0., 0.],
        [137., 91.],
        [249, 100, 230, 210],
        [22, 245, 90, 43],
        false
    ));
    assert!(e.select_rect([32, 12, 74, 60], true, Combine::Replace));
    assert!(e.fill([219, 82, 54, 255]));
    e.deselect();
    Studio::new(e)
}

#[test]
fn groups_localization_commands_and_preview_match_undoable_output() {
    let mut s = ramp();
    let source = s.doc().layer_rgba(0);
    let before = s.e.history_position().0;
    let mut menu_ids = vec![];
    for lang in [Lang::Zh, Lang::Ja, Lang::En] {
        s.prefs.lang = lang;
        let menus = s.menus();
        let top = menus.iter().find(|m| m.key == "filter").unwrap();
        assert_eq!(top.items.len(), 8);
        assert_eq!(top.items[2].key, "menu.cleanup");
        assert!(top.items[2].divider);
        let mut ids = vec![];
        for item in &top.items {
            if item.key == "menu.cleanup" {
                continue;
            }
            let key = item.key.strip_prefix("menu.").unwrap();
            let sub = menus.iter().find(|m| m.key == key).unwrap();
            assert_eq!(item.title, sub.title);
            for effect in &sub.items {
                if effect.key.starts_with("fx.") {
                    let panel = FilterPanel::lookup(&effect.key, lang).unwrap();
                    assert!(
                        panel
                            .controls
                            .iter()
                            .all(|p| !p.label.is_empty() && (p.min..=p.max).contains(&p.initial))
                    );
                    assert_eq!(effect.value.as_deref(), Some(panel.defaults().as_str()));
                    ids.push(effect.key.clone());
                }
            }
        }
        if menu_ids.is_empty() {
            menu_ids = ids
        } else {
            assert_eq!(menu_ids, ids);
        }
    }
    assert_eq!(menu_ids.len(), 18);
    for id in menu_ids {
        let ver = s.doc().version();
        let args = s.prompt_value(&id);
        let result = s
            .filter_job(&id, &args)
            .unwrap()
            .unwrap()
            .run()
            .unwrap_or_else(|| panic!("{id}"));
        let image = result.preview().doc().rgba(false);
        assert!(s.doc().rgba(false) != image, "{id}");
        assert_eq!(s.doc().version(), ver);
        assert!(s.doc().layer_rgba(0) == source);
        assert_eq!(s.e.history_position().0, before);
        assert!(s.action(&id, &args).unwrap(), "{id}");
        assert_eq!(s.e.history_position().0, before + 1);
        assert!(s.doc().rgba(false) == image, "{id}");
        assert!(s.e.undo());
        assert!(s.doc().layer_rgba(0) == source);
        assert!(s.e.redo());
        assert!(s.doc().rgba(false) == image);
        assert!(s.e.undo());
    }
}

#[test]
fn transparent_motion_crosses_tile_boundary_without_a_dark_fringe() {
    let mut e = Engine::new(131, 3, 1).unwrap();
    e.select_rect([63, 0, 64, 3], false, Combine::Replace);
    e.fill([224, 130, 41, 192]);
    e.deselect();
    let mut s = Studio::new(e);
    assert!(s.action("fx.motion", "4 0 50").unwrap());
    assert_eq!(s.doc().pixel(0, 65, 1), [224, 130, 41, 19]);
    assert_eq!(s.doc().pixel(0, 63, 1), [224, 130, 41, 115]);
    assert_eq!(s.doc().pixel(0, 66, 1), [0; 4]);
    assert!(s.e.undo());
    assert!(s.e.alpha_lock(true));
    assert!(!s.action("fx.motion", "4 0 50").unwrap());
    assert_eq!(s.doc().pixel(0, 64, 1), [0; 4]);
    assert_eq!(s.doc().pixel(0, 63, 1), [224, 130, 41, 192]);
}

#[test]
fn feathered_selection_blends_only_the_selected_pixels() {
    let mut s = ramp();
    s.e.select_rect([24, 10, 100, 70], true, Combine::Replace);
    s.e.feather(4);
    let selection = s.e.selection().unwrap().clone();
    let mut sample_found = false;
    let orig = s.doc().clone();
    assert!(s.action("fx.posterize", "2 100").unwrap());
    for y in 0..91 {
        for x in 0..137 {
            let m = selection.sample(x, y) as u32;
            sample_found |= m > 0 && m < 255;
            let p = orig.pixel(0, x, y);
            let q = s.doc().pixel(0, x, y);
            for j in 0..3 {
                let goal = if p[j] >= 128 { 255 } else { 0 };
                assert_eq!(
                    q[j] as u32,
                    (p[j] as u32 * (255 - m) + goal * m + 127) / 255
                );
            }
            assert_eq!(q[3], p[3]);
        }
    }
    assert!(sample_found);
    assert_eq!(s.e.selection(), Some(&selection));
}

#[test]
fn mosaic_samples_across_tile_and_selection_edges_in_premultiplied_alpha() {
    let mut e = Engine::new(70, 2, 1).unwrap();
    e.select_rect([63, 0, 64, 2], false, Combine::Replace);
    e.fill([240, 50, 20, 255]);
    e.select_rect([64, 0, 70, 2], false, Combine::Replace);
    let mut s = Studio::new(e);
    assert!(s.action("fx.mosaic", "10").unwrap());
    assert_eq!(s.doc().pixel(0, 69, 1), [240, 50, 20, 26]);
    assert_eq!(s.doc().pixel(0, 63, 1), [240, 50, 20, 255]);
    assert_eq!(s.doc().pixel(0, 62, 1), [0; 4]);
}

#[test]
fn invalid_cancelled_stale_locked_mask_and_noop_do_not_commit() {
    let mut s = ramp();
    let before = s.doc().encode();
    for arg in [
        "NaN",
        "3.7",
        "0",
        "18",
        "3 50",
        "3 50 -1",
        "3 50 2 101",
        "3 50 2 0 9",
    ] {
        assert!(s.action("fx.unsharp", arg).is_err(), "{arg}");
    }
    assert!(!s.action("fx.unsharp", "3 50 2 0").unwrap());
    let job = || s.filter_job("fx.silver", "").unwrap().unwrap();
    assert!(job().run_cancellable(&AtomicBool::new(true)).is_none());
    let pending = job().run().unwrap();
    let outdated = job().run().unwrap();
    s.e.select_rect([1, 3, 45, 65], false, Combine::Replace);
    assert!(!pending.commit(&mut s.e));
    s.e.deselect();
    assert_eq!(s.doc().encode(), before);
    s.e.lock(true);
    assert!(!s.action("fx.grain", "").unwrap());
    s.e.lock(false);
    assert!(!outdated.commit(&mut s.e));
    s.e.add_mask(false);
    assert!(s.e.set_target(Target::Mask));
    assert!(!s.action("fx.dots", "").unwrap());
}

#[test]
fn antialiasing_noise_and_effect_limits() {
    let mut s = Studio::new(Engine::new(96, 64, 1).unwrap());
    s.e.fill([125, 125, 125, 255]);
    assert!(s.action("fx.dots", "8 37").unwrap());
    let values = s.doc().layer_rgba(0).unwrap();
    let shades: Vec<_> = values.as_chunks::<4>().0.iter().map(|p| p[0]).collect();
    assert!(shades.iter().any(|v| (1..255).contains(v)));
    let average = shades.iter().map(|v| *v as usize).sum::<usize>() / shades.len();
    assert!((120..=130).contains(&average), "{average}");
    s.e.undo();
    for id in [
        "fx.unsharp",
        "fx.mosaic",
        "fx.swirl",
        "fx.motion",
        "fx.wave",
        "fx.surface",
        "fx.chroma",
    ] {
        let c = FilterPanel::lookup(id, Lang::En).unwrap().controls;
        let values = c
            .iter()
            .map(|v| v.max.to_string())
            .collect::<Vec<_>>()
            .join(" ");
        let _ = s.action(id, &values).unwrap();
    }
}

#[test]
fn selective_blur_preserves_sharp_edges_and_smooths_small_changes() {
    let mut e = Engine::new(16, 8, 1).unwrap();
    e.fill([40, 40, 40, 255]);
    e.select_rect([8, 0, 16, 8], false, Combine::Replace);
    e.fill([235, 235, 235, 255]);
    e.select_rect([6, 3, 7, 4], false, Combine::Replace);
    e.fill([46, 46, 46, 255]);
    e.deselect();
    let mut s = Studio::new(e);
    assert!(s.action("fx.surface", "3 20").unwrap());
    assert!(s.doc().pixel(0, 6, 3)[0] < 43);
    assert!(s.doc().pixel(0, 7, 3)[0] < 43);
    assert_eq!(s.doc().pixel(0, 8, 3)[0], 235);
}

#[test]
fn parallel_tiles_match_serial_crops_for_neighbourhood_filters() {
    let mut e = Engine::new(207, 160, 1).unwrap();
    e.gradient(
        [0., 0.],
        [207., 160.],
        [1, 45, 190, 50],
        [250, 240, 150, 241],
        false,
    );
    e.select_rect([18, 24, 144, 139], true, Combine::Replace);
    e.fill([250, 40, 130, 255]);
    e.deselect();
    let mut s = Studio::new(e);
    for id in [
        "fx.surface",
        "fx.motion",
        "fx.dots",
        "fx.unsharp",
        "fx.mosaic",
        "fx.chroma",
    ] {
        let full = s
            .filter_job(id, "")
            .unwrap()
            .unwrap()
            .run()
            .unwrap()
            .preview();
        s.e.select_rect([56, 53, 127, 129], false, Combine::Replace);
        let crop = s
            .filter_job(id, "")
            .unwrap()
            .unwrap()
            .run()
            .unwrap()
            .preview();
        for y in 53..129 {
            for x in 56..127 {
                assert_eq!(
                    full.doc().pixel(0, x, y),
                    crop.doc().pixel(0, x, y),
                    "{id} {x} {y}"
                );
            }
        }
        s.e.deselect();
    }
}

#[test]
fn white_scan_to_alpha_retains_coloured_ink_and_smooth_edges() {
    let mut e = Engine::new(5, 1, 1).unwrap();
    for (i, p) in [
        [255; 4],
        [0, 0, 0, 255],
        [128, 128, 128, 255],
        [95, 173, 231, 255],
        [245, 245, 245, 127],
    ]
    .into_iter()
    .enumerate()
    {
        e.select_rect([i as i32, 0, i as i32 + 1, 1], false, Combine::Replace);
        e.fill(p);
    }
    e.deselect();
    let mut s = Studio::new(e);
    let original = s.doc().rgba(true);
    assert!(s.action("fx.white_alpha", "").unwrap());
    assert_eq!(s.doc().pixel(0, 0, 0), [0; 4]);
    assert_eq!(s.doc().pixel(0, 1, 0), [0, 0, 0, 255]);
    assert_eq!(s.doc().pixel(0, 2, 0), [0, 0, 0, 127]);
    assert_eq!(s.doc().pixel(0, 3, 0)[3], 160);
    assert_eq!(s.doc().pixel(0, 4, 0)[3], 5);
    assert_eq!(s.doc().rgba(true), original);
    assert!(s.e.undo());
    assert!(s.action("fx.white_alpha", "245 100").unwrap());
    assert_eq!(s.doc().pixel(0, 4, 0), [0; 4]);
    s.e.undo();
    s.e.alpha_lock(true);
    assert!(s.action("fx.white_alpha", "").is_err());
    assert_eq!(s.doc().rgba(true), original);
}
