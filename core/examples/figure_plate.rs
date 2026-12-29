//! Offline visual regression sheet, e.g. cargo run -p irism-core --example figure_plate -- plate.png
use image::RgbaImage;
use irism_core::reference::*;
fn main() {
    use Gesture3::*;
    use Pose::*;
    let output = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "figure_plate.png".into());
    let (w, h) = (320, 440);
    let mut plate = RgbaImage::new(w * 4, h * 2);
    for (i, (pose, gesture, yaw)) in [
        (Stand, Relax, 0.),
        (Balance, Hips, 32.),
        (Stand, Wave, 68.),
        (Stretch, Relax, 155.),
        (Sit, Cup, 44.),
        (Run, Relax, -51.),
        (Squat, Relax, 42.),
        (Sit, Cup, 28.),
    ]
    .into_iter()
    .enumerate()
    {
        let mut f = Figure::new(pose, gesture);
        match i {
            1 => {
                f.set_shape(BodyShape {
                    heads: 8.5,
                    shoulders: 0.91,
                    hips: 1.17,
                    legs: 1.14,
                });
                f.build = 0.91;
            }
            2 => {
                f.set_shape(BodyShape {
                    heads: 6.5,
                    shoulders: 1.1,
                    hips: 1.,
                    legs: 0.93,
                });
                f.build = 1.18;
            }
            _ => {}
        }
        let mut s = Scene {
            construction: matches!(i, 1 | 3 | 5),
            grid: false,
            figures: vec![f],
            ..Scene::default()
        };
        s.camera.yaw = yaw;
        s.camera.distance = 2.96;
        if pose == Sit {
            s.props.push(Prop::handheld(&s.figures[0]).unwrap());
            s.props
                .push(Prop::new(PropKind::Chair, vec3(0., 0., 0.078)));
            s.camera.focus = vec3(0., 0.712, 0.124);
            s.camera.distance = 2.46;
        }
        if pose == Squat {
            s.camera.focus = vec3(0., 0.49, 0.12);
            s.camera.distance = 1.92;
        }
        if i == 7 {
            s.camera.focus = vec3(0., 0.881, 0.371);
            s.camera.distance = 0.66;
        }
        let pixels = s.render(s.camera, w as usize, h as usize, Quality::Fine);
        image::imageops::replace(
            &mut plate,
            &RgbaImage::from_raw(w, h, pixels).unwrap(),
            (i % 4) as i64 * w as i64,
            (i / 4) as i64 * h as i64,
        );
    }
    plate.save(output).unwrap();
}
