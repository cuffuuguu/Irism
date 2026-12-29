//! Side-by-side geometry comparison with identical pose, framing and lights.
//! cargo run -p irism-core --example model_styles -- styles.png
use image::{Rgba, RgbaImage};
use irism_core::reference::*;

fn glyph(c: char) -> [u8; 7] {
    match c {
        'A' => [14, 17, 17, 31, 17, 17, 17],
        'E' => [31, 16, 16, 30, 16, 16, 31],
        'F' => [31, 16, 16, 30, 16, 16, 16],
        'I' => [31, 4, 4, 4, 4, 4, 31],
        'L' => [16, 16, 16, 16, 16, 16, 31],
        'M' => [17, 27, 21, 21, 17, 17, 17],
        'N' => [17, 25, 21, 21, 19, 17, 17],
        'R' => [30, 17, 17, 30, 20, 18, 17],
        'T' => [31, 4, 4, 4, 4, 4, 4],
        'U' => [17, 17, 17, 17, 17, 17, 14],
        '/' => [1, 1, 2, 4, 8, 16, 16],
        ' ' => [0; 7],
        _ => panic!("missing label glyph"),
    }
}
fn label(sheet: &mut RgbaImage, x: u32, y: u32, text: &str, ink: Rgba<u8>) {
    for (i, c) in text.chars().enumerate() {
        for (row, bits) in glyph(c).into_iter().enumerate() {
            for col in 0..5 {
                if bits & (16 >> col) != 0 {
                    for dx in 0..3 {
                        for dy in 0..3 {
                            sheet.put_pixel(
                                x + 21 * i as u32 + col * 3 + dx,
                                y + 3 * row as u32 + dy,
                                ink,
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
        .unwrap_or_else(|| "model_styles.png".into());
    let (w, h, gap, bar) = (460u32, 672u32, 4u32, 54u32);
    let mut sheet = RgbaImage::from_pixel(
        (w + gap) * 2 - gap,
        (h + bar + gap) * 2 - gap,
        Rgba([30, 39, 49, 255]),
    );
    for (row, (style, style_label, accent)) in [
        (ModelStyle::Natural, "NATURAL", Rgba([139, 221, 210, 255])),
        (ModelStyle::Anime, "ANIME", Rgba([255, 188, 156, 255])),
    ]
    .into_iter()
    .enumerate()
    {
        for (col, (shape, shape_label)) in
            [(BodyShape::MALE, "MALE"), (BodyShape::FEMALE, "FEMALE")]
                .into_iter()
                .enumerate()
        {
            let mut figure = Figure::new(Pose::Stand, Gesture3::Relax);
            figure.style = style;
            figure.set_shape(shape);
            let scene = Scene {
                figures: vec![figure],
                grid: false,
                construction: false,
                ..Scene::default()
            };
            let camera = Camera {
                yaw: 11.,
                pitch: 4.,
                distance: 2.87,
                focus: vec3(0., 0.90, 0.),
                ..scene.camera
            };
            let pixels = scene.render(camera, w as usize, h as usize, Quality::Fine);
            let x = col as u32 * (w + gap);
            let y = row as u32 * (h + bar + gap);
            image::imageops::replace(
                &mut sheet,
                &RgbaImage::from_raw(w, h, pixels).unwrap(),
                x as i64,
                (y + bar) as i64,
            );
            label(&mut sheet, x + 26, y + 16, style_label, accent);
            label(&mut sheet, x + 200, y + 16, "/", Rgba([111, 132, 150, 255]));
            label(
                &mut sheet,
                x + 250,
                y + 16,
                shape_label,
                Rgba([239, 242, 244, 255]),
            );
        }
    }
    sheet.save(path).unwrap();
}
