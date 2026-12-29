use irism_core::*;

fn studio() -> Studio {
    Studio::new(new_canvas("1200 1600 254").unwrap())
}

#[test]
fn menu_tree_shortcuts_and_languages_match() {
    let mut s = studio();
    for (key, id) in [
        ("CTRL+NUM+", "view.in"),
        ("CTRL+NUM-", "view.out"),
        ("CTRL+ALT+0", "view.actual"),
        ("CTRL+0", "view.fit"),
        ("CTRL+`", "view.center"),
        ("CTRL+R", "view.rulers"),
        ("CTRL+1", "view.actual"),
        ("+", "view.in"),
        ("-", "view.out"),
    ] {
        assert_eq!(s.prefs.shortcut(key).as_deref(), Some(id))
    }
    for lang in [Lang::Zh, Lang::Ja, Lang::En] {
        s.prefs.lang = lang;
        let groups = s.menus();
        let menu = |key: &str| groups.iter().find(|m| m.key == key).unwrap();
        for item in &menu("view").items {
            if let Some(sub) = item.key.strip_prefix("menu.") {
                assert!(!menu(sub).items.is_empty())
            }
        }
        assert_eq!(menu("view.quick").items.len(), QUICK_COMMANDS.len() + 1);
        assert!(
            menu("view.profile")
                .items
                .iter()
                .any(|i| i.key == "view.proof")
        );
        assert!(
            menu("view.profile")
                .items
                .iter()
                .any(|i| i.key == "file.proof")
        );
        for (key, hotkey) in [
            ("view.in", "Ctrl+Num+"),
            ("view.actual", "Ctrl+Alt+0"),
            ("view.rulers", "Ctrl+R"),
        ] {
            let item = menu("view").items.iter().find(|i| i.key == key).unwrap();
            assert_eq!(item.shortcut, hotkey)
        }
    }
    s.action("key.view.rulers", "Ctrl+Shift+R").unwrap();
    assert!(s.prefs.shortcut("CTRL+R").is_none());
    assert_eq!(
        s.prefs.shortcut("CTRL+SHIFT+R").as_deref(),
        Some("view.rulers")
    );
    s.action("key.view.in", "Ctrl+Num+").unwrap();
    s.action("key.view.center", "Ctrl+`").unwrap();
}

#[test]
fn settings_persist_locally_without_editing_the_image_or_history() {
    let mut s = studio();
    let before = s.doc().encode();
    let undo = s.e.history_position();
    for (key, arg) in [
        ("view.screen_dpi", "144"),
        ("view.rulers", ""),
        ("view.scrollbars", ""),
        ("view.border", ""),
        ("view.quick.3", ""),
        ("view.launcher", ""),
        ("view.left90", ""),
        ("view.flip", ""),
        ("view.flip_y", ""),
        ("view.trim_settings", "4 12 6"),
        ("view.safety", ""),
        ("view.webtoon_settings", "1080 1920"),
        ("view.guide_x", "300"),
        ("view.grid_spacing", "80 4"),
        ("view.origin_center", ""),
        ("view.checkers", ""),
    ] {
        assert!(s.action(key, arg).unwrap())
    }
    assert_eq!(s.view.origin, [600., 800.]);
    assert_eq!(s.frame_insets(), [40., 160., 100.]);
    assert_eq!(s.view.webtoon_size, [1080, 1920]);
    assert!(s.view.mirror_y && s.mirror_x && s.angle == -90.);
    s.action("view.reset", "").unwrap();
    assert!(!s.view.mirror_y && !s.mirror_x && s.angle == 0.);
    let mut screen = vec![0; 1200 * 1600 * 4];
    s.render(&mut screen, true).unwrap();
    assert_ne!(&screen[0..3], &[255; 3]);
    assert_eq!(before, s.doc().encode());
    assert_eq!(undo, s.e.history_position());
    let p = Preferences::parse(&s.settings_bytes()).unwrap();
    assert_eq!(p.view.screen_dpi, 144.);
    assert!(p.view.rulers && !p.view.scrollbars);
    assert!(!p.view.launcher && !p.view.buttons[3] && !p.view.border);
    assert_eq!(p.view.grid_step(1.), (20., 4));
    s.install(new_canvas("300 300 300").unwrap());
    assert!(s.view.guides.is_empty() && !s.view.trim && !s.view.webtoon);
    assert_eq!(s.prefs.view.screen_dpi, 144.);
}

#[test]
fn snaps_use_visible_targets_and_logical_screen_tolerance() {
    let mut s = studio();
    s.action("view.grid_spacing", "100 4").unwrap();
    s.action("view.origin", "10 5").unwrap();
    let p = [38., 39.];
    assert_eq!(s.snap_position(p, 1.), p);
    s.action("view.snap_grid", "").unwrap();
    assert_eq!(s.snap_position(p, 1.), [35., 39.]);
    assert_eq!(s.snap_position(p, 4.), p);
    assert_eq!(s.prefs.view.grid_step(0.1), (100., 1));
    s.action("view.grid", "").unwrap();
    assert_eq!(s.snap_position(p, 1.), p);
    s.action("view.mm", "").unwrap();
    s.action("view.guide_y", "3.5").unwrap();
    assert_eq!(s.view.guides[0].at, 40.);
    s.action("view.snap_guides", "").unwrap();
    assert_eq!(s.snap_position(p, 1.), [38., 40.]);
    s.action("view.guide_lock", "").unwrap();
    assert!(s.action("view.guide_clear", "").is_err());
    s.action("view.guides", "").unwrap();
    assert_eq!(s.snap_position(p, 1.), p);
    s.action("view.snap_frame", "").unwrap();
    assert_eq!(s.snap_position([32., 1473.], 1.), [30., 1470.]);
    s.action("view.snap_canvas", "").unwrap();
    assert_eq!(s.snap_position([599., 1598.], 1.), [600., 1600.]);
    s.action("view.snap", "").unwrap();
    assert_eq!(s.snap_position([599., 1598.], 1.), [599., 1598.]);
}

#[test]
fn out_of_range_settings_preserve_last_valid_values() {
    let mut s = studio();
    for (id, arg) in [
        ("view.trim_settings", "65 10 20"),
        ("view.trim_settings", "NaN 4 8"),
        ("view.webtoon_settings", "0 1"),
        ("view.webtoon_settings", "800 1280.4"),
        ("view.grid_spacing", "200 0"),
        ("view.grid_spacing", "100 1.5"),
        ("view.guide_x", "1201"),
        ("view.guide_y", "-1"),
        ("view.origin", "1e20 1"),
        ("view.snap_distance", "0"),
        ("view.screen_dpi", "1210"),
        ("view.quick.99", ""),
    ] {
        assert!(s.action(id, arg).is_err(), "{id}: {arg}")
    }
    assert_eq!(s.margins_mm(), [3., 10., 5.]);
    assert_eq!(s.view.webtoon_size, [800, 1280]);
    assert!(s.view.guides.is_empty());
    assert_eq!(s.prefs.view.divisions, 4);
    assert_eq!(s.prefs.view.screen_dpi, 96.);
    assert!(Preferences::parse(br#"{"view":{"divisions":0}}"#).is_none());
    assert!(Preferences::parse(br#"{}"#).is_some())
}
