use irism_core::*;

fn blend(mode: Blend, base: Rgb, source: Rgb) -> Rgba {
    let mut e = Engine::new(1, 1, 1).unwrap();
    let [r, g, b] = base;
    e.fill([r, g, b, 255]);
    e.add_layer("Top");
    let [r, g, b] = source;
    e.fill([r, g, b, 255]);
    e.blend(mode);
    e.doc().eyedropper(0, 0, 1)
}

#[test]
fn extended_blends_apply_to_the_correct_channels() {
    use Blend::*;
    let base = [192, 96, 96];
    let top = [64, 160, 224];
    for (mode, expected) in [
        (VividLight, [129, 129, 255]),
        (LinearLight, [65, 161, 255]),
        (PinLight, [128, 96, 193]),
        (LighterColor, top),
        (DarkerColor, base),
        (Divide, [255, 153, 109]),
    ] {
        assert_eq!(blend(mode, base, top)[..3], expected, "{mode:?}");
    }
    assert_eq!(
        blend(HardMix, [127, 128, 95], [128, 127, 159]),
        [0, 255, 0, 255]
    );
    assert_eq!(blend(Divide, [0, 1, 255], [0, 0, 255]), [0, 255, 255, 255]);
    assert_eq!(
        blend(VividLight, [0, 255, 0], [255, 0, 0]),
        [0, 255, 0, 255]
    );
    // A per-channel maximum would yield magenta. Lighter colour keeps red.
    assert_eq!(
        blend(LighterColor, [255, 0, 0], [0, 0, 255]),
        [255, 0, 0, 255]
    );
    assert_eq!(
        blend(DarkerColor, [255, 0, 0], [0, 0, 255]),
        [0, 0, 255, 255]
    );
}

#[test]
fn mode_keys_roundtrip_across_native_psd_psb_and_clip() {
    let mut e = Engine::new(3, 2, 1).unwrap();
    for (i, mode) in Blend::ALL.into_iter().enumerate() {
        if i > 0 {
            assert!(e.add_layer(&format!("Mode {i}")));
        }
        e.blend(mode);
        e.fill([48, 80, 128, 192]);
    }
    let doc = e.doc();
    for restored in [
        Engine::decode(&doc.encode()).unwrap(),
        Engine::decode_photoshop(&doc.photoshop(Photoshop::Psd).unwrap()).unwrap(),
        Engine::decode_photoshop(&doc.photoshop(Photoshop::Psb).unwrap()).unwrap(),
        Engine::decode_clip(doc.clip_bytes().unwrap()).unwrap(),
    ] {
        assert!(!restored.import.warnings.contains(&Warning::Blend));
        for (i, mode) in Blend::ALL.into_iter().enumerate() {
            assert_eq!(restored.doc().info(i).unwrap().blend, mode);
        }
        assert_eq!(restored.doc().rgba(false), doc.rgba(false));
    }
}
