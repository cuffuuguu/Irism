use irism_core::*;
fn chart() -> Engine {
    let mut v = Vec::new();
    for y in 0..64 {
        for x in 0..96 {
            v.extend_from_slice(&match (x / 32, y / 32) {
                (0, 0) => [255u8, 0, 0, 255],
                (1, 0) => [0, 255, 0, 255],
                (2, 0) => [0, 0, 255, 255],
                (0, 1) => [255, 255, 255, 255],
                (1, 1) => [0, 0, 0, 255],
                _ => [25, 75, 114, 128],
            })
        }
    }
    Engine::from_rgba(96, 64, &v).unwrap()
}
#[test]
fn raster_profile_roundtrip() {
    let e = chart();
    let d = e.doc();
    let original = d.encode();
    for kind in [
        Raster::Png,
        Raster::WebP,
        Raster::Tiff,
        Raster::Jpeg,
        Raster::CmykTiff,
        Raster::CmykJpeg,
    ] {
        let bytes = d.raster_bytes(kind, false).unwrap();
        println!("{kind:?} {}", bytes.len());
        let result = Engine::decode_raster(&bytes).unwrap();
        let loaded = result.doc();
        assert_eq!(loaded.width(), 96);
        assert_eq!(loaded.height(), 64);
        if kind.print() {
            assert_eq!(loaded.proof_bytes(), JAPAN_COLOR);
            assert_eq!(loaded.proof_name(), "Embedded CMYK");
            let proof = d.soft_proof().unwrap();
            for (x, y) in [(12, 12), (45, 15), (70, 19), (13, 42), (45, 44), (76, 47)] {
                let j = (y * 96 + x) * 4;
                let p = loaded.pixel(0, x, y);
                let expected = &proof[j..j + 4];
                assert!(
                    p.iter().zip(expected).all(|(a, b)| a.abs_diff(*b) < 9),
                    "{kind:?} {p:?} {expected:?}"
                );
            }
        } else if kind != Raster::Jpeg {
            assert_eq!(d.rgba(false), loaded.rgba(false), "{kind:?}")
        } else {
            assert!(loaded.pixel(0, 12, 12)[0] > 230)
        }
        assert_eq!(d.encode(), original);
    }
}
#[test]
fn fills_lines_masks_gradients_and_magic_wand() {
    let mut e = Engine::new(135, 151, 1).unwrap();
    let brush = Brush {
        diameter: 2.,
        rgb: [5, 5, 5],
        ..Brush::default()
    };
    assert!(e.shape(
        Shape::Rectangle,
        [20., 20.],
        [110., 110.],
        brush,
        Dynamics::default()
    ));
    assert!(e.bucket(61, 72, 0, false, [40, 80, 255, 255]));
    assert_eq!(e.doc().pixel(0, 22, 22), [40, 80, 255, 255]);
    assert_eq!(e.doc().pixel(0, 14, 22), [0; 4]);
    assert!(e.magic_wand(45, 85, 5, false, true, Combine::Replace));
    assert!(e.gradient([20., 20.], [110., 20.], [0, 0, 0, 255], [255; 4], false));
    assert!(e.doc().pixel(0, 26, 50)[0] < e.doc().pixel(0, 81, 50)[0]);
    assert_eq!(e.doc().pixel(0, 12, 104), [0; 4]);
    assert!(e.adjust(Adjustment::Invert));
    assert!(e.doc().pixel(0, 26, 50)[0] > e.doc().pixel(0, 81, 50)[0]);
    assert!(e.undo());
    assert!(e.undo());
    assert_eq!(e.doc().pixel(0, 26, 50), [40, 80, 255, 255]);
}
