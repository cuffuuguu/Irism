use irism_core::*;
fn sample_layer() -> Engine {
    let mut e = Engine::new(100, 75, 1).unwrap();
    assert!(e.begin(
        Brush {
            diameter: 15.,
            rgb: [255, 90, 0],
            ..Brush::default()
        },
        Sample::new(18., 20., 1.)
    ));
    e.end();
    e
}
#[test]
fn move_selected_area_as_one_history_entry() {
    let mut e = sample_layer();
    e.select_rect([8, 8, 29, 31], false, Combine::Replace);
    let before = e.doc().rgba(false);
    assert!(e.transform(Transform::translate(52., 32.), false));
    assert_eq!(e.doc().pixel(0, 18, 20), [0; 4]);
    assert_eq!(e.doc().pixel(0, 70, 52), [255, 90, 0, 255]);
    assert_eq!(e.selection().unwrap().bounds(), [60, 40, 81, 63]);
    assert!(e.undo());
    assert_eq!(e.doc().rgba(false), before);
    assert_eq!(e.selection().unwrap().bounds(), [8, 8, 29, 31]);
    assert!(e.redo());
    assert_eq!(e.selection().unwrap().bounds(), [60, 40, 81, 63]);
    let copy = e.copy(false).unwrap();
    assert!(e.paste(&copy));
    assert_eq!(e.doc().pixel(1, 70, 52), [255, 90, 0, 255]);
}
#[test]
fn quad_validity_and_round_trip() {
    let handles = [[5., 4.], [94., 12.], [75., 68.], [8., 70.]];
    let map = Transform::quad([0, 0, 100, 75], handles).unwrap();
    for ((x, y), dest) in [(0., 0.), (100., 0.), (100., 75.), (0., 75.)]
        .into_iter()
        .zip(handles)
    {
        let pt = map.point(x, y);
        assert!((pt[0] - dest[0]).abs() < 1e-8 && (pt[1] - dest[1]).abs() < 1e-8)
    }
    assert!(
        Transform::quad(
            [0, 0, 100, 75],
            [[5., 4.], [75., 68.], [94., 12.], [8., 70.]]
        )
        .is_none()
    );
    let mut e = sample_layer();
    let before = e.doc().rgba(false);
    assert!(e.transform(map, false));
    assert_ne!(e.doc().rgba(false), before);
    assert!(e.undo());
    assert_eq!(e.doc().rgba(false), before);
}
#[test]
fn resize_mask_and_colour_no_dark_border() {
    let mut e = sample_layer();
    e.select_rect([0, 0, 25, 28], false, Combine::Replace);
    e.add_mask(false);
    e.deselect();
    let old = e.doc().rgba(false);
    assert!(e.resample(201, 152, false));
    for pixel in e.doc().rgba(false).as_chunks::<4>().0 {
        if pixel[3] > 0 {
            assert_eq!(&pixel[..3], &[255, 90, 0])
        }
    }
    assert!(e.undo());
    assert_eq!(e.doc().rgba(false), old);
    assert!(e.resize_canvas(125, 91, 15, 6));
    assert_eq!(e.doc().pixel(0, 33, 26), [255, 90, 0, 255]);
    assert_eq!(e.doc().mask_at(0, 43, 26), 0);
    assert_eq!(e.doc().mask_at(0, 33, 26), 255);
    assert!(e.select_rect([15, 6, 115, 81], false, Combine::Replace));
    assert!(e.crop_selection());
    assert_eq!(e.doc().rgba(false), old);
    assert!(e.selection().is_none());
}
#[test]
fn whole_layer_trace_and_mask_move_together() {
    let mut e = sample_layer();
    let t = Transform::around([50., 37.5], [0.; 2], [-1., 1.], 0.);
    e.select_rect([0, 0, 20, 29], false, Combine::Replace);
    e.add_mask(false);
    e.deselect();
    assert!(e.transform(t, true));
    assert_eq!(e.doc().mask_at(0, 82, 20), 255);
    assert_eq!(e.doc().mask_at(0, 17, 20), 0);
    assert_eq!(e.doc().traces(0).unwrap()[0].path[0].x, 82.);
    assert_eq!(e.doc().pixel(0, 82, 20), [255, 90, 0, 255]);
}
