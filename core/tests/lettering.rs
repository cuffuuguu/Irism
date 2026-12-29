use irism_core::*;
fn fresh() -> Engine {
    Engine::new(180, 124, 1).unwrap()
}
fn reopen(e: &Engine) -> Engine {
    let path = std::env::temp_dir().join(format!("irism-letters-{}.irsp", e.doc().id()));
    e.doc().save(&path).unwrap();
    let loaded = Engine::open(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(e.doc().rgba(false), loaded.doc().rgba(false));
    assert_eq!(
        e.doc().lettering(e.doc().active()),
        loaded.doc().lettering(loaded.doc().active())
    );
    loaded
}
fn text() -> (ComicObject, GlyphMask) {
    let block = TextBlock {
        at: [22., 12.],
        content: "你好。\nおはよう！\nHello.".into(),
        stroke: 2,
        color: [8, 50, 96],
        vertical: true,
        ..TextBlock::default()
    };
    let mask = GlyphMask {
        origin: [0, 0],
        size: [3, 3],
        alpha: vec![0, 255, 0, 255, 255, 255, 0, 128, 0],
    };
    (ComicObject::Text(block), mask)
}
#[test]
fn editable_glyphs_round_trip_and_move() {
    let mut e = fresh();
    let (mut object, mask) = text();
    assert!(e.put_lettering(None, "文字", object.clone(), Some(&mask)));
    assert_eq!(e.doc().current().kind, Kind::Lettering);
    assert_eq!(e.doc().pixel(1, 23, 13), [8, 50, 96, 255]);
    assert_eq!(e.doc().pixel(1, 21, 13), [255; 4]);
    assert_eq!(e.doc().pixel(1, 15, 15), [0; 4]);
    assert!(e.doc().lettering(1).unwrap().hit([23., 13.]));
    let mut e = reopen(&e);
    let id = e.doc().current().id;
    assert!(e.transform(Transform::translate(35., 16.), true));
    assert!(!e.doc().lettering(1).unwrap().hit([23., 13.]));
    assert!(e.doc().lettering(1).unwrap().hit([58., 29.]));
    let mut e = reopen(&e);
    let ComicObject::Text(t) = &mut object else {
        unreachable!()
    };
    t.color = [110, 50, 9];
    t.content = "改稿".into();
    assert!(e.put_lettering(Some(id), "", object.clone(), Some(&mask)));
    assert_eq!(e.doc().pixel(1, 58, 29), [110, 50, 9, 255]);
    assert!(e.undo());
    assert_eq!(e.doc().pixel(1, 58, 29), [8, 50, 96, 255]);
    assert!(e.redo());
    assert!(!e.clear_layer());
    assert!(e.rasterize_lettering());
    assert!(e.clear_layer());
    assert!(e.undo() && e.undo());
    assert_eq!(e.doc().lettering(1).unwrap().object(), &object);
}
#[test]
fn invalid_objects_do_not_modify_document() {
    let mut e = fresh();
    let (obj, mut mask) = text();
    assert!(!e.put_lettering(Some(e.doc().current().id), "", obj.clone(), Some(&mask)));
    assert!(!e.put_lettering(None, "字", obj.clone(), None));
    mask.alpha.clear();
    assert!(!e.put_lettering(None, "字", obj.clone(), Some(&mask)));
    mask.size = [usize::MAX, usize::MAX];
    assert!(!e.put_lettering(None, "字", obj, Some(&mask)));
    assert_eq!(e.doc().layer_count(), 1);
    assert!(!e.can_undo());
    let mut t = TextBlock {
        content: "a".into(),
        ..TextBlock::default()
    };
    assert!(t.valid());
    t.content = "例".repeat(TEXT_UNITS + 1);
    assert!(!t.valid());
    t.content = "例".into();
    t.at[0] = f32::NAN;
    assert!(!t.valid());
}

fn bubble() -> Balloon {
    Balloon {
        a: [10., 10.],
        b: [110., 70.],
        color: [0; 3],
        fill: Some([255; 3]),
        weight: 2.,
        tail_width: 20.,
        shape: BalloonShape::Ellipse,
        tail: None,
    }
}

#[test]
fn tail_has_no_visible_separator_and_retains_metadata() {
    let mut e = fresh();
    let mut b = bubble();
    assert!(!b.set_tail([5., 5.], [60., 95.]));
    assert!(!b.set_tail([60., 40.], [80., 45.]));
    assert!(b.set_tail([60., 40.], [60., 95.]));
    assert!(e.put_lettering(None, "對話框", ComicObject::Balloon(b.clone()), None));
    assert_eq!(e.doc().pixel(1, 60, 70), [255; 4]);
    assert_eq!(e.doc().pixel(1, 60, 80), [255; 4]);
    assert_eq!(e.doc().pixel(1, 60, 110), [0; 4]);
    let mut e = reopen(&e);
    let id = e.doc().current().id;
    b.tail = None;
    b.shape = BalloonShape::Rounded;
    assert!(e.put_lettering(Some(id), "", ComicObject::Balloon(b.clone()), None));
    assert_eq!(e.doc().pixel(1, 60, 80), [0; 4]);
    assert!(e.lock(true));
    assert!(!e.put_lettering(Some(id), "", ComicObject::Balloon(b), None));
    assert!(!e.rasterize_lettering());
}
#[test]
fn diagonal_and_nested_panel_splits_and_masks() {
    let mut f = ComicFrame::new([10., 10.], [170., 110.], [5, 5, 5], 2., 8.);
    assert!(!f.split([0., 0.], [1., 1.]));
    assert!(f.split([80., 1.], [100., 119.]));
    assert!(f.split([15., 60.], [74., 60.]));
    assert_eq!(f.panel_count(), 3);
    let mut e = fresh();
    assert!(e.put_lettering(None, "分格", ComicObject::Frame(f.clone()), None));
    let mut e = reopen(&e);
    assert!(e.mask_below_frame());
    assert_eq!(e.doc().mask_at(0, 30, 30), 255);
    assert_eq!(e.doc().mask_at(0, 40, 60), 0);
    assert_eq!(e.doc().mask_at(0, 130, 60), 255);
    assert_eq!(e.doc().mask_at(0, 90, 60), 0);
    assert_eq!(e.doc().mask_at(0, 5, 30), 0);
    assert!(!e.mask_below_frame());
    assert!(e.undo());
    assert!(!e.panel_folder([40., 60.], "Panel", "Layer"));
    assert!(e.panel_folder([30., 20.], "Panel", "Layer"));
    assert_eq!(e.doc().layer_count(), 4);
    assert_eq!(e.doc().active(), 1);
    let group = e.doc().info(2).unwrap();
    assert_eq!(e.doc().current().parent, Some(group.id));
    assert!(group.mask && group.kind == Kind::Group);
    assert_eq!(e.doc().mask_at(2, 30, 30), 255);
    assert_eq!(e.doc().mask_at(2, 30, 80), 0);
    assert!(e.undo());
    assert_eq!(e.doc().layer_count(), 2);
    assert!(f.remove_last_split());
    f.gutter = 16.;
    assert_eq!(f.panels().unwrap().len(), 2);
}
#[test]
fn motion_line_geometry_is_repeatable() {
    for focus in [false, true] {
        let mut e = fresh();
        let obj = ComicObject::Lines(MotionLines {
            from: [70., 60.],
            to: [100., 70.],
            color: [0; 3],
            weight: 3.,
            count: 80,
            focus,
            span: 96.,
        });
        assert!(e.put_lettering(None, "効果線", obj.clone(), None));
        if focus {
            assert_eq!(e.doc().pixel(1, 75, 65), [0; 4]);
        }
        let first = e.doc().layer_rgba(1).unwrap();
        assert!(first.iter().any(|&x| x > 0));
        let mut e = reopen(&e);
        assert!(e.put_lettering(Some(e.doc().current().id), "", obj, None));
        assert_eq!(first, e.doc().layer_rgba(1).unwrap());
    }
}
#[test]
fn localized_menus_keyboard_and_help() {
    let mut work = Studio::new(fresh());
    assert_eq!(work.prefs.shortcut("T").as_deref(), Some("tool.text"));
    for lang in [Lang::Zh, Lang::Ja, Lang::En] {
        work.prefs.lang = lang;
        let menu = work.menus().into_iter().find(|m| m.key == "comic").unwrap();
        for t in Tool::COMICS {
            assert!(menu.items.iter().any(|item| item.title == t.title(lang)));
            assert!(!t.comic_hint(lang).is_empty());
            assert!(work.action(&format!("tool.{}", t.code()), "").unwrap());
            assert_eq!(work.tool, t);
        }
    }
}
