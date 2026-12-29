//! Local deterministic workload. No machine-independent timing threshold.
//! Measure just Engine::end on short corrections, then validate undo and redo.
use irism_core::*;
use std::time::Instant;

fn ink(e: &mut Engine, x: f32, y: f32, len: f32, d: f32) {
    let brush = Brush {
        diameter: d,
        ..Brush::default()
    };
    assert!(e.begin(brush, Sample::new(x, y, 0.72)));
    for i in 1..=18 {
        let a = i as f32 / 18.;
        e.push(Sample::new(
            x + len * a,
            y + (a * 4.).sin() * 4.,
            0.65 + a * 0.3,
        ));
    }
}
fn main() {
    let mut e = Engine::new(2048, 2048, 29).unwrap();
    for i in 0..48 {
        for pass in 0..3 {
            ink(
                &mut e,
                80. + (i % 6) as f32 * 310.,
                90. + (i / 6) as f32 * 240. + pass as f32 * 1.6,
                240.,
                5.,
            );
            assert!(e.end());
        }
    }
    let original = e.doc().layer_rgba(0).unwrap();
    let start = Instant::now();
    assert!(e.add_cleanup("Cleanup", false, 170));
    let global = start.elapsed().as_secs_f64() * 1000.;
    assert_eq!(e.doc().layer_count(), 30);
    assert_eq!(e.doc().layer_rgba(0).unwrap(), original);
    assert!(e.select(0));
    let mut times = Vec::new();
    let mut buffer = vec![0; 2048 * 2048 * 4];
    e.render(&mut buffer, false);
    let mut tiles = 0;
    for i in 0..48 {
        ink(
            &mut e,
            130. + (i % 6) as f32 * 310.,
            90. + (i / 6) as f32 * 240. + 2.,
            92.,
            4.,
        );
        let start = Instant::now();
        assert!(e.end());
        times.push(start.elapsed().as_secs_f64() * 1000.);
        tiles += e.render(&mut buffer, false);
    }
    let stored = e.doc().rgba(false);
    assert!(e.undo());
    assert!(e.redo());
    assert!(stored == e.doc().rgba(false));
    assert!(buffer == e.doc().preview(true));
    times.sort_by(f64::total_cmp);
    println!(
        "2048x2048, 30 layers, 48 local edits. Whole layer {global:.2} ms. Pen-up median {:.2} ms, p95 {:.2} ms, mean dirty tiles {:.1}.",
        times[24],
        times[45],
        tiles as f32 / 48.
    );
}
