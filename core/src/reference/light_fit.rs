//! Local, cancellable thumbnail search. The caller owns the snapshot and
//! decides whether to commit one SceneEdit::Light after checking its revision.
use super::*;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Copy)]
pub enum Target {
    Sketch,
    /// Relative areas in dark, middle and light order.
    Areas([f32; 3]),
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Issue {
    Locked,
    EmptySketch,
    InvalidAreas,
    Unavailable,
    Cancelled,
    NoImprovement,
}

#[derive(Debug, Clone, Copy)]
pub struct Candidate {
    pub light: Light,
    pub score: f32,
    pub stats: ValueStats,
}

#[derive(Debug)]
pub struct Results {
    pub original: f32,
    /// In descending order. Only includes improvements over the current light.
    pub options: Vec<Candidate>,
    pub size: [usize; 2],
}

fn check(stop: &AtomicBool) -> Result<(), Issue> {
    if stop.load(Ordering::Relaxed) {
        Err(Issue::Cancelled)
    } else {
        Ok(())
    }
}

enum Metric {
    Spatial(Vec<(usize, f64, f64)>),
    Areas([f32; 3]),
}
impl Metric {
    fn score(&self, rgba: &mut [u8], stats: ValueStats) -> f32 {
        match self {
            Self::Areas([d, m, l]) => {
                // Histogram intersection is the fraction of area already in agreement.
                (stats.dark.min(*d) + stats.mid.min(*m) + stats.light.min(*l)).min(1.)
            }
            Self::Spatial(samples) => {
                ValueMode::Gray.apply(rgba);
                let error: f64 = samples
                    .iter()
                    .map(|&(i, gray, weight)| (f64::from(rgba[i * 4]) - gray).abs() * weight)
                    .sum();
                (1. - error / 255.).clamp(0., 1.) as f32
            }
        }
    }
}

fn metric(
    doc: &Snapshot,
    target: Target,
    [w, h]: [usize; 2],
    [left, top, right, bottom]: [f64; 4],
    stop: &AtomicBool,
) -> Result<Metric, Issue> {
    if let Target::Areas(areas) = target {
        let sum: f32 = areas.iter().sum();
        if !sum.is_finite() || sum <= 0. || areas.iter().any(|&a| a < 0.) {
            return Err(Issue::InvalidAreas);
        }
        return Ok(Metric::Areas(areas.map(|a| a / sum)));
    }
    if doc.current().kind != Kind::Paint {
        return Err(Issue::EmptySketch);
    }
    // Area-average occupied tiles so even a single fine stroke on a large
    // transparent sheet contributes. Never allocate a page-sized buffer.
    let mut cells = vec![[0_u64; 2]; w * h];
    let coord = |i: usize, lo: f64, hi: f64, n: usize| {
        let f = (i as f64 + 0.5 - lo) / (hi - lo);
        (0.0..1.0)
            .contains(&f)
            .then(|| ((f * n as f64) as usize).min(n - 1))
    };
    let xs: Vec<_> = (0..doc.width()).map(|x| coord(x, left, right, w)).collect();
    let cols = doc.cols();
    let mut total = 0_u64;
    // Compare in the same display space as the value sheet. The renderer
    // already returns sRGB; convert each occupied sketch tile just once.
    let display = doc
        .display_transform(false)
        .map_err(|_| Issue::Unavailable)?;
    let mut converted = Vec::new();
    for (&key, tile) in doc.layers[doc.active()].tiles.iter() {
        check(stop)?;
        let tile = if let Some(op) = &display {
            converted.clear();
            converted.extend_from_slice(tile.as_slice());
            op.paint(&mut converted).map_err(|_| Issue::Unavailable)?;
            converted.as_slice()
        } else {
            tile.as_slice()
        };
        let x = key as usize % cols * SIDE;
        let y = key as usize / cols * SIDE;
        for j in 0..SIDE.min(doc.height() - y) {
            let Some(row) = coord(y + j, top, bottom, h) else {
                continue;
            };
            for (i, &col) in xs[x..].iter().take(SIDE).enumerate() {
                let Some(col) = col else { continue };
                let p = (j * SIDE + i) * 4;
                let a = u64::from(tile[p + 3]);
                if a == 0 {
                    continue;
                }
                let gray = u64::from(crate::grey([tile[p], tile[p + 1], tile[p + 2]]));
                let cell = &mut cells[row * w + col];
                cell[0] += gray * a;
                cell[1] += a;
                total += a;
            }
        }
    }
    if total == 0 {
        return Err(Issue::EmptySketch);
    }
    Ok(Metric::Spatial(
        cells
            .into_iter()
            .enumerate()
            .filter(|(_, c)| c[1] > 0)
            .map(|(i, [sum, a])| (i, sum as f64 / a as f64, a as f64 / total as f64))
            .collect(),
    ))
}

/// All guesses share the same composition, environment, light type and tint.
/// Each direction explores several key/fill balances, including a dark study.
pub fn search(
    doc: &Snapshot,
    id: u32,
    target: Target,
    stop: &AtomicBool,
) -> Result<Results, Issue> {
    check(stop)?;
    let source = doc.scene(id).ok_or(Issue::Unavailable)?;
    if source.locks.light || !doc.find(id).is_some_and(|i| doc.editable(i)) {
        return Err(Issue::Locked);
    }
    let (size, bounds) = source.registration.map_or(
        (
            [doc.width(), doc.height()],
            [0., 0., doc.width() as f64, doc.height() as f64],
        ),
        |reg| (reg.gate, reg.bounds),
    );
    let scale = 96. / size[0].max(size[1]) as f32;
    let [w, h] = size.map(|n| (n as f32 * scale).round().max(1.) as usize);
    let metric = metric(doc, target, [w, h], bounds, stop)?;
    let mut scene = source.clone();
    let mut render = |light: Light, quality: Quality| -> Result<Candidate, Issue> {
        check(stop)?;
        scene.light = light;
        let mut rgba = scene.render(scene.camera, w, h, quality);
        if rgba.is_empty() {
            return Err(Issue::Unavailable);
        }
        let stats = ValueStats::from_rgba(&rgba);
        let score = metric.score(&mut rgba, stats);
        Ok(Candidate {
            light,
            score,
            stats,
        })
    };
    let base = source.light;
    let original = render(base, Quality::Preview)?.score;
    if original >= 1. {
        return Err(Issue::NoImprovement);
    }
    let (s, c) = source.camera.yaw.to_radians().sin_cos();
    let right = vec3(c, 0., -s);
    let front = vec3(s, 0., c);
    let mut shortlist = Vec::new();
    for (x, y, z) in [
        (0., 0., 0.),
        (-1.8, 1.6, 1.5),
        (1.8, 1.6, 1.5),
        (-1.7, 1., -1.9),
        (1.7, 1., -1.9),
        (0., 2.8, 0.3),
        (0., 0.55, 2.3),
    ] {
        let position = if y == 0. {
            base.position
        } else {
            (base.aim + right * x + Vec3::Y * y + front * z)
                .clamp(Vec3::splat(-24.), Vec3::splat(24.))
        };
        let mut best: Option<Candidate> = None;
        for (power, ambient) in [
            (0.24, 0.035),
            (1.5, 0.09),
            (2.6, 0.42),
            (4., 1.05),
            (base.power, base.ambient),
        ] {
            let light = Light {
                position,
                power,
                ambient,
                ..base
            };
            if light == base {
                continue;
            }
            let guess = render(light, Quality::Drag)?;
            if best.is_none_or(|old| guess.score > old.score) {
                best = Some(guess);
            }
        }
        if let Some(best) = best {
            // Compare the finalists and the original at the same quality,
            // including contact shadows, garments, wet reflections and AA.
            let candidate = render(best.light, Quality::Preview)?;
            if candidate.score > original + 0.0001 {
                shortlist.push(candidate);
            }
        }
    }
    check(stop)?;
    shortlist.sort_by(|a, b| b.score.total_cmp(&a.score));
    shortlist.dedup_by_key(|v| v.light);
    shortlist.truncate(3);
    if shortlist.is_empty() {
        return Err(Issue::NoImprovement);
    }
    Ok(Results {
        original,
        options: shortlist,
        size,
    })
}
