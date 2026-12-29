//! Offline lighting contact sheet. Pass an output PNG path as the first argument.
use image::{RgbaImage, imageops::replace};
use irism_core::reference::*;
use std::time::Instant;

fn main() {
    let path = std::env::args_os()
        .nth(1)
        .unwrap_or_else(|| "light_plate.png".into());
    let mut scenes = compose_scenes("雨夜，一個人坐在候車亭的長椅上等末班車，雙手捧杯。").unwrap();
    scenes.truncate(3);
    for pose in [Pose::Stand, Pose::Run] {
        let mut scene = Scene::default();
        scene.apply(SceneEdit::Pose(0, pose));
        scene.grid = false;
        if pose == Pose::Run {
            scene.directional = true;
            scene.light.position = vec3(1.5, 2.4, -0.7);
            scene.environment = Environment::Sunset;
        }
        scenes.push(scene);
    }
    let mut study = Scene::default();
    study.figures.clear();
    study.grid = false;
    study.directional = true;
    study.camera.focus.y = 0.35;
    study.camera.pitch = 16.;
    study.camera.distance = 2.8;
    for (i, kind) in [PropKind::Box, PropKind::Sphere, PropKind::Cylinder]
        .into_iter()
        .enumerate()
    {
        study
            .props
            .push(Prop::new(kind, vec3((i as f32 - 1.) * 0.78, 0., 0.)));
    }
    scenes.push(study);
    let (w, h) = (384, 288);
    let mut plate = RgbaImage::new(w * 3, h * 3);
    for (i, scene) in scenes.iter().enumerate() {
        let start = Instant::now();
        let bytes = scene.render(scene.camera, w as usize, h as usize, Quality::Preview);
        println!(
            "{i} {:?} {:?}",
            start.elapsed(),
            ValueStats::from_rgba(&bytes)
        );
        let mut copy = |bytes: Vec<u8>, index: usize| {
            replace(
                &mut plate,
                &RgbaImage::from_raw(w, h, bytes).unwrap(),
                (index as u32 % 3 * w).into(),
                (index as u32 / 3 * h).into(),
            )
        };
        if i == 0 {
            for (j, mode) in [ValueMode::Two, ValueMode::Three, ValueMode::Five]
                .into_iter()
                .enumerate()
            {
                let mut band = bytes.clone();
                mode.apply(&mut band);
                copy(band, 6 + j);
            }
        }
        copy(bytes, i);
    }
    plate.save(path).unwrap();
}
