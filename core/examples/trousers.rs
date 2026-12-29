//! Synthetic wardrobe fit sheet. cargo run -p irism-core --example trousers -- trousers.png
use image::{Rgba, RgbaImage};
use irism_core::reference::*;
fn main() {
    use BodyBase::*;
    use GarmentKind::{LongSleeve as Shirt, Off, ShortSleeve as Tee};
    use Gesture3::*;
    use Pose::*;
    let dest = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "trousers.png".into());
    let (w, h, gap) = (357u32, 456u32, 4u32);
    let mut sheet =
        RgbaImage::from_pixel(4 * w + 3 * gap, 3 * h + 2 * gap, Rgba([32, 40, 47, 255]));
    // Same light direction relative to the lens at every viewing angle.
    for (i, (base, pose, arms, top, yaw, length, width, flare)) in [
        (Male, Stand, Relax, Tee, 12., 0., 0., 0.),
        (Female, Balance, Hips, Off, -28., 0., -0.55, 0.),
        (Male, Walk, Relax, Shirt, 146., 0.47, 0.12, 0.),
        (Female, Stand, Cup, Tee, 54., 0., 0.35, 0.84),
        (Female, Sit, Read, Shirt, 58., 0., 0., 0.),
        (Male, Sit, Cup, Tee, -27., 0.42, 0.26, 0.),
        (Female, Squat, Relax, Tee, 39., 0., 0., 0.),
        (Male, Kneel, Relax, Off, -70., 0., 0., 0.),
        (Male, Walk, Relax, Tee, 36., -0.86, 0.2, 0.),
        (Female, Run, Relax, Tee, 130., -1., 0.15, 0.),
        (Female, Leap, Relax, Shirt, 48., -0.32, 0.52, 0.),
        (Male, Stand, Hips, Off, 164., 0.68, 0.63, 0.12),
    ]
    .into_iter()
    .enumerate()
    {
        let mut f = Figure::new(pose, arms);
        f.set_shape(base.shape());
        if i == 3 || i == 9 {
            f.style = ModelStyle::Anime;
        }
        f.garment = Garment::default().with_clothes(top, Bottom::Trousers, length < -0.45);
        f.garment.cut.lower_length = length;
        f.garment.cut.leg_width = width;
        f.garment.cut.flare = flare;
        let mut scene = Scene {
            figures: vec![f],
            grid: false,
            environment: Environment::Sun,
            ..Scene::default()
        };
        if pose == Sit {
            scene
                .props
                .push(Prop::new(PropKind::Chair, vec3(0., 0., 0.078)));
        }
        if let Some(p) = Prop::handheld(&scene.figures[0]) {
            scene.props.push(p);
        }
        let (focus, distance) = match pose {
            Sit => (vec3(0., 0.695, 0.13), 2.28),
            Squat => (vec3(0., 0.51, 0.128), 1.96),
            Kneel => (vec3(0., 0.66, -0.06), 2.4),
            Leap => (vec3(0., 1.08, 0.), 3.13),
            _ => (vec3(0., 0.89, 0.), 2.92),
        };
        let camera = Camera {
            yaw,
            distance,
            focus,
            pitch: if pose == Sit || pose == Squat {
                12.
            } else {
                5.
            },
            ..scene.camera
        };
        let (s, c) = (yaw - 41.).to_radians().sin_cos();
        scene.light.position = focus + vec3(2.23 * s, 1.88, 2.23 * c);
        scene.light.aim = focus;
        scene.light.ambient = 0.29;
        let pixels = scene.render(camera, w as usize, h as usize, Quality::Fine);
        image::imageops::replace(
            &mut sheet,
            &RgbaImage::from_raw(w, h, pixels).unwrap(),
            (i % 4) as i64 * (w + gap) as i64,
            (i / 4) as i64 * (h + gap) as i64,
        );
    }
    sheet.save(dest).unwrap();
}
