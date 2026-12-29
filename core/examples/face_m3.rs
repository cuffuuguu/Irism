//! Paired views of the same rig, camera and lighting before and after editing.
//! Run face_m3 <output.png> [simple] [marks].
use image::{Rgba, RgbaImage};
use irism_core::reference::*;

const W: u32 = 296;
const H: u32 = 344;

fn label(image: &mut RgbaImage, center: u32, top: u32, text: &str) {
    let mut x = center - text.len() as u32 * 6;
    for ch in text.chars() {
        let glyph = match ch {
            'A' => [14, 17, 17, 31, 17, 17, 17],
            'B' => [30, 17, 17, 30, 17, 17, 30],
            'E' => [31, 16, 16, 30, 16, 16, 31],
            'F' => [31, 16, 16, 30, 16, 16, 16],
            'I' => [14, 4, 4, 4, 4, 4, 14],
            'L' => [16, 16, 16, 16, 16, 16, 31],
            'M' => [17, 27, 21, 21, 17, 17, 17],
            'N' => [17, 25, 25, 21, 19, 19, 17],
            'O' => [14, 17, 17, 17, 17, 17, 14],
            'R' => [30, 17, 17, 30, 20, 18, 17],
            'T' => [31, 4, 4, 4, 4, 4, 4],
            'U' => [17, 17, 17, 17, 17, 17, 14],
            _ => unreachable!(),
        };
        for (row, bits) in glyph.into_iter().enumerate() {
            for i in 0..10 {
                if bits & (16 >> (i / 2)) != 0 {
                    for y in [0, 1] {
                        image.put_pixel(
                            x + i,
                            top + row as u32 * 2 + y,
                            Rgba([231, 237, 244, 255]),
                        );
                    }
                }
            }
        }
        x += 12;
    }
}

fn main() {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "face_m3.png".into());
    let mut sheet = RgbaImage::from_pixel(4 * W + 12, 3 * H + 68, Rgba([36, 43, 55, 255]));
    for (i, (style, shape, name)) in [
        (ModelStyle::Natural, BodyShape::MALE, "NATURAL"),
        (ModelStyle::Anime, BodyShape::FEMALE, "ANIME"),
    ]
    .into_iter()
    .enumerate()
    {
        let start = i as u32 * (2 * W + 12);
        label(&mut sheet, start + W, 12, name);
        let mut figure = Figure::new(Pose::Stand, Gesture3::Relax);
        figure.set_shape(shape);
        figure.style = style;
        figure.simple_face = std::env::args().skip(2).any(|arg| arg == "simple");
        let focus = figure.world(figure.joint(Joint::Head)) - Vec3::Y * 0.012;
        for (col, stage) in ["BEFORE", "AFTER"].into_iter().enumerate() {
            let x = start + col as u32 * W;
            label(&mut sheet, x + W / 2, 42, stage);
            if col == 1 {
                let d = if i == 0 { 1. } else { -1. };
                figure.face = FaceShape {
                    width: -0.55 * d,
                    length: 0.62 * d,
                    cheek: 0.55 * d,
                    jaw: -0.7 * d,
                    chin: 0.53 * d,
                    eye_y: 0.58 * d,
                    eye_spacing: 0.56 * d,
                    eye_width: 0.55,
                    eye_open: -0.68 * d,
                    eye_tilt: 0.7 * d,
                    nose_height: 0.72 * d,
                    nose_width: -0.52 * d,
                    mouth_width: 0.68 * d,
                    mouth_y: 0.52 * d,
                    nose_y: -0.48 * d,
                    brow: 0.76 * d,
                };
            }
            let mut scene = Scene {
                figures: vec![figure.clone()],
                grid: false,
                construction: std::env::args().skip(2).any(|arg| arg == "marks"),
                ..Scene::default()
            };
            scene.light.aim = focus;
            scene.light.ambient = 0.32;
            for (row, yaw) in [0., 45., 90.].into_iter().enumerate() {
                let camera = Camera {
                    focus,
                    yaw,
                    pitch: 0.,
                    distance: 1.18,
                    fov: 15.5,
                    roll: 0.,
                };
                let (s, c) = camera.yaw.to_radians().sin_cos();
                scene.light.position =
                    focus + vec3(-1.25 * c + 2.05 * s, 1.46, 1.25 * s + 2.05 * c);
                let pixels = scene.render(camera, W as usize, H as usize, Quality::Fine);
                let tile = RgbaImage::from_raw(W, H, pixels).unwrap();
                image::imageops::replace(&mut sheet, &tile, x.into(), (68 + H * row as u32).into());
            }
        }
    }
    sheet.save(path).unwrap();
}
