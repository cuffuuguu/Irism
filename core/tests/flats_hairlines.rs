//! Low-pressure stroke recovery is inferred from a narrow run of real alpha,
//! independently of the opaque-paper detector.
use irism_core::*;

const W: usize = 143;
const H: usize = 127;
const FILL: Rgba = [83, 155, 177, 255];
const CLEAR: Rgba = [0; 4];

fn reference(alpha: impl Fn(usize, usize) -> u8) -> Engine {
    let mut rgba = vec![0; W * H * 4];
    for (i, c) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        *c = [58, 41, 73, alpha(i % W, i / W)];
    }
    Engine::from_rgba(W, H, &rgba).unwrap()
}

#[test]
fn light_strokes_cross_tile_boundaries_without_rewriting_the_ink() {
    for diagonal in [false, true] {
        let mut e = reference(|x, y| {
            let axis = if diagonal { 32 + y / 2 } else { 64 };
            if x == axis { 34 + (y % 41) as u8 } else { 0 }
        });
        let old = e.doc().layer_rgba(0).unwrap();
        assert!(e.add_flats("pressure"));
        assert!(e.flat_bucket(3, 65, FILL));
        assert_eq!(e.doc().pixel(0, 141, 65), CLEAR);
        assert_eq!(e.doc().layer_rgba(1).unwrap(), old);
        assert!(e.undo());
        assert!(e.flat_settings(0, 0));
        assert!(e.flat_bucket(3, 65, FILL));
        assert_eq!(e.doc().pixel(0, 141, 65), FILL);
    }
}

#[test]
fn broad_washes_and_isolated_specks_remain_open() {
    let mut e = reference(|x, y| {
        if (35..=104).contains(&x) || (x == 10 && y == 7) {
            68
        } else {
            0
        }
    });
    assert!(e.add_flats("wash"));
    assert!(e.flat_settings(10, 0));
    assert!(e.flat_bucket(10, 7, FILL));
    for p in [(14, 9), (37, 65), (71, 118), (138, 116)] {
        assert_eq!(e.doc().pixel(0, p.0, p.1), FILL);
    }
}

#[test]
fn tapered_ends_do_not_consume_the_gap_allowance() {
    let mut e = reference(|x, y| {
        if x == 64 && !(62..=64).contains(&y) {
            42
        } else {
            0
        }
    });
    assert!(e.add_flats("taper"));
    assert!(e.flat_bucket(5, 51, FILL));
    assert_eq!(e.doc().pixel(0, 120, 51), CLEAR);
    assert!(e.undo());
    assert!(e.flat_settings(2, 0));
    assert!(e.flat_bucket(5, 51, FILL));
    assert_eq!(e.doc().pixel(0, 120, 51), FILL);
}

#[test]
fn a_real_opening_in_a_faint_stroke_stays_open_beyond_the_gap_limit() {
    let mut e = reference(|x, y| {
        if x == 63 && !(51..=63).contains(&y) {
            62
        } else {
            0
        }
    });
    assert!(e.add_flats("open"));
    assert!(e.flat_settings(12, 0));
    assert!(e.flat_bucket(3, 7, FILL));
    assert_eq!(e.doc().pixel(0, 137, 106), FILL);
}

#[test]
fn a_low_pressure_section_in_an_otherwise_dark_contour_stops_a_fill() {
    let mut e = reference(|x, y| {
        if y == 64 {
            if (30..=113).contains(&x) { 38 } else { 255 }
        } else {
            0
        }
    });
    assert!(e.add_flats("fade"));
    assert!(e.flat_bucket(52, 25, FILL));
    assert_eq!(e.doc().pixel(0, 49, 97), CLEAR);
    assert!(e.undo());
    assert!(e.flat_settings(0, 0));
    assert!(e.flat_bucket(52, 25, FILL));
    assert_eq!(e.doc().pixel(0, 49, 97), FILL);
}
