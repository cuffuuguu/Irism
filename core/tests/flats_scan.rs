use irism_core::*;

const W: usize = 137;
const H: usize = 83;
const WHITE: Rgba = [255; 4];
const BLACK: Rgba = [0, 0, 0, 255];
const RED: Rgba = [231, 70, 78, 255];
const BLUE: Rgba = [58, 103, 215, 255];
const CLEAR: Rgba = [0; 4];

fn image(mut at: impl FnMut(usize, usize) -> Rgba) -> Engine {
    let mut pixels = Vec::with_capacity(W * H * 4);
    for y in 0..H {
        for x in 0..W {
            pixels.extend(at(x, y));
        }
    }
    Engine::from_rgba(W, H, &pixels).unwrap()
}
fn drawing(paper: Rgba, ink: Rgba) -> Engine {
    image(|x, _| if x == 64 || x == 96 { ink } else { paper })
}
fn pixel(pixels: &[u8], x: usize, y: usize) -> Rgba {
    let i = (y * W + x) * 4;
    pixels[i..i + 4].try_into().unwrap()
}

#[test]
fn opaque_scan_fills_visibly_without_mutating_the_original_or_painting_other_cells() {
    let mut e = drawing(WHITE, BLACK);
    let source = e.doc().current().id;
    let original = e.doc().layer_rgba(0).unwrap();
    assert!(e.add_flats("Flats"));
    let paint = e.doc().active();
    assert_eq!(e.doc().flat_source(paint), Some(0));
    assert_eq!(e.doc().current().blend, Blend::Multiply);
    assert_eq!(e.doc().rgba(false), original);
    assert!(!e.flat_bucket(64, 30, RED));
    assert!(e.flat_bucket(76, 30, RED));
    assert_eq!(e.doc().pixel(paint, 88, 30), RED);
    assert_eq!(e.doc().pixel(paint, 5, 30), CLEAR);
    assert_eq!(e.doc().pixel(paint, 124, 30), CLEAR);
    let composite = e.doc().rgba(false);
    assert_eq!(pixel(&composite, 74, 8), RED);
    assert_eq!(pixel(&composite, 64, 8), BLACK);
    assert_eq!(pixel(&composite, 3, 8), WHITE);
    assert_eq!(
        e.doc().layer_rgba(e.doc().find(source).unwrap()).unwrap(),
        original
    );
    assert!(e.undo());
    assert_eq!(e.doc().rgba(false), original);
    assert!(e.redo());
    assert_eq!(e.doc().rgba(false), composite);
    assert!(e.undo());
    assert!(e.undo());
    assert_eq!(e.doc().layer_count(), 1);
    assert_eq!(e.doc().current().id, source);
}

#[test]
fn repainting_scan_after_reopen_respects_drawn_marks_and_erased_holes() {
    let mut e = drawing(WHITE, BLACK);
    let source = e.doc().layer_rgba(0).unwrap();
    assert!(e.add_flats("Colour"));
    assert!(e.flat_bucket(16, 16, RED));
    let active = e.doc().active();
    for (x, tip) in [(15, Tip::Ink), (31, Tip::Eraser)] {
        let pen = Brush {
            tip,
            rgb: [255, 202, 34],
            diameter: 9.,
            ..Brush::default()
        };
        assert!(e.begin(pen, Sample::new(x as f32 + 0.5, 27.5, 1.)));
        assert!(e.end());
        assert!(e.doc().flat_protected(active, x, 27));
    }
    let hand = e.doc().pixel(active, 15, 27);
    assert_ne!(hand, RED);
    assert_eq!(e.doc().pixel(active, 31, 27), CLEAR);
    let mut e = Engine::decode(&e.doc().try_encode().unwrap()).unwrap();
    assert!(e.flat_bucket(40, 26, BLUE));
    assert_eq!(e.doc().pixel(active, 40, 26), BLUE);
    assert_eq!(e.doc().pixel(active, 15, 27), hand);
    assert_eq!(e.doc().pixel(active, 31, 27), CLEAR);
    assert_eq!(e.doc().layer_rgba(0).unwrap(), source);
    assert_eq!(pixel(&e.doc().rgba(false), 40, 26), BLUE);
}

#[test]
fn scan_lasso_closes_a_short_break_across_tiles_without_flooding_the_paper() {
    let e = image(|x, y| {
        let side = (x == 21 || x == 110) && (12..=72).contains(&y);
        let horizontal = (y == 12 || y == 72) && (21..=110).contains(&x);
        if side || (horizontal && !(y == 12 && (63..=65).contains(&x))) {
            BLACK
        } else {
            WHITE
        }
    });
    let mut s = Studio::new(e);
    assert!(s.action("flat.add", "").unwrap());
    assert!(s.smart_flats());
    let outer = [[9., 5.], [123., 5.], [123., 79.], [9., 79.]];
    assert!(s.e.flat_settings(0, 0));
    assert!(!s.e.flat_enclose(&outer, BLUE));
    assert!(s.e.flat_settings(3, 0));
    assert!(s.e.flat_enclose(&outer, BLUE));
    let shown = s.doc().rgba(false);
    assert_eq!(pixel(&shown, 64, 62), BLUE);
    assert_eq!(pixel(&shown, 66, 12), BLACK);
    assert_eq!(pixel(&shown, 67, 10), WHITE);
    assert_eq!(pixel(&shown, 123, 78), WHITE);
}

#[test]
fn warm_paper_and_pencil_use_one_threshold_across_tiles_and_hints() {
    let mut e = image(|x, y| {
        if x == 64 || x == 96 {
            return [165, 162, 156, 255];
        }
        let noise = ((x * 5 + y * 7) % 13) as u8;
        [244 - noise, 239 - noise, 225 - noise, 255]
    });
    assert!(e.add_flats("Pencil"));
    assert!(e.flat_settings(0, 0));
    assert!(e.add_flat_hint(&[[21., 25.]], RED));
    assert!(e.add_flat_hint(&[[88., 47.]], BLUE));
    assert!(e.apply_flat_hints());
    let i = e.doc().active();
    for y in [0, 31, 63, 64, H - 1] {
        assert_eq!(e.doc().pixel(i, 63, y), RED);
        assert_eq!(e.doc().pixel(i, 64, y), CLEAR);
        assert_eq!(e.doc().pixel(i, 65, y), BLUE);
        assert_eq!(e.doc().pixel(i, 96, y), CLEAR);
        assert_eq!(e.doc().pixel(i, 97, y), CLEAR);
    }
}

#[test]
fn white_ink_on_transparency_and_coloured_images_are_not_scans() {
    for ink in [WHITE, [245, 237, 248, 124], BLACK] {
        let mut e = drawing(CLEAR, ink);
        assert!(e.add_flats("Transparent"));
        assert_eq!(e.doc().active(), 0);
        assert_eq!(e.doc().current().blend, Blend::Normal);
        assert!(e.flat_bucket(10, 8, RED));
        assert_eq!(e.doc().pixel(0, 89, 8), CLEAR);
    }
    let mut painting = drawing([230, 90, 75, 255], BLUE);
    assert!(painting.add_flats("Ordinary"));
    assert_eq!(painting.doc().active(), 0);
    assert!(!painting.flat_bucket(10, 8, RED));
}

#[test]
fn source_mask_and_clipped_siblings_remain_attached() {
    let mut e = drawing(WHITE, BLACK);
    let source = e.doc().current().id;
    assert!(e.group("Art"));
    let parent = e.doc().current().id;
    assert!(e.add_layer("Clip"));
    assert!(e.clipping(true));
    let clip = e.doc().current().id;
    assert!(e.select(e.doc().find(source).unwrap()));
    assert!(e.add_cleanup("Clean", false, 100));
    let cleanup = e.doc().current().id;
    assert!(e.add_flats("Paint"));
    let i = e.doc().active();
    assert_eq!(e.doc().current().parent, Some(parent));
    assert_eq!(e.doc().current().source, Some(cleanup));
    assert_eq!(e.doc().find(clip), Some(i - 1));
    assert_eq!(e.doc().find(parent), Some(i + 1));
    assert!(e.flat_settings(0, 0));
    assert!(e.flat_bucket(11, 22, BLUE));
    assert_eq!(e.doc().pixel(i, 73, 22), CLEAR);
    assert!(e.select(e.doc().find(source).unwrap()));
    assert!(e.add_mask(true));
    assert!(e.select(i));
    assert!(e.flat_bucket(11, 22, RED));
    assert_eq!(e.doc().pixel(i, 73, 22), RED);
}

#[test]
fn adopting_a_normal_layer_keeps_its_painted_pixels_and_does_not_hide_dark_lines() {
    let mut e = drawing(WHITE, BLACK);
    let ink = e.doc().current().id;
    assert!(e.add_layer("Paint"));
    assert!(e.begin(
        Brush {
            diameter: 8.,
            rgb: [3, 54, 11],
            ..Brush::default()
        },
        Sample::new(23.5, 23.5, 1.)
    ));
    assert!(e.end());
    let hand = e.doc().pixel(1, 23, 23);
    assert!(e.set_flat_source(ink));
    assert!(e.flat_bucket(21, 21, RED));
    assert_eq!(e.doc().current().blend, Blend::Normal);
    assert_eq!(e.doc().pixel(1, 23, 23), hand);
    assert_eq!(e.doc().pixel(1, 39, 23), RED);
    assert_eq!(pixel(&e.doc().rgba(false), 64, 23), BLACK);
}
