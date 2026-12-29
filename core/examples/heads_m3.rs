//! Fixed camera and studio light for comparing both head designs.
//! Columns are body presets, rows turn the camera around the same pose.
use image::{Rgba, RgbaImage};
use irism_core::reference::*;

fn label(sheet: &mut RgbaImage, center: u32, y: u32, title: &str) {
    let left = center - (title.len() as u32 * 6 - 1);
    for (i, ch) in title.chars().enumerate() {
        let rows = match ch {
            'A' => [14, 17, 17, 31, 17, 17, 17],
            'E' => [31, 16, 16, 30, 16, 16, 31],
            'F' => [31, 16, 16, 30, 16, 16, 16],
            'I' => [14, 4, 4, 4, 4, 4, 14],
            'L' => [16, 16, 16, 16, 16, 16, 31],
            'M' => [17, 27, 21, 21, 17, 17, 17],
            'N' => [17, 25, 25, 21, 19, 19, 17],
            'R' => [30, 17, 17, 30, 20, 18, 17],
            'T' => [31, 4, 4, 4, 4, 4, 4],
            'U' => [17, 17, 17, 17, 17, 17, 14],
            '0' => [14, 17, 17, 17, 17, 17, 14],
            '4' => [2, 6, 10, 18, 31, 2, 2],
            '5' => [31, 16, 16, 30, 1, 1, 30],
            '9' => [14, 17, 17, 15, 1, 1, 14],
            _ => unreachable!(),
        };
        for (j, row) in rows.into_iter().enumerate() {
            for k in 0..5 {
                if row & (16 >> k) != 0 {
                    for dx in 0..2 {
                        for dy in 0..2 {
                            sheet.put_pixel(
                                left + 12 * i as u32 + 2 * k + dx,
                                y + 2 * j as u32 + dy,
                                Rgba([230, 235, 242, 255]),
                            );
                        }
                    }
                }
            }
        }
    }
}

fn main() {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "heads_m3.png".into());
    let simple = std::env::args().skip(2).any(|arg| arg == "simple");
    let marks = std::env::args().skip(2).any(|arg| arg == "marks");
    const W: u32 = 296;
    const H: u32 = 348;
    let mut sheet = RgbaImage::from_pixel(60 + 4 * W + 12, 72 + 3 * H, Rgba([35, 43, 54, 255]));
    for (group, (style, name)) in [
        (ModelStyle::Natural, "NATURAL"),
        (ModelStyle::Anime, "ANIME"),
    ]
    .into_iter()
    .enumerate()
    {
        let start = 60 + group as u32 * (2 * W + 12);
        label(&mut sheet, start + W, 13, name);
        for (column, (shape, tag)) in [(BodyShape::MALE, "MALE"), (BodyShape::FEMALE, "FEMALE")]
            .into_iter()
            .enumerate()
        {
            let x = start + column as u32 * W;
            label(&mut sheet, x + W / 2, 43, tag);
            let mut f = Figure::new(Pose::Stand, Gesture3::Relax);
            f.set_shape(shape);
            f.style = style;
            f.simple_face = simple;
            let focus = f.world(f.joint(Joint::Head)) - Vec3::Y * 0.009;
            let mut scene = Scene {
                figures: vec![f],
                construction: marks,
                grid: false,
                light: Light {
                    aim: focus,
                    ambient: 0.32,
                    ..Light::default()
                },
                ..Scene::default()
            };
            for (row, (yaw, angle)) in [(0., "0"), (45., "45"), (90., "90")]
                .into_iter()
                .enumerate()
            {
                let y = 72 + row as u32 * H;
                if group == 0 && column == 0 {
                    label(&mut sheet, 30, y + H / 2 - 7, angle)
                }
                let camera = Camera {
                    focus,
                    yaw,
                    pitch: 0.,
                    distance: 1.18,
                    fov: 15.5,
                    roll: 0.,
                };
                // Keep the key a little to camera-left at every yaw.
                let (s, c) = camera.yaw.to_radians().sin_cos();
                scene.light.position =
                    focus + vec3(-1.25 * c + 2.05 * s, 1.46, 1.25 * s + 2.05 * c);
                let pixels = scene.render(camera, W as usize, H as usize, Quality::Fine);
                let tile = RgbaImage::from_raw(W, H, pixels).unwrap();
                image::imageops::replace(&mut sheet, &tile, x.into(), y.into());
            }
        }
    }
    sheet.save(path).unwrap();
}
