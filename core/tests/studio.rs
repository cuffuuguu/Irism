use irism_core::*;
fn work() -> Studio {
    Studio::new(new_canvas("142 105 300").unwrap())
}
#[test]
fn contrast_matches_full_rebuild_at_tile_boundaries_and_keeps_distant_pixels() {
    let mut s = Studio::new(Engine::new(515, 399, 1).unwrap());
    s.preview_mode(Preview::Contrast).unwrap();
    let mut buf = vec![0; 515 * 399 * 4];
    s.render(&mut buf, true).unwrap();
    s.e.begin(
        Brush {
            diameter: 4.,
            ..Brush::default()
        },
        Sample::new(62., 64., 1.),
    );
    s.e.end();
    let n = s.render(&mut buf, true).unwrap();
    assert!((1..=8).contains(&n));
    let mut other = vec![0; buf.len()];
    s.e.invalidate();
    s.render(&mut other, true).unwrap();
    assert!(buf == other);
    assert_eq!(buf[(64 * 515 + 68) * 4], 255);
    s.e.undo();
    s.render(&mut buf, true).unwrap();
    assert!(buf.as_chunks::<4>().0.iter().all(|c| *c == [0, 0, 0, 255]))
}
fn line(s: &mut Studio, y: f32) {
    assert!(s.begin(Sample::new(10., y, 0.13), false, None));
    s.update(Sample::new(111., y, 0.99));
    assert!(s.finish())
}
#[test]
fn cross_platform_menu_edit_session() {
    let mut s = work();
    line(&mut s, 41.);
    for (id, value) in [
        ("layer.name", "人物 / 顔"),
        ("layer.add", ""),
        ("tool.water", ""),
        ("brush.size", "48"),
        ("color.fg", "#AA5020"),
    ] {
        assert!(s.action(id, value).unwrap())
    }
    line(&mut s, 40.);
    assert!(s.action("layer.clip", "").unwrap());
    s.action("layer.opacity", "42").unwrap();
    assert!(s.action("layer.group", "").unwrap());
    assert!(s.action("layer.add", "").unwrap());
    let doc = s.doc().encode();
    let mut t = Studio::new(Engine::decode(&doc).unwrap());
    assert_eq!(t.doc().encode(), doc);
    t.action("lang.ja", "").unwrap();
    t.action("tool.pencil", "").unwrap();
    line(&mut t, 50.);
    let reloaded = Studio::new(Engine::decode(&t.doc().encode()).unwrap());
    assert_eq!(t.doc().rgba(false), reloaded.doc().rgba(false));
    assert_eq!(reloaded.doc().info(0).unwrap().name, "人物 / 顔");
}
#[test]
fn geometry_tools_and_colour_setting_persistence() {
    let mut s = work();
    assert!(s.action("tool.line", "").unwrap());
    line(&mut s, 20.);
    s.action("tool.rect", "").unwrap();
    assert!(s.begin(Sample::new(6., 8., 1.), false, None));
    s.update(Sample::new(70., 63., 1.));
    s.finish();
    assert_eq!(s.e.selection().unwrap().bounds(), [6, 8, 70, 63]);
    assert!(s.action("mask.add", "").unwrap());
    s.action("sel.none", "").unwrap();
    s.action("mask.edit", "").unwrap();
    s.action("tool.air", "").unwrap();
    s.action("brush.size", "78").unwrap();
    s.action("favorite.add", "Soft mist").unwrap();
    s.action("pressure", "1.4").unwrap();
    s.action("keys.ps", "").unwrap();
    s.action("key.tool.ink", "ctrl+R").unwrap();
    let mut t = work();
    t.apply_prefs(Preferences::parse(&s.settings_bytes()).unwrap());
    assert_eq!(t.tool, Tool::Airbrush);
    assert_eq!(t.prefs.gamma, 1.4);
    assert_eq!(t.brush.diameter, 78.);
    assert_eq!(t.prefs.favorites[0].name, "Soft mist");
    assert_eq!(t.prefs.shortcut("CTRL+R").unwrap(), "tool.ink");
    assert!(t.prefs.shortcut("B").is_none());
    assert_eq!(t.prefs.shortcut("G").unwrap(), "tool.gradient");
}
#[test]
fn display_aids_do_not_enter_delivery_or_history() {
    let mut s = work();
    line(&mut s, 50.);
    let bytes = s.doc().encode();
    let mut pixels = vec![0; 142 * 105 * 4];
    s.render(&mut pixels, false).unwrap();
    assert_eq!(pixels, s.doc().rgba(true));
    for mode in Preview::ALL {
        s.preview_mode(mode).unwrap();
        s.render(&mut pixels, false).unwrap();
        if mode == Preview::Proof {
            assert_eq!(pixels, s.doc().soft_proof().unwrap())
        }
        assert_eq!(s.doc().encode(), bytes)
    }
    assert!(s.e.undo());
    assert!(!s.e.can_undo());
}
#[test]
fn all_three_languages_expose_the_same_toolset() {
    let mut s = work();
    let mut keys = vec![];
    for l in [Lang::Zh, Lang::Ja, Lang::En] {
        s.prefs.lang = l;
        let menus = s.menus();
        let ids: Vec<_> = menus
            .into_iter()
            .flat_map(|m| m.items)
            .map(|c| {
                assert!(!c.title.is_empty());
                c.key
            })
            .collect();
        if !keys.is_empty() {
            assert_eq!(ids, keys)
        }
        keys = ids;
    }
    for t in Tool::ALL {
        assert!(keys.contains(&format!("tool.{}", t.code())))
    }
    assert!(s.action("brush.size", "NaN").is_err());
    assert!(s.action("pressure", "-1").is_err());
    assert!(s.action("color.fg", "FF00FFxx").is_err());
}
