use irism_core::*;

fn ruler() -> Symmetry {
    Symmetry {
        enabled: true,
        ..Default::default()
    }
}

#[test]
fn radial_live_pressure_history_and_serialization() {
    for sectors in 2..=12 {
        let mut e = Engine::new(256, 256, 1).unwrap();
        let r = Symmetry {
            sectors,
            mode: SymmetryMode::Radial,
            ..ruler()
        };
        let p = Sample::new(202., 128., 0.4).pen(17., -22., 24);
        let q = Sample::new(214., 132., 0.9).pen(11., -12., 52);
        assert!(e.begin_symmetric(Brush::default(), Dynamics::default(), p, None, r));
        e.push(q);
        let copies = r.copies([256.; 2]).collect::<Vec<_>>();
        assert_eq!(copies.len() + 1, sectors as usize);
        for m in &copies {
            let [x, y] = m.point([q.x, q.y]);
            assert!(e.doc().pixel(0, x as usize, y as usize)[3] > 0);
        }
        assert!(e.end());
        assert_eq!(e.history_position(), (1, 1));
        let traces = e.doc().traces(0).unwrap();
        assert_eq!(traces.len(), sectors as usize);
        for (trace, m) in traces[1..].iter().zip(copies) {
            let a = trace.path[0];
            let b = trace.path[1];
            assert_eq!([a.tilt_x, a.tilt_y], m.vector([17., -22.]));
            assert_eq!((a.pressure, b.pressure, b.ms), (0.4, 0.9, 52));
        }
        let output = e.doc().rgba(false);
        assert_eq!(
            Engine::decode(&e.doc().encode()).unwrap().doc().rgba(false),
            output
        );
        assert!(e.undo());
        assert_eq!(e.doc().tile_count(), 0);
        assert!(e.redo());
        assert_eq!(e.doc().rgba(false), output);
    }
}

#[test]
fn mirror_selection_clips_only_one_arm_and_cancel_restores_both() {
    let mut e = Engine::new(128, 128, 1).unwrap();
    let p = Sample::new(28., 48., 1.);
    let r = Symmetry {
        center: Some([52., 56.]),
        ..ruler()
    };
    assert!(e.begin_symmetric(Brush::default(), Dynamics::default(), p, None, r));
    assert_ne!(e.doc().pixel(0, 76, 48)[3], 0);
    e.cancel();
    assert_eq!(e.doc().tile_count(), 0);
    assert!(!e.can_undo());
    assert!(e.select_rect([64, 0, 128, 128], false, Combine::Replace));
    assert!(e.begin_symmetric(Brush::default(), Dynamics::default(), p, None, r));
    assert!(e.end());
    assert_eq!(e.doc().pixel(0, 28, 48)[3], 0);
    assert_ne!(e.doc().pixel(0, 76, 48)[3], 0);
    let traces = e.doc().traces(0).unwrap();
    assert_eq!(traces.len(), 1);
    assert_eq!(traces[0].path[0].x, 76.);
}

#[test]
fn mirrored_texture_and_tilt_match_across_the_vertical_axis() {
    for (tip, nib) in [
        (Tip::Pencil, Nib::Round),
        (Tip::Ink, Nib::Chalk),
        (Tip::Ink, Nib::Spray),
        (Tip::Ink, Nib::Flat),
    ] {
        let mut e = Engine::new(128, 128, 1).unwrap();
        let b = Brush {
            tip,
            diameter: 28.,
            ..Brush::default()
        };
        let p = Sample::new(27., 45., 0.9).pen(45., 22., 16);
        assert!(e.begin_symmetric(b, Dynamics::preset(nib), p, None, ruler()));
        assert!(e.end());
        for y in 0..128 {
            for x in 0..64 {
                assert_eq!(
                    e.doc().pixel(0, x, y),
                    e.doc().pixel(0, 127 - x, y),
                    "{nib:?} {x} {y}"
                );
            }
        }
    }
}

#[test]
fn coincident_round_dabs_do_not_build_up_twice() {
    let mut e = Engine::new(128, 128, 1).unwrap();
    let d = Dynamics {
        build_up: true,
        ..Default::default()
    };
    let b = Brush {
        opacity: 88,
        ..Default::default()
    };
    let p = Sample::new(64., 64., 1.);
    let r = Symmetry {
        mode: SymmetryMode::Kaleidoscope,
        sectors: 12,
        ..ruler()
    };
    assert!(e.begin_symmetric(b, d, p, None, r));
    assert!(e.end());
    assert_eq!(e.doc().pixel(0, 64, 64)[3], 88);
    assert_eq!(e.doc().traces(0).unwrap().len(), 1);
}

#[test]
fn alternating_reflections_and_invalid_sector_counts() {
    for n in 1..=13 {
        let r = Symmetry {
            mode: SymmetryMode::Kaleidoscope,
            sectors: n,
            ..ruler()
        };
        assert_eq!(r.valid(), n % 2 == 0);
        let mut e = Engine::new(128, 128, 1).unwrap();
        let p = Sample::new(107., 69., 0.85);
        assert_eq!(
            e.begin_symmetric(Brush::default(), Dynamics::default(), p, None, r),
            r.valid()
        );
        if r.valid() {
            for (i, m) in r.copies([128.; 2]).enumerate() {
                assert_eq!(m.reflected, i % 2 == 0);
                let [x, y] = m.point([p.x, p.y]);
                assert!(e.doc().pixel(0, x as usize, y as usize)[3] > 0);
            }
            assert!(e.end());
            assert_eq!(e.doc().traces(0).unwrap().len(), n as usize);
        } else {
            assert_eq!(e.doc().tile_count(), 0);
        }
    }
}
