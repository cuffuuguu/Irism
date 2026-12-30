use irism_core::{Engine, reference::*};

fn pair() -> Scene {
    let mut s = compose_scenes("兩個人並肩坐著，全身").unwrap().remove(0);
    s.begin_character_study();
    assert_eq!(s.figures.len(), 2);
    assert!(s.figures.iter().all(|f| f.pose == Pose::Sit));
    assert!(s.seat_guides && !s.grid && s.figures_only && s.props.is_empty());
    s
}
#[test]
fn transparent_contact_can_be_revised_without_changing_the_pose_or_camera() {
    let mut s = pair();
    assert!(s.apply(SceneEdit::Grid(true)));
    let mut e = Engine::new(440, 440, 1).unwrap();
    let id = e.add_scene("坐姿", s.clone(), 180).unwrap();
    let rgba = e.doc().layer_rgba(e.doc().find(id).unwrap()).unwrap();
    for test in [0, 255, 64] {
        assert!(rgba.chunks_exact(4).any(|p| if test == 64 {
            p[3] > 0 && p[3] < 255
        } else {
            p[3] == test
        }));
    }
    let edits = interpret_revision(&s, "隱藏座面，隱藏地面格線").unwrap();
    let change = e
        .doc()
        .prepare_scene_edits(id, &edits, Quality::Fine)
        .unwrap();
    assert!(e.commit_scene(change));
    let after = e.doc().scene(id).unwrap();
    assert!(!after.grid && !after.seat_guides);
    assert_eq!(after.figures, s.figures);
    assert_eq!(after.camera, s.camera);
    let again = Engine::decode(&e.doc().try_encode().unwrap()).unwrap();
    assert_eq!(again.doc().scene(id), Some(after));
    assert!(e.undo());
    assert_eq!(e.doc().scene(id), Some(&s));
    let mut old = serde_json::to_value(&s).unwrap();
    old.as_object_mut().unwrap().remove("seat_guides");
    assert!(!serde_json::from_value::<Scene>(old).unwrap().seat_guides);
    let solo = compose_scenes("一個人坐著，只要人偶").unwrap().remove(0);
    assert!(!solo.grid && !solo.seat_guides && solo.figures_only);
}
#[test]
fn inspect_camera_views() {
    let mut s = pair();
    let old = s.camera;
    let dir = std::env::var_os("IRISM_SEAT_PROOF").map(std::path::PathBuf::from);
    if let Some(dir) = &dir {
        std::fs::create_dir_all(dir).unwrap();
    }
    let w = if dir.is_some() { 800 } else { 192 };
    for (name, yaw, pitch) in [
        ("prompt", old.yaw, old.pitch),
        ("front", 0., 7.),
        ("oblique", 35., 22.),
        ("low", -18., -7.),
    ] {
        if name != "prompt" {
            s.camera = Camera {
                focus: vec3(0., 0.69, 0.),
                yaw,
                pitch,
                distance: 3.25,
                fov: 37.,
                roll: 0.,
            };
        }
        let quality = if dir.is_some() {
            Quality::Fine
        } else {
            Quality::Drag
        };
        let buf = s.render(s.camera, w, w, quality);
        let mut solo = s.clone();
        solo.seat_guides = false;
        assert_ne!(solo.render(s.camera, w, w, quality), buf);
        if let Some(dir) = &dir {
            image::RgbaImage::from_raw(w as _, w as _, buf)
                .unwrap()
                .save(dir.join(format!("{name}.png")))
                .unwrap();
            let mut e = Engine::new(w, w, 1).unwrap();
            e.add_scene("坐姿參考", s.clone(), 220).unwrap();
            let bytes = e.doc().try_encode().unwrap();
            Engine::decode(&bytes).unwrap();
            std::fs::write(dir.join(format!("{name}.irsp")), bytes).unwrap();
        }
    }
}
