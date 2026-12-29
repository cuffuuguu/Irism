//! Build original synthetic proof sheets without external files or fonts.
//! cargo run -p irism-core --example grain_pack -- path/to/output
use image::{Rgba, RgbaImage, imageops};
use irism_core::{
    Engine, ShowcaseOptions,
    grain::{GrainOptions, GrainStyle},
};
use std::{
    env,
    f32::consts::{PI, TAU},
    fs,
    path::PathBuf,
};

const W: u32 = 480;
const H: u32 = 320;
type Colour = [f32; 3];

fn rgb(c: u32) -> Colour {
    [
        ((c >> 16) & 255) as f32,
        ((c >> 8) & 255) as f32,
        (c & 255) as f32,
    ]
}
fn mix(a: Colour, b: Colour, t: f32) -> Colour {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t.clamp(0., 1.))
}
fn pixel(c: Colour) -> Rgba<u8> {
    let [r, g, b] = c.map(|v| v.round() as u8);
    Rgba([r, g, b, 255])
}

// A botanical plate with fine curled contour lines, a pale ground and
// alternating ink weights, including subpixel veins in the outer petals.
fn bloom(x: f32, y: f32) -> Colour {
    let ink = rgb(0x183e42);
    let (dx, dy) = (x - 239., y - 152.);
    let mut paper = rgb(0xf7ecd9);
    if (dx - 33.).hypot(dy + 12.) < 138. {
        paper = rgb(0xe1cba8);
    }
    if (x - 233. - 0.33 * dy - 0.001 * dy * dy).abs() < 2.5 && dy > 0. {
        paper = ink;
    }
    for (cx, cy, slope) in [
        (140., 242., 0.42),
        (358., 221., -0.69),
        (105., 148., 0.87),
        (378., 123., -0.84),
    ] {
        let u = (x - cx) + (y - cy) * slope;
        let v = (y - cy) - (x - cx) * slope;
        let edge = 32. * (1. - (u / 105.).powi(2));
        if edge > v.abs() {
            paper = if v.abs() < 1.0 || edge - v.abs() < 1.4 {
                ink
            } else if ((u - v.abs() * slope.signum() * 1.1).rem_euclid(7.)) < 0.85 {
                rgb(0x30615b)
            } else if v < 0. {
                rgb(0x9db6a0)
            } else {
                rgb(0x739a8c)
            };
        }
    }
    let radius = dx.hypot(dy);
    let angle = dy.atan2(dx);
    for (count, length, turn) in [(13., 120., 0.13), (10., 90., 0.39), (8., 62., 0.09)] {
        let t = angle + turn + 0.31 * (radius / length).powi(2);
        let k = (t * count / TAU).round();
        let f = (t * count - k * TAU) / PI;
        let reach = length * (1. + 0.057 * (k * 4.3).cos());
        let end = reach * (1. - 0.45 * f * f - 0.054 * (f * TAU).cos());
        if radius > end {
            continue;
        }
        let vein = (f * 5. + 0.045 * (radius * 0.16).sin()).rem_euclid(1.);
        let base = mix(rgb(0xf3947c), rgb(0xfff7e1), radius / reach);
        paper = if end - radius < 1.65 || f.abs() > 0.975 {
            ink
        } else if vein < 0.105 && radius < end * 0.88 {
            rgb(0xb7604f)
        } else {
            base
        };
    }
    if radius < 32. {
        let phase = angle * 13. + radius * 0.24;
        paper = if radius > 30. || (radius + phase.cos() * 1.4).rem_euclid(5.) < 1.6 {
            ink
        } else {
            rgb(0xf5ac4b)
        };
    }
    paper
}

// Soft sunset, layered foothills, ocean glints and a distant sloop.
fn sunset(x: f32, y: f32) -> Colour {
    let mut c = mix(rgb(0x344d86), rgb(0xe88288), y / 138.);
    c = mix(c, rgb(0xffcb86), (y - 123.) / 82.);
    let radius = (x - 299.).hypot(y - 140.);
    c = mix(c, rgb(0xffc56b), 0.32 * (-radius * radius / 6500.).exp());
    if radius < 45. {
        c = rgb(0xffefbd);
    }
    let far = 181. + 13. * (0.023 * x).sin() - 23. * (x * 0.011).cos() + 3. * (x * 0.095).sin();
    if y > far {
        c = rgb(0xac687d);
    }
    if y > 191. - (x - 256.).abs() * 0.19 + 10. * (x * 0.026).cos() + 1.2 * (x * 0.13).sin() {
        c = rgb(0x664a70);
    }
    if y >= 203. {
        c = mix(rgb(0xe58382), rgb(0x283f67), (y - 203.) / 115.);
        let wave = 0.5 + 0.5 * (y * 1.45 + 1.24 * (x * 0.084 + y * 0.3).sin()).cos();
        let stripe = 0.5 + 0.5 * (y * 0.83 + x * 0.016).sin();
        let glint =
            (1. - (x - 299. + 10. * (y * 1.6).sin()).abs() / (35. + 0.46 * (y - 203.))).max(0.);
        c = mix(c, rgb(0xffcd83), glint * (0.28 + 0.68 * wave));
        if wave > 0.92 && stripe + glint > 1.08 {
            c = rgb(0xffdfa1);
        }
        if y < 238. - x * 0.28 + 3. * (x * 0.08).sin()
            || y < 0.46 * x + 9. * (x * 0.056).cos() + 15.
        {
            c = rgb(0x363454);
        }
    }
    let (u, v) = (x - 188., y - 251.);
    if v > -47. && v < -4. && u < -1. && -u < (47. + v) * 0.44 {
        c = rgb(0xffe1b4);
    }
    if v > -37. && v < -4. && u > 2. && u < (37. + v) * 0.38 + 2. {
        c = rgb(0xffb783);
    }
    if ((-2. ..3.).contains(&v) && u.abs() < 21. - v) || (u.abs() < 0.8 && v > -49. && v < 0.) {
        c = rgb(0x2a2a44);
    }
    c
}

// Poster-like architecture, warm and cool flat inks, smooth arc silhouettes.
fn courtyard(x: f32, y: f32) -> Colour {
    let mut c = if x < 343. {
        rgb(0xec905e)
    } else {
        rgb(0xb4544b)
    };
    if y < 0.57 * x - 83. {
        c = rgb(0xffce87);
    }
    let arch = |u: f32, v: f32, r: f32| u.abs() < r && (v >= 0. || u * u + v * v < r * r);
    if arch(x - 198., y - 155., 113.) {
        c = rgb(0x8c3843);
    }
    if arch(x - 212., y - 163., 106.) {
        c = rgb(0x329ba7);
        if (x - 247.).hypot(y - 112.) < 36. {
            c = rgb(0xffdc87);
        }
        if y > 185. {
            c = rgb(0x17647c);
        }
        if y > 216. + 9. * (x * 0.038).cos() {
            c = rgb(0x113f5b);
        }
    }
    if y > 252. {
        c = rgb(0xffca83);
    }
    if y > 252. && x < 340. - (y - 252.) * 1.58 {
        c = rgb(0xc4654e);
    }
    if x > 323. && y > 106. + ((480. - x) / 25.).floor() * 24. {
        c = if (y - 106.).rem_euclid(24.) < 6. {
            rgb(0xffdf9c)
        } else {
            rgb(0x7c3e4d)
        };
    }
    if x < 132. && y > 0.55 * x + 140. {
        c = rgb(0x184659);
    }
    if x < 132. && y > 0.55 * x + 140. && y < 0.55 * x + 149. {
        c = rgb(0x60b3ad);
    }
    if (x - 100.).hypot(y - 312.) < 55. {
        c = rgb(0xffb242);
    }
    c
}

fn render(scene: fn(f32, f32) -> Colour) -> RgbaImage {
    RgbaImage::from_fn(W, H, |x, y| {
        let mut sum = [0.; 3];
        for j in 0..3 {
            for i in 0..3 {
                let c = scene(
                    x as f32 + (i as f32 + 0.5) / 3.,
                    y as f32 + (j as f32 + 0.5) / 3.,
                );
                for k in 0..3 {
                    sum[k] += c[k] / 9.;
                }
            }
        }
        pixel(sum)
    })
}

fn header(sheet: &mut RgbaImage, x: u32, s: &str) {
    for (i, ch) in s.chars().enumerate() {
        let glyph: [u8; 7] = match ch {
            'A' => [14, 17, 17, 31, 17, 17, 17],
            'C' => [15, 16, 16, 16, 16, 16, 15],
            'E' => [31, 16, 16, 30, 16, 16, 31],
            'G' => [15, 16, 16, 23, 17, 17, 15],
            'H' => [17, 17, 17, 31, 17, 17, 17],
            'I' => [14, 4, 4, 4, 4, 4, 14],
            'L' => [16, 16, 16, 16, 16, 16, 31],
            'M' => [17, 27, 21, 21, 17, 17, 17],
            'N' => [17, 25, 25, 21, 19, 19, 17],
            'O' => [14, 17, 17, 17, 17, 17, 14],
            'P' => [30, 17, 17, 30, 16, 16, 16],
            'R' => [30, 17, 17, 30, 20, 18, 17],
            'S' => [15, 16, 16, 14, 1, 1, 30],
            _ => [0; 7],
        };
        for j in 0..14 {
            for k in 0..10 {
                if glyph[j / 2] & (16 >> (k / 2)) != 0 {
                    sheet.put_pixel(x + i as u32 * 16 + k, 23 + j as u32, pixel(rgb(0x26343d)));
                }
            }
        }
    }
}

fn main() {
    let dir = env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("grain-pack"));
    fs::create_dir_all(&dir).unwrap();
    let mut board =
        RgbaImage::from_pixel(4 * (W + 14) + 26, 3 * (H + 14) + 66, pixel(rgb(0xf3f0e9)));
    let mut details = board.clone();
    let columns = [
        ("ORIGINAL", GrainStyle::Off),
        ("CHROMA", GrainStyle::Chroma),
        ("PAPER", GrainStyle::Paper),
        ("SCREEN", GrainStyle::Screen),
    ];
    for (i, (title, _)) in columns.iter().enumerate() {
        let x = 20 + i as u32 * (W + 14);
        header(&mut board, x, title);
        header(&mut details, x, title);
    }
    type SampleColour = fn(f32, f32) -> Colour;
    let scenes: [(&str, SampleColour); 3] =
        [("ink", bloom), ("sunset", sunset), ("blocks", courtyard)];
    for (row, (name, scene)) in scenes.into_iter().enumerate() {
        let source = render(scene);
        let engine = Engine::from_rgba(W as usize, H as usize, source.as_raw()).unwrap();
        for (col, (label, style)) in columns.into_iter().enumerate() {
            let proof = engine
                .doc()
                .showcase(&ShowcaseOptions {
                    grain: GrainOptions {
                        style,
                        strength: 72,
                        scale: 120,
                        seed: irism_core::grain::author_seed("Irism-Print"),
                    },
                    ..Default::default()
                })
                .unwrap();
            fs::write(
                dir.join(format!("{name}-{}.png", label.to_ascii_lowercase())),
                proof.png_bytes().unwrap(),
            )
            .unwrap();
            let tile = RgbaImage::from_raw(W, H, proof.rgba().to_vec()).unwrap();
            // Match the same feature across columns at an exact 4x scale.
            let (cx, cy) = [(177, 112), (240, 93), (212, 74)][row];
            let crop = imageops::crop_imm(&tile, cx, cy, W / 4, H / 4).to_image();
            let large = imageops::resize(&crop, W, H, imageops::FilterType::Nearest);
            let (x, y) = (
                20 + col as i64 * (W + 14) as i64,
                56 + row as i64 * (H + 14) as i64,
            );
            imageops::replace(&mut board, &tile, x, y);
            imageops::replace(&mut details, &large, x, y);
        }
    }
    board.save(dir.join("grain-comparison.png")).unwrap();
    details.save(dir.join("grain-details.png")).unwrap();
}
