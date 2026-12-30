use irism_core::Engine;

// Deliberately cross a tile boundary in both axes. Include a one-pixel
// break, a fine line with identical jitter and two close parallel strands.
#[test]
fn repeated_one_pixel_jitter_recovers_a_steadier_contour_without_joining_strands() {
    const W: usize = 160;
    for white in [false, true] {
        for transpose in [false, true] {
            let at = |u: usize, v: usize| {
                let (x, y) = if transpose { (v, u) } else { (u, v) };
                (y * W + x) * 4
            };
            let mut raw = vec![if white { 255u8 } else { 0 }; W * W * 4];
            for v in 8..W - 8 {
                if v == 100 {
                    continue;
                }
                for (start, width) in [(20, 2), (60, 6), (106, 6), (116, 6)] {
                    let u = start + 2 * (v % 2);
                    for delta in 0..width {
                        let i = at(u + delta, v);
                        raw[i..i + 4].copy_from_slice(&[0, 0, 0, 255]);
                    }
                }
            }
            let mut e = Engine::from_rgba(W, W, &raw).unwrap();
            assert!(e.add_cleanup("Contour", false, 255));
            let out = e.doc().rgba(false);
            let weight = |pixels: &[u8], u, v| {
                let i = at(u, v);
                if white { 255 - pixels[i] } else { pixels[i + 3] }
            };
            let center = |pixels: &[u8], v| {
                let mut sum = 0.;
                let mut moment = 0.;
                for u in 58..70 {
                    let value = weight(pixels, u, v) as f32;
                    sum += value;
                    moment += value * u as f32;
                }
                assert!(sum >= 4. * 255., "the contour must retain its body");
                moment / sum
            };
            assert!((center(&raw, 63) - center(&raw, 64)).abs() > 1.9);
            assert!((center(&out, 63) - center(&out, 64)).abs() < 0.85);
            for v in 0..W {
                for u in 0..W {
                    let i = at(u, v);
                    if !(60..68).contains(&u) || weight(&raw, u, v) == 0 {
                        assert_eq!(&out[i..i + 4], &raw[i..i + 4], "u={u} v={v}");
                    }
                }
            }
            assert!(raw == e.doc().layer_rgba(0).unwrap());
            assert!(e.undo());
            assert!(raw == e.doc().rgba(false));
            assert!(e.redo());
            assert!(out == e.doc().rgba(false));
        }
    }
}
