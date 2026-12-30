use super::*;
use rusqlite::Connection;

fn fixture(fields: &str, mask: Option<Mask>) -> ImportedBrush {
    let c = Connection::open_in_memory().unwrap();
    let sql = format!("SELECT 1 AS UseDualBrush, {fields}");
    let mut b = ImportedBrush::new("Test", BrushFormat::Sut);
    b.preset.size = 40.;
    c.query_row(&sql, [], |row| {
        b.load_dual(row, mask);
        Ok(())
    })
    .unwrap();
    assert!(b.valid());
    b
}

fn dotted(mode: u8, packet: usize, hover: bool) -> Engine {
    let tip = fixture(
        &format!(
            "0 AS DualUsePatternImage, 8 AS DualSize, 250 AS DualInterval,
             0 AS DualAntiAlias, {mode} AS DualBrushCompositeMode"
        ),
        None,
    );
    assert_eq!(tip.dual_step(40., 1.), Some(20.));
    let mut e = Engine::new(384, 80, 1).unwrap();
    let start = Sample::new(24., 40., if hover { 0. } else { 1. });
    assert!(e.begin_symmetric(
        crate::Brush {
            diameter: 40.,
            ..Default::default()
        },
        Dynamics {
            spacing: 0.125,
            ..Default::default()
        },
        start,
        Some(Arc::new(tip)),
        crate::Symmetry {
            enabled: true,
            ..Default::default()
        },
    ));
    if hover {
        e.push(Sample::new(24., 40., 1.));
    }
    for x in (1..=120).filter(|x| x % packet == 0 || *x == 120) {
        e.push(Sample::new((24 + x) as f32, 40., 1.));
    }
    assert!(e.end());
    assert_eq!(e.history_position(), (1, 1));
    assert_eq!(e.doc().traces(0).unwrap().len(), 2);
    e
}

#[test]
fn dual_spacing_crosses_tile_boundaries_and_survives_stationary_pressure_start() {
    let mut e = dotted(1, 120, false);
    let pixels = e.doc().layer_rgba(0).unwrap();
    for x in (24..=144).step_by(20) {
        for x in [x, 383 - x] {
            assert_eq!(e.doc().pixel(0, x, 40)[3], 255, "missing dot at {x}");
            assert_eq!(e.doc().pixel(0, x + 10, 40)[3], 0, "filled gap at {x}");
        }
    }
    assert!(e.undo());
    assert_eq!(e.doc().tile_count(), 0);
    assert!(e.redo());
    assert!(pixels == e.doc().layer_rgba(0).unwrap());
    for packet in [1, 7, 120] {
        for hover in [false, true] {
            let other = dotted(1, packet, hover);
            assert!(
                pixels == other.doc().layer_rgba(0).unwrap(),
                "packet={packet} hover={hover}"
            );
        }
    }
}

#[test]
fn later_subtracting_stamps_cut_through_the_previous_primary_impression() {
    for mode in [3, 12] {
        let e = dotted(mode, 7, false);
        for x in (24..=144).step_by(20) {
            for x in [x, 383 - x] {
                assert_eq!(e.doc().pixel(0, x, 40)[3], 0, "mode={mode} x={x}");
                assert_eq!(e.doc().pixel(0, x + 10, 40)[3], 255);
            }
        }
    }
}

#[test]
fn explicit_round_secondary_does_not_require_primary_bitmap() {
    let mut b=fixture("0 AS DualUsePatternImage, 20 AS DualSize, 25 AS DualInterval, 50 AS DualFlow,
      50 AS DualThickness, 1 AS DualVerticalThicknes, 0 AS DualAntiAlias, 1 AS DualBrushCompositeMode",None);
    assert!(b.has_secondary());
    assert_eq!(b.dual_step(40., 1.), Some(5.));
    assert_eq!(b.dual_step(80., 1.), Some(10.));
    let dab = b.dual_mask(40., 1., 0, 0.).unwrap();
    assert_eq!(dab.coverage(7., 0.), 0.5);
    assert_eq!(dab.coverage(0., 7.), 0.);
    assert_eq!(b.dual_combine(0.8, 0.5), 0.4);
    b.mapping.controls.dual_angle = 90.;
    let dab = b.dual_mask(40., 1., 0, 0.).unwrap();
    assert_eq!(dab.coverage(7., 0.), 0.);
    assert_eq!(dab.coverage(0., 7.), 0.5);
    b.mapping.controls.dual_depth = 0.;
    assert_eq!(b.dual_step(40., 1.), None);
    assert_eq!(b.dual_combine(0.9, 0.), 0.9);
}

#[test]
fn missing_pattern_and_unknown_tip_never_fabricate_a_circle() {
    for fields in ["1 AS DualUsePatternImage", "10 AS DualSize"] {
        let b = fixture(fields, None);
        assert!(!b.has_secondary());
        assert!(b.dual_mask(40., 1., 1, 0.).is_none());
        assert!(b.notices().contains(&BrushNotice::DualMissing));
        assert_eq!(b.dual_combine(0.25, 0.), 0.25);
    }
}

#[test]
fn unlinked_bitmap_keeps_its_diameter_flip_and_pressure_mapping() {
    let mask = Mask::new(2, 1, vec![255, 0]).unwrap();
    let b = fixture(
        "1 AS DualUsePatternImage,20 AS DualSize,0 AS SyncDualBrushSize,
       1 AS DualPatternReverseHorizontal,20 AS DualInterval,2 AS DualAutoIntervalType,
       x'00000014000000f0000000100000003200000064' AS DualSizeEffector",
        Some(mask),
    );
    assert_eq!(b.dual_step(80., 1.), Some(1.));
    assert_eq!(b.dual_step(80., 0.), Some(0.5));
    let m = b.dual_mask(40., 1., 7, 0.).unwrap();
    assert_eq!(m.coverage(5., 0.), 1.);
    assert_eq!(m.coverage(-5., 0.), 0.);
    assert_eq!(m.coverage(0., 6.), 0.);
    let mut pack = BrushPack::default();
    pack.push(b).unwrap();
    let mut library = BrushLibrary::open(Path::new(":memory:")).unwrap();
    let id = library.add_pack(&pack).unwrap()[0];
    let loaded = library.get(id).unwrap();
    assert!(loaded.has_secondary());
    assert_eq!(loaded.dual_step(80., 0.), Some(0.5));
    assert_eq!(
        loaded.dual_mask(40., 1., 7, 0.).unwrap().coverage(5., 0.),
        1.
    );
}

#[test]
fn independent_spray_is_bounded_repeatable_and_varies_per_stamp() {
    let b = fixture(
        "0 AS DualUsePatternImage,1 AS DualUseSpray,6 AS DualSpraySize,
       12 AS DualSprayDensity,0 AS DualBrushCompositeMode,0 AS DualSprayBias",
        None,
    );
    let sweep = |serial| {
        let dab = b.dual_mask(40., 1., serial, 0.).unwrap();
        assert!(dab.radius() <= 25.);
        (-25..=25)
            .flat_map(|y| (-25..=25).map(move |x| (x, y)))
            .map(|(x, y)| dab.coverage(x as f32, y as f32))
            .collect::<Vec<_>>()
    };
    let samples = sweep(25);
    assert_eq!(samples, sweep(25));
    assert_ne!(samples, sweep(26));
    assert!(samples.iter().any(|&a| a > 0.));
    assert!(b.dual_outside());
}

#[test]
fn old_manual_pair_and_all_coverage_modes() {
    let mut b = fixture("0 AS DualUsePatternImage,1 AS DualBrushCompositeMode", None);
    for mode in 0..=12 {
        b.mapping.dual.as_mut().unwrap().mode = mode;
        let mut outside = false;
        for p in [0., 0.2, 0.7, 1.] {
            for s in [0., 0.5, 1.] {
                let v = b.dual_combine(p, s);
                assert!((0.0..=1.).contains(&v));
                outside |= p == 0. && v > 0.;
            }
        }
        assert_eq!(b.dual_outside(), outside);
    }
    b.shapes.push(Mask::new(1, 1, vec![255]).unwrap());
    let paired = b.with_secondary(&b, "Manual").unwrap();
    assert!(paired.has_secondary());
    assert!(paired.mapping.dual.is_none());
    assert_eq!(paired.dual_step(20., 1.), None);
    assert!(paired.mapping.secondary.is_some());
    let old: Mapping = serde_json::from_str("{}").unwrap();
    assert!(old.dual.is_none());
    assert!(old.valid());
}
