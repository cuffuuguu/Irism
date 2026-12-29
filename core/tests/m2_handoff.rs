//! Integration checks across independently developed editing and file-format code.
use irism_core::*;

#[test]
fn appearance_and_history_survive_adjustment_handoff() {
    let mut e = Engine::new(153, 77, 1).unwrap();
    e.rename("部件");
    assert!(e.fill([21, 131, 209, 190]));
    assert!(e.select_rect([20, 7, 115, 62], true, Combine::Replace));
    assert!(e.add_tone_layer(ToneAdjustment::Invert, Lang::Zh));
    e.deselect();
    let native = e.doc().encode();
    let expected = e.doc().rgba(false);
    assert_eq!(
        &expected[(30 * 153 + 60) * 4..(30 * 153 + 60) * 4 + 4],
        &[234, 124, 46, 190]
    );
    let csp = Engine::decode_clip(e.doc().clip_bytes().unwrap()).unwrap();
    let ps = Engine::decode_photoshop(&e.doc().photoshop(Photoshop::Psd).unwrap()).unwrap();
    for imported in [&csp, &ps] {
        let d = imported.doc();
        assert_eq!(d.layer_count(), 2);
        assert!(d.info(0).unwrap().hidden);
        assert!(d.visible(1));
        assert_eq!(d.info(0).unwrap().name, "部件");
        let actual = d.rgba(false);
        if let Some(i) = actual.iter().zip(&expected).position(|(x, y)| x != y) {
            panic!(
                "{} byte {i} = {} not {}",
                imported.import.format, actual[i], expected[i]
            )
        }
    }
    let parts = Engine::decode_photoshop(&e.doc().photoshop(Photoshop::Parts).unwrap()).unwrap();
    assert_eq!(parts.doc().layer_count(), 1);
    assert_eq!(parts.doc().info(0).unwrap().name, "部件");
    assert_eq!(parts.doc().pixel(0, 62, 31), [21, 131, 209, 190]);
    assert_eq!(e.doc().encode(), native);
    assert!(e.undo());
    assert_eq!(e.doc().layer_count(), 1);
    assert!(e.redo());
    assert!(e.doc().rgba(false) == expected);
    let native = Engine::decode(&native).unwrap();
    assert_eq!(
        native.doc().current().adjustment,
        Some(ToneAdjustment::Invert)
    );
}
#[test]
fn pen_to_mask_to_transform_to_file_and_revision() {
    let mut s = Studio::new(new_canvas("320 206 350").unwrap());
    s.action("layer.name", "手繪").unwrap();
    s.choose(Tool::Ink);
    s.brush.diameter = 23.;
    let user = |n: usize| {
        let t = n as f32 / 96.;
        Sample::new(12. + 260. * t, 70. + 20. * (t * 8.).sin(), 0.12 + 0.83 * t).pen(
            18.,
            -10.,
            n as u32 * 5,
        )
    };
    s.begin(user(0), false, None);
    for i in 1..=96 {
        s.update(user(i))
    }
    assert!(s.finish());
    let original = s.doc().rgba(false);
    s.action("layer.group", "").unwrap();
    s.action("layer.add", "").unwrap();
    s.action("color.fg", "795174").unwrap();
    s.action("layer.clip", "").unwrap();
    s.action("fill", "").unwrap();
    assert!(s.e.select_rect([34, 10, 156, 127], false, Combine::Replace));
    s.action("mask.add", "").unwrap();
    s.action("mask.edit", "").unwrap();
    s.e.deselect();
    assert!(s.e.select(2));
    assert!(s.e.transform(Transform::translate(21., 5.), true));
    assert_eq!(s.doc().mask_at(1, 164, 32), 255);
    assert_eq!(s.doc().mask_at(1, 42, 18), 0);
    let view = s.doc().rgba(false);
    assert!(view != original);
    let mut restored = Studio::new(Engine::decode(&s.doc().try_encode().unwrap()).unwrap());
    assert_eq!(restored.doc().settings().dpi, 350);
    assert_eq!(restored.doc().traces(0).unwrap()[0].path.len(), 97);
    assert!(restored.e.select(0));
    restored.choose(Tool::Pencil);
    assert!(restored.begin(Sample::new(250., 140., 0.8), false, None));
    assert!(restored.finish());
    assert!(restored.e.undo());
    assert!(restored.doc().rgba(false) == view);
    assert!(restored.e.redo());
    for kind in [Photoshop::Psd, Photoshop::Psb] {
        let layer_file = restored.doc().photoshop(kind).unwrap();
        let reopen = Engine::decode_photoshop(&layer_file).unwrap();
        assert_eq!(reopen.doc().layer_count(), 3);
        assert!(reopen.doc().rgba(false) == restored.doc().rgba(false));
    }
    let clip = Engine::decode_clip(restored.doc().clip_bytes().unwrap()).unwrap();
    assert!(clip.doc().rgba(false) == restored.doc().rgba(false));
}
