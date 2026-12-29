use irism_core::reference::*;

#[test]
fn values_preserve_alpha_boundaries_and_area() {
    let bytes: Vec<_> = (0..=255u8).flat_map(|y| [y, y, y, 255]).collect();
    for (mode, count) in ValueMode::ALL.into_iter().zip([256, 256, 2, 3, 5]) {
        let mut result = bytes.clone();
        mode.apply(&mut result);
        let mut shades: Vec<_> = result
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| {
                assert_eq!(*p, [p[0], p[0], p[0], 255]);
                p[0]
            })
            .collect();
        assert!(shades.is_sorted());
        shades.dedup();
        assert_eq!(shades.len(), count);
        let once = result.clone();
        mode.apply(&mut result);
        assert_eq!(result, once);
    }
    let stats = ValueStats::from_rgba(&bytes);
    assert_eq!(
        stats,
        ValueStats {
            dark: 86. / 256.,
            mid: 85. / 256.,
            light: 85. / 256.,
            mean: 0.5
        }
    );
    assert_eq!(
        ValueStats::from_rgba(&[255, 255, 255, 0, 42]),
        ValueStats::default()
    );
    let mut partial = [255, 0, 0, 11, 0, 255, 0, 22, 1];
    ValueMode::Gray.apply(&mut partial);
    assert_eq!(partial, [54, 54, 54, 11, 182, 182, 182, 22, 1]);
    assert_eq!(ValueStats::from_rgba(&partial).dark, 1. / 3.);
}

fn render(scene: &Scene) -> Vec<u8> {
    scene.render(scene.camera, 131, 103, Quality::Preview)
}

#[test]
fn directional_shadow_is_parallel_and_independent_of_distance_and_cone() {
    let mut s = Scene::default();
    s.figures.clear();
    s.props.push(Prop::new(PropKind::Sphere, Vec3::ZERO));
    s.camera.focus.y = 0.3;
    s.directional = true;
    s.light.aim = Vec3::ZERO;
    s.light.position = vec3(-2., 2., 1.);
    let a = render(&s);
    s.light.position *= 4.;
    s.light.cone = 8.;
    assert!(a == render(&s));
    s.light.position.x *= -1.;
    let b = render(&s);
    assert!(
        a.iter()
            .zip(&b)
            .filter(|(x, y)| x.abs_diff(**y) > 24)
            .count()
            > 300
    );
    s.directional = false;
    assert!(b != render(&s));
}

#[test]
fn observer_override_matches_cached_view_after_weather_and_reflection() {
    let mut s = Scene {
        rain: true,
        monochrome: true,
        environment: Environment::Night,
        ..Scene::default()
    };
    s.apply(SceneEdit::Pose(0, Pose::Sit));
    s.props.push(Prop::new(PropKind::Shelter, Vec3::ZERO));
    let mut color = s.render_mode(s.camera, 131, 103, Quality::Preview, ValueMode::Color);
    let stats = ValueStats::from_rgba(&color);
    assert!(stats.dark > 0.2 && stats.light > 0.);
    ValueMode::Gray.apply(&mut color);
    assert!(color == render(&s));
    ValueMode::Three.apply(&mut color);
    assert!(color == s.render_mode(s.camera, 131, 103, Quality::Preview, ValueMode::Three));
    assert!(s.monochrome);
    assert!(
        s.render_mode(s.camera, usize::MAX, 2, Quality::Fine, ValueMode::Five)
            .is_empty()
    );
}

#[test]
fn poses_and_light_controls_affect_the_same_visible_surface() {
    let mut s = Scene {
        grid: false,
        directional: true,
        ..Scene::default()
    };
    s.camera.pitch = 12.;
    s.light.position = vec3(-2., 3., 1.);
    let standing = render(&s);
    assert!(s.apply(SceneEdit::Pose(0, Pose::Run)));
    let running = render(&s);
    assert!(
        standing
            .iter()
            .zip(&running)
            .filter(|(a, b)| a.abs_diff(**b) > 16)
            .count()
            > 600
    );
    s.light.power = 0.;
    let ambient = render(&s);
    s.light.ambient = 0.;
    let off = render(&s);
    let mean = |rgba: &[u8]| ValueStats::from_rgba(rgba).mean;
    assert!(mean(&running) > mean(&ambient) + 0.04);
    assert!(mean(&ambient) > mean(&off) + 0.04);
    s.figures.clear();
    for (w, h) in [(1, 1), (1, 7), (9, 2)] {
        let tiny = s.render(s.camera, w, h, Quality::Fine);
        assert_eq!(tiny.len(), w * h * 4);
        assert!(tiny.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
    }
}
