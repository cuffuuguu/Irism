//! End-to-end software brush benchmark. No window, input hardware, or vsync.
//! Four hardware-like samples per composite; p95 uses the nearest-rank estimator.
use irism_core::*;
use std::{fmt::Write, fs, path::PathBuf, time::Instant};
fn seed() -> Engine {
    let mut e = Engine::new(2048, 2048, 30).unwrap();
    assert!(e.gradient(
        [0., 0.],
        [1800., 1950.],
        [219, 226, 224, 255],
        [184, 201, 220, 255],
        false
    ));
    for i in 1..30 {
        e.select(i);
        let f = i as f32;
        let b = Brush {
            tip: Tip::Ink,
            diameter: 64. + (i % 5) as f32 * 20.,
            rgb: [30 + 5 * i as u8, 140 - i as u8 * 3, 215 - i as u8 * 4],
            opacity: 144,
        };
        let y = |t: f32| 60. + f * 63. + (t * 10. + f).sin() * 108.;
        e.begin(b, Sample::new(40., y(0.), 0.5));
        for j in 1..=120 {
            let u = j as f32 / 120.;
            e.push(Sample::new(
                40. + u * 1960.,
                y(u),
                0.75 + 0.24 * (u * 11.).cos(),
            ))
        }
        assert!(e.end())
    }
    // Keep material under the wet brush on the active layer.
    e.select(29);
    e.gradient(
        [150., 300.],
        [1430., 1800.],
        [50, 147, 135, 84],
        [196, 73, 109, 62],
        false,
    );
    e
}
fn stats(v: &[f64]) -> [f64; 3] {
    let mut v = v.to_vec();
    v.sort_by(f64::total_cmp);
    [
        v[v.len().div_ceil(2) - 1],
        v[(v.len() * 95).div_ceil(100) - 1],
        v[v.len() - 1],
    ]
}
fn main() {
    let label = std::env::args().nth(1).unwrap_or_else(|| "trial".into());
    assert!(
        label
            .bytes()
            .all(|v| v.is_ascii_alphanumeric() || v == b'-')
    );
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/watercolor");
    fs::create_dir_all(&out).unwrap();
    let model = seed();
    let doc = model.snapshot().unwrap();
    let baseline = doc.rgba(true);
    let mut screen = baseline.clone();
    let mut details =
        String::from("load,diameter,stroke,batch,paint_ms,composite_ms,combined_ms,tiles\n");
    let mut summary = String::from(
        "load,diameter,first_p95,paint_p50,paint_p95,paint_max,composite_p50,composite_p95,composite_max,both_p50,both_p95,both_max,over_16_7,over_8_3,batches,end_p95,crc32\n",
    );
    let mut coverage = vec![];
    for i in 0..30 {
        let n = doc
            .layer_rgba(i)
            .unwrap()
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] != 0)
            .count();
        assert!(n > 0);
        coverage.push(n)
    }
    println!(
        "2048x2048 30 populated layers · {} allocated tiles · {:.2} MiB · coverage {:?}",
        doc.tile_count(),
        doc.tile_count() as f32 / 64.,
        coverage
    );
    fs::write(
        out.join("coverage.txt"),
        format!(
            "pixels with alpha > 0, bottom to top: {coverage:?}\n{} tiles",
            doc.tile_count()
        ),
    )
    .unwrap();
    let batches = 120usize;
    let repeats = 3;
    for mode in ["variable", "full"] {
        for diameter in [128, 256, 512, 1024] {
            let mut first = vec![];
            let mut paint = vec![];
            let mut merge = vec![];
            let mut total = vec![];
            let mut end = vec![];
            let mut crc = 0;
            for iteration in 0..=repeats {
                let mut s = Studio::new(Engine::from_snapshot(doc.clone()));
                s.choose(Tool::Water);
                s.brush.diameter = diameter as f32;
                s.brush.rgb = [21, 87, 144];
                s.brush.opacity = 255;
                s.render(&mut screen, false).unwrap();
                let sample = |i: usize| {
                    let t = i as f32 / (batches * 4) as f32;
                    let p = if mode == "variable" {
                        0.62 - 0.36 * (t * std::f32::consts::TAU * 2.).cos()
                    } else {
                        1.
                    };
                    Sample::new(
                        1024. - (t * std::f32::consts::TAU).cos() * 520.,
                        1024. + (t * std::f32::consts::TAU * 2.).sin() * 355.,
                        p,
                    )
                    .pen(0., 0., (i * 1000 / 240) as u32)
                };
                let start = Instant::now();
                assert!(s.begin(sample(0), false, None));
                s.render(&mut screen, false).unwrap();
                if iteration != 0 {
                    first.push(start.elapsed().as_secs_f64() * 1e3)
                }
                for j in 0..batches {
                    let begin = Instant::now();
                    for k in 1..=4 {
                        s.update(sample(j * 4 + k))
                    }
                    let mid = Instant::now();
                    let n = s.render(&mut screen, false).unwrap();
                    let stop = Instant::now();
                    if iteration > 0 {
                        let a = (mid - begin).as_secs_f64() * 1e3;
                        let b = (stop - mid).as_secs_f64() * 1e3;
                        let c = (stop - begin).as_secs_f64() * 1e3;
                        paint.push(a);
                        merge.push(b);
                        total.push(c);
                        writeln!(
                            details,
                            "{mode},{diameter},{iteration},{j},{a:.6},{b:.6},{c:.6},{n}"
                        )
                        .unwrap();
                    }
                }
                let before = Instant::now();
                assert!(s.finish());
                s.render(&mut screen, false).unwrap();
                if iteration != 0 {
                    end.push(before.elapsed().as_secs_f64() * 1e3)
                }
                assert!(screen == s.doc().rgba(true));
                let hash = crc32fast::hash(&screen);
                if iteration == 0 {
                    crc = hash
                } else {
                    assert_eq!(hash, crc)
                }
                if iteration == 1 {
                    s.doc()
                        .export(
                            &out.join(format!("water-{label}-{mode}-{diameter}.png")),
                            true,
                        )
                        .unwrap()
                }
                assert!(s.e.undo());
                s.render(&mut screen, false).unwrap();
                assert!(baseline == screen);
            }
            let mut line = format!("{mode},{diameter},{:.3}", stats(&first)[1]);
            for col in [&paint, &merge, &total] {
                for v in stats(col) {
                    write!(line, ",{v:.3}").unwrap()
                }
            }
            for hz in [60, 120] {
                write!(
                    line,
                    ",{}",
                    total.iter().filter(|&&f| f > 1000. / hz as f64).count()
                )
                .unwrap()
            }
            write!(line, ",{},{:.3},{crc:08x}", total.len(), stats(&end)[1]).unwrap();
            println!("{line}");
            writeln!(summary, "{line}").unwrap();
            fs::write(out.join(format!("{label}.csv")), &summary).unwrap();
        }
    }
    fs::write(out.join(format!("{label}-batches.csv")), details).unwrap()
}
