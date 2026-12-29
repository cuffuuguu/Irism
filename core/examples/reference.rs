//! Inspect the procedural assets and the three composition studies offline.
//! Run from the workspace with cargo run --release --example reference.
use irism_core::reference::*;

fn show(label: &str, s: &Scene, w: usize, h: usize) {
    let t = std::time::Instant::now();
    let pixels = s.render(s.camera, w, h, Quality::Fine);
    println!("{label} {w}×{h} · {} ms", t.elapsed().as_millis());
    image::save_buffer(
        format!("target/scene-{label}.png"),
        &pixels,
        w as u32,
        h as u32,
        image::ColorType::Rgba8,
    )
    .unwrap();
}
fn main() {
    let mut s = Scene::default();
    show("studio", &s, 600, 760);
    s.apply(SceneEdit::Pose(0, Pose::Sit));
    s.apply(SceneEdit::Arms(0, Gesture3::Cup));
    s.props
        .push(Prop::new(PropKind::Bench, vec3(0., 0., 0.078)));
    s.camera.focus = vec3(0., 0.712, 0.124);
    s.camera.distance = 2.37;
    s.camera.yaw = 42.;
    show("cup", &s, 760, 760);
    s.camera.focus = vec3(0., 0.941, 0.342);
    s.camera.distance = 0.978;
    show("detail", &s, 760, 576);
    s.figures = vec![Figure::new(Pose::Run, Gesture3::Relax)];
    s.props.clear();
    s.construction = true;
    s.camera = Camera {
        yaw: -33.,
        ..Camera::default()
    };
    show("run", &s, 590, 690);
    for (i, s) in compose_scenes("雨夜，一個人坐在候車亭的長椅上等末班車，雙手捧杯")
        .unwrap()
        .iter()
        .enumerate()
    {
        show(&format!("rain-{i}"), s, 980, 668);
    }
}
