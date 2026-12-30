//! Compare the distribution of light on a synthetic rig, then pick the
//! environment. No document pixels or user layers enter either gallery.
use super::*;

fn studies(l: Lang) -> Vec<Choice> {
    let lights = [
        (
            ["左側光", "左侧光", "左から", "Left light", "왼쪽 빛"],
            [-2.5, 1.1, 0.6],
            1.6,
            0.12,
            94.,
        ),
        (
            ["右側光", "右侧光", "右から", "Right light", "오른쪽 빛"],
            [2.5, 1.1, 0.6],
            1.6,
            0.12,
            94.,
        ),
        (
            ["背光剪影", "背光剪影", "逆光", "Silhouette", "역광"],
            [0.2, 1.2, -2.4],
            2.4,
            0.03,
            70.,
        ),
        (
            [
                "正面柔光",
                "正面柔光",
                "正面の柔光",
                "Soft front",
                "부드러운 정면광",
            ],
            [0.1, 0.8, 2.6],
            1.2,
            0.38,
            110.,
        ),
        (
            ["頂光", "顶光", "真上から", "Overhead", "상단광"],
            [0., 2.9, 0.1],
            2.1,
            0.08,
            63.,
        ),
        (
            ["低角度光", "低角度光", "下から", "Low angle", "하단광"],
            [0.45, -0.69, 1.3],
            1.4,
            0.07,
            79.,
        ),
        (
            ["聚光", "聚光", "スポット", "Spotlight", "스포트라이트"],
            [-0.7, 1.2, 1.8],
            2.6,
            0.04,
            32.,
        ),
        (
            ["高明度", "高明度", "ハイキー", "High key", "밝은 명암"],
            [1., 2., 2.4],
            1.3,
            0.61,
            110.,
        ),
    ];
    lights
        .into_iter()
        .map(|(names, offset, power, ambient, cone)| {
            let mut scene = Scene {
                grid: false,
                monochrome: true,
                ..Scene::default()
            };
            scene.camera.yaw = 0.;
            scene.camera.pitch = 7.;
            scene.camera.distance = 3.05;
            scene.light.position = scene.light.aim + Vec3::from_array(offset);
            scene.light.power = power;
            scene.light.ambient = ambient;
            scene.light.cone = cone;
            scene.light.warmth = 0.;
            // The same wall and forms make the lit area and cast shadows legible.
            scene
                .props
                .push(Prop::new(PropKind::Wall, vec3(0., 0., -0.83)));
            scene
                .props
                .push(Prop::new(PropKind::Box, vec3(-0.66, 0., 0.04)));
            scene
                .props
                .push(Prop::new(PropKind::Sphere, vec3(0.65, 0., 0.07)));
            Choice {
                name: tr(l, names),
                scene,
            }
        })
        .collect()
}

fn lit_scenes(l: Lang, study: &Scene) -> Vec<Choice> {
    let delta = study.light.position - study.light.aim;
    let mut choices = scenes(l);
    for choice in &mut choices {
        let s = &mut choice.scene;
        let aim = s.light.aim;
        let (sin, cos) = (s.camera.yaw - study.camera.yaw).to_radians().sin_cos();
        s.light = Light {
            aim,
            position: aim
                + vec3(
                    delta.x * cos + delta.z * sin,
                    delta.y,
                    delta.z * cos - delta.x * sin,
                ),
            ..study.light
        };
        s.directional = study.directional;
        s.monochrome = true;
    }
    choices
}

fn selection(l: Lang, mut pick: impl FnMut(Vec<Choice>, bool) -> Option<Scene>) -> Option<Scene> {
    let study = pick(studies(l), true)?;
    let choices = lit_scenes(l, &study);
    if choices.is_empty() {
        return None;
    }
    pick(choices, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancelling_either_value_step_never_returns_a_layer() {
        let mut calls = 0;
        assert!(
            selection(Lang::Zh, |_, three| {
                calls += 1;
                assert!(three);
                None
            })
            .is_none()
        );
        assert_eq!(calls, 1);
        let mut calls = 0;
        let result = selection(Lang::En, |choices, three| {
            calls += 1;
            if three {
                Some(choices[3].scene.clone())
            } else {
                None
            }
        });
        assert!(result.is_none());
        assert_eq!(calls, 2);
    }
    #[test]
    fn value_choices_are_synthetic_and_only_transfer_the_light() {
        let choices = studies(Lang::Zh);
        assert_eq!(choices.len(), COUNT);
        let standard = scenes(Lang::Zh);
        for item in choices {
            assert!(item.scene.valid() && item.scene.monochrome);
            let lit = lit_scenes(Lang::Zh, &item.scene);
            assert_eq!(lit.len(), standard.len());
            for (choice, original) in lit.iter().zip(&standard) {
                let s = &choice.scene;
                assert!(s.valid() && s.monochrome);
                assert_eq!(s.figures, original.scene.figures);
                assert_eq!(s.props, original.scene.props);
                assert_eq!(s.camera, original.scene.camera);
                assert_eq!(s.light.power, item.scene.light.power);
                assert_eq!(s.light.ambient, item.scene.light.ambient);
                assert_eq!(s.light.cone, item.scene.light.cone);
                let direction = |s: &Scene| {
                    let d = s.light.position - s.light.aim;
                    let (sin, cos) = s.camera.yaw.to_radians().sin_cos();
                    vec3(cos * d.x - sin * d.z, d.y, sin * d.x + cos * d.z)
                };
                assert!(direction(s).distance(direction(&item.scene)) < 1e-4);
            }
        }
    }
}
