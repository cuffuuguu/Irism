//! Run in release mode. Synthetic Studio input and CPU redraw only, excluding
//! the OS, pen driver, presentation, hover, scene creation and the first render.
use irism_core::{Engine, Sample, Studio, Tool, reference::Scene};
use std::{f32::consts::PI, time::Instant};

const W: usize = 384;
const H: usize = 256;
const SIZE: f32 = 24.;
const BLOCK: usize = 8;
const BLOCKS: usize = 12;
const BATCHES: usize = 12;
const MODES: [&str; 4] = ["manual", "aids_idle", "adaptive", "manual_matched"];
const PHASES: [&str; 3] = ["down", "move_x4", "up"];

#[derive(Default)]
struct Timing {
    core: Vec<f64>,
    redraw_inclusive: Vec<f64>,
}

impl Timing {
    fn record(&mut self, start: Instant, ink: Instant, end: Instant) {
        self.core.push((ink - start).as_secs_f64() * 1e3);
        self.redraw_inclusive
            .push((end - start).as_secs_f64() * 1e3);
    }
}

fn percentiles(times: &mut [f64]) -> (f64, f64) {
    times.sort_unstable_by(f64::total_cmp);
    let rank = |p: usize| times[(times.len() * p).div_ceil(100) - 1];
    (rank(50), rank(95))
}

struct Pad {
    studio: Studio,
    screen: Vec<u8>,
    times: [Timing; 3],
}

impl Pad {
    fn new(mode: usize, scene: bool) -> Self {
        // Alternating ink and transparent stripes at the stroke origins
        // exercise detail sampling without covering the reference figure.
        let mut rgba = vec![0; W * H * 4];
        for row in rgba.as_chunks_mut::<{ W * 4 }>().0 {
            for x in (12..58).step_by(2) {
                row[x * 4 + 3] = 255;
            }
        }
        let mut e = Engine::from_rgba(W, H, &rgba).unwrap();
        if scene {
            e.add_scene("Reference", Scene::default(), 160).unwrap();
        }
        assert!(e.add_layer("Ink"));
        let mut studio = Studio::new(e);
        studio.choose(Tool::Ink);
        studio.prefs.assists = matches!(mode, 1 | 2);
        studio.prefs.adaptive_diameter = mode == 2;
        studio.brush.diameter = SIZE;
        let mut screen = vec![0; W * H * 4];
        studio.render(&mut screen, true).unwrap();
        Self {
            studio,
            screen,
            times: Default::default(),
        }
    }

    fn stroke(&mut self, samples: &[Sample], measure: bool) -> f32 {
        let s = &mut self.studio;
        let start = Instant::now();
        let began = s.begin(samples[0], false, None);
        let ink = Instant::now();
        s.render(&mut self.screen, true).unwrap();
        let end = Instant::now();
        assert!(began);
        if measure {
            self.times[0].record(start, ink, end);
        }
        // While the pen is down this reads the latched diameter, without
        // resampling the neighbourhood. Keep it outside the timed intervals.
        let diameter = s.effective_diameter([samples[0].x, samples[0].y], false);
        for batch in samples[1..].as_chunks::<4>().0 {
            let start = Instant::now();
            for &p in batch {
                s.update(p);
            }
            let ink = Instant::now();
            s.render(&mut self.screen, true).unwrap();
            let end = Instant::now();
            if measure {
                self.times[1].record(start, ink, end);
            }
        }
        let start = Instant::now();
        let committed = s.finish();
        let ink = Instant::now();
        s.render(&mut self.screen, true).unwrap();
        let end = Instant::now();
        assert!(committed);
        if measure {
            self.times[2].record(start, ink, end);
        }
        diameter
    }

    fn rewind(&mut self) {
        for _ in 0..BLOCK {
            assert!(self.studio.e.undo());
        }
        self.studio.render(&mut self.screen, true).unwrap();
    }
}

fn run(scene: bool) {
    let mut pads = [0, 1, 2, 3].map(|mode| Pad::new(mode, scene));
    let mut changed = 0;
    // Warm up one block. Rewind after each block to bound undo memory.
    for block in 0..=BLOCKS {
        for row in 0..BLOCK {
            let k = block * BLOCK + row;
            let samples: [Sample; BATCHES * 4 + 1] = std::array::from_fn(|i| {
                let f = i as f32 / (BATCHES * 4) as f32;
                let x = 28. + (k % 7) as f32 + 310. * f;
                let y = 23. + 30. * row as f32 + 6. * (f * PI * 4. + k as f32).sin();
                Sample::new(x, y, 0.32 + 0.63 * (PI * f).sin())
            });
            // Rotate the primary runs. Replay the actual adaptive diameter
            // manually as a separate control for the change in painted area.
            for step in 0..3 {
                let mode = (k + step) % 3;
                let diameter = pads[mode].stroke(&samples, block != 0);
                if mode == 2 {
                    pads[3].studio.brush.diameter = diameter;
                    if block != 0 && diameter < SIZE {
                        changed += 1;
                    }
                }
            }
            pads[3].stroke(&samples, block != 0);
        }
        for (a, b) in [(0, 1), (2, 3)] {
            assert!(
                pads[a].screen == pads[b].screen,
                "display mismatch: {a}/{b}"
            );
            assert!(
                pads[a].studio.doc().rgba(false) == pads[b].studio.doc().rgba(false),
                "artwork mismatch: {a}/{b}, block {block}"
            );
        }
        if block < BLOCKS {
            for pad in &mut pads {
                pad.rewind();
            }
        }
    }
    assert!(changed > 0, "adaptive sizing was not exercised");
    let bg = if scene { "static_3d" } else { "paint" };
    println!(
        "# {bg}: pixel equality manual=idle and adaptive=matched; resized={changed}/{}",
        BLOCKS * BLOCK
    );
    for (phase, name) in PHASES.iter().enumerate() {
        let results = pads.each_mut().map(|pad| {
            let t = &mut pad.times[phase];
            (
                t.core.len(),
                percentiles(&mut t.core),
                percentiles(&mut t.redraw_inclusive),
            )
        });
        for (mode, &(n, (p50, p95), (total50, total95))) in results.iter().enumerate() {
            let control = if mode == 2 { 3 } else { 0 };
            let (_, (_, core_ref), (_, total_ref)) = results[control];
            let total = &pads[mode].times[phase].redraw_inclusive;
            let over = |hz: f64| total.iter().filter(|&&ms| ms > 1000. / hz).count();
            println!(
                "{bg},{},{name},{n},{p50:.5},{p95:.5},{total50:.5},{total95:.5},{},{:+.5},{:+.5},{},{}",
                MODES[mode],
                MODES[control],
                p95 - core_ref,
                total95 - total_ref,
                over(120.),
                over(60.)
            );
        }
    }
}

fn main() {
    println!(
        "# {W}x{H}, {SIZE}px Ink, release={}, nearest-rank ms; total includes Studio redraw, excludes display latency.",
        !cfg!(debug_assertions)
    );
    println!(
        "background,mode,phase,n,core_p50,core_p95,total_p50,total_p95,control,core_p95_delta,total_p95_delta,total_over_8_33ms,total_over_16_67ms"
    );
    run(false);
    run(true);
}
