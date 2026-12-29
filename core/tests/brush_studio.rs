use irism_core::*;
use std::{fs, io::Cursor, path::Path};

fn work() -> Studio {
    Studio::new(Engine::new(100, 80, 1).unwrap())
}
fn path(s: &mut BrushStudio) {
    assert!(s.begin_trial(Sample::new(34., 74., 0.25), false));
    s.push_trial(Sample::new(230., 136., 0.66).pen(20., 13., 30));
    s.push_trial(Sample::new(338., 62., 0.92).pen(8., 12., 52));
    s.finish_trial(false);
}
#[test]
fn editing_test_strokes_isolated_and_replayable() {
    let mut s = work();
    s.choose(Tool::Flat);
    s.brush.diameter = 54.;
    assert!(s.begin(Sample::new(24., 20., 0.8), false, None));
    assert!(s.finish());
    let before = s.doc().encode();
    let history = s.e.history_position();
    let prefs = s.settings_bytes();
    let mut session = BrushStudio::new(&s, false).unwrap();
    let original = session.pixels().to_vec();
    assert!(session.has_sample());
    path(&mut session);
    assert_eq!(session.trial_count(), 1);
    let manual = session.pixels().to_vec();
    assert_ne!(original, manual);
    for (k, v) in [
        (BrushKnob::Angle, 71.),
        (BrushKnob::Stabilizer, 90.),
        (BrushKnob::Pressure, 60.),
        (BrushKnob::Hardness, 5.),
        (BrushKnob::Spacing, 91.),
        (BrushKnob::Minimum, 89.),
        (BrushKnob::Flow, 19.),
        (BrushKnob::Opacity, 53.),
        (BrushKnob::Aspect, 82.),
        (BrushKnob::Diameter, 39.),
        (BrushKnob::Curve, 2.25),
    ] {
        session.reset();
        assert!(session.set(k, v));
        assert!(session.pixels() != manual, "{k:?}");
    }
    session.reset();
    assert_eq!(session.pixels(), manual);
    assert!(session.tilt_supported());
    session.set_tilt(false);
    assert_ne!(session.pixels(), manual);
    session.set_build_up(true);
    assert!(session.dynamics().build_up);
    session.reset();
    assert!(session.undo_trial());
    assert_eq!(session.trial_count(), 0);
    session.show_sample();
    assert_eq!(session.pixels(), original);
    assert_eq!(s.settings_bytes(), prefs);
    assert_eq!(s.doc().encode(), before);
    assert_eq!(s.e.history_position(), history);
}
#[test]
fn calibrated_curve_and_atomic_favourite_survive_restart() {
    let mut s = work();
    s.prefs.gamma = 2.;
    let mut session = BrushStudio::new(&s, false).unwrap();
    session.set(BrushKnob::Diameter, 64.);
    session.set(BrushKnob::Minimum, 0.);
    session.set(BrushKnob::Pressure, 100.);
    assert!(session.drag_curve(0.5, 0.25));
    assert_eq!(session.dynamics().gamma, 2.);
    assert_eq!(session.calibrated(0.5), 0.25);
    assert_eq!(session.response(0.5), [4., 0.0625]);
    let before = s.settings_bytes();
    assert!(session.apply(&mut s, Some("  ")).is_err());
    assert_eq!(s.settings_bytes(), before);
    assert_eq!(s.brush.diameter, 16.);
    session.apply(&mut s, Some("輪郭")).unwrap();
    let mut restored = work();
    restored.apply_prefs(Preferences::parse(&s.settings_bytes()).unwrap());
    assert_eq!(restored.dynamics.gamma, 2.);
    assert_eq!(restored.brush.diameter, 64.);
    restored.choose(Tool::Pencil);
    restored.action("favorite.0", "").unwrap();
    assert_eq!(restored.tool, Tool::Ink);
    assert_eq!(restored.dynamics, session.dynamics());
    assert_eq!(restored.prefs.gamma, 2.);
    assert!(restored.prefs.favorites[0].name == "輪郭");
    assert!(!s.e.can_undo());
}
#[test]
fn pressure_limits_limits_of_pad_and_source_selection() {
    let mut s = work();
    let mut session = BrushStudio::new(&s, false).unwrap();
    for knob in BrushKnob::ALL {
        let [lo, hi] = knob.limits();
        for n in 0..=100 {
            let val = knob.from_position(n as f32 * 0.01);
            assert!(session.set(knob, val));
            assert!((0.0..=1.).contains(&knob.position(val)));
            assert!(session.dynamics().valid());
        }
        for bad in [lo - 1., hi + 1., f32::NAN, f32::INFINITY] {
            assert!(!session.set(knob, bad))
        }
        assert!(session.set(knob, lo) && session.set(knob, hi));
    }
    assert!(session.preview_scale() < 0.1);
    assert!(!session.begin_trial(Sample::new(-1., 1., 1.), false));
    assert!(session.begin_trial(Sample::new(100., 30., 0.4), false));
    assert!(!session.set(BrushKnob::Diameter, 100.));
    assert!(session.apply(&mut s, None).is_err());
    session.finish_trial(true);
    assert_eq!(session.trial_count(), 0);
    s.choose(Tool::Rect);
    assert!(session.apply(&mut s, None).is_err());
    assert!(BrushStudio::new(&s, false).is_none());
}
#[test]
fn imported_tip_and_local_override_used_by_preview_and_favourite() {
    let mut s = work();
    let path = std::env::temp_dir().join(format!(
        "irism-brush-studio-{}-{}.sqlite3",
        s.doc().id(),
        std::process::id()
    ));
    s.set_brush_library(&path);
    let mut png = Cursor::new(vec![]);
    image::RgbaImage::from_fn(48, 48, |x, _| {
        image::Rgba([0u8, 0, 0, if x < 16 { 255 } else { 0 }])
    })
    .write_to(&mut png, image::ImageFormat::Png)
    .unwrap();
    let pack = decode_brushes(Path::new("left.png"), &png.into_inner()).unwrap();
    let id = s.brush_library().unwrap().add_pack(&pack).unwrap()[0];
    s.select_library_brush(id).unwrap();
    s.action("brush.mirror_x", "").unwrap();
    let mut session = BrushStudio::new(&s, false).unwrap();
    session.clear();
    assert!(session.begin_trial(Sample::new(48., 48., 1.), false));
    session.finish_trial(false);
    let first = session.pixels();
    let brightness = |x: usize| first[(48 * BrushStudio::WIDTH + x) * 4 + 1];
    assert!(brightness(30) > brightness(66));
    session.set(BrushKnob::Angle, 90.);
    session.apply(&mut s, Some("custom")).unwrap();
    s.choose(Tool::Pencil);
    s.action("favorite.0", "").unwrap();
    assert_eq!(s.imported_id(), Some(id));
    assert_eq!(s.dynamics.angle, 90.);
    assert!(s.prefs.favorites[0].tip_controls.unwrap().reverse_x);
    assert!(!s.e.can_undo());
    fs::remove_file(path).unwrap();
}
#[test]
fn menu_and_parameter_labels_for_all_languages() {
    let mut s = work();
    for lang in [Lang::Zh, Lang::Ja, Lang::En] {
        s.prefs.lang = lang;
        for knob in BrushKnob::ALL {
            assert!(!knob.title(lang).is_empty());
        }
        let m = s.menus().into_iter().find(|m| m.key == "brush").unwrap();
        assert!(
            m.items
                .iter()
                .any(|i| i.key == "brush.studio" && i.enabled && !i.title.is_empty())
        );
    }
}
