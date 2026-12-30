use super::*;
use crate::{Brush, Combine};
use rusqlite::Connection;

fn ribbon(w: usize, h: usize, pixels: Vec<u8>) -> ImportedBrush {
    let db = Connection::open_in_memory().unwrap();
    let mut brush = ImportedBrush::new("Pattern", BrushFormat::Sut);
    brush.shapes.push(Mask::new(w, h, pixels).unwrap());
    db.query_row("SELECT 1 AS BrushRibbon", [], |row| {
        brush.load_ribbon(row);
        Ok(())
    })
    .unwrap();
    assert!(brush.is_ribbon());
    brush
}

fn draw(brush: ImportedBrush, path: &[(f32, f32)], clip: bool) -> Engine {
    let mut engine = Engine::new(128, 128, 1).unwrap();
    if clip {
        assert!(engine.select_rect([8, 0, 20, 120], false, Combine::Replace));
    }
    let start = Sample::new(path[0].0, path[0].1, 1.);
    let d = brush.preset.dynamics;
    assert!(engine.begin_imported(
        Brush {
            diameter: 8.,
            ..Brush::default()
        },
        d,
        start,
        Some(Arc::new(brush))
    ));
    for &(x, y) in &path[1..] {
        engine.push(Sample::new(x, y, 1.));
    }
    assert!(engine.end());
    engine
}
fn alpha(e: &Engine, x: usize, y: usize) -> u8 {
    e.doc().pixel(0, x, y)[3]
}

#[test]
fn ribbon_requires_a_tip_and_survives_library_reload() {
    let db = Connection::open_in_memory().unwrap();
    let mut blank = ImportedBrush::new("Standard", BrushFormat::Sut);
    db.query_row("SELECT 1 AS BrushRibbon", [], |row| {
        blank.load_ribbon(row);
        Ok(())
    })
    .unwrap();
    assert!(!blank.is_ribbon());
    let mut pack = BrushPack::default();
    pack.push(ribbon(8, 8, vec![255; 64])).unwrap();
    let mut library = BrushLibrary::open(Path::new(":memory:")).unwrap();
    let id = library.add_pack(&pack).unwrap()[0];
    let mut loaded = library.get(id).unwrap();
    assert!(loaded.is_ribbon());
    db.query_row("SELECT 0 AS BrushRibbon", [], |row| {
        loaded.load_ribbon(row);
        Ok(())
    })
    .unwrap();
    assert!(!loaded.is_ribbon());
}

#[test]
fn ribbon_phase_ignores_packet_boundaries_and_dab_spacing() {
    let ramp = [20, 50, 80, 110, 140, 170, 200, 230];
    let mut b = ribbon(8, 8, ramp.repeat(8));
    let single = draw(b.clone(), &[(4., 16.), (100., 16.)], false);
    b.preset.dynamics.spacing = 1.;
    let dense = draw(
        b,
        &[
            (4., 16.),
            (7., 16.),
            (12., 16.),
            (21., 16.),
            (63., 16.),
            (77., 16.),
            (100., 16.),
        ],
        false,
    );
    assert_eq!(alpha(&single, 3, 16), 0);
    assert_eq!(alpha(&single, 100, 16), 0);
    for x in 4..100 {
        assert!(
            alpha(&single, x, 16).abs_diff(ramp[(x - 4) % 8]) <= 1,
            "x={x}"
        );
        assert!(alpha(&single, x, 16).abs_diff(alpha(&dense, x, 16)) <= 1);
    }
}

#[test]
fn ribbon_turn_transports_phase_and_fills_outer_join() {
    let b = ribbon(8, 8, [50, 75, 100, 125, 150, 175, 200, 225].repeat(8));
    let e = draw(b, &[(8., 16.), (27., 16.), (27., 46.)], false);
    // Five pixels after the bend, total arc length is 24.5 px.
    assert!(alpha(&e, 26, 21).abs_diff(50) <= 1);
    assert!(alpha(&e, 28, 14) > 0);
    assert_eq!(alpha(&e, 35, 8), 0);
}

#[test]
fn ribbon_changes_frame_only_on_repeat_and_obeys_selection() {
    let mut b = ribbon(8, 8, vec![200; 64]);
    b.shapes.push(Mask::new(8, 8, vec![80; 64]).unwrap());
    let mut e = draw(b, &[(4., 16.), (7., 16.), (32., 16.)], true);
    for (x, want) in [(7, 0), (8, 200), (11, 200), (12, 80), (19, 80), (20, 0)] {
        assert_eq!(alpha(&e, x, 16), want, "x={x}");
    }
    assert!(e.undo());
    assert_eq!(alpha(&e, 8, 16), 0);
    assert!(e.redo());
    assert_eq!(alpha(&e, 8, 16), 200);
}

#[test]
fn vertical_bitmap_and_flips_follow_the_path() {
    let mut b = ribbon(8, 16, (0..16u8).flat_map(|i| [16 * i; 8]).collect());
    let e = draw(b.clone(), &[(8., 8.), (8., 64.)], false);
    assert!(alpha(&e, 8, 10) < alpha(&e, 8, 21));
    let mut controls = b.controls();
    controls.reverse_y = true;
    b.preset.tip_controls = Some(controls);
    let flipped = draw(b, &[(8., 8.), (8., 64.)], false);
    assert!(alpha(&flipped, 8, 10) > alpha(&flipped, 8, 21));
}

#[test]
fn half_pixel_boundaries_do_not_punch_holes_or_repaint() {
    let mut b = ribbon(8, 8, vec![123; 64]);
    b.preset.dynamics.build_up = true;
    let e = draw(
        b,
        &[(4.5, 32.), (14.5, 32.), (25.5, 32.), (92.5, 32.)],
        false,
    );
    for x in 4..92 {
        assert_eq!(alpha(&e, x, 32), 123, "pixel at x={x}");
    }
    assert_eq!(alpha(&e, 92, 32), 0);
}
