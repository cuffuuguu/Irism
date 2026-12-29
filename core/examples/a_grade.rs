//! Repeatable engine-only workload. No display, OS pen driver or latency claims.
use irism_core::*;
use std::{sync::Arc, time::Instant};
fn sample(x: f32, y: f32, p: f32) -> Sample {
    Sample::new(x, y, p)
}
fn main() {
    let mut e = Engine::new(2048, 2048, 30).unwrap();
    let mut screen = vec![0; 2048 * 2048 * 4];
    let mut model = Brush::default();
    let start = Instant::now();
    e.render(&mut screen, true);
    println!(
        "blank: {} allocated paint tiles, white display buffer {} MiB, init {:.2} ms",
        e.doc().tile_count(),
        screen.len() / 1048576,
        start.elapsed().as_secs_f64() * 1e3
    );
    for i in 0..30 {
        e.select(i);
        let y = 80. + i as f32 * 60.;
        model.diameter = 36.;
        model.rgb = [32 + i as u8 * 3, 65 + i as u8 * 4, 106 + i as u8 * 3];
        model.opacity = 120;
        e.begin(model, sample(100., y, 0.2));
        for p in 1..=120 {
            let f = p as f32 / 120.;
            e.push(sample(
                100. + f * 1848.,
                y + 33. * (f * 12. + i as f32).sin(),
                0.2 + 0.8 * (f * std::f32::consts::PI).sin(),
            ))
        }
        e.end();
    }
    e.render(&mut screen, true);
    let snap = Arc::new(e.snapshot().unwrap());
    println!(
        "30 visible layers, {} ink tiles, ink {:.2} MiB",
        snap.tile_count(),
        (snap.tile_count() * BYTES) as f64 / 1048576.
    );
    for bg in [false, true] {
        for (tip, size) in [(Tip::Ink, 8.), (Tip::Pencil, 128.)] {
            let worker = if bg {
                let s = snap.clone();
                Some(std::thread::spawn(move || s.encode().len()))
            } else {
                None
            };
            let mut times = Vec::new();
            let mut count = 0;
            model.diameter = size;
            model.tip = tip;
            model.rgb = [97, 48, 25];
            e.begin(model, sample(100., 930., 0.2));
            for j in 0..240 {
                let start = Instant::now();
                for step in 1..=4 {
                    let f = (j * 4 + step) as f32 / 960.;
                    e.push(sample(
                        100. + f * 1848.,
                        930. + 190. * (f * 28.).sin(),
                        0.6 - 0.4 * (f * 23.).cos(),
                    ))
                }
                count += e.render(&mut screen, true);
                times.push(start.elapsed().as_secs_f64() * 1000.);
            }
            e.end();
            e.render(&mut screen, true);
            let mut actual = screen.clone();
            for p in actual.as_chunks_mut::<4>().0 {
                p.swap(0, 2)
            }
            assert_eq!(actual, e.doc().rgba(true));
            if let Some(w) = worker {
                assert!(w.join().unwrap() > 0)
            }
            times.sort_by(f64::total_cmp);
            println!(
                "{tip:?} {size}px, encode={bg}, 240 batches x 4 samples, {count} dirty tiles, ms: p50 {:.3}, p95 {:.3}, max {:.3}",
                times[119], times[227], times[239]
            );
            e.undo();
            e.render(&mut screen, true);
            assert_eq!(snap.rgba(true), e.doc().rgba(true))
        }
    }
    println!(
        "verified redraw, undo and snapshot. encoded bytes: {}",
        snap.encode().len()
    )
}
