//! Edge ownership in the automatically repaired band of a regional fill.
use irism_core::*;

#[test]
fn a_single_bucket_respects_a_prior_hint_boundary_but_a_sweep_is_explicit() {
    let mut e = art(5, 2, false, |_, _| false);
    assert!(e.add_flat_hint(&[[20., 40.]], RED));
    assert!(e.add_flat_hint(&[[113., 40.]], BLUE));
    assert!(e.apply_flat_hints());
    let green = [17, 158, 102, 255];
    assert!(e.flat_bucket(62, 40, green));
    assert_eq!(at(&e, 5, 40), green);
    assert_eq!(at(&e, 132, 40), BLUE);
    assert!(e.flat_drag(&[[62.1, 40.1], [62.75, 40.25]], RED));
    assert_eq!(at(&e, 132, 40), BLUE);
    assert!(e.flat_drag(&[[12., 40.], [114., 40.]], RED));
    assert_eq!(at(&e, 132, 40), RED);
}

#[test]
fn repaired_lines_reveal_new_paper_without_erasing_the_neighbour_colour() {
    let mut e = art(0, 0, false, |x, _| x == 64);
    assert!(e.flat_bucket(32, 14, RED));
    assert!(e.flat_bucket(99, 39, BLUE));
    let paint = e.doc().active();
    assert!(e.select(e.doc().flat_source(paint).unwrap()));
    let eraser = Brush {
        tip: Tip::Eraser,
        diameter: 9.,
        ..Brush::default()
    };
    assert!(e.begin(eraser, Sample::new(64.5, 45.5, 1.)));
    assert!(e.end());
    assert!(e.select(paint));
    assert_eq!(at(&e, 64, 45), EMPTY);
    let green = [40, 162, 128, 255];
    assert!(e.flat_bucket(40, 53, green));
    assert_eq!(at(&e, 64, 45), green);
    assert_eq!(at(&e, 65, 45), BLUE);
    assert_eq!(at(&e, 130, 65), BLUE);
    assert!(e.undo());
    assert_eq!(at(&e, 64, 45), EMPTY);
    assert_eq!(at(&e, 63, 45), RED);
}
const W: usize = 136;
const H: usize = 123;
const RED: Rgba = [202, 61, 62, 255];
const BLUE: Rgba = [50, 103, 184, 255];
const EMPTY: Rgba = [0; 4];

fn art(gap: u8, fringe: u8, paper: bool, wall: impl Fn(usize, usize) -> bool) -> Engine {
    let mut pixels = vec![if paper { 255 } else { 0 }; W * H * 4];
    for (i, c) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        if wall(i % W, i / W) {
            *c = [0, 0, 0, 255];
        }
    }
    let mut e = Engine::from_rgba(W, H, &pixels).unwrap();
    assert!(e.add_flats("Flats"));
    e.flat_settings(gap, fringe);
    e
}
fn at(e: &Engine, x: usize, y: usize) -> Rgba {
    e.doc().pixel(e.doc().active(), x, y)
}

#[test]
fn off_axis_gaps_across_tiles_and_rotated_ends_are_sealed_only_in_range() {
    for reverse in [false, true] {
        for transpose in [false, true] {
            let point = |x: usize, y: usize| if transpose { (y, x) } else { (x, y) };
            let wall = |x, y| {
                let (x, y) = point(x, y);
                (x <= 60 && y == 61) || (x >= 67 && y == if reverse { 58 } else { 64 })
            };
            let mut e = art(6, 0, false, wall);
            let (x, y) = point(30, 33);
            let (a, b) = point(29, 94);
            assert!(e.flat_bucket(x, y, RED));
            assert_eq!(at(&e, a, b), EMPTY);
            let mut short = art(5, 0, false, wall);
            assert!(short.flat_bucket(x, y, RED));
            assert_eq!(at(&short, a, b), RED);
        }
    }
}

#[test]
fn parallel_edges_keep_a_narrow_unpainted_channel_and_a_thin_separator() {
    let mut e = art(12, 3, false, |x, y| {
        let offset = y / 4;
        x == 37 + offset || x == 40 + offset
    });
    assert!(e.flat_bucket(12, 7, BLUE));
    for y in 0..H {
        assert_eq!(at(&e, 38 + y / 4, y), EMPTY);
        assert_eq!(at(&e, 39 + y / 4, y), EMPTY);
        assert_eq!(at(&e, 50 + y / 4, y), EMPTY);
    }
    assert!(e.flat_bucket(39, 0, RED));
    for y in 0..H {
        assert_eq!(at(&e, 38 + y / 4, y), RED);
        assert_eq!(at(&e, 39 + y / 4, y), RED);
        assert_eq!(at(&e, 37 + y / 4, y), BLUE, "shared edge at row {y}");
    }
}

#[test]
fn short_accents_and_pointed_corners_do_not_carve_white_triangles() {
    for paper in [false, true] {
        let wall = |x: usize, y: usize| {
            (8..=10).contains(&y)
                || (57..=60).contains(&x) && (17..=20).contains(&y)
                || (70..=71).contains(&x) && (14..=16).contains(&y)
        };
        let mut e = art(10, 0, paper, wall);
        assert!(e.flat_bucket(68, 52, RED));
        for y in 11..25 {
            for x in 37..84 {
                assert_eq!(
                    at(&e, x, y),
                    if wall(x, y) { EMPTY } else { RED },
                    "{paper} {x} {y}"
                );
            }
        }
        assert_eq!(at(&e, 59, 4), EMPTY);
    }
}

#[test]
fn an_unbroken_small_triangle_is_not_a_repair_candidate() {
    let mut e = art(12, 2, false, |x, y| {
        x >= 58 && y >= 60 && x + y <= 126 && (x == 58 || y == 60 || x + y == 126)
    });
    assert!(e.flat_bucket(54, 60, BLUE));
    assert_eq!(at(&e, 60, 62), EMPTY);
    assert_eq!(at(&e, 59, 61), EMPTY);
    assert!(e.flat_bucket(60, 62, RED));
    assert_eq!(at(&e, 54, 60), BLUE);
}

#[test]
fn shared_edges_keep_the_first_colour_but_allow_repainting_its_own_side() {
    let mut e = art(6, 2, false, |x, y| x == 64 && !(59..=61).contains(&y));
    assert!(e.flat_bucket(25, 32, RED));
    assert_eq!(at(&e, 64, 60), RED);
    assert!(e.flat_bucket(81, 34, BLUE));
    assert_eq!(at(&e, 64, 60), RED);
    assert_eq!(at(&e, 64, 75), RED);
    assert!(e.flat_bucket(24, 63, [39, 182, 129, 255]));
    assert_eq!(at(&e, 64, 60), [39, 182, 129, 255]);
    assert_eq!(at(&e, 65, 60), BLUE);
}

#[test]
fn transparent_hint_and_a_protected_eraser_survive_bridge_resolution() {
    let mut e = art(8, 2, false, |x, y| y == 64 && !(61..=66).contains(&x));
    assert!(e.flat_bucket(80, 80, RED));
    let brush = Brush {
        tip: Tip::Eraser,
        diameter: 5.,
        opacity: 255,
        rgb: [0; 3],
    };
    assert!(e.begin(brush, Sample::new(64.5, 64.5, 1.)));
    assert!(e.end());
    assert!(e.doc().flat_protected(e.doc().active(), 64, 64));
    assert!(e.add_flat_hint(&[[20., 13.]], BLUE));
    assert!(e.add_flat_hint(&[[20., 80.]], EMPTY));
    assert!(e.apply_flat_hints());
    assert_eq!(at(&e, 20, 80), EMPTY);
    assert_eq!(at(&e, 64, 64), EMPTY);
    assert_eq!(at(&e, 20, 13), BLUE);
}
