//! A synthetic, layered pen calibration card. It exercises the desktop
//! document APIs and the same opaque bridge that the tablet host uses.
use irism_core::*;
use std::{env, fs, io, path::Path};

const W: usize = 1800;
const H: usize = 1200;

struct Paper(Vec<u8>);
impl Paper {
    fn paint(&mut self, x: usize, y: usize, w: usize, h: usize, tone: u8) {
        for v in y..y + h {
            for u in x..x + w {
                let c = match (tone, u < W / 2) {
                    (0, true) => [243, 242, 236],
                    (0, false) => [36, 41, 51],
                    (1, true) => [39, 49, 55],
                    (1, false) => [233, 235, 232],
                    (2, true) => [174, 180, 177],
                    (2, false) => [95, 102, 109],
                    (3, true) => [209, 210, 201],
                    (3, false) => [61, 68, 79],
                    (4, _) => [17, 168, 152],
                    _ => [242, 123, 75],
                };
                let i = 4 * (v * W + u);
                self.0[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
    }
    // A tiny dot-matrix alphabet for the instrument markings. No fonts,
    // user artwork or external resources are used to generate these tests.
    fn text(&mut self, x: usize, y: usize, text: &str, scale: usize, tone: u8) {
        for (index, letter) in text.chars().enumerate() {
            let lines = match letter {
                'A' => [14, 17, 17, 31, 17, 17, 17],
                'E' => [31, 16, 16, 30, 16, 16, 31],
                'I' => [31, 4, 4, 4, 4, 4, 31],
                'K' => [17, 18, 20, 24, 20, 18, 17],
                'L' => [16, 16, 16, 16, 16, 16, 31],
                'M' => [17, 27, 21, 21, 17, 17, 17],
                'N' => [17, 25, 25, 21, 19, 19, 17],
                'P' => [30, 17, 17, 30, 16, 16, 16],
                'R' => [30, 17, 17, 30, 20, 18, 17],
                'S' => [15, 16, 16, 14, 1, 1, 30],
                'T' => [31, 4, 4, 4, 4, 4, 4],
                'U' => [17, 17, 17, 17, 17, 17, 14],
                '0' => [14, 17, 19, 21, 25, 17, 14],
                '1' => [4, 12, 4, 4, 4, 4, 14],
                '2' => [14, 17, 1, 2, 4, 8, 31],
                '3' => [30, 1, 1, 14, 1, 1, 30],
                '/' => [1, 1, 2, 4, 8, 16, 16],
                ' ' => [0; 7],
                _ => unreachable!(),
            };
            for (j, row) in lines.iter().enumerate() {
                for k in 0..5 {
                    if row & (16 >> k) != 0 {
                        self.paint(
                            x + (index * 7 + k) * scale,
                            y + j * scale,
                            scale,
                            scale,
                            tone,
                        )
                    }
                }
            }
        }
    }
    fn chart() -> Self {
        let mut paper = Self(vec![0; W * H * 4]);
        paper.paint(0, 0, W, H, 0);
        for i in 0..3 {
            paper.paint(70 + 16 * i, 60, 10, 15 + i * 10, 4)
        }
        paper.text(139, 60, "IRISM", 5, 1);
        paper.text(1490, 66, "PEN TEST", 4, 1);
        for y in [144, 414, 684, 1134] {
            paper.paint(70, y, 1660, 2, 3)
        }
        for (row, label) in ["01   PRESSURE", "02   TILT", "03   TRIAL"]
            .iter()
            .enumerate()
        {
            let y = 181 + 270 * row;
            paper.text(72, y, label, 3, 1);
            for k in 0..=40 {
                let big = k % 5 == 0;
                paper.paint(
                    531 + k * 30,
                    y + if big { 0 } else { 9 },
                    2,
                    if big { 21 } else { 12 },
                    if big { 2 } else { 3 },
                );
            }
        }
        for j in 0..8 {
            for i in 0..56 {
                paper.paint(74 + i * 30, 793 + j * 42, 3, 3, 2);
            }
        }
        paper
    }
}
fn trace(e: &mut Engine, flat: bool) {
    let brush = Brush {
        rgb: if flat { [240, 125, 73] } else { [13, 165, 151] },
        diameter: if flat { 93. } else { 56. },
        ..Brush::default()
    };
    let dyns = if flat {
        Dynamics::preset(Nib::Flat)
    } else {
        Dynamics::default()
    };
    let point = |i: u32| {
        let t = i as f32 / 600.;
        let angle = t * std::f32::consts::TAU;
        let y = if flat {
            565. - 46. * (angle * 3.).sin()
        } else {
            294. - 41. * (angle * 2.).sin()
        };
        let p = if flat {
            0.86
        } else {
            0.06 + 0.93 * (t * std::f32::consts::PI).sin()
        };
        let mut sample = Sample::new(96. + 1608. * t, y, p);
        if flat {
            sample = sample.pen(35., 43. * angle.cos(), i * 5)
        } else {
            sample.ms = i * 5;
        }
        sample
    };
    assert!(e.begin_with(brush, dyns, point(0)));
    for i in 1..=600 {
        e.push(point(i))
    }
    assert!(e.end());
}
fn create(dir: &Path) -> io::Result<()> {
    fs::create_dir(dir)?;
    let mut e = Engine::from_rgba(W, H, &Paper::chart().0).unwrap();
    e.rename("底板 / Chart");
    assert!(e.lock(true));
    for (label, flat) in [("筆壓 / Pressure", false), ("傾斜 / Tilt", true)] {
        assert!(e.add_layer(label));
        trace(&mut e, flat);
        assert!(e.opacity(if flat { 225 } else { 243 }));
        assert!(e.lock(true));
    }
    assert!(e.add_layer("試筆 / 試し描き / Trial"));
    let path = dir.join("pen-card.irsp");
    e.doc().save(&path)?;
    e.doc().export(&dir.join("pen-card.png"), false)?;
    let s = Engine::open(&path)?;
    assert!(s.doc().rgba(false) == e.doc().rgba(false));
    assert_eq!(s.doc().active(), 3);
    assert_eq!(s.doc().traces(2).unwrap()[0].path.len(), 601);
    // Asymmetric hollow nib with a bevel, to check mirroring and orientation.
    let nib = image::RgbaImage::from_fn(128, 128, |x, y| {
        let dx = x as f32 - 63.5;
        let dy = y as f32 - 63.5;
        let m = (dx + dy * 0.36).abs() / 37. + dy.abs() / 58.;
        let alpha = if (0.47..1.).contains(&m) && !(dx > 9. && dy.abs() < 5.) {
            255
        } else {
            0
        };
        image::Rgba([0, 0, 0, alpha])
    });
    let file = dir.join("open-nib.png");
    nib.save(&file).map_err(io::Error::other)?;
    let mut studio = Studio::new(s);
    studio
        .select_brush(import_brush_file(&file).unwrap().brushes.remove(0))
        .unwrap();
    let f = studio.footprint(&mut TipOutline::default(), None, [0., 0.], false);
    assert!(!f.paths.is_empty() && f.diameter == 128.);
    assert!(studio.doc().rgba(false) == e.doc().rgba(false));
    println!("Created 1800 x 1200 native card, 4 layers, 1202 pen samples and a tested PNG nib");
    Ok(())
}
fn check(dir: &Path) -> io::Result<()> {
    let source = Engine::open(&dir.join("pen-card.irsp"))?;
    let mut work = Engine::open(&dir.join("from-bridge.irsp"))?;
    assert_eq!(source.doc().id(), work.doc().id());
    assert_eq!(work.doc().active(), 3);
    assert_eq!(work.doc().layer_count(), 4);
    for i in 0..3 {
        assert!(work.doc().layer_rgba(i) == source.doc().layer_rgba(i));
        assert_eq!(work.doc().traces(i), source.doc().traces(i));
        assert_eq!(work.doc().info(i), source.doc().info(i));
    }
    assert_eq!(source.doc().pixel(3, 900, 940), [0; 4]);
    let pixel = work.doc().pixel(3, 900, 940);
    assert!(pixel[3] > 0 && pixel[3] < 255);
    assert_eq!(work.doc().traces(3).unwrap()[0].path.len(), 181);
    let before = work.doc().rgba(false);
    assert!(work.add_layer("回稿 / Return"));
    assert!(work.begin(
        Brush {
            diameter: 48.,
            rgb: [125, 93, 205],
            ..Brush::default()
        },
        Sample::new(1600., 1010., 1.)
    ));
    assert!(work.end());
    assert!(work.undo());
    assert!(work.doc().rgba(false) == before);
    assert!(work.redo());
    work.doc().save(&dir.join("return.irsp"))?;
    println!(
        "Desktop reopened C bridge edit. Original layers, alpha, metadata, tilt and pressure paths unchanged. Undo/redo OK."
    );
    Ok(())
}
fn main() -> io::Result<()> {
    let dir = Path::new("target/pen-check");
    if env::args().nth(1).as_deref() == Some("check") {
        check(dir)
    } else {
        create(dir)
    }
}
