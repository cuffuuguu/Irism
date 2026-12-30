use irism_core::{reference::*, *};

#[test]
fn new_scene_finishes_after_a_stroke_without_replacing_ink_or_selection() {
    let mut e = Engine::new(80, 64, 1).unwrap();
    let draft = e.doc().current().id;
    let source = e.doc().clone();
    let task = std::thread::spawn(move || source.prepare_new_scene(Scene::default()).unwrap());
    assert!(e.begin(Brush::default(), Sample::new(4., 5., 1.)));
    e.push(Sample::new(50., 24., 1.));
    assert!(e.end());
    assert!(e.add_mask(false));
    assert!(e.set_target(Target::Mask));
    assert!(e.select_rect([1, 2, 36, 40], false, Combine::Replace));
    let selection = e.selection().cloned();
    let pixels = e.doc().layer_rgba(0).unwrap();
    let before = e.history_position().0;
    let ready: irism_core::reference::PreparedScene = task.join().unwrap();
    let id = e.commit_new_scene("3D", ready, 127).unwrap();
    assert_eq!(e.history_position().0, before + 1);
    assert_eq!(e.doc().current().id, draft);
    assert_eq!(e.target(), Target::Mask);
    assert_eq!(e.selection(), selection.as_ref());
    assert_eq!(e.doc().layer_rgba(e.doc().active()).unwrap(), pixels);
    assert_eq!(e.doc().find(id), Some(0));
    assert_eq!(e.doc().info(0).unwrap().opacity, 127);
    assert!(e.undo());
    assert_eq!(e.doc().layer_count(), 1);
    assert_eq!(e.doc().layer_rgba(0).unwrap(), pixels);
    assert!(e.redo());
    assert!(e.doc().scene(id).is_some());
}

#[test]
fn new_scene_refuses_a_different_draft_page_canvas_or_profile() {
    fn check(change: impl FnOnce(&mut Engine)) {
        let mut e = Engine::new(48, 48, 2).unwrap();
        assert!(e.add_page(true));
        let ready = e.doc().prepare_new_scene(Scene::default()).unwrap();
        change(&mut e);
        let before = e.doc().encode();
        let history = e.history_position();
        assert!(e.commit_new_scene("3D", ready, 128).is_none());
        assert_eq!(e.doc().encode(), before);
        assert_eq!(e.history_position(), history);
    }
    check(|e| *e = Engine::new(48, 48, 2).unwrap());
    check(|e| assert!(e.select(1)));
    check(|e| assert!(e.switch_page(0)));
    check(|e| assert!(e.resize_canvas(49, 48, 0, 0)));
    check(|e| assert!(e.set_intent(Intent::Perceptual)));
    check(|e| {
        assert!(e.remove_page());
        assert!(e.add_page(true));
    });
}

#[test]
fn text_edits_are_transactional_specific_and_lock_aware() {
    let scene = compose_scenes(RAIN[0]).unwrap().remove(1);
    for phrase in [
        "只改成逆光，手和杯子別動",
        "逆光に変更、両手とカップはそのまま",
        "Change only to backlight, keep the hands and cup still",
    ] {
        let a = interpret_edit(&scene, phrase).unwrap();
        assert!(!a.preserved.is_empty());
        assert_eq!(a.preview.figures, scene.figures);
        assert_eq!(a.preview.camera, scene.camera);
        assert_eq!(a.preview.props, scene.props);
        assert_eq!(a.preview.locks, scene.locks);
        assert_eq!(a.preview.light.power, scene.light.power);
        assert_eq!(a.preview.light.warmth, scene.light.warmth);
        assert_ne!(a.preview.light.position, scene.light.position);
        let mut locked = scene.clone();
        locked.locks.light = true;
        assert_eq!(
            interpret_edit(&locked, phrase).unwrap_err(),
            EditIssue::Locked
        );
    }
    assert_eq!(
        interpret_edit(&scene, "背光，光源不要動").unwrap_err(),
        EditIssue::Protected
    );
    let no_prop=interpret_edit(&scene, "raise both hands, keep the cup still").unwrap();
    assert!(scene.props.is_empty() && no_prop.preview.props.is_empty());
    assert_eq!(no_prop.preview.figures[0].gesture,Gesture3::Raise);
    let a = interpret_edit(&scene, "鎖定人偶和鏡頭").unwrap();
    assert_eq!(
        a.preview.locks,
        Locks {
            pose: true,
            camera: true,
            ..Locks::default()
        }
    );
}

const RAIN: [&str; 3] = [
    "雨夜，一個人坐在候車亭的長椅上等末班車，雙手捧杯。",
    "雨の夜、一人がバス停のベンチに座って最終バスを待っている。両手でカップを持つ。",
    "A rainy night, one person sitting on a bench at the bus stop waiting for the last bus, holding a cup in both hands.",
];

#[test]
fn weather_place_count_and_hands_survive_all_views_in_three_languages() {
    let mut baseline = Vec::new();
    for (idx, description) in RAIN.into_iter().enumerate() {
        let study = interpret_scene(description).unwrap();
        assert_eq!(study.scenes.len(), 3);
        assert!(study.waiting);
        assert!(study.unsupported.is_empty(), "{:?}", study.unsupported);
        for l in [Lang::Zh, Lang::Ja, Lang::En] {
            assert!(!study.freedom(l).is_empty());
            assert!(!study.notes(l).is_empty());
        }
        for (j, s) in study.scenes.iter().enumerate() {
            assert!(s.valid());
            assert!(s.rain);
            assert_eq!(s.environment, Environment::Night);
            assert_eq!(s.figures.len(), 1);
            assert_eq!(s.figures[0].pose, Pose::Sit);
            assert_eq!(s.figures[0].gesture, Gesture3::Cup);
            assert!(s.props.is_empty());
            let mug = Prop::handheld(&s.figures[0]).unwrap();
            for joint in [Joint::HandR, Joint::HandL] {
                let d = s.joint_world(0, joint).unwrap().distance(mug.position);
                assert!((0.045..0.083).contains(&d), "{d}");
            }
            let mut state = s.clone();
            state.description.clear();
            if idx == 0 {
                baseline.push(state)
            } else {
                assert_eq!(state, baseline[j])
            }
        }
        assert_ne!(study.scenes[1].light, study.scenes[0].light);
        assert_ne!(study.scenes[2].camera, study.scenes[0].camera);
    }
}

#[test]
fn fixed_views_collapse_and_conflicting_demands_need_revision() {
    for text in [
        "一個人坐在長椅上，平視側面，遠景，背光",
        "一人がベンチに座って、目線の高さ、真横、遠景、逆光",
        "One person seated on a bench, level view, from the side, wide shot, backlit",
    ] {
        let a = interpret_scene(text).unwrap();
        assert_eq!(a.scenes.len(), 1, "{text}");
        assert!(!a.free_direction && !a.free_elevation && !a.free_distance && !a.free_light);
        assert_eq!(a.scenes[0].camera.yaw, 90.);
        assert_eq!(a.scenes[0].camera.pitch, 0.);
    }
    for (text, issue) in [
        ("One person sitting and standing", CompositionIssue::Pose),
        (
            "一人が両手でカップを持って、腕を組む",
            CompositionIssue::Gesture,
        ),
        ("一個人站立，遠景和近景", CompositionIssue::Camera),
        ("a person at night and at noon", CompositionIssue::Time),
        ("七個人坐在長椅上", CompositionIssue::Capacity),
        ("22 people waiting", CompositionIssue::Capacity),
        ("two people, three people", CompositionIssue::Count),
        ("雨夜，無雨", CompositionIssue::Weather),
        (
            "person, backlit and overhead light",
            CompositionIssue::Lighting,
        ),
        (
            "熱氣球以外無法辨認的星系".trim_start_matches("熱氣球"),
            CompositionIssue::Unknown,
        ),
    ] {
        assert_eq!(compose_scenes(text), Err(issue), "{text}");
    }
}

#[test]
fn actor_binding_exclusions_and_unrecognized_phrases_are_visible() {
    for text in [
        "兩人，一人站著，另一人坐著雙手捧杯，不要傘",
        "二人、一人は立って、もう一人は座って両手でカップを持つ。傘なし",
        "Two people, one standing, the other sitting holding a cup in both hands, without an umbrella",
    ] {
        let study = interpret_scene(text).unwrap();
        assert!(!study.exclusions.is_empty(), "{text}");
        for s in &study.scenes {
            assert_eq!(s.figures.len(), 2);
            assert_eq!(s.figures[0].pose, Pose::Stand);
            assert_eq!(s.figures[0].gesture, Gesture3::Relax);
            assert_eq!(s.figures[1].pose, Pose::Sit);
            assert_eq!(s.figures[1].gesture, Gesture3::Cup);
            assert!(!s.props.iter().any(|p| p.kind == PropKind::Umbrella));
        }
    }
    let study =
        interpret_scene("A lonely adult standing with a turquoise bicycle, no rain and no bench")
            .unwrap();
    assert_eq!(study.moods, [Mood::Quiet]);
    assert!(study.unsupported.contains(&"bicycle".into()));
    assert_eq!(study.exclusions.len(), 2);
    assert!(study.scenes.iter().all(|s| !s.rain && s.props.is_empty()));
    let other = compose_scenes("Adult standing").unwrap();
    for (s, o) in study.scenes.iter().zip(other) {
        assert_eq!(s.camera, o.camera);
        assert_eq!(s.light, o.light);
    }
}

#[test]
fn ik_chain_lengths_survive_unreachable_targets() {
    use Joint::*;
    for pose in Pose::ALL {
        for gesture in Gesture3::ALL {
            let mut f = Figure::new(pose, gesture);
            for [a, b, c] in [
                [ShoulderR, ElbowR, WristR],
                [ShoulderL, ElbowL, WristL],
                [HipR, KneeR, AnkleR],
                [HipL, KneeL, AnkleL],
            ] {
                let ab = f[a].distance(f[b]);
                let bc = f[b].distance(f[c]);
                assert!(f.move_joint(c, vec3(4., 3., 2.)));
                assert!((f[a].distance(f[b]) - ab).abs() < 0.0001);
                assert!((f[b].distance(f[c]) - bc).abs() < 0.0001);
                assert!(!f.move_joint(c, Vec3::NAN));
            }
        }
    }
}

#[test]
fn independent_camera_and_category_locks_preserve_the_figure() {
    let mut s = compose_scenes(RAIN[0]).unwrap().remove(1);
    let mut observer = s.camera;
    observer.orbit(151., -15.);
    observer.pan_pixels(5., -2., 111, 93);
    observer.zoom(0.94);
    assert!(s.apply(SceneEdit::Locks(Locks::all(true))));
    let frozen = s.clone();
    let mut lamp = s.light;
    lamp.position.z += 1.;
    for edit in [
        SceneEdit::Light(lamp),
        SceneEdit::Pose(0, Pose::Kneel),
        SceneEdit::AddFigure,
        SceneEdit::Arms(0, Gesture3::Wave),
        SceneEdit::Camera(observer),
        SceneEdit::RemoveProp(0),
        SceneEdit::Rain(false),
        SceneEdit::Grid(true),
        SceneEdit::Joint(0, Joint::WristR, Vec3::ZERO),
        SceneEdit::Monochrome(true),
    ] {
        assert!(!s.apply(edit))
    }
    let primary = s.render(s.camera, 111, 93, Quality::Drag);
    assert_ne!(primary, s.render(observer, 111, 93, Quality::Drag));
    assert_eq!(s, frozen);
    let mut partial = s.locks;
    partial.light = false;
    assert!(s.apply(SceneEdit::Locks(partial)));
    assert!(s.apply(SceneEdit::Light(lamp)));
    assert_ne!(primary, s.render(s.camera, 111, 93, Quality::Drag));
    assert_eq!(s.camera, frozen.camera);
    assert_eq!(s.props, frozen.props);
    assert_eq!(s.figures, frozen.figures);
    assert!(s.render(observer, usize::MAX, 99, Quality::Fine).is_empty());
}

#[test]
fn scene_layer_is_native_undoable_copyable_and_excluded_from_delivery() {
    let mut e = Engine::new(89, 72, 1).unwrap();
    assert!(e.fill([240, 50, 80, 110]));
    let delivery = e.doc().rgba(false);
    let paper = e.doc().current().id;
    let s = compose_scenes(RAIN[1]).unwrap().remove(0);
    let id = e.add_scene("3D", s.clone(), 119).unwrap();
    assert_eq!(e.doc().current().id, paper);
    assert_eq!(e.doc().find(id), Some(0));
    assert_eq!(e.doc().info(0).unwrap().role, Role::Reference);
    assert_eq!(e.doc().info(0).unwrap().kind, Kind::Scene);
    assert_eq!(e.doc().rgba(false), delivery);
    assert_ne!(e.doc().preview(false), delivery);
    assert_eq!(e.doc().scene(id), Some(&s));
    let staged = e
        .doc()
        .prepare_scene(id, SceneEdit::Pose(0, Pose::Run), Quality::Drag)
        .unwrap();
    assert!(e.scene_opacity(id, 77));
    assert!(e.edit_scene(id, SceneEdit::Locks(Locks::all(true))));
    assert!(!e.commit_scene(staged));
    assert!(e.select(0));
    assert!(!e.role(Role::Artwork));
    assert!(e.duplicate());
    let twin = e.doc().current().id;
    assert_ne!(id, twin);
    assert!(e.edit_scene(twin, SceneEdit::Locks(Locks::default())));
    assert!(e.edit_scene(twin, SceneEdit::Pose(0, Pose::Stand)));
    assert_eq!(e.doc().scene(id).unwrap().figures[0].pose, Pose::Sit);
    assert!(e.undo());
    assert_eq!(e.doc().scene(twin).unwrap().figures[0].pose, Pose::Sit);
    assert!(e.redo());
    assert_eq!(e.doc().scene(twin).unwrap().figures[0].pose, Pose::Stand);
    let bytes = e.doc().encode();
    let loaded = Engine::decode(&bytes).unwrap();
    assert_eq!(loaded.doc().scene(twin), e.doc().scene(twin));
    assert_eq!(loaded.doc().scene(id), e.doc().scene(id));
    assert!(loaded.doc().scene(id).unwrap().locks.locked());
    assert_eq!(loaded.doc().info(0).unwrap().opacity, 77);
    assert_eq!(loaded.doc().rgba(false), delivery);
    assert_eq!(loaded.doc().preview(false), e.doc().preview(false));
    let png = loaded.doc().raster_bytes(Raster::Png, false).unwrap();
    assert_eq!(
        Engine::decode_raster(&png).unwrap().doc().rgba(false),
        delivery
    );
    for kind in [Photoshop::Psd, Photoshop::Psb, Photoshop::Parts] {
        let bytes = loaded.doc().photoshop(kind).unwrap();
        let copy = Engine::decode_photoshop(&bytes).unwrap();
        assert_eq!(copy.doc().layer_count(), 1);
        assert_eq!(copy.doc().rgba(false), delivery);
    }
}

#[test]
fn selecting_a_brush_returns_to_the_drawing_but_preserves_mask_edits() {
    let mut app = Studio::new(Engine::new(99, 74, 1).unwrap());
    let drawing = app.doc().current().id;
    let id = app.e.add_scene("Study", Scene::default(), 128).unwrap();
    assert!(app.choose_layer(0));
    assert_eq!(app.doc().current().id, id);
    app.choose(Tool::Pencil);
    assert_eq!(app.doc().current().id, drawing);
    assert!(app.choose_layer(0));
    app.choose(Tool::Pencil);
    assert_eq!(app.doc().current().id, drawing);
    assert!(app.choose_layer(0));
    assert!(app.e.add_mask(false));
    assert!(app.e.set_target(Target::Mask));
    app.choose(Tool::Erase);
    assert_eq!(app.doc().current().id, id);
    assert_eq!(app.e.target(), Target::Mask);
}

#[test]
fn body_light_and_prop_edits_roundtrip_and_locks_protect_each_class() {
    let mut e = Engine::new(72, 67, 1).unwrap();
    let id = e
        .add_scene("Figure", compose_scenes(RAIN[0]).unwrap().remove(0), 150)
        .unwrap();
    assert!(e.doc().scene(id).unwrap().props.is_empty());
    assert!(e.edit_scene(id, SceneEdit::AddProp(PropKind::Bench)));
    assert!(e.edit_scene(id, SceneEdit::AddProp(PropKind::Box)));
    let original = e.doc().scene(id).unwrap().clone();
    let shape = BodyShape {
        heads: 6.75,
        shoulders: 1.14,
        hips: 0.85,
        legs: 0.9,
    };
    assert!(e.edit_scene(id, SceneEdit::Body(0, shape)));
    assert!(e.edit_scene(id, SceneEdit::Directional(true)));
    assert!(e.edit_scene(id, SceneEdit::PropAngles(1, 11., 22.)));
    let changed = e.doc().scene(id).unwrap();
    assert_eq!(changed.figures[0].shape(), shape);
    assert_ne!(changed.figures[0], original.figures[0]);
    assert_eq!(changed.camera, original.camera);
    assert!(changed.directional);
    assert_eq!(changed.props[1].pitch, 11.);
    assert_eq!(changed.props[1].roll, 22.);
    let state = Engine::decode(&e.doc().encode()).unwrap();
    assert_eq!(state.doc().scene(id), Some(changed));
    assert!(e.edit_scene(id, SceneEdit::Locks(Locks::all(true))));
    for edit in [
        SceneEdit::Body(0, BodyShape::default()),
        SceneEdit::Directional(false),
        SceneEdit::PropAngles(1, 0., 0.),
    ] {
        assert!(!e.edit_scene(id, edit))
    }
}

#[test]
fn pending_frame_cannot_replay_after_an_undo_to_the_same_scene() {
    let mut e = Engine::new(64, 55, 1).unwrap();
    let id = e.add_scene("A", Scene::default(), 185).unwrap();
    let stale = e
        .doc()
        .prepare_scene(id, SceneEdit::Grid(false), Quality::Drag)
        .unwrap();
    assert!(e.scene_opacity(id, 95));
    assert!(e.undo());
    assert!(!e.commit_scene(stale));
}

#[test]
fn relighting_preserves_registration_after_a_canvas_resize() {
    let mut e = Engine::new(73, 67, 1).unwrap();
    let id = e.add_scene("Layout", Scene::default(), 128).unwrap();
    let before = e.doc().layer_rgba(0).unwrap();
    assert!(e.resize_canvas(100, 98, 14, 12));
    assert!(e.doc().scene(id).unwrap().registration.is_some());
    assert_eq!(e.doc().pixel(0, 0, 0), [0; 4]);
    assert!(e.edit_scene(id, SceneEdit::Grid(false)));
    assert!(e.edit_scene(id, SceneEdit::Grid(true)));
    let e = Engine::decode(&e.doc().encode()).unwrap();
    assert_eq!(e.doc().pixel(0, 0, 0), [0; 4]);
    for y in 0..67 {
        for x in 0..73 {
            let i = (y * 73 + x) * 4;
            assert_eq!(&e.doc().pixel(0, x + 14, y + 12), &before[i..i + 4]);
        }
    }
}

#[test]
fn replacing_a_handheld_proxy_preserves_its_anchor_across_edits_and_reopen() {
    let mesh = std::sync::Arc::new(
        MeshAsset::parse(
            b"v -1 0 0\nv 1 0 0\nv 0 1 0\nv 0 0 1\nf 1 2 3\nf 1 4 2\nf 1 3 4\nf 2 4 3\n",
        )
        .unwrap(),
    );
    let mut e = Engine::new(129, 97, 1).unwrap();
    let mut scene = compose_scenes(RAIN[0]).unwrap().remove(1);
    assert!(scene.props.is_empty());
    let initial = Prop::handheld(&scene.figures[0]).unwrap();
    scene.props.push(initial.clone());
    let cup = 0;
    let id = e.add_scene("Study", scene, 180).unwrap();
    assert!(e.import_scene_asset(id, Some(cup), mesh.clone()));
    let after = &e.doc().scene(id).unwrap().props[cup];
    assert_eq!(after.kind, initial.kind);
    assert_eq!(after.position, initial.position);
    assert_eq!(after.tint, initial.tint);
    assert_eq!(after.scale, initial.scale);
    assert_eq!(after.asset.as_ref(), Some(&mesh));
    assert!(e.edit_scene(id, SceneEdit::Figure(0, vec3(0.2, 0., 0.), 23., 1.2)));
    let mut e = Engine::decode(&e.doc().encode()).unwrap();
    let after = &e.doc().scene(id).unwrap().props[cup];
    assert_eq!(after.asset.as_ref(), Some(&mesh));
    assert_ne!(after.position, initial.position);
    assert_eq!(after.scale, Vec3::splat(1.2));
    assert_eq!(after.yaw, 23.);
    assert!(e.edit_scene(
        id,
        SceneEdit::Locks(Locks {
            objects: true,
            ..Locks::default()
        })
    ));
    assert!(!e.import_scene_asset(id, None, mesh.clone()));
    assert!(!e.edit_scene(id, SceneEdit::RemoveAsset(cup)));
    assert!(e.edit_scene(id, SceneEdit::Locks(Locks::default())));
    assert!(e.edit_scene(id, SceneEdit::RemoveAsset(cup)));
    assert_eq!(e.doc().scene(id).unwrap().mesh_triangles(), 0);
    assert!(e.undo());
    assert_eq!(e.doc().scene(id).unwrap().mesh_triangles(), 4);
    assert_eq!(e.doc().rgba(false), vec![0; 129 * 97 * 4]);
}

#[test]
fn inserting_below_a_group_keeps_the_group_and_clipping_stack_intact() {
    let mut e = Engine::new(41, 45, 1).unwrap();
    assert!(e.group("Folder"));
    let folder = e.doc().current().id;
    let id = e.add_scene("Study", Scene::default(), 110).unwrap();
    assert_eq!(e.doc().current().id, folder);
    assert_eq!(
        e.doc().info(e.doc().find(id).unwrap()).unwrap().parent,
        None
    );
    assert_eq!(e.doc().info(1).unwrap().parent, Some(folder));
    assert!(e.add_layer("Base"));
    let base = e.doc().current().id;
    assert!(e.add_layer("Clip"));
    assert!(e.clipping(true));
    let id = e.add_scene("More", Scene::default(), 110).unwrap();
    assert_eq!(e.doc().find(id).unwrap() + 1, e.doc().find(base).unwrap());
    assert!(e.doc().current().clip);
}
