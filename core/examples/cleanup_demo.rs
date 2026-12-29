//! Reproducible synthetic test strokes. The three panels show source,
//! full-strength cleanup, and a locally restored section on the same curve.
//! cargo run --offline --locked -p irism-core --example cleanup_demo
use irism_core::*;
use std::path::Path;

fn sweep(e: &mut Engine, diameter: f32, offset: f32, phase: f32, detail: bool) {
    let brush = Brush {
        diameter,
        rgb: if detail { [89, 67, 83] } else { [31, 52, 79] },
        ..Brush::default()
    };
    for i in 0..=156 {
        let t = i as f32 / 156.;
        let x = if detail {
            132. + offset + 30. * t - 17. * (t * 3.).sin()
        } else {
            67. + 164. * t * t * t + (offset + 1.7 * (phase + t * 17.).sin()) * (t * 9.).min(1.)
        };
        let y = if detail {
            34. + 128. * t
        } else {
            31. + 220. * t - 33. * t.powi(6)
        };
        let p = Sample::new(x, y, 0.52 + 0.47 * (t * std::f32::consts::PI).sin());
        if i == 0 {
            assert!(e.begin(brush, p));
        } else {
            e.push(p);
        }
    }
    assert!(e.end());
}
fn main() -> std::io::Result<()> {
    let (w, h) = (272, 256);
    let mut e = Engine::new(w, h, 1).unwrap();
    for (i, offset) in [-2.3, 0., 2.3].into_iter().enumerate() {
        sweep(&mut e, 6.4, offset, i as f32 * 1.3, false);
    }
    for offset in [0., 8.] {
        sweep(&mut e, 2.4, offset, 0., true);
    }
    let source = e.doc().rgba(true);
    assert!(e.add_cleanup("Cleanup", false, 255));
    let clean = e.doc().rgba(true);
    assert_ne!(clean, source);
    assert!(e.begin_with(
        Brush {
            tip: Tip::Eraser,
            diameter: 56.,
            ..Brush::default()
        },
        Dynamics {
            hardness: 0.18,
            ..Dynamics::default()
        },
        Sample::new(70., 94., 1.),
    ));
    e.push(Sample::new(81., 115., 0.9));
    assert!(e.end());
    let protected = e.doc().rgba(true);
    let width = w * 3 + 2;
    let mut strip = vec![240; width * h * 4];
    for (panel, image) in [&source, &clean, &protected].into_iter().enumerate() {
        for (y, row) in image.chunks_exact(w * 4).enumerate() {
            let j = (y * width + panel * (w + 1)) * 4;
            strip[j..j + row.len()].copy_from_slice(row);
        }
    }
    std::fs::create_dir_all("target")?;
    Engine::from_rgba(width, h, &strip)
        .unwrap()
        .doc()
        .export(Path::new("target/cleanup-comparison.png"), true)?;
    e.doc().save(Path::new("target/cleanup-demo.irsp"))
}
