use irism_core::reference::*;

fn changed(s: &Scene, phrase: &str) -> Scene {
    let result = interpret_edit(s, phrase).unwrap_or_else(|e| panic!("{phrase}: {e:?}"));
    let SceneEdit::Camera(camera) = result.edit else {
        panic!("not a camera edit: {phrase}")
    };
    assert_eq!(result.original, *s);
    let mut expected = s.clone();
    expected.camera = camera;
    assert_eq!(expected, result.preview, "{phrase}");
    assert!(result.unsupported.is_empty(), "{phrase}");
    assert!(expected.valid());
    let mut applied = s.clone();
    assert!(applied.apply(result.edit));
    assert_eq!(applied, expected);
    expected
}
fn span(c: Camera) -> f32 {
    c.distance * (0.5 * c.fov.to_radians()).tan()
}

#[test]
fn relative_prompts_work_in_all_ui_languages() {
    let s = Scene::default();
    for phrase in [
        "動態效果更大一點",
        "动态效果更大一点",
        "動きをもっと大きく",
        "make the movement more dynamic",
        "카메라를 조금 더 역동적으로",
    ] {
        let c = changed(&s, phrase).camera;
        assert!(c.roll.abs() > 0. && c.pitch > s.camera.pitch, "{phrase}");
        assert_eq!(c.focus, s.camera.focus);
    }
    for phrase in [
        "透視更誇張一點",
        "透视更夸张一点",
        "パースをもっと強く",
        "遠近感をもう少し強く",
        "exaggerate the perspective",
        "원근감을 조금 더 강하게",
    ] {
        let c = changed(&s, phrase).camera;
        assert!(
            c.fov > s.camera.fov && c.distance < s.camera.distance,
            "{phrase}"
        );
        assert!((span(s.camera) - span(c)).abs() < 1e-5);
        assert_eq!(c.focus, s.camera.focus);
        assert_eq!(c.roll, s.camera.roll);
    }
}

#[test]
fn combined_edit_is_repeatable_preserves_low_angle_and_other_scene_data() {
    let mut s = Scene::default();
    assert!(s.apply(SceneEdit::Arms(0, Gesture3::Cup)));
    assert!(s.props.is_empty());
    s.props.push(Prop::handheld(&s.figures[0]).unwrap());
    assert!(!s.props.is_empty());
    s.camera.pitch = -10.;
    s.camera.roll = -3.;
    s.locks.pose = true;
    s.locks.objects = true;
    s.locks.light = true;
    let a = changed(&s, "動態效果更大一點，透視更誇張一點");
    let b = changed(&a, "動態效果更大一點，透視更誇張一點");
    for (old, next) in [(s.camera, a.camera), (a.camera, b.camera)] {
        assert!(next.fov > old.fov && next.distance < old.distance);
        assert!(next.roll < old.roll && next.pitch < 0.);
        assert_eq!(next.focus, old.focus);
        assert!(next.eye().y > 0.);
    }
    let calm = changed(&b, "動感弱一點，壓平透視");
    assert!(calm.camera.roll.abs() < b.camera.roll.abs());
    assert!(calm.camera.fov < b.camera.fov && calm.camera.distance > b.camera.distance);
    let wide = changed(
        &s,
        "make the movement more dynamic and exaggerate the perspective",
    );
    assert!(wide.camera.roll < s.camera.roll && wide.camera.fov > s.camera.fov);
}

#[test]
fn dolly_height_and_pan_are_distinct_and_degree_sensitive() {
    let s = Scene::default();
    let old = s.camera;
    for phrase in [
        "再靠近一點",
        "鏡頭再靠近一些",
        "move the camera closer",
        "カメラを少し近づけて",
    ] {
        let c = changed(&s, phrase).camera;
        assert!(c.distance < old.distance);
        assert_eq!(c.fov, old.fov);
    }
    for phrase in [
        "鏡頭拉遠一點",
        "更多留白",
        "多留一點留白",
        "leave more breathing room",
        "余白をもっと広く",
    ] {
        assert!(changed(&s, phrase).camera.distance > old.distance);
    }
    for phrase in ["把鏡頭往左移一點", "pan left", "カメラを少し左へ"] {
        let c = changed(&s, phrase).camera;
        assert!(c.project(old.focus, 640, 640).unwrap()[0] > 320.);
        assert_eq!(c.yaw, old.yaw);
    }
    assert!(
        changed(&s, "往右移動")
            .camera
            .project(old.focus, 640, 640)
            .unwrap()[0]
            < 320.
    );
    assert!(changed(&s, "降低鏡頭").camera.pitch < old.pitch);
    assert!(changed(&s, "鏡頭抬高一點").camera.pitch > old.pitch);
    let subtle = changed(&s, "稍微增強透視");
    let strong = changed(&s, "大幅增強透視");
    assert!(strong.camera.fov > subtle.camera.fov);
    assert!(changed(&strong, "flatten perspective").camera.fov < strong.camera.fov);
}

#[test]
fn conflicts_locks_and_negated_requests_are_never_partial_camera_edits() {
    let mut s = Scene::default();
    for text in [
        "動感更強，改成逆光",
        "透視更誇張一點，把右手舉高",
        "往左移，往右移",
        "靠近，拉遠",
        "不要加強透視",
        "Don't make the movement more dynamic",
        "keep the camera, exaggerate perspective",
        "鏡頭不要動，更多留白",
        "鎖定鏡頭，透視強一點",
        "make the pose more dynamic",
        "more dynamic and add a dog",
    ] {
        assert!(interpret_edit(&s, text).is_err(), "{text}");
    }
    changed(&s, "保持姿勢，透視更強一點");
    s.locks.camera = true;
    assert_eq!(
        interpret_edit(&s, "透視更誇張一點").unwrap_err(),
        EditIssue::Locked
    );
}

#[test]
fn repeated_changes_stay_above_ground_and_outside_near_plane() {
    for phrase in [
        "降低鏡頭",
        "再靠近一點",
        "加強透視",
        "壓平透視",
        "多留一點留白",
        "動態效果更大一點",
    ] {
        let mut s = Scene::default();
        s.camera.pitch = -8.;
        for _ in 0..40 {
            match interpret_edit(&s, phrase) {
                Ok(change) => s = change.preview,
                Err(EditIssue::NoChange) => break,
                Err(e) => panic!("{phrase}: {e:?}"),
            }
            assert!(
                s.camera.valid() && s.camera.eye().y >= 0.06,
                "{phrase}: {:?}",
                s.camera
            );
            for f in &s.figures {
                for j in Joint::ALL {
                    assert!(
                        s.camera.project(f.world(f[j]), 800, 800).is_some(),
                        "{phrase}: {j:?}"
                    );
                }
            }
        }
    }
}
