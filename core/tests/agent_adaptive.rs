use irism_core::*;

const EDGE: [f32; 2] = [32., 32.];
const BLANK: [f32; 2] = [90., 32.];

fn ink() -> Studio {
    let mut pixels = vec![255; 128 * 64 * 4];
    for row in pixels.as_chunks_mut::<{ 128 * 4 }>().0 {
        for x in (14..50).step_by(2) {
            row[x * 4..x * 4 + 3].fill(0);
        }
    }
    let mut s = Studio::new(Engine::from_rgba(128, 64, &pixels).unwrap());
    s.brush.diameter = 24.;
    s
}

#[test]
fn preferences_are_opt_in_and_require_drawing_aids() {
    let mut s = ink();
    assert!(!Preferences::parse(b"{}").unwrap().adaptive_diameter);
    assert_eq!(s.effective_diameter(EDGE, false), 24.);
    assert!(s.action("brush.adaptive", "").unwrap());
    assert!(s.effective_diameter(EDGE, false) < 24.);
    assert!(
        Preferences::parse(&s.settings_bytes())
            .unwrap()
            .adaptive_diameter
    );
    assert!(s.action("assist", "").unwrap());
    assert!(!s.action("brush.adaptive", "").unwrap());
    assert_eq!(s.effective_diameter(EDGE, false), 24.);
    let brush = s.menus().into_iter().find(|m| m.key == "brush").unwrap();
    assert!(
        !brush
            .items
            .iter()
            .find(|i| i.key == "brush.adaptive")
            .unwrap()
            .enabled
    );
    assert!(s.action("assist", "").unwrap());
    assert!(s.action("brush.adaptive", "").unwrap());
    assert!(!s.prefs.adaptive_diameter);
}

#[test]
fn one_size_per_stroke_matches_the_same_manual_brush_and_pressure() {
    let mut s = ink();
    s.prefs.adaptive_diameter = true;
    s.prefs.gamma = 1.2;
    s.dynamics.gamma = 0.8;
    let preset = s.brush;
    let history = s.e.history_position();
    let size = s.effective_diameter(EDGE, false);
    assert!((18.0..24.0).contains(&size));
    assert_eq!(s.effective_diameter(BLANK, false), 24.);
    let mut cache = TipOutline::default();
    assert_eq!(
        s.footprint_at(&mut cache, None, [0.; 2], false, Some(EDGE))
            .diameter,
        size
    );
    assert_eq!(s.e.history_position(), history);
    let mut manual = ink();
    manual.brush.diameter = size;
    manual.prefs.gamma = s.prefs.gamma;
    manual.dynamics = s.dynamics;
    for work in [&mut s, &mut manual] {
        assert!(work.begin(Sample::new(32., 32., 0.4), false, None));
        work.update(Sample::new(90., 32., 0.72));
    }
    assert_eq!(s.effective_diameter(BLANK, false), size);
    assert_eq!(
        s.footprint_at(&mut cache, Some(0.72), [0.; 2], false, Some(BLANK))
            .diameter,
        manual
            .footprint(&mut cache, Some(0.72), [0.; 2], false)
            .diameter
    );
    assert!(s.finish() && manual.finish());
    assert_eq!(s.doc().rgba(false), manual.doc().rgba(false));
    let trace = s.doc().traces(0).unwrap().last().unwrap();
    assert_eq!(trace.brush.diameter, size);
    assert_eq!(trace.brush.rgb, preset.rgb);
    assert_eq!(trace.dynamics, s.dynamics);
    assert_eq!(s.brush, preset);
    assert!(s.e.undo());
    assert_eq!(s.effective_diameter(BLANK, false), 24.);
    assert!(s.begin(Sample::new(32., 32., 1.), false, None));
    s.cancel();
    assert_eq!(s.effective_diameter(BLANK, false), 24.);
    assert_eq!(s.brush, preset);
}

#[test]
fn selection_visible_underpainting_and_exclusions() {
    let mut s = ink();
    s.prefs.adaptive_diameter = true;
    assert!(s.e.add_layer("Ink"));
    assert!(s.effective_diameter(EDGE, false) < 24.);
    assert!(s.e.select(0));
    assert!(s.e.toggle());
    assert!(s.e.select(1));
    assert_eq!(s.effective_diameter(EDGE, false), 24.);
    assert_eq!(s.effective_diameter([0., 0.], false), 24.);
    assert!(s.e.select_rect([32, 0, 127, 64], false, Combine::Replace));
    assert!(s.effective_diameter(EDGE, false) < 24.);
    assert_eq!(s.effective_diameter(BLANK, false), 24.);
    assert_eq!(s.effective_diameter(EDGE, true), 24.);
    assert!(s.e.start_quick_mask());
    assert_eq!(s.effective_diameter(EDGE, false), 24.);
    let mut s = ink();
    s.prefs.adaptive_diameter = true;
    assert!(s.e.add_mask(false));
    assert_eq!(s.effective_diameter(EDGE, false), 24.);
    let mut s = ink();
    s.prefs.adaptive_diameter = true;
    assert!(s.e.add_cleanup("Clean", false, 85));
    assert!(s.e.select(0));
    assert_eq!(s.effective_diameter(EDGE, false), 24.);
    let mut s = ink();
    s.prefs.adaptive_diameter = true;
    assert!(s.action("cleanup.trim", "").unwrap());
    assert_eq!(s.effective_diameter(EDGE, false), 24.);
    for tool in [
        Tool::Erase,
        Tool::Smudge,
        Tool::Blur,
        Tool::Glaze,
        Tool::Line,
    ] {
        s.choose(tool);
        assert_eq!(s.effective_diameter(EDGE, false), s.brush.diameter);
    }
}

#[test]
fn imported_pixel_tips_and_practice_pads_are_unchanged() {
    let mut s = ink();
    s.prefs.adaptive_diameter = true;
    assert!(!coach::blank_pad(&s).prefs.adaptive_diameter);
    s.brush.diameter = 1.;
    assert_eq!(s.effective_diameter(EDGE, false), 1.);
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_fn(48, 48, |x, _| {
        image::Rgba([0, 0, 0, if x < 16 { 255 } else { 0 }])
    })
    .write_to(&mut png, image::ImageFormat::Png)
    .unwrap();
    let mut pack = decode_brushes(std::path::Path::new("flat.png"), png.get_ref()).unwrap();
    s.select_brush(pack.brushes.remove(0)).unwrap();
    s.brush.diameter = 24.;
    assert_eq!(s.effective_diameter(EDGE, false), 24.);
}
