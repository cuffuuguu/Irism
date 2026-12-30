use irism_core::*;
use std::io::Cursor;

fn op(angle: i16, density: u8, x: i32, y: i32) -> ToneAdjustment {
    ToneAdjustment::Screen(ScreenTone::new(60, angle, density, x, y))
}

#[test]
fn screen_600dpi_png_keeps_global_phase_across_tiles_and_after_reopen() {
    let (w, h) = (SIDE * 3 + 7, SIDE * 2 + 9);
    let mut e = Engine::new(w, h, 1).unwrap();
    assert!(e.dpi(600));
    let mut live = vec![0; w * h * 4];
    e.render(&mut live, false);
    assert!(e.add_tone_layer(op(0, 36, 3, -2), Lang::En));
    assert!(e.render(&mut live, false) > 0);
    assert_eq!(live, e.doc().rgba(true));
    let png = e.doc().raster_bytes(Raster::Png, false).unwrap();
    let mut reader = png::Decoder::new(Cursor::new(png)).read_info().unwrap();
    let dims = reader.info().pixel_dims.as_ref().unwrap();
    assert_eq!((dims.xppu, dims.yppu), (23622, 23622));
    let mut a = vec![0; w * h * 4];
    reader.next_frame(&mut a).unwrap();
    assert_eq!(a, e.doc().rgba(false));
    assert_eq!(a[(8 * w + 3) * 4 + 3], 255);
    assert_eq!(a[(3 * w + 8) * 4 + 3], 0);
    // At 600 dpi, 60 lines/inch gives a 10 px lattice. 64 is not
    // divisible by 10, so a local tile origin would fail both comparisons.
    for y in 0..h {
        for x in 0..w {
            assert_eq!(
                a[4 * (y * w + x) + 3],
                a[4 * ((y % 10) * w + x % 10) + 3],
                "{x},{y}"
            );
        }
    }
    let baked = e.doc().bake_adjustments_for_export().unwrap();
    assert_eq!(baked.rgba(false), a);
    let mut reopened = Engine::decode(&e.doc().encode()).unwrap();
    assert_eq!(reopened.doc().rgba(false), a);
    let Some(ToneAdjustment::Screen(t)) = reopened.doc().current().adjustment else {
        panic!()
    };
    assert_eq!(
        (t.dpi(), t.lpi, t.angle, t.density, t.phase_x, t.phase_y),
        (600, 60, 0, 36, 3, -2)
    );
    assert!(reopened.edit_tone_layer(op(31, 36, 3, -2)));
    let b = reopened.doc().rgba(false);
    assert_ne!(b, a);
    assert!(reopened.edit_tone_layer(op(31, 36, 4, 0)));
    let c = reopened.doc().rgba(false);
    for y in 2..h {
        for x in 1..w {
            assert_eq!(c[4 * (y * w + x) + 3], b[4 * ((y - 2) * w + x - 1) + 3]);
        }
    }
    assert!(reopened.undo());
    assert_eq!(reopened.doc().rgba(false), b);
    assert!(reopened.undo());
    assert_eq!(reopened.doc().rgba(false), a);
}

#[test]
fn mask_preview_reopen_and_reedit_keep_source_and_mask() {
    let (w, h) = (410, 310);
    let mut e = Engine::new(w, h, 1).unwrap();
    assert!(e.dpi(600));
    assert!(e.fill([169, 110, 61, 255]));
    let source = e.doc().layer_rgba(0).unwrap();
    assert!(e.select_rect([300, 200, 350, 250], false, Combine::Replace));
    let base = e.doc().encode();
    let effect = op(37, 41, -6, 9);
    let mut preview = TonePreview::new(&e, effect, false, 64).unwrap();
    let crop = preview.render(Some(effect));
    assert_eq!(e.doc().encode(), base);
    assert!(e.add_tone_layer(effect, Lang::En));
    let rgba = e.doc().rgba(true);
    for y in 0..64 {
        let start = 4 * ((225 - 32 + y) * w + 325 - 32);
        assert_eq!(&crop[y * 256..(y + 1) * 256], &rgba[start..start + 256]);
    }
    let mut e = Engine::decode(&e.doc().encode()).unwrap();
    assert_eq!(e.doc().rgba(true), rgba);
    assert!(e.doc().current().mask);
    assert_eq!(e.doc().mask_at(1, 299, 220), 0);
    assert_eq!(e.doc().mask_at(1, 300, 220), 255);
    assert!(e.edit_tone_layer(op(15, 100, 0, 0)));
    let result = e.doc().rgba(false);
    assert_eq!(&result[..4], &source[..4]);
    let i = 4 * (220 * w + 325);
    assert_eq!(&result[i..i + 4], &[0, 0, 0, 255]);
    assert!(e.mask_enabled(false));
    assert_eq!(&e.doc().rgba(false)[..4], &[0, 0, 0, 255]);
    assert!(e.mask_enabled(true));
    assert_eq!(e.doc().rgba(false), result);
    assert_eq!(e.doc().layer_rgba(0).unwrap(), source);
}

#[test]
fn density_clipping_validation_and_book_dpi() {
    let mut e = Engine::new(150, 150, 1).unwrap();
    assert!(e.dpi(600));
    assert!(!e.add_tone_layer(
        ToneAdjustment::Screen(ScreenTone::new(0, 0, 50, 0, 0)),
        Lang::En
    ));
    assert!(!e.add_tone_layer(op(0, 101, 0, 0), Lang::En));
    assert!(e.add_tone_layer(op(29, 0, 0, 0), Lang::En));
    assert!(e.doc().rgba(false).iter().all(|&v| v == 0));
    for density in [10, 40, 70, 85, 96, 100] {
        assert!(e.edit_tone_layer(op(29, density, 0, 0)));
        let a = e.doc().rgba(false);
        let mean = a.chunks_exact(4).map(|v| v[3] as f64).sum::<f64>() / (150. * 150. * 255.);
        assert!(
            (mean - density as f64 / 100.).abs() < 0.01,
            "{density}, {mean}"
        );
    }
    assert!(e.clipping(true));
    assert!(e.doc().rgba(false).iter().all(|&v| v == 0));
    assert!(e.clipping(false));
    assert!(e.edit_tone_layer(op(29, 50, 0, 0)));
    let before = e.doc().rgba(false);
    assert!(e.add_page(true));
    assert!(e.dpi(300));
    for sheet in e.doc().sheets() {
        assert_ne!(sheet.rgba(false), before);
    }
    assert!(e.undo());
    for sheet in e.doc().sheets() {
        assert_eq!(sheet.rgba(false), before);
    }
}

#[test]
fn menu_parameters_validate_and_edit_in_place() {
    let mut w = Studio::new(Engine::new(64, 64, 1).unwrap());
    assert!(w.action("tone.screen", "60 30 40 5 -4").unwrap());
    assert!(w.action("tone.edit", "60 15 50 6 4").unwrap());
    assert_eq!(w.doc().current().adjustment, Some(op(15, 50, 6, 4)));
    for invalid in [
        "0 0 0 0 0",
        "60 181 20 0 0",
        "60 0 -1 0 0",
        "60 0 15 4097 0",
    ] {
        assert!(w.action("tone.edit", invalid).is_err());
    }
    assert_eq!(w.doc().layer_count(), 2);
}
