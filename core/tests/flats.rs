use irism_core::*;

const BLUE: Rgba = [45, 95, 207, 255];
const RED: Rgba = [201, 25, 54, 255];
const GOLD: Rgba = [252, 192, 25, 255];
const CLEAR: Rgba = [0; 4];
const INK: Rgba = [10, 10, 20, 255];

fn border(x: usize, y: usize, [l, t, r, b]: [usize; 4]) -> bool {
    ((x == l || x == r) && (t..=b).contains(&y)) || ((y == t || y == b) && (l..=r).contains(&x))
}
fn art(w: usize, h: usize, ink: impl Fn(usize, usize) -> bool) -> Engine {
    let mut bytes = vec![0; w * h * 4];
    for (j, c) in bytes.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        if ink(j % w, j / w) {
            *c = INK
        }
    }
    Engine::from_rgba(w, h, &bytes).unwrap()
}
fn three() -> Engine {
    art(160, 78, |x, y| {
        border(x, y, [8, 9, 47, 62])
            || border(x, y, [54, 9, 100, 62])
            || border(x, y, [110, 9, 151, 62])
    })
}
fn reopen(e: &Engine) -> Engine {
    let bytes = e.doc().try_encode().unwrap();
    let restored = Engine::decode(&bytes).unwrap();
    assert_eq!(restored.doc().try_encode().unwrap(), bytes);
    assert_eq!(restored.doc().rgba(false), e.doc().rgba(false));
    restored
}
fn stroke(e: &mut Engine, color: Rgba, from: [f32; 2], to: [f32; 2], width: f32) {
    let brush = Brush {
        diameter: width,
        rgb: [color[0], color[1], color[2]],
        tip: if color[3] == 0 { Tip::Eraser } else { Tip::Ink },
        opacity: 255,
    };
    assert!(e.begin(brush, Sample::new(from[0], from[1], 1.)));
    if from != to {
        e.push(Sample::new(to[0], to[1], 1.))
    }
    assert!(e.end())
}
fn gesture(s: &mut Studio, path: &[[f32; 2]]) {
    assert!(s.begin(Sample::new(path[0][0], path[0][1], 1.), false, None));
    for &[x, y] in &path[1..] {
        s.update(Sample::new(x, y, 1.))
    }
    assert!(s.finish())
}

#[test]
fn ordinary_paint_layer_stays_independent_and_keeps_manual_paint_and_holes() {
    let mut e = three();
    let source = e.doc().current().id;
    assert!(e.add_flats("底色"));
    assert_eq!(e.doc().current().kind, Kind::Paint);
    assert_eq!(e.doc().current().source, Some(source));
    assert_eq!(e.doc().flat_source(0), Some(1));
    assert!(e.flat_bucket(14, 14, BLUE));
    stroke(&mut e, GOLD, [25.5, 31.5], [25.5, 41.5], 3.);
    stroke(&mut e, CLEAR, [40.5, 31.5], [40.5, 31.5], 4.);
    let mut e = reopen(&e);
    assert!(e.flat_bucket(18, 15, RED));
    assert_eq!(e.doc().pixel(0, 22, 23), RED);
    assert_eq!(e.doc().pixel(0, 25, 35), GOLD);
    assert_eq!(e.doc().pixel(0, 40, 31), CLEAR);
    assert!(e.doc().flat_protected(0, 40, 31));
    assert!(e.select(1));
    let saved = e.doc().layer_rgba(0);
    stroke(&mut e, CLEAR, [47.5, 20.5], [47.5, 51.5], 4.);
    assert_eq!(e.doc().layer_rgba(0), saved);
    assert!(e.undo());
    assert!(e.select(0));
    assert!(e.select_rect([34, 23, 45, 40], false, Combine::Replace));
    assert!(e.release_flat_protection());
    assert!(e.flat_bucket(40, 30, BLUE));
    assert_eq!(e.doc().pixel(0, 40, 31), BLUE);
    assert_eq!(e.doc().pixel(0, 25, 35), GOLD);
    assert_eq!(e.doc().pixel(0, 19, 30), RED);
    assert!(e.undo());
    assert_eq!(e.doc().pixel(0, 40, 31), CLEAR);
}
#[test]
fn drag_interpolates_pen_packets_and_undo_restores_all_cells_together() {
    let mut s = Studio::new(three());
    assert!(s.action("flat.add", "").unwrap());
    s.color([45, 95, 207]);
    assert_eq!(s.tool, Tool::Bucket);
    let old = s.e.history_position();
    gesture(&mut s, &[[18., 30.], [130., 30.]]);
    for x in [24, 77, 130] {
        assert_eq!(s.doc().pixel(0, x, 27), BLUE)
    }
    for x in [0, 50, 103, 156] {
        assert_eq!(s.doc().pixel(0, x, 27), CLEAR)
    }
    assert_eq!(s.e.history_position().0, old.0 + 1);
    assert!(s.e.undo());
    for x in [24, 77, 130] {
        assert_eq!(s.doc().pixel(0, x, 27), CLEAR)
    }
    assert!(s.e.redo());
    for x in [24, 77, 130] {
        assert_eq!(s.doc().pixel(0, x, 27), BLUE)
    }
}
#[test]
fn enclose_ignores_partially_intersected_cells_and_honours_existing_selection() {
    let mut s = Studio::new(three());
    assert!(s.action("flat.add", "").unwrap());
    assert!(s.action("flat.enclose", "").unwrap());
    s.color([201, 25, 54]);
    gesture(&mut s, &[[2., 3.], [135., 3.], [135., 71.], [2., 71.]]);
    assert_eq!(s.doc().pixel(0, 14, 40), RED);
    assert_eq!(s.doc().pixel(0, 73, 40), RED);
    assert_eq!(s.doc().pixel(0, 125, 40), CLEAR);
    assert_eq!(s.doc().pixel(0, 50, 40), CLEAR);
    assert!(s.e.selection().is_none());
    assert!(s.e.select_rect([50, 4, 157, 72], false, Combine::Replace));
    s.color([45, 95, 207]);
    assert!(s.action("flat.selection", "").unwrap());
    assert_eq!(s.doc().pixel(0, 14, 40), RED);
    assert_eq!(s.doc().pixel(0, 73, 40), BLUE);
    assert_eq!(s.doc().pixel(0, 125, 40), BLUE);
    assert_eq!(s.e.selection().unwrap().bounds(), [50, 4, 157, 72]);
}
#[test]
fn simultaneous_colour_and_transparent_hints_use_contours_and_persist() {
    let mut s = Studio::new(three());
    assert!(s.action("flat.add", "").unwrap());
    assert!(s.e.flat_bucket(75, 30, GOLD));
    let before = s.doc().rgba(false);
    assert!(s.action("flat.hint", "").unwrap());
    s.color([201, 25, 54]);
    gesture(&mut s, &[[18., 16.], [18., 48.]]);
    s.color([45, 95, 207]);
    gesture(&mut s, &[[37., 16.], [37., 48.]]);
    gesture(&mut s, &[[125., 24.], [128., 35.]]);
    assert!(s.action("flat.transparent", "").unwrap());
    gesture(&mut s, &[[68., 28.]]);
    assert_eq!(s.doc().rgba(false), before);
    let mut e = reopen(&s.e);
    assert_eq!(e.doc().flat_data(0).unwrap().hints.len(), 4);
    assert!(e.apply_flat_hints());
    assert_eq!(e.doc().pixel(0, 21, 29), RED);
    assert_eq!(e.doc().pixel(0, 40, 29), BLUE);
    assert_eq!(e.doc().pixel(0, 62, 29), CLEAR);
    assert_eq!(e.doc().pixel(0, 140, 29), BLUE);
    assert_eq!(e.doc().pixel(0, 50, 29), CLEAR);
    assert!(e.undo());
    assert_eq!(e.doc().rgba(false), before);
    assert!(e.clear_flat_hints(true));
    assert_eq!(e.doc().flat_data(0).unwrap().hints.len(), 3);
}
#[test]
fn mug_gaps_divider_brush_and_eraser_never_export_or_change_ink() {
    let mut e = art(134, 76, |x, y| {
        (border(x, y, [8, 9, 77, 60]) && !(y == 9 && (63..=65).contains(&x)))
            || (border(x, y, [77, 15, 116, 52]) && !(x == 116 && (27..=39).contains(&y)))
            || border(x, y, [80, 21, 82, 41])
    });
    let original = e.doc().rgba(false);
    assert!(e.add_flats("杯"));
    assert!(e.set_target(Target::Divider));
    stroke(&mut e, INK, [116.5, 23.5], [116.5, 45.5], 1.);
    assert_eq!(e.doc().rgba(false), original);
    let mut e = reopen(&e);
    assert!(e.flat_bucket(22, 22, RED));
    assert!(e.flat_bucket(97, 29, BLUE));
    assert_eq!(e.doc().pixel(0, 25, 2), CLEAR);
    assert_eq!(e.doc().pixel(0, 129, 30), CLEAR);
    assert_eq!(e.doc().pixel(0, 81, 30), CLEAR);
    assert_eq!(e.doc().pixel(0, 116, 29), BLUE);
    assert_eq!(e.doc().divider_at(0, 64, 9), 0);
    assert_ne!(e.doc().divider_at(0, 116, 29), 0);
    assert_eq!(e.doc().layer_rgba(1).unwrap(), original);
    assert!(e.set_target(Target::Divider));
    stroke(&mut e, CLEAR, [116.5, 26.5], [116.5, 41.5], 3.);
    assert_eq!(e.doc().divider_at(0, 116, 29), 0);
    assert!(e.undo());
    let mut s = Studio::new(e);
    assert!(s.action("flat.show", "").unwrap());
    let mut screen = vec![0; 134 * 76 * 4];
    s.render(&mut screen, false).unwrap();
    assert_ne!(s.doc().rgba(true), screen);
    assert!(s.action("flat.show", "").unwrap());
    s.render(&mut screen, false).unwrap();
    assert_eq!(s.doc().rgba(true), screen);
}
#[test]
fn adjustable_fringe_only_underpaints_ink_and_keeps_unfilled_slits() {
    let mut e = art(103, 73, |x, y| {
        border(x, y, [8, 4, 90, 64])
            || ((37..=41).contains(&x) || (43..=46).contains(&x)) && (5..64).contains(&y)
    });
    assert!(e.add_flats("edge"));
    assert!(e.flat_settings(2, 0));
    assert!(e.flat_bucket(22, 22, RED));
    assert_eq!(e.doc().pixel(0, 37, 25), CLEAR);
    assert!(e.flat_settings(2, 2));
    assert!(e.flat_bucket(22, 22, RED));
    assert_eq!(e.doc().pixel(0, 38, 25), RED);
    assert_eq!(e.doc().pixel(0, 39, 25), CLEAR);
    assert_eq!(e.doc().pixel(0, 42, 25), CLEAR);
    assert_eq!(e.doc().pixel(0, 49, 25), CLEAR);
    assert!(!e.flat_settings(13, 1));
    assert!(!e.flat_settings(0, 7));
}

#[test]
fn adopting_existing_ink_stable_reference_relink_and_detach() {
    let mut e = three();
    let first = e.doc().current().id;
    assert!(e.duplicate());
    let duplicate = e.doc().current().id;
    assert!(e.add_layer("paint"));
    stroke(&mut e, GOLD, [25.5, 35.5], [25.5, 35.5], 3.);
    assert!(e.set_flat_source(first));
    assert!(e.doc().flat_protected(2, 25, 35));
    assert!(e.move_layer(false));
    assert_eq!(e.doc().flat_source(1), e.doc().find(first));
    assert!(e.flat_bucket(18, 19, BLUE));
    assert_eq!(e.doc().pixel(1, 25, 35), GOLD);
    let id = e.doc().current().id;
    let art = e.doc().layer_rgba(1);
    assert!(e.select(e.doc().find(first).unwrap()));
    assert!(e.remove_layer());
    assert!(e.select(e.doc().find(id).unwrap()));
    assert_eq!(e.doc().flat_source(e.doc().active()), None);
    assert!(!e.flat_bucket(24, 28, RED));
    assert_eq!(e.doc().layer_rgba(e.doc().active()), art);
    assert!(e.set_flat_source(duplicate));
    assert!(e.flat_bucket(24, 28, RED));
    assert!(e.detach_flats());
    assert_eq!(e.doc().pixel(e.doc().active(), 24, 28), RED);
    assert!(e.doc().flat_data(e.doc().active()).is_none());
    assert!(e.undo());
    assert!(e.doc().flat_protected(e.doc().active(), 25, 35));
}

#[test]
fn degenerate_bounds_locks_and_invalid_hint_samples() {
    for (w, h) in [(1, 1), (1, 65), (63, 1), (64, 64), (65, 65)] {
        let mut e = Engine::new(w, h, 1).unwrap();
        assert!(e.add_flats("tiny"));
        assert!(e.flat_settings(12, 6));
        assert!(!e.add_flat_hint(&[[f32::INFINITY, 2.]], RED));
        assert!(!e.add_flat_hint(&[[-1., 0.]], RED));
        assert!(!e.flat_bucket(w, h, RED));
        assert!(e.alpha_lock(true));
        assert!(!e.flat_bucket(0, 0, BLUE));
        assert!(e.alpha_lock(false));
        assert!(e.flat_bucket(w - 1, h - 1, BLUE));
        assert_eq!(e.doc().pixel(0, 0, 0), BLUE);
        assert!(e.lock(true));
        assert!(!e.flat_bucket(0, 0, RED));
        assert_eq!(reopen(&e).doc().pixel(0, w - 1, h - 1), BLUE);
    }
}

#[test]
fn translation_moves_hints_and_dividers_with_ordinary_layer() {
    let mut e = three();
    assert!(e.add_flats("hints"));
    assert!(e.add_flat_hint(&[[16., 28.], [19., 28.]], BLUE));
    assert!(e.set_target(Target::Divider));
    stroke(&mut e, INK, [29.5, 9.5], [29.5, 62.5], 1.);
    assert!(e.set_target(Target::Pixels));
    assert!(e.resize_canvas(197, 104, 15, 12));
    let mut e = reopen(&e);
    assert_eq!(e.doc().flat_data(0).unwrap().hints[0].path[0], [31., 40.]);
    assert_ne!(e.doc().divider_at(0, 44, 47), 0);
    assert!(e.apply_flat_hints());
    assert_eq!(e.doc().pixel(0, 34, 40), BLUE);
    assert_eq!(e.doc().pixel(0, 53, 40), CLEAR);
}

#[test]
fn selector_and_source_mask_do_not_replace_prior_selection_or_modify_ink() {
    let mut e = three();
    assert!(e.select_rect([47, 20, 48, 42], false, Combine::Replace));
    assert!(e.add_mask(true));
    e.deselect();
    assert!(e.set_target(Target::Pixels));
    let ink = e.doc().layer_rgba(0);
    assert!(e.add_flats("mask"));
    assert!(e.select_rect([2, 3, 110, 74], false, Combine::Replace));
    let sel = e.selection().unwrap().bounds();
    assert!(e.flat_enclose(&[[3., 4.], [144., 4.], [144., 70.], [3., 70.]], RED));
    assert_eq!(e.selection().unwrap().bounds(), sel);
    assert_eq!(e.doc().pixel(0, 28, 32), CLEAR);
    assert_eq!(e.doc().pixel(0, 73, 32), RED);
    assert_eq!(e.doc().layer_rgba(1), ink);
}
