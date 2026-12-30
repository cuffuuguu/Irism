use irism_core::Engine;

#[test]
fn two_passes_keep_soft_tapered_hair_continuous_on_white_and_transparent_layers() {
    for white in [false, true] {
        for transpose in [false, true] {
            let mut raw = vec![if white { 255u8 } else { 0 }; W * W * 4];
            // A soft, pressure-varying brush with a small lateral tremor.
            // Existing paint is neither a hard capsule nor a solid ridge.
            for v in 6..W - 6 {
                let t = v as f32 - 80.;
                let center = 66. + 0.32 * t + 3.0 * (0.068 * t).sin() + 0.18 * (2.1 * t).sin();
                let radius = 5. + 1.6 * (0.085 * t).cos() + 0.026 * t;
                for u in 0..W {
                    let d = (u as f32 - center).abs();
                    let a = (170. * ((radius + 1.3 - d) / 2.6).clamp(0., 1.)).round() as u8;
                    let i = at(u, v, transpose);
                    if white {
                        raw[i..i + 3].fill(255 - a);
                    } else {
                        raw[i + 3] = a;
                    }
                }
            }
            let mut e = Engine::from_rgba(W, W, &raw).unwrap();
            let mut previous = raw.clone();
            for pass in 0..2 {
                if pass == 1 {
                    assert!(e.next_cleanup_pass("Rendered"));
                }
                assert!(e.add_cleanup("Gentle", false, 255));
                let out = e.doc().rgba(false);
                let mut changed = 0;
                let coverage = |px: &[u8]| if white { 255 - px[0] } else { px[3] };
                for (before, after) in previous.chunks_exact(4).zip(out.chunks_exact(4)) {
                    let a = coverage(before);
                    let b = coverage(after);
                    assert!(b <= a);
                    assert!(a - b <= 32, "hard cut in pass {pass}: {a} becomes {b}");
                    if a > 8 {
                        assert!(b > 0, "gap in the antialias ramp");
                    }
                    changed += usize::from(a > b);
                }
                assert!(changed > 25, "a genuine tremor should be corrected");
                assert!(raw == e.doc().layer_rgba(0).unwrap());
                previous = out;
            }
        }
    }
}

const W: usize = 160;

#[test]
fn high_resolution_retrace_recedes_gradually_without_erasing_the_darker_pass() {
    // Two broad, overlapping, translucent pencil strokes. Their combined
    // width exceeds the old 26 px detector. The lighter one fades into the
    // darker one without an intervening paper-coloured gap.
    let profile = [
        16u8, 24, 36, 54, 70, 85, 94, 98, 100, 98, 96, 93, 89, 81, 73, 58, 52, 56, 64, 85, 106,
        121, 130, 137, 140, 141, 140, 137, 131, 119, 94, 71, 44, 20,
    ];
    for transpose in [false, true] {
        let mut raw = vec![0u8; W * W * 4];
        for v in 10..150 {
            for (n, alpha) in profile.into_iter().enumerate() {
                raw[at(48 + n, v, transpose) + 3] = alpha;
            }
            for u in 100..104 {
                raw[at(u, v, transpose) + 3] = 120;
            }
        }
        let mut e = Engine::from_rgba(W, W, &raw).unwrap();
        assert!(e.add_cleanup("Large sketch", false, 220));
        let out = e.doc().rgba(false);
        for v in 22..138 {
            assert!(out[at(54, v, transpose) + 3] <= 65);
            assert_eq!(out[at(73, v, transpose) + 3], 141);
            assert_eq!(out[at(102, v, transpose) + 3], 120);
            for n in 0..profile.len() {
                let a = out[at(48 + n, v, transpose) + 3];
                assert!(a > 0 && a <= profile[n]);
                assert_eq!(a, out[at(48 + n, 64, transpose) + 3]);
            }
        }
        assert!(raw == e.doc().layer_rgba(0).unwrap());
    }
}

fn at(u: usize, v: usize, transpose: bool) -> usize {
    (if transpose { u * W + v } else { v * W + u }) * 4
}

#[test]
fn a_light_one_sided_retrace_fades_toward_local_paper_but_the_ink_stays_put() {
    for paper in [[0; 4], [255; 4], [239, 232, 222, 255]] {
        for transpose in [false, true] {
            let transparent = paper[3] == 0;
            let light = if transparent {
                [24, 24, 24, 80]
            } else {
                [165, 165, 165, 255]
            };
            let ink = [24, 24, 24, 255];
            let mut raw = paper.repeat(W * W);
            for v in 8..W - 8 {
                if v == 95 {
                    continue;
                }
                let mut mark = |u, c: [u8; 4]| {
                    let i = at(u, v, transpose);
                    raw[i..i + 4].copy_from_slice(&c);
                };
                // The light stroke protrudes to the left and to the right
                // of two otherwise identical dark contours.
                for u in 60..67 {
                    mark(u, if u < 63 { light } else { ink });
                    mark(u - 40, if u >= 64 { light } else { ink });
                }
                // The same shape next to a second strand must be protected.
                for u in 88..95 {
                    mark(u, if u < 91 { light } else { ink });
                }
                for u in 99..101 {
                    mark(u, ink);
                }
                // A deliberately coloured rim is not a pencil retrace.
                for u in 124..131 {
                    mark(
                        u,
                        if u < 127 {
                            [224, 123, 49, light[3]]
                        } else {
                            ink
                        },
                    );
                }
            }
            let mut e = Engine::from_rgba(W, W, &raw).unwrap();
            assert!(e.add_cleanup("Pencil proof", false, 255));
            let out = e.doc().rgba(false);
            for u in [25, 61] {
                let i = at(u, 64, transpose);
                if transparent {
                    assert!((1..40).contains(&out[i + 3]));
                } else {
                    assert_eq!(out[i + 3], 255);
                    for c in 0..3 {
                        assert!(out[i + c] > light[c] + 30);
                        assert!(out[i + c] <= paper[c]);
                    }
                    if paper[0] != paper[2] {
                        assert!(out[i] > out[i + 2] + 6);
                    }
                }
            }
            for v in 0..W {
                for u in 0..W {
                    let i = at(u, v, transpose);
                    if !(24..27).contains(&u) && !(60..63).contains(&u) || v.abs_diff(95) <= 4 {
                        assert_eq!(&raw[i..i + 4], &out[i..i + 4], "u={u} v={v}");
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

#[test]
fn a_local_scan_proof_matches_commit_across_a_tile_edge() {
    let mut raw = [237u8, 228, 218, 255].repeat(W * W);
    for y in 10..150 {
        for x in 59..66 {
            let i = at(x, y, false);
            raw[i..i + 3].fill(if x < 62 { 164 } else { 20 });
        }
    }
    let mut e = Engine::from_rgba(W, W, &raw).unwrap();
    assert!(e.select_rect([52, 32, 80, 84], false, irism_core::Combine::Replace));
    let proof = e.cleanup_preview(true).unwrap();
    let bgra = proof.bgra(192, false);
    assert!(bgra != proof.bgra(192, true));
    assert!(e.add_cleanup("Regional", true, 192));
    for (i, p) in bgra.as_chunks::<4>().0.iter().enumerate() {
        let [r, g, b, a] = e.doc().pixel(1, 52 + i % proof.width, 32 + i / proof.width);
        assert_eq!(*p, [b, g, r, a]);
    }
    assert_eq!(e.doc().pixel(1, 60, 112), e.doc().pixel(0, 60, 112));
}

#[test]
fn soft_retrace_confidence_is_continuous_after_two_passes_and_translation() {
    // A pale scanner streak extends the apparent band on one row without
    // changing either pen pass. It must not punch a step in the result.
    let profile = [
        16u8, 24, 36, 54, 70, 85, 94, 98, 100, 98, 96, 93, 89, 81, 73, 58, 52, 56, 64, 85, 106,
        121, 130, 137, 140, 141, 140, 137, 131, 119, 94, 71, 44, 20,
    ];
    let render = |offset: usize, transpose: bool| {
        let mut raw = vec![0u8; W * W * 4];
        let pixel = |u: usize, v: usize| at(u + offset, v + offset, transpose);
        for v in 8..116 {
            for (n, a) in profile.into_iter().enumerate() {
                raw[pixel(32 + n, v) + 3] = a;
            }
            if v == 64 {
                for u in 20..32 {
                    raw[pixel(u, v) + 3] = 11;
                }
            }
            // A separate fine strand must not inherit the broad brush fit.
            for u in 83..86 {
                raw[pixel(u, v) + 3] = 103;
            }
        }
        let mut e = Engine::from_rgba(W, W, &raw).unwrap();
        let mut result = vec![];
        for (pass, strength) in [205, 190].into_iter().enumerate() {
            if pass != 0 {
                assert!(e.next_cleanup_pass("Copy"));
            }
            assert!(e.add_cleanup("Contour", false, strength));
            let out = e.doc().rgba(false);
            let coverage = |u, v| out[pixel(u, v) + 3];
            assert!(
                coverage(38, 64) < 75,
                "one noisy row disabled the correction"
            );
            for v in 50..78 {
                assert_eq!(coverage(57, v), 141);
                assert_eq!(coverage(84, v), 103);
                for u in 32..66 {
                    let a = coverage(u, v);
                    assert!(a > 0, "unintended hole");
                    assert!(
                        a.abs_diff(coverage(u, v + 1)) <= 9,
                        "horizontal step at ({u},{v})"
                    );
                    result.push(a);
                }
            }
            assert!(raw == e.doc().layer_rgba(0).unwrap());
        }
        result
    };
    let reference = render(0, false);
    for (offset, transpose) in [(19, false), (0, true), (31, true)] {
        assert!(
            render(offset, transpose) == reference,
            "offset={offset}, transpose={transpose}"
        );
    }
}

#[test]
fn influence_dab_on_four_tiles_matches_pen_up_and_history() {
    use irism_core::{Brush, Sample, Tip};
    let mut raw = vec![0u8; W * W * 4];
    for v in 0..W {
        for u in 49..83 {
            let alpha: u8 = if u <= 64 { 94 } else { 141 };
            raw[at(u, v, false) + 3] = alpha;
        }
    }
    let mut e = Engine::from_rgba(W, W, &raw).unwrap();
    assert!(e.add_cleanup("Wide stroke", false, 205));
    let before = e.doc().rgba(false);
    assert!(e.begin(
        Brush {
            tip: Tip::Eraser,
            diameter: 22.,
            ..Brush::default()
        },
        Sample::new(64., 64., 1.)
    ));
    let live = e.doc().rgba(false);
    assert!(live != before);
    assert!(e.end());
    assert!(live == e.doc().rgba(false));
    assert!(e.undo());
    assert!(before == e.doc().rgba(false));
    assert!(e.redo());
    assert!(live == e.doc().rgba(false));
    assert!(raw == e.doc().layer_rgba(0).unwrap());
}
