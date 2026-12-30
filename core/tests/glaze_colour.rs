//! Synthetic colour and coverage fixtures. No file or UI dependencies.
use irism_core::{
    coach::{Study, warmth},
    *,
};
use std::sync::atomic::AtomicBool;

fn capture(engine: &Engine) -> Study {
    Study::capture(engine.doc(), engine.selection(), &AtomicBool::new(false)).unwrap()
}

fn bordered(inner: Rgb, far: Rgb) -> Engine {
    let mut pixels = Vec::new();
    for y in 0..144 {
        for x in 0..144 {
            let inside = |left| (left..144 - left).contains(&x) && (left..144 - left).contains(&y);
            let c = if inside(32) {
                [153, 142, 124]
            } else if inside(31) {
                // A fine ink contour between the subject and the colour field.
                [11, 11, 11]
            } else if inside(27) {
                inner
            } else {
                far
            };
            pixels.extend(c);
            pixels.push(255);
        }
    }
    let mut engine = Engine::from_rgba(144, 144, &pixels).unwrap();
    assert!(engine.select_rect([32, 32, 112, 112], false, Combine::Replace));
    engine
}

#[test]
fn reflected_colour_tracks_the_near_edge_despite_an_opposite_background() {
    let cool = [22, 111, 227];
    let warm = [230, 112, 32];
    let e = bordered(cool, warm);
    let snapshot = e.doc().encode();
    let cold = capture(&e);
    let hot = capture(&bordered(warm, cool));
    assert_eq!(cold.local, hot.local);
    assert_eq!(cold.local.mean, [153, 142, 124]);
    assert!(warmth(cold.global.mean) > 0);
    assert!(warmth(hot.global.mean) < 0);
    assert!(warmth(cold.lighting(None, None).1) < -25);
    assert!(warmth(hot.lighting(None, None).1) > 25);
    let guess = [145, 145, 145];
    let a = cold.palette(guess, None, None);
    let b = hot.palette(guess, None, None);
    assert!(warmth(a[3].1) < warmth(b[3].1));
    for i in 0..4 {
        assert!(grey(a[i].1).abs_diff(grey(b[i].1)) <= 1);
    }
    assert_eq!(cold.lighting(Some(cool), Some(warm)), (cool, warm));
    assert_eq!(
        cold.palette(guess, Some(cool), Some(warm)),
        hot.palette(guess, Some(cool), Some(warm))
    );
    assert_eq!(e.doc().encode(), snapshot);
}

#[test]
fn distance_weighting_follows_a_hole_and_handles_a_selection_on_the_canvas_edge() {
    let mut e = Engine::new(64, 64, 1).unwrap();
    e.fill([140, 120, 115, 255]);
    e.select_rect([20, 19, 39, 42], false, Combine::Replace);
    e.fill([19, 88, 196, 255]);
    e.select_rect([0, 0, 64, 64], false, Combine::Replace);
    e.select_rect([20, 19, 39, 42], false, Combine::Subtract);
    let study = capture(&e);
    assert_eq!(study.nearby.unwrap().mean, [19, 88, 196]);
    assert_eq!(study.local.mean, [140, 120, 115]);
    let all = Study::capture(e.doc(), None, &AtomicBool::new(false)).unwrap();
    assert!(all.nearby.is_none());
    assert_eq!(all.lighting(None, None).1, all.global.mean);
}

#[test]
fn black_ink_and_white_paper_leave_headroom_for_chromatic_suggestions() {
    let mut pixels = [0u8, 0, 0, 255].repeat(32 * 16);
    pixels.extend([255u8; 4].repeat(32 * 16));
    let e = Engine::from_rgba(32, 32, &pixels).unwrap();
    let study = capture(&e);
    assert_eq!((study.local.low, study.local.high), (0, 255));
    let choices = study.palette([154, 101, 190], Some([249, 138, 38]), Some([54, 108, 244]));
    let [middle, shadow, highlight, bounce] = choices.map(|(_, rgb)| grey(rgb));
    assert!(middle.abs_diff(study.local.value) <= 1);
    assert!(
        0 < shadow && shadow < bounce && bounce < middle && middle < highlight && highlight < 255
    );
    assert!(choices[1].1[2] > choices[1].1[0]);
    assert!(choices[2].1[0] > choices[2].1[2]);
}

#[test]
fn half_coverage_rounding_preserves_composited_grey_and_original_pigment() {
    // Each sample straddles a rounding boundary on the ray to white or black.
    for (base, tint, opacity) in [
        ([39, 145, 215], [249, 135, 48], 127),
        ([121, 163, 237], [139, 181, 10], 127),
        ([151, 1, 39], [105, 23, 96], 71),
        ([140, 214, 86], [254, 226, 73], 182),
    ] {
        let mut e = Engine::new(10, 10, 1).unwrap();
        let [r, g, b] = base;
        e.fill([r, g, b, 255]);
        let source = e.doc().current().id;
        assert!(e.add_glaze("pigment", source));
        let [r, g, b] = tint;
        let pigment = [r, g, b, 255];
        assert!(e.fill(pigment));
        let opaque = e.doc().rgba(false);
        assert!(e.opacity(opacity));
        let applied = e.doc().rgba(false);
        assert_ne!(applied, opaque);
        assert_ne!(&applied[..3], &base);
        assert_eq!(
            grey(applied[..3].try_into().unwrap()),
            grey(base),
            "{base:?} {tint:?} {opacity}"
        );
        assert_eq!(e.doc().glaze_pigment(1, 4, 4), Some(pigment));
        assert_eq!(e.doc().pixel(1, 4, 4)[3], 255);
        assert_eq!(&e.doc().pixel(0, 4, 4)[..3], &base);
        assert!(e.undo());
        assert_eq!(e.doc().rgba(false), opaque);
        assert!(e.redo());
        assert_eq!(e.doc().rgba(false), applied);
    }
}
