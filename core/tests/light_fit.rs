use irism_core::{
    Engine,
    reference::{light_fit::*, *},
};
use std::sync::atomic::AtomicBool;

#[test]
fn dark_sketch_improves_without_reframing_or_touching_ink() {
    let mut scene = Scene::default();
    assert!(scene.apply(SceneEdit::AddProp(PropKind::Box)));
    scene.locks = Locks {
        light: false,
        ..Locks::all(true)
    };
    scene.light.ambient = 1.8;
    scene.light.power = 5.;
    let mut ink = [255, 255, 255, 0].repeat(96 * 96);
    for row in 50..90 {
        for col in 20..76 {
            let start = (row * 96 + col) * 4;
            ink[start..start + 4].copy_from_slice(&[0, 0, 0, 127]);
        }
    }
    let mut e = Engine::from_rgba(96, 96, &ink).unwrap();
    let id = e.add_scene("Subject", scene.clone(), 160).unwrap();
    let version = e.doc().version();
    let result = search(e.doc(), id, Target::Sketch, &AtomicBool::new(false)).unwrap();
    assert_eq!(e.doc().version(), version);
    assert!((1..=3).contains(&result.options.len()));
    assert!(result.options.windows(2).all(|p| p[0].score >= p[1].score));
    let best = result.options[0];
    assert!(best.score > result.original);
    assert!((0.0..=1.0).contains(&best.score));
    assert!(e.edit_scene(id, SceneEdit::Light(best.light)));
    let applied = e.doc().scene(id).unwrap();
    assert_eq!(
        applied,
        &Scene {
            light: best.light,
            ..scene.clone()
        }
    );
    assert_eq!(e.doc().layer_rgba(e.doc().active()).unwrap(), ink);
    // Only the painted rectangle contributes, even though the surrounding
    // transparent pixels have white RGB channels.
    let mut rgba = applied.render(applied.camera, 96, 96, Quality::Preview);
    ValueMode::Gray.apply(&mut rgba);
    let sum: u32 = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(ink.as_chunks::<4>().0)
        .filter(|(_, p)| p[3] > 0)
        .map(|(pix, _)| u32::from(pix[0]))
        .sum();
    let expected = 1. - sum as f32 / (255. * 40. * 56.);
    assert!((best.score - expected).abs() < 1e-5);
    assert!(e.undo());
    assert_eq!(e.doc().scene(id), Some(&scene));
    assert!(e.redo());
    assert_eq!(e.doc().scene(id).unwrap().light, best.light);
}

#[test]
fn areas_can_work_without_a_sketch_and_respect_locks() {
    let mut e = Engine::new(48, 32, 1).unwrap();
    let mut scene = Scene::default();
    scene.light.ambient = 1.9;
    let id = e.add_scene("Light", scene, 255).unwrap();
    let run = &AtomicBool::new(false);
    let dark = Target::Areas([5., 0., 0.]);
    let result = search(e.doc(), id, dark, run).unwrap();
    for c in result.options {
        assert_eq!(c.score, c.stats.dark);
        assert!(c.score > result.original);
    }
    assert_eq!(
        search(e.doc(), id, Target::Sketch, run).unwrap_err(),
        Issue::EmptySketch
    );
    for values in [
        [0.; 3],
        [1., -1., 2.],
        [1., f32::NAN, 1.],
        [f32::INFINITY, 0., 0.],
    ] {
        assert_eq!(
            search(e.doc(), id, Target::Areas(values), run).unwrap_err(),
            Issue::InvalidAreas
        );
    }
    assert_eq!(
        search(e.doc(), id, dark, &AtomicBool::new(true)).unwrap_err(),
        Issue::Cancelled
    );
    assert!(e.edit_scene(id, SceneEdit::Locks(Locks::all(true))));
    assert_eq!(search(e.doc(), id, dark, run).unwrap_err(), Issue::Locked);
}

#[test]
fn exact_match_never_offers_a_worse_light() {
    let scene = Scene::default();
    let pixels = scene.render(scene.camera, 96, 64, Quality::Preview);
    let mut e = Engine::from_rgba(96, 64, &pixels).unwrap();
    let id = e.add_scene("Same", scene, 200).unwrap();
    assert_eq!(
        search(e.doc(), id, Target::Sketch, &AtomicBool::new(false)).unwrap_err(),
        Issue::NoImprovement
    );
}
