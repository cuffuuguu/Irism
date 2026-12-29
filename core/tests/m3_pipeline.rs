use irism_core::{reference::Scene, *};

const BASE: Rgba = [153, 153, 153, 255];
const DARK: Rgba = [55, 55, 55, 255];

fn split_page() -> Engine {
    let mut pixels = vec![0; 96 * 96 * 4];
    for row in pixels.as_chunks_mut::<{ 96 * 4 }>().0 {
        row[48 * 4 + 3] = 255;
    }
    Engine::from_rgba(96, 96, &pixels).unwrap()
}

fn mark(e: &mut Engine, x: f32, rgb: Rgb, tip: Tip) {
    let brush = Brush {
        diameter: 7.,
        rgb,
        tip,
        opacity: 255,
    };
    assert!(e.begin(brush, Sample::new(x, 40.5, 1.)));
    assert!(e.end());
}

#[test]
fn cleanup_and_clipped_siblings_stay_together_inside_their_folder() {
    let mut e = split_page();
    let base = e.doc().current().id;
    assert!(e.group("Folder"));
    let folder = e.doc().current().id;
    assert!(e.add_layer("Clip"));
    assert!(e.clipping(true));
    assert!(e.add_cleanup("First", false, 160));
    assert!(e.add_layer("Ink"));
    assert!(e.clipping(true));
    let ink = e.doc().current().id;
    assert!(e.add_cleanup("Second", false, 160));
    let effect = e.doc().current().id;
    let mut s = Studio::new(e);
    assert!(s.action("flat.add", "").unwrap());
    assert!(s.smart_flats());
    assert_eq!(s.e.target(), Target::Pixels);
    let p = s.doc();
    assert_eq!(p.active(), 0);
    assert_eq!(p.current().parent, Some(folder));
    assert_eq!(p.current().source, Some(effect));
    assert_eq!(p.find(base), Some(1));
    assert!(p.info(2).unwrap().clip);
    assert_eq!(p.cleanup_index(2), Some(3));
    assert_eq!(p.find(ink), Some(4));
    assert!(p.info(4).unwrap().clip);
    assert_eq!(p.cleanup_index(4), Some(5));
    assert_eq!(p.flat_source(0), Some(5));
    assert!(s.action("flat.source", "").unwrap());
    assert_eq!(s.doc().current().id, effect);
    assert_eq!(s.e.target(), Target::Influence);
    assert!(s.e.undo());
    assert_eq!(s.doc().current().id, effect);
    assert_eq!(s.doc().find(base), Some(0));
}

#[test]
fn explicit_cleanup_reference_uses_the_paint_mask_only() {
    let mut e = split_page();
    assert!(e.add_cleanup("Cleanup", false, 255));
    // Hiding the effect everywhere restores the original line.
    assert!(e.add_mask(true));
    assert!(e.add_flats("Flats"));
    assert!(e.flat_settings(0, 0));
    assert!(e.flat_bucket(12, 32, BASE));
    assert_eq!(e.doc().pixel(0, 75, 32), [0; 4]);
    assert!(e.select(1));
    assert!(e.add_mask(true));
    assert!(e.select(0));
    assert!(e.flat_bucket(12, 32, DARK));
    assert_eq!(e.doc().pixel(0, 75, 32), DARK);
    assert!(e.select(1));
    assert!(e.mask_enabled(false));
    assert!(e.select(0));
    assert!(e.flat_bucket(12, 32, BASE));
    assert_eq!(e.doc().pixel(0, 75, 32), DARK);
}

#[test]
fn paint_reference_tracks_visible_cleanup_only_on_the_next_fill() {
    let mut e = Engine::new(96, 96, 1).unwrap();
    for x in [41.5, 43.5, 45.5] {
        assert!(e.begin(
            Brush {
                diameter: 5.,
                tip: Tip::Ink,
                ..Brush::default()
            },
            Sample::new(x, 8., 1.)
        ));
        e.push(Sample::new(x, 88., 1.));
        assert!(e.end());
    }
    let ink = e.doc().current().id;
    assert!(e.add_cleanup("Clean", false, 255));
    let x = (35..51)
        .find(|&x| e.doc().pixel(0, x, 40)[3] >= 96 && e.doc().pixel(1, x, 40)[3] < 96)
        .expect("the cleanup should thin the overlapping strokes");
    assert!(e.select(0));
    assert!(e.add_flats("Base"));
    assert_eq!(e.doc().current().source, Some(ink));
    assert!(e.flat_settings(0, 0));
    assert!(e.flat_bucket(x, 40, BASE));
    assert!(e.select(2));
    assert!(e.toggle());
    assert_eq!(e.doc().pixel(0, x, 40), BASE);
    assert!(e.select(0));
    assert!(!e.flat_bucket(x, 40, DARK));
    assert_eq!(e.doc().pixel(0, x, 40), BASE);
}

#[test]
fn repainting_a_flat_refreshes_glaze_but_preserves_hand_edits_and_raw_pigment() {
    let mut e = split_page();
    assert!(e.add_cleanup("Cleanup", false, 190));
    assert!(e.add_flats("Flats"));
    let flat = e.doc().current().id;
    assert!(e.flat_bucket(4, 4, BASE));
    mark(&mut e, 8.5, [12, 180, 74], Tip::Ink);
    mark(&mut e, 16.5, [0; 3], Tip::Eraser);
    let painted = e.doc().pixel(0, 8, 40);
    assert_ne!(painted, BASE);
    assert_eq!(e.doc().pixel(0, 16, 40), [0; 4]);
    assert!(e.add_glaze("Tint", flat));
    assert!(e.begin_with(
        Brush {
            diameter: 10.,
            rgb: [50, 30, 215],
            ..Brush::default()
        },
        Dynamics::preset(Nib::Glaze),
        Sample::new(24., 40.5, 1.)
    ));
    e.push(Sample::new(40., 40.5, 1.));
    assert!(e.end());
    let pigment = e.doc().glaze_pigment(1, 32, 40).unwrap();
    assert_ne!(pigment[3], 0);
    let before = e.doc().pixel(1, 32, 40);
    assert!(e.select(0));
    assert!(e.flat_bucket(4, 4, DARK));
    let after = e.doc().pixel(1, 32, 40);
    assert_ne!(before, after);
    assert!(e.undo());
    assert_eq!(e.doc().pixel(1, 32, 40), before);
    assert_eq!(e.doc().pixel(0, 32, 40), BASE);
    assert!(e.redo());
    let copy = Engine::decode(&e.doc().try_encode().unwrap()).unwrap();
    let p = copy.doc();
    assert_eq!(p.rgba(false), e.doc().rgba(false));
    assert_eq!(p.flat_source(0), Some(3));
    assert_eq!(p.glaze_source(1), Some(0));
    assert_eq!(p.glaze_pigment(1, 32, 40), Some(pigment));
    assert_eq!(p.pixel(1, 32, 40), after);
    assert_eq!(p.pixel(0, 32, 40), DARK);
    assert_eq!(p.pixel(0, 8, 40), painted);
    assert_eq!(p.pixel(0, 16, 40), [0; 4]);
    assert!(p.flat_protected(0, 8, 40) && p.flat_protected(0, 16, 40));
}

#[test]
fn scene_and_fill_aids_survive_native_save_but_stay_out_of_delivery() {
    for active in [0, 1] {
        let mut e = split_page();
        assert!(e.add_cleanup("Cleanup", false, 190));
        assert!(e.select(active));
        let reference = e.doc().current().id;
        let scene = e.add_scene("Study", Scene::default(), 170).unwrap();
        assert_eq!(e.doc().current().id, reference);
        assert_eq!(e.doc().find(scene), Some(0));
        assert!(e.add_flats("Flats"));
        assert_eq!(e.doc().active(), 1);
        assert_eq!(e.doc().flat_source(1), Some(2 + active));
        assert_eq!(e.doc().cleanup_index(2), Some(3));
        assert!(e.flat_bucket(8, 8, BASE));
        let expected = e.doc().rgba(false);
        assert!(e.add_flat_hint(&[[80., 12.]], DARK));
        assert!(e.set_target(Target::Divider));
        mark(&mut e, 76.5, [0; 3], Tip::Ink);
        let copy = Engine::decode(&e.doc().try_encode().unwrap()).unwrap();
        let p = copy.doc();
        assert!(p.scene(scene).is_some());
        assert_eq!(p.flat_data(1).unwrap().hints.len(), 1);
        assert_ne!(p.divider_at(1, 76, 40), 0);
        assert_eq!(p.rgba(false), expected);
        let png = p.raster_bytes(Raster::Png, false).unwrap();
        assert_eq!(
            Engine::decode_raster(&png).unwrap().doc().rgba(false),
            expected
        );
        let psd = Engine::decode_photoshop(&p.photoshop(Photoshop::Psd).unwrap()).unwrap();
        assert_eq!(psd.doc().layer_count(), 2);
        assert!(!psd.doc().has_cleanup());
        assert!(psd.doc().flat_data(0).is_none());
        assert_eq!(psd.doc().rgba(false), expected);
    }
}
