use irism_core::*;
#[test]
fn bundled_cmyk_writes_ink_not_an_alpha_channel() {
    let src = [
        255, 255, 255, 255, 0, 0, 0, 255, 255, 0, 0, 255, 0, 0, 255, 255, 20, 70, 120, 96,
    ];
    let e = Engine::from_rgba(5, 1, &src).unwrap();
    let before = e.doc().encode();
    let ink = e.doc().print_pixels().unwrap();
    let proof = e.doc().soft_proof().unwrap();
    println!("ink {ink:?}, proof {proof:?}");
    assert_eq!(ink.len(), src.len());
    assert_eq!(proof.len(), src.len());
    assert!(ink[0..4].iter().all(|&c| c < 10));
    assert!(ink[7] > 80 && ink[4..8].iter().map(|&x| x as usize).sum::<usize>() > 280);
    assert!(ink[9] > 180 && ink[10] > 150 && ink[8] < 60);
    assert!(ink[12] > 130 && ink[13] > 120);
    assert!(proof[0] > 200 && proof[4] < 90 && proof[8] > proof[10]);
    assert_eq!(before, e.doc().encode());
    assert_eq!(e.doc().rgba(false), src);
    assert!(!e.can_undo());
}
#[test]
fn embedded_profiles_persist_and_invalid_profiles_do_not_modify_art() {
    let src = [255, 75, 0, 120, 33, 69, 129, 255];
    let mut e = Engine::from_rgba(2, 1, &src).unwrap();
    assert!(e.working_space(RgbSpace::P3, true).unwrap());
    let p3 = e.doc().rgba(false);
    assert_ne!(p3, src);
    assert_eq!(p3[3], 120);
    assert!(e.set_proof("My proof", JAPAN_COLOR).unwrap());
    assert!(e.set_intent(Intent::Perceptual));
    assert!(e.dpi(600));
    let buf = e.doc().encode();
    let loaded = Engine::decode(&buf).unwrap();
    assert_eq!(loaded.doc().proof_name(), "My proof");
    assert_eq!(loaded.doc().settings().dpi, 600);
    assert_eq!(loaded.doc().settings().profile_name, "Display P3");
    assert_eq!(
        loaded.doc().soft_proof().unwrap(),
        e.doc().soft_proof().unwrap()
    );
    assert!(e.set_proof("bad", b"xyz").is_err());
    assert!(e.set_rgb("wrong type", JAPAN_COLOR, true).is_err());
    assert_eq!(e.doc().encode(), buf);
    assert!(e.working_space(RgbSpace::Srgb, true).unwrap());
    assert!(e.undo());
    assert_eq!(e.doc().rgba(false), p3)
}
