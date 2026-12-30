use irism_core::{reference::*, *};

#[test]
fn strokes_are_reversible_clipped_and_independent_of_the_original() {
    let mut e = Engine::new(250, 125, 1).unwrap();
    let mut s = ValueSheet::capture(e.doc(), StudySource::Blank).unwrap();
    assert_eq!(s.size(), [250, 125]);
    let start = s.rgba(0);
    assert_eq!(start[..4], [128, 128, 128, 255]);
    assert!(s.begin(0));
    s.mark(BlockTool::Brush, [190., 42.], [20., 42.], 8., 0);
    assert!(!e.add_value_study(&s, 1, false, "guide"));
    assert!(s.end(true));
    let dark = s.rgba(0);
    assert_eq!(dark[(42 * 250 + 131) * 4], 51);
    assert_eq!(s.rgba(1)[0], 51);
    assert_eq!(s.history(false), Some(0));
    assert!(s.rgba(0) == start);
    assert_eq!(s.history(true), Some(0));
    assert!(s.rgba(0) == dark);
    assert!(s.begin(0));
    s.mark(BlockTool::Bucket, [201., 97.], [201., 97.], 4., 2);
    assert!(s.end(true));
    let light = s.rgba(0);
    assert_eq!(light[0], 204);
    assert_eq!(light[(42 * 250 + 120) * 4], 51);
    assert!(s.begin(0));
    s.mark(BlockTool::Restore, [120., 42.], [120., 42.], 5., 0);
    s.end(false);
    assert!(s.rgba(0) == light);
    assert!(s.copy(0, 2));
    assert!(s.begin(2));
    s.close_lasso(&[[-3., -2.], [242., 14.], [201., 124.]], 1);
    assert!(s.end(true));
    assert!(s.rgba(2) != light);
    assert!(s.rgba(0) == light);
    assert!(s.original() == start);
    assert!(s.clear_marks(0));
    assert!(s.rgba(0) == start);
}

#[test]
fn page_size_is_kept_during_draft_and_all_three_stay_out_of_delivery() {
    let mut e = Engine::new(1203, 913, 1).unwrap();
    let before = e.doc().rgba(false);
    let s = ValueSheet::capture(e.doc(), StudySource::Blank).unwrap();
    assert_eq!(s.size()[0], 800);
    assert!(e.add_value_study(&s, 2, true, "value"));
    assert_eq!(e.doc().layer_count(), 4);
    assert_eq!(e.doc().current().role, Role::Guide);
    assert_eq!(e.doc().rgba(false), before);
    assert_ne!(e.doc().preview(false), before);
    assert_eq!((1..4).filter(|&i| e.doc().visible(i)).count(), 1);
    assert!(!e.add_value_study(&s, 2, true, "stale"));
    assert!(e.undo());
    assert_eq!(e.doc().layer_count(), 1);
    assert!(e.redo());
    assert_eq!(e.doc().layer_count(), 4);
}

#[test]
fn choosing_a_framing_pose_lighting_and_study_is_one_undo() {
    let mut e = Engine::new(270, 340, 1).unwrap();
    let scene = interpret_scene("一個人站著，正面")
        .unwrap()
        .scenes
        .remove(0);
    let id = e.add_scene("rig", scene.clone(), 133).unwrap();
    let mut cam = scene.camera;
    cam.yaw += 27.;
    let mut actor = scene.figures[0].clone();
    actor.set_pose(Pose::Walk, Gesture3::Relax);
    let points = Joint::ALL.map(|j| actor.joint(j).to_array());
    let variants = vec![vec![SceneEdit::Estimate(0, points, Pose::Walk)]];
    let mut s = ValueSheet::compositions_with_poses(e.doc(), id, &[cam], true, &variants).unwrap();
    assert_ne!(s.card(0).original(), s.card(1).original());
    assert_ne!(s.card(0).setup, s.card(1).setup);
    assert!(s.switch_view(&mut e, 1));
    let b = e.doc().scene(id).unwrap().clone();
    assert_eq!(b.camera, cam);
    assert_ne!(b.light, scene.light);
    assert_eq!(b.figures[0].pose, Pose::Walk);
    assert!(s.switch_view(&mut e, 0));
    assert_eq!(e.doc().scene(id).unwrap(), &scene);
    assert!(e.add_value_study(&s, 1, false, "test"));
    assert_eq!(e.doc().scene(id).unwrap(), &b);
    assert!(e.undo());
    assert_eq!(e.doc().scene(id).unwrap(), &scene);
    assert_eq!(e.doc().layer_count(), 2);
}

#[test]
fn comparison_respects_locks_and_rejects_non_pose_deltas() {
    let mut e = Engine::new(240, 187, 1).unwrap();
    let mut scene = interpret_scene("兩人並肩坐著").unwrap().scenes.remove(0);
    scene.locks.camera = true;
    scene.locks.pose = true;
    scene.locks.light = true;
    let id = e.add_scene("pair", scene.clone(), 184).unwrap();
    let mut cam = scene.camera;
    cam.yaw += 39.;
    let s = ValueSheet::compositions_with_poses(
        e.doc(),
        id,
        &[cam],
        true,
        &[vec![SceneEdit::Grid(true)]],
    )
    .unwrap();
    assert!(s.apply_view(&mut e, 2));
    assert_eq!(s.card(0).setup, s.card(1).setup);
    assert_eq!(e.doc().scene(id).unwrap(), &scene);
}

#[test]
fn four_shots_can_branch_to_lighting_or_an_independent_guide() {
    let mut e = Engine::new(304, 230, 1).unwrap();
    let s = interpret_scene("兩個人站著說話，逆光")
        .unwrap()
        .scenes
        .remove(0);
    let c = s.camera;
    let mut cameras = [c; 4];
    for (i, cam) in cameras.iter_mut().enumerate() {
        cam.yaw += i as f32 * 12.;
    }
    let id = e.add_scene("scene", s.clone(), 255).unwrap();
    let a = ValueSheet::compositions(e.doc(), id, &cameras, false).unwrap();
    assert_eq!(a.count(), 4);
    assert_eq!(a.card(3).setup, Some((cameras[3], s.light)));
    let b = a.lighting_for(e.doc(), 3).unwrap();
    assert_eq!(b.count(), 4);
    for i in 0..4 {
        assert_eq!(b.card(i).setup.unwrap().0, cameras[3]);
        for j in 0..i {
            assert_ne!(b.card(i).setup, b.card(j).setup);
        }
    }
    assert_eq!(e.doc().scene(id).unwrap(), &s);
    assert!(e.add_value_guide(&b, 3, true, "independent"));
    assert_eq!(e.doc().scene(id).unwrap(), &s);
    assert_eq!(e.doc().layer_count(), 6);
    assert_eq!(e.doc().current().role, Role::Guide);
    assert!(!e.add_value_guide(&a, 1, false, "stale"));
    assert!(e.undo());
    assert_eq!(e.doc().layer_count(), 2);
    let c = ValueSheet::compositions(e.doc(), id, &cameras, false).unwrap();
    let d = c.lighting_for(e.doc(), 3).unwrap();
    assert!(d.apply_view(&mut e, 1));
    assert_eq!(e.doc().scene(id).unwrap().camera, cameras[3]);
    assert_eq!(e.doc().scene(id).unwrap().figures, s.figures);
    assert_eq!(e.doc().scene(id).unwrap().light, d.card(1).setup.unwrap().1);
    assert!(e.undo());
    assert_eq!(e.doc().scene(id).unwrap(), &s);
}

#[test]
fn flat_defaults_use_actual_document_scale_and_keep_manual_edits() {
    for (h, gap) in [
        (500, 3),
        (2100, 3),
        (3000, 4),
        (3750, 5),
        (4500, 6),
        (7500, 6),
    ] {
        let mut e = Engine::new(900, h, 1).unwrap();
        assert!(e.add_flats("base"));
        assert_eq!(e.doc().flat_data(0).unwrap().gap, gap);
        assert!(e.flat_settings(1, 2));
        assert!(e.undo());
        assert_eq!(e.doc().flat_data(0).unwrap().gap, gap);
        assert!(e.redo());
        assert_eq!(e.doc().flat_data(0).unwrap().gap, 1);
    }
}
