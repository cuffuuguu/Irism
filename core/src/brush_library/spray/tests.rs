use super::*;
use crate::{Brush, Combine, Symmetry};
use rusqlite::{Connection, params};

fn effector(flags: u32, floor: u32, random: u32) -> Vec<u8> {
    let mut data: Vec<_> = [
        44u32, 0xf0, flags, floor, 0, 0, random, 0, 0, 0, 100, 12, 3, 16,
    ]
    .into_iter()
    .flat_map(u32::to_be_bytes)
    .collect();
    data.extend(
        [0f64, 0., 0.5, 0.25, 1., 1.]
            .into_iter()
            .flat_map(f64::to_be_bytes),
    );
    data
}

fn imported(edit: &str) -> ImportedBrush {
    let mut db = Connection::open_in_memory().unwrap();
    db.execute_batch(
        "CREATE TABLE Variant(
        BrushSize REAL,BrushUseSpray INTEGER,BrushInterval REAL,BrushSpraySize REAL,
        BrushSpraySizeSyncBrushSize INTEGER,BrushSprayDensity INTEGER,BrushSprayBias INTEGER,
        BrushRotationInSpray REAL,BrushRotationEffectorInSpray INTEGER,
        BrushRotationRandomInSpray REAL,BrushSpraySizeEffector BLOB,BrushSprayDensityEffector BLOB
    );",
    )
    .unwrap();
    db.execute(
        "INSERT INTO Variant VALUES(64,1,25,4,1,4,25,90,129,50,?1,?2)",
        params![effector(0x90, 20, 50), effector(0x10, 0, 0)],
    )
    .unwrap();
    db.execute_batch(edit).unwrap();
    let bytes = db.serialize("main").unwrap();
    sut::decode(&bytes, "Synthetic spray")
        .unwrap()
        .brushes
        .remove(0)
}

#[test]
fn csp_spray_pressure_link_rotation_and_library_round_trip() {
    let brush = imported("");
    let check = |brush: &ImportedBrush| {
        assert!(brush.is_spray());
        let weak = brush.spray_group(64., 0.5).unwrap();
        assert!((weak.diameter - 1.6).abs() < 1e-5);
        assert_eq!(weak.density, 1.);
        assert_eq!(
            (weak.bias, weak.random_angle, weak.size_floor),
            (0.25, 0.5, 0.5)
        );
        assert!((weak.angle.to_degrees() - 90.).abs() < 0.001);
        let strong = brush.spray_group(128., 1.).unwrap();
        assert_eq!((strong.diameter, strong.density), (8., 4.));
    };
    check(&brush);
    let mut lib = BrushLibrary::open(Path::new(":memory:")).unwrap();
    let mut pack = BrushPack::default();
    pack.push(brush).unwrap();
    let id = lib.add_pack(&pack).unwrap()[0];
    check(&lib.get(id).unwrap());
    let fixed =
        imported("UPDATE Variant SET BrushSpraySizeSyncBrushSize=0,BrushRotationEffectorInSpray=1");
    let group = fixed.spray_group(256., 1.).unwrap();
    assert_eq!((group.diameter, group.random_angle), (4., 0.));
    assert!(!imported("UPDATE Variant SET BrushUseSpray=0").is_spray());
}

#[test]
fn csp_spray_malformed_channels_are_bounded() {
    let brush = imported(
        "UPDATE Variant SET BrushSpraySize=999999, BrushSprayBias=-999, BrushSprayDensity=200,
                        BrushSprayDensityEffector=x'00',BrushSpraySizeEffector=zeroblob(12)",
    );
    assert!(brush.partial && brush.valid());
    let group = brush.spray_group(2048., 0.1).unwrap();
    assert_eq!(
        (group.diameter, group.density, group.bias),
        (2048., 10., -1.)
    );
    let mut settings = brush.mapping.spray.unwrap();
    settings.angle = f32::NAN;
    assert!(!settings.valid());
}

fn stroke(brush: Arc<ImportedBrush>, packets: usize, mirror: bool, clip: bool) -> Engine {
    let mut e = Engine::new(384, 160, 1).unwrap();
    if clip {
        assert!(e.select_rect([192, 0, 384, 160], false, Combine::Replace));
    }
    let b = Brush {
        diameter: 64.,
        ..Default::default()
    };
    let r = Symmetry {
        enabled: mirror,
        ..Default::default()
    };
    let d = brush.preset.dynamics;
    assert!(e.begin_symmetric(b, d, Sample::new(58., 80., 1.), Some(brush), r));
    for j in 1..=packets {
        e.push(Sample::new(58. + 96. * j as f32 / packets as f32, 80., 1.));
    }
    assert!(e.end());
    e
}

#[test]
fn csp_spray_follows_distance_not_packets_and_replays_identically() {
    let brush = Arc::new(imported(""));
    let one = stroke(brush.clone(), 1, false, false);
    let many = stroke(brush.clone(), 96, false, false);
    let expected = one.doc().layer_rgba(0).unwrap();
    assert_eq!(expected, many.doc().layer_rgba(0).unwrap());
    let painted = expected.chunks_exact(4).filter(|p| p[3] != 0).count();
    assert!(
        (30..3500).contains(&painted),
        "expected sparse particles, got {painted} pixels"
    );
    let mut both = stroke(brush.clone(), 12, true, false);
    assert_eq!(both.history_position(), (1, 1));
    let mirror_only = stroke(brush, 12, true, true);
    for y in 0..160 {
        for x in 0..192 {
            let p = both.doc().pixel(0, x, y);
            let q = both.doc().pixel(0, 383 - x, y);
            assert!(p[3].abs_diff(q[3]) <= 1);
            assert_eq!(q, mirror_only.doc().pixel(0, 383 - x, y));
            assert_eq!(mirror_only.doc().pixel(0, x, y), [0; 4]);
        }
    }
    let proof = both.doc().layer_rgba(0).unwrap();
    assert!(both.undo());
    assert_eq!(both.doc().tile_count(), 0);
    assert!(both.redo());
    assert_eq!(both.doc().layer_rgba(0).unwrap(), proof);
}

#[test]
fn csp_spray_rotates_asymmetric_particle_tips_and_cancellation_discards_all_particles() {
    let mut brush = imported(
        "UPDATE Variant SET BrushSpraySize=12, BrushSprayDensity=2, BrushRotationEffectorInSpray=1, BrushRotationInSpray=0",
    );
    let pixels = (0..12 * 12)
        .map(|i| if i % 12 < 3 && i / 12 < 8 { 255 } else { 0 })
        .collect();
    brush.shapes.push(Mask::new(12, 12, pixels).unwrap());
    let horizontal = stroke(Arc::new(brush.clone()), 1, false, false);
    brush.mapping.spray.as_mut().unwrap().angle = 90.;
    let turned = stroke(Arc::new(brush.clone()), 1, false, false);
    assert_ne!(horizontal.doc().layer_rgba(0), turned.doc().layer_rgba(0));
    let mut e = Engine::new(160, 160, 1).unwrap();
    let d = brush.preset.dynamics;
    let b = Brush {
        diameter: 64.,
        ..Default::default()
    };
    assert!(e.begin_imported(b, d, Sample::new(80., 80., 1.), Some(Arc::new(brush))));
    assert!(
        e.doc()
            .layer_rgba(0)
            .unwrap()
            .chunks_exact(4)
            .any(|p| p[3] != 0)
    );
    e.cancel();
    assert!(!e.can_undo());
    assert_eq!(e.doc().tile_count(), 0);
}
