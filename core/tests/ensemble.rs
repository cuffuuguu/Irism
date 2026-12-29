use irism_core::reference::*;

#[test]
fn furniture_supports_each_seated_person_without_cutting_through_standers() {
    use Pose::Sit;
    use PropKind::{Bench, Chair};
    for (text, count) in [
        (
            "三人，左邊男生穿 T 恤和長褲站著抱胸，中間女生穿襯衫和長裙坐著看書，右邊女生穿 T 恤和短褲站著揮手",
            1,
        ),
        ("三人，左邊坐著看書，中間站著抱胸，右邊坐著捧杯", 2),
        ("三人，左邊坐在長椅上，中間站著，右邊坐著", 2),
        ("雨夜，候車亭，兩人坐在長椅上，左邊看書、右邊捧杯", 1),
        (
            "六人並排，第一位站著，第二位站著，第三位坐著，第四位站著，第五位站著，第六位站著",
            1,
        ),
    ] {
        let scenes = compose_scenes(text).unwrap_or_else(|e| panic!("{text} {e:?}"));
        assert_eq!(scenes.len(), 3);
        for s in scenes {
            let seats = s
                .props
                .iter()
                .filter(|p| matches!(p.kind, Chair | Bench))
                .collect::<Vec<_>>();
            assert_eq!(seats.len(), count, "{text}");
            for f in &s.figures {
                let pelvis = f.world(f[Joint::Pelvis]);
                let in_seat = seats.iter().any(|p| {
                    let half = if p.kind == Bench { 1.14 } else { 0.2465 };
                    (pelvis.x - p.position.x).abs() < half * p.scale.x + 0.11
                        && (pelvis.z - p.position.z).abs() < 0.241 * p.scale.z + 0.09
                });
                assert_eq!(in_seat, f.pose == Sit, "{text} {f:?}");
                if let Some(item) = Prop::handheld(f) {
                    assert!(s.props.contains(&item));
                }
            }
        }
    }
}

#[test]
fn free_cameras_separate_heads_and_keep_explicit_views() {
    for text in [
        "兩人坐在長椅上",
        "三人，左邊站著，中間坐著，右邊站著",
        "六人站著並排",
    ] {
        for s in compose_scenes(text).unwrap() {
            let mut heads = vec![];
            for f in &s.figures {
                let [x, y, depth] = s
                    .camera
                    .project(f.world(f[Joint::Head]), 1200, 850)
                    .unwrap();
                let r = 0.095 * f.scale * (425. / (s.camera.fov.to_radians() * 0.5).tan()) / depth;
                assert!(
                    x > r && x < 1200. - r && y > r && y < 850. - r,
                    "{text} ({x},{y}) {r}"
                );
                for &(u, v, rad) in &heads {
                    let dx: f32 = x - u;
                    assert!(dx.hypot(y - v) > r + rad, "{text} {x} {u} {}", s.camera.yaw);
                }
                heads.push((x, y, r));
            }
        }
    }
    for s in compose_scenes("兩人站著，側面").unwrap() {
        assert_eq!(s.camera.yaw, 90.);
    }
}

#[test]
fn editing_one_outfit_preserves_manually_sculpted_heads_and_other_people() {
    let mut scene = compose_scenes("三人，左邊穿 T 恤和長褲，中間穿襯衫和長裙，右邊穿 T 恤和短褲")
        .unwrap()
        .remove(0);
    for (i, f) in scene.figures.iter_mut().enumerate() {
        f.face.jaw = 0.22 * (i + 1) as f32;
    }
    let edit = interpret_edit(&scene, "中間改穿短裙").unwrap();
    let f = &edit.preview.figures;
    assert_eq!(f[0], scene.figures[0]);
    assert_eq!(f[2], scene.figures[2]);
    assert_eq!(f[1].face, scene.figures[1].face);
    assert_eq!(
        f[1].garment.pieces(),
        (GarmentKind::LongSleeve, Bottom::Skirt, false)
    );
    assert!(f[1].garment.short_bottom());
    assert_eq!(edit.preview.camera, scene.camera);
    assert_eq!(edit.preview.props, scene.props);
    assert_eq!(edit.preview.light, scene.light);
}
