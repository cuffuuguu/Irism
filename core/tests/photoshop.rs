use irism_core::*;
fn sample() -> Engine {
    let mut e = Engine::new(136, 112, 1).unwrap();
    e.rename("眼睛・目");
    e.select_rect([20, 10, 62, 88], true, Combine::Replace);
    e.fill([255, 118, 80, 180]);
    e.deselect();
    e.group("臉");
    e.add_layer("髮絲");
    e.select_rect([44, 20, 100, 88], false, Combine::Replace);
    e.fill([40, 78, 217, 196]);
    e.deselect();
    e.opacity(208);
    e.blend(Blend::Multiply);
    e.select_rect([20, 13, 81, 65], true, Combine::Replace);
    e.add_mask(false);
    e.deselect();
    e.add_layer("剪裁亮部");
    e.clipping(true);
    e.fill([119, 188, 90, 108]);
    e.blend(Blend::Screen);
    e.select(3);
    e.opacity(220);
    e.select_rect([15, 14, 110, 81], false, Combine::Replace);
    e.add_mask(false);
    e.deselect();
    e.add_layer("參考");
    e.fill([44, 45, 46, 255]);
    e.role(Role::Guide);
    e.add_layer("隱藏");
    e.fill([92, 121, 194, 255]);
    e.toggle();
    e.dpi(350);
    e
}
#[test]
fn layered_documents_survive_psd_and_psb() {
    let e = sample();
    for kind in [Photoshop::Psd, Photoshop::Psb] {
        let bytes = e.doc().photoshop(kind).unwrap();
        let work = Engine::decode_photoshop(&bytes).unwrap();
        let d = work.doc();
        assert_eq!(d.settings().dpi, 350);
        assert_eq!(d.layer_count(), 5, "{:?}", work.import);
        assert_eq!(d.info(0).unwrap().name, "眼睛・目");
        assert_eq!(d.info(0).unwrap().parent, Some(d.info(4).unwrap().id));
        assert_eq!(d.info(4).unwrap().name, "臉");
        assert_eq!(d.info(4).unwrap().kind, Kind::Group);
        assert!(d.info(4).unwrap().mask);
        assert!(d.info(1).unwrap().mask);
        assert!(d.info(2).unwrap().clip);
        assert!(d.info(3).unwrap().hidden);
        assert_eq!(d.info(1).unwrap().blend, Blend::Multiply);
        assert_eq!(d.mask_at(1, 71, 50), e.doc().mask_at(1, 71, 50));
        let a = e.doc().rgba(false);
        let b = d.rgba(false);
        if let Some(i) = a.iter().zip(&b).position(|(x, y)| x != y) {
            panic!("{kind:?} mismatch {i} {} vs {}", a[i], b[i])
        }
    }
}
#[test]
fn parts_remove_hidden_masks_clipping_and_guides() {
    let e = sample();
    let bytes = e.doc().photoshop(Photoshop::Parts).unwrap();
    let result = Engine::decode_photoshop(&bytes).unwrap();
    let d = result.doc();
    assert_eq!(d.layer_count(), 2);
    assert_eq!(d.info(0).unwrap().name, "眼睛・目");
    for j in 0..d.layer_count() {
        let l = d.info(j).unwrap();
        assert!(d.visible(j) && !l.mask && !l.clip && l.parent.is_none())
    }
    assert_eq!(d.pixel(1, 99, 80)[3], 0);
    assert!(d.pixel(1, 53, 35)[3] > 0);
}
#[test]
fn print_cmyk_opens_as_rgb_proof() {
    let e = sample();
    let master = e.doc().encode();
    for f in [Photoshop::PrintPsd, Photoshop::PrintPsb] {
        let file = e.doc().photoshop(f).unwrap();
        assert_eq!(&file[24..26], &[0, 4]);
        let im = Engine::decode_photoshop(&file).unwrap();
        assert!(im.import.warnings.contains(&Warning::Composite));
        assert_eq!(im.doc().proof_bytes(), JAPAN_COLOR);
        assert!(im.doc().rgba(true) == e.doc().soft_proof().unwrap());
    }
    assert_eq!(master, e.doc().encode())
}
#[test]
fn large_dimension_uses_psb() {
    let mut e = Engine::new(30017, 19, 1).unwrap();
    e.begin(Brush::default(), Sample::new(30012., 8., 1.));
    assert!(e.end());
    assert!(e.doc().photoshop(Photoshop::Psd).is_err());
    let bytes = e.doc().photoshop(Photoshop::Psb).unwrap();
    let load = Engine::decode_photoshop(&bytes).unwrap();
    assert_eq!(load.doc().width(), 30017);
    assert_eq!(load.doc().pixel(0, 30012, 8)[3], 255);
    assert!(e.doc().rgba(false) == load.doc().rgba(false));
}
