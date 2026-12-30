use super::*;
use rusqlite::{Connection, params};

fn pressure(floor: u32, knots: &[(f64, f64)]) -> Vec<u8> {
    let mut bytes = vec![0u8; 48];
    bytes[..4].copy_from_slice(&48u32.to_be_bytes());
    bytes[8..12].copy_from_slice(&16u32.to_be_bytes());
    bytes[12..16].copy_from_slice(&floor.to_be_bytes());
    bytes.extend(
        [12, knots.len() as u32, 16]
            .into_iter()
            .flat_map(u32::to_be_bytes),
    );
    for &(x, y) in knots {
        bytes.extend(x.to_be_bytes());
        bytes.extend(y.to_be_bytes());
    }
    bytes
}

fn primary(edit: &str) -> ImportedBrush {
    let mut db = Connection::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE Variant(BrushSize REAL,BrushSizeEffector BLOB,
        BrushFlowEffector BLOB,BrushUsePatternImage INTEGER,BrushRibbon INTEGER,
        BrushUseWaterColor INTEGER,BrushWaterColor INTEGER,BrushMixColor REAL,BrushMixAlpha REAL,
        BrushMixColorExtension REAL,BrushBlur REAL,BrushBlurLinkSize INTEGER,BrushMixColorEffector BLOB,
        BrushMixAlphaEffector BLOB,BrushBlurEffector BLOB,FlickerReduction INTEGER,BrushUseRevision INTEGER,
        BrushRevision INTEGER,BrushAutoIntervalType INTEGER,BrushInterval REAL,BrushUseIn INTEGER,BrushUseOut INTEGER,
        BrushInOutTarget BLOB);").unwrap();
    db.execute(
        "INSERT INTO Variant VALUES(50,?1,?2,0,1,1,1,70,77,44,0.1,1,?3,?4,?5,15,0,10,1,0.1,0,0,?6)",
        params![
            pressure(
                7,
                &[
                    (0., 14. / 110.),
                    (39. / 110., 27. / 110.),
                    (91. / 110., 78. / 110.),
                    (1., 1.)
                ]
            ),
            pressure(0, &[(0., 0.), (1., 1.)]),
            pressure(50, &[(0., 12. / 110.), (79. / 110., 0.1), (1., 1.)]),
            pressure(18, &[(0., 39. / 110.), (1., 1.)]),
            pressure(0, &[(0., 1.), (98. / 110., 1.), (1., 0.)]),
            [12u32, 1, 12, 1001, 1, 0]
                .into_iter()
                .flat_map(u32::to_be_bytes)
                .collect::<Vec<_>>()
        ],
    )
    .unwrap();
    if !edit.is_empty() {
        db.execute_batch(edit).unwrap();
    }
    let snapshot = db.serialize("main").unwrap();
    sut::decode(&snapshot, "Test").unwrap().brushes.remove(0)
}

fn close(a: f32, b: f32) {
    assert!((a - b).abs() < 1e-5, "{a} != {b}");
}

#[test]
fn pen_up_replaces_provisional_wet_pixels_with_one_undoable_tapered_stroke() {
    let brush = Arc::new(primary(
        "ALTER TABLE Variant ADD COLUMN BrushInLength REAL;
         ALTER TABLE Variant ADD COLUMN BrushOutLength REAL;
         UPDATE Variant SET BrushUseIn=1, BrushUseOut=1, BrushInLength=60,
         BrushOutLength=60, FlickerReduction=0",
    ));
    let mut e = Engine::new(320, 96, 1).unwrap();
    let paint = |e: &mut Engine| {
        assert!(e.begin_imported(
            crate::Brush {
                diameter: 50.,
                ..Default::default()
            },
            brush.preset.dynamics,
            Sample::new(40., 48., 1.),
            Some(brush.clone()),
        ));
        // Even if the tablet sends only two events, the replay should use
        // the full distance and keep both pressure endpoints in the trace.
        e.push(Sample::new(280., 48., 1.));
        for x in [24, 160, 296] {
            assert_ne!(e.doc().pixel(0, x, 48)[3], 0, "provisional x={x}");
        }
    };
    paint(&mut e);
    e.cancel();
    assert_eq!(e.doc().tile_count(), 0);
    assert_eq!(e.history_position(), (0, 0));
    paint(&mut e);
    assert!(e.end());
    assert_eq!(e.history_position(), (1, 1));
    assert_eq!(e.doc().pixel(0, 24, 48)[3], 0);
    assert_eq!(e.doc().pixel(0, 296, 48)[3], 0);
    assert_ne!(e.doc().pixel(0, 160, 48)[3], 0);
    let traces = e.doc().traces(0).unwrap();
    assert_eq!(traces.len(), 1);
    assert_eq!(traces[0].path.len(), 2);
    let pixels = e.doc().layer_rgba(0).unwrap();
    assert!(e.undo());
    assert_eq!(e.doc().tile_count(), 0);
    assert!(e.redo());
    assert!(pixels == e.doc().layer_rgba(0).unwrap());
    assert!(
        pixels
            == Engine::decode(&e.doc().encode())
                .unwrap()
                .doc()
                .layer_rgba(0)
                .unwrap()
    );
}

#[test]
fn csp_finish_preserves_endpoints_pressure_and_corners() {
    let brush = primary("UPDATE Variant SET BrushUseRevision=1,BrushRevision=65");
    let path: Vec<_> = (0..41)
        .map(|i| {
            Sample::new(
                i as f32,
                if i % 2 == 0 { 0. } else { 0.45 },
                0.2 + i as f32 * 0.015,
            )
            .pen(i as f32, -12., i * 4)
        })
        .collect();
    let revised = brush.csp_finish(&path, 25.).unwrap();
    assert_eq!(revised.len(), path.len());
    assert_eq!(revised.first(), path.first());
    assert_eq!(revised.last(), path.last());
    assert!(revised[19].y - revised[20].y < 0.22);
    for (a, b) in path.iter().zip(&revised) {
        assert_eq!(
            (a.pressure, a.tilt_x, a.tilt_y, a.ms),
            (b.pressure, b.tilt_x, b.tilt_y, b.ms)
        );
    }
    let corner = [
        Sample::new(0., 0., 1.),
        Sample::new(24., 0., 0.9),
        Sample::new(24., 24., 0.8),
    ];
    assert!(brush.csp_finish(&corner, 20.).is_none());
    assert!(brush.csp_finish(&path[..1], 25.).is_none());
    assert!(brush.csp_finish(&[path[0]; 8], 25.).is_none());
    let mut bad = path.clone();
    bad[2].x = f32::NAN;
    assert!(brush.csp_finish(&bad, 25.).is_none());
}

#[test]
fn csp_finish_resampling_keeps_same_arc_length_response() {
    let brush = primary("UPDATE Variant SET BrushUseRevision=1,BrushRevision=60");
    let mut coarse = vec![];
    let mut fine = vec![];
    for i in 0..17 {
        let p = Sample::new(4. * i as f32, if i % 2 == 0 { 0. } else { 1. }, 0.6);
        coarse.push(p);
        fine.push(p);
        if i != 16 {
            fine.push(Sample::new(p.x + 2., 0.5, 0.6));
            if i % 3 == 0 {
                fine.push(Sample::new(p.x + 2., 0.5, 0.7));
            }
        }
    }
    let a = brush.csp_finish(&coarse, 24.).unwrap();
    let b = brush.csp_finish(&fine, 24.).unwrap();
    for (point, fine_point) in a.iter().zip(
        fine.iter()
            .zip(&b)
            .filter(|(p, _)| p.x % 4. == 0.)
            .map(|(_, q)| q),
    ) {
        close(point.x, fine_point.x);
        close(point.y, fine_point.y);
    }
}

#[test]
fn csp_finish_tapers_independent_outputs_over_distance() {
    let mut brush = primary(
        "ALTER TABLE Variant ADD COLUMN BrushInLength REAL;
        ALTER TABLE Variant ADD COLUMN BrushOutLength REAL;
        UPDATE Variant SET BrushUseIn=1,BrushUseOut=1,BrushInLength=20,BrushOutLength=40",
    );
    let path = [Sample::new(0., 0., 0.4), Sample::new(100., 0., 0.75)];
    assert_eq!(brush.csp_finish(&path, 50.).unwrap(), path);
    assert_eq!(brush.csp_envelope(0., 100.), [0., 1.]);
    assert_eq!(brush.csp_envelope(10., 100.), [0.5, 1.]);
    assert_eq!(brush.csp_envelope(55., 100.), [1., 1.]);
    assert_eq!(brush.csp_envelope(80., 100.), [0.5, 1.]);
    assert_eq!(brush.csp_envelope(100., 100.), [0., 1.]);
    assert_eq!(brush.csp_envelope(4., 12.), [1., 1.]);
    assert_eq!(brush.csp_envelope(0., 0.5), [1., 1.]);
    assert!(
        brush
            .csp_finish(&[path[0], Sample::new(0.5, 0., 1.)], 50.)
            .is_none()
    );
    let t = brush.mapping.csp.as_mut().unwrap().taper.as_mut().unwrap();
    t.by_ratio = true;
    t.targets = vec![(112, 20), (1001, 40)];
    assert_eq!(brush.csp_envelope(20., 200.), brush.csp_envelope(10., 100.));
    let [size, opacity] = brush.csp_envelope(0., 200.);
    close(size, 0.4);
    close(opacity, 0.2);
    let t = brush.mapping.csp.as_mut().unwrap().taper.as_mut().unwrap();
    t.by_ratio = false;
    t.start = Some(100.);
    t.end = Some(100.);
    t.targets = vec![(112, 0)];
    assert_eq!(brush.csp_envelope(5., 10.), [1., 1.]);
    assert_eq!(brush.csp_envelope(0., 10.), [1., 0.]);
    brush
        .mapping
        .csp
        .as_mut()
        .unwrap()
        .taper
        .as_mut()
        .unwrap()
        .targets = vec![(1082, 50)];
    assert!(brush.csp_finish(&path, 10.).is_none());
}

#[test]
fn csp_speed_stabilization_is_optional_and_backwards_compatible() {
    let mut brush = primary(
        "ALTER TABLE Variant ADD COLUMN FlickerReductionBySpeed INTEGER;
        ALTER TABLE Variant ADD COLUMN FlickerReductionBySpeedType INTEGER;
        UPDATE Variant SET FlickerReductionBySpeed=1,FlickerReductionBySpeedType=0",
    );
    assert_eq!(brush.csp_stabilizer(0.6, 0.), 0.6);
    assert!(brush.csp_stabilizer(0.6, 2.) < 0.6);
    brush.mapping.csp.as_mut().unwrap().speed_stabilization = Some(1);
    assert!(brush.csp_stabilizer(0.6, 0.02) > 0.6);
    assert_eq!(brush.csp_stabilizer(0.6, 2.), 0.6);
    assert_eq!(brush.csp_stabilizer(0., 0.3), 0.);
    assert_eq!(brush.csp_stabilizer(0.6, f32::NAN), 0.6);
    brush.mapping.csp = Some(serde_json::from_str("{}").unwrap());
    assert_eq!(brush.csp_stabilizer(0.6, 1.), 0.6);
    assert!(
        brush
            .csp_finish(&[Sample::new(0., 0., 1.); 3], 16.)
            .is_none()
    );
}

fn verify(brush: &ImportedBrush, expected_size: f32) {
    let d = brush.preset.dynamics;
    assert_eq!(brush.tip_count(), 0);
    assert_eq!(brush.preset.tool, Tool::Water);
    close(brush.preset.size, expected_size);
    close(
        brush.csp_spacing(d, expected_size),
        (expected_size * 0.02).max(0.42),
    );
    close(d.stabilizer, 0.15);
    close(d.min_size, 0.07);
    close(brush.size_at(39. / 110.), 27. / 110.);
    close(brush.flow_at(0.3), 0.3);
    close(brush.csp_spacing(d, 50.), 1.);
    close(brush.csp_spacing(d, 1.), 0.42);
    let p = brush.controls().csp.unwrap();
    close(p.amount, 0.7);
    close(p.density, 0.77);
    close(p.stretch, 0.44);
    close(p.bleed, 0.001);
    let low = brush.csp_paint_at(0.).unwrap();
    close(low.amount, 0.7 * (0.5 + 0.5 * 12. / 110.));
    close(low.density, 0.77 * (0.18 + 0.82 * 39. / 110.));
    close(low.bleed, 0.001);
    let mid = brush.csp_paint_at(79. / 110.).unwrap();
    close(mid.amount, 0.385);
    close(mid.stretch, 0.44);
    close(mid.bleed, 0.001);
    let full = brush.csp_paint_at(1.).unwrap();
    close(full.amount, 0.7);
    close(full.density, 0.77);
    close(full.bleed, 0.);
    let mapping = brush.mapping.csp.as_ref().unwrap();
    assert!(mapping.valid() && mapping.post_correction.is_none() && mapping.taper.is_none());
}

#[test]
fn csp_main_watercolour_parameters_survive_library_reload() {
    let brush = primary("");
    verify(&brush, 50.);
    assert!(!brush.partial);
    let mut library = BrushLibrary::open(Path::new(":memory:")).unwrap();
    let mut pack = BrushPack::default();
    pack.push(brush).unwrap();
    let id = library.add_pack(&pack).unwrap()[0];
    verify(&library.get(id).unwrap(), 50.);
}

#[test]
fn csp_malformed_pressure_channels_are_not_applied() {
    for points in [
        vec![],
        vec![[0., 1.]],
        vec![[0., 0.], [1., 0.]],
        vec![[0., 1.], [0.5, 0.]],
        vec![[0., 1.], [0.75, 0.5], [0.3, 0.2], [1., 0.]],
        vec![[0., f32::NAN], [1., 0.]],
    ] {
        assert!(!Response { floor: 0., points }.valid());
    }
    let brush =
        primary("UPDATE Variant SET BrushMixColorEffector=zeroblob(48),BrushBlurEffector=NULL");
    let p = brush.csp_paint_at(1.).unwrap();
    close(p.amount, 0.7);
    close(p.bleed, 0.001);
}

#[test]
fn csp_disabled_and_incomplete_channels_do_not_eat_paint() {
    let brush = primary(
        "UPDATE Variant SET BrushUseWaterColor=0, BrushUseRevision=1, BrushUseIn=1,BrushAutoIntervalType=0,BrushInterval=8",
    );
    assert!(brush.csp_paint_at(1.).is_none());
    close(brush.preset.dynamics.stabilizer, 0.15);
    close(brush.csp_spacing(brush.preset.dynamics, 50.), 4.);
    let settings = brush.mapping.csp.unwrap();
    assert!(settings.taper.is_some());
    close(settings.post_correction.unwrap(), 0.1);
    let mut brush = primary(
        "UPDATE Variant SET BrushWaterColor=0,BrushMixColorEffector=NULL,BrushMixAlphaEffector=x'00'",
    );
    let p = brush.csp_paint_at(0.).unwrap();
    close(p.bleed, 0.);
    close(p.amount, 0.70);
    close(p.density, 0.77);
    let mut controls = brush.controls();
    controls.csp.as_mut().unwrap().bleed = 0.41;
    brush.preset.tip_controls = Some(controls);
    close(brush.csp_paint_at(1.).unwrap().bleed, 0.41);
    brush.mapping.csp = None;
    close(brush.csp_paint_at(0.).unwrap().bleed, 0.41);
    let mut other = ImportedBrush::new("manual", BrushFormat::Png);
    other.preset.tip_controls = Some(controls);
    close(other.csp_paint_at(0.).unwrap().amount, 0.70);
    close(
        other.csp_spacing(Dynamics::default(), 40.),
        40. * Dynamics::default().spacing,
    );
}

#[test]
#[ignore = "Read-only check of the installed artist brush"]
fn csp_installed_main_watercolour() {
    let path = std::path::PathBuf::from(std::env::var_os("APPDATA").unwrap())
        .join("CELSYSUserData/CELSYS/CLIPStudioPaintVer1_5_0/Tool/EditImageTool.todb");
    let mut limit = MAX_FILE as u64;
    let pack = import_local_todb(&path, &mut limit).unwrap();
    let wanted =
        std::env::var("IRISM_CSP_NAME").expect("set IRISM_CSP_NAME to the reference brush");
    let brush = pack
        .brushes
        .iter()
        .find(|b| b.preset.name == wanted)
        .expect("reference brush missing from the imported palette");
    let expected_size = std::env::var("IRISM_CSP_SIZE")
        .unwrap_or_else(|_| "50".into())
        .parse::<f32>()
        .expect("reference diameter in px");
    verify(brush, expected_size);
    println!("Verified CSP native settings at {expected_size} px");
}

#[test]
fn wet_round_fast_path_matches_full_selection_across_tiles() {
    use std::sync::Arc;
    let tip = Arc::new(primary(""));
    let mut base = Engine::new(301, 178, 1).unwrap();
    assert!(base.gradient(
        [34., 44.],
        [181., 97.],
        [210, 68, 31, 232],
        [17, 85, 225, 57],
        false
    ));
    let run = |select: bool| {
        let mut e = Engine::from_snapshot(base.snapshot().unwrap());
        if select {
            assert!(e.select_rect([0, 0, 301, 178], false, crate::Combine::Replace));
        }
        let b = crate::Brush {
            diameter: 172.,
            rgb: [230, 166, 19],
            ..Default::default()
        };
        let p = Sample::new(88.8, 75.1, 0.83);
        assert!(e.begin_imported(b, tip.preset.dynamics, p, Some(tip.clone())));
        e.push(Sample::new(135.3, 95.8, 1.));
        assert!(e.end());
        e.doc().layer_rgba(0).unwrap()
    };
    let a = run(false);
    let b = run(true);
    assert_eq!(a.len(), b.len());
    assert_eq!(a.iter().zip(b).filter(|(x, y)| **x != *y).count(), 0);
}
#[test]
fn wet_cancel_lock_and_selection_protect_paper() {
    use std::sync::Arc;
    let tip = Arc::new(primary(""));
    let mut e = Engine::new(180, 120, 1).unwrap();
    assert!(e.select_rect([18, 20, 90, 100], false, crate::Combine::Replace));
    assert!(e.fill([5, 70, 144, 122]));
    e.deselect();
    assert!(e.alpha_lock(true));
    let src = e.doc().layer_rgba(0).unwrap();
    let run = |e: &mut Engine| {
        assert!(e.begin_imported(
            crate::Brush {
                diameter: 50.,
                rgb: [211, 43, 18],
                ..Default::default()
            },
            tip.preset.dynamics,
            Sample::new(20., 50., 0.65),
            Some(tip.clone())
        ));
        e.push(Sample::new(156., 54., 1.));
    };
    run(&mut e);
    e.cancel();
    assert!(src == e.doc().layer_rgba(0).unwrap());
    run(&mut e);
    assert!(e.end());
    let result = e.doc().layer_rgba(0).unwrap();
    assert!(src != result);
    for (a, b) in src.chunks_exact(4).zip(result.chunks_exact(4)) {
        assert_eq!(a[3], b[3]);
        if a[3] == 0 {
            assert_eq!(a, b);
        }
    }
    assert!(e.undo());
    assert!(src == e.doc().layer_rgba(0).unwrap());
}
