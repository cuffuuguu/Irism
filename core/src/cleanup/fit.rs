//! A bounded, rotation-symmetric local fit. Scan both axes, follow a single
//! ridge through nine cross sections and solve the least-squares quadratic.
//! Never bridge a transparent gap, shift a stroke into blank space or connect
//! two nearby ridges. Stored traces contribute evidence only, never geometry.
use super::*;
use glam::Vec2;

// Never exceed one tile: local invalidation includes the adjacent ring.
pub(super) const HALO: usize = SIDE;
const N: usize = SIDE + 2 * HALO;
const MIN: u8 = 9;
const MAX_BAND: usize = 46;
const FADE: usize = 5;
const MARGIN: usize = FADE + 4;
const PAD: usize = HALO - FADE;
const SPAN: usize = SIDE + 2 * FADE;
#[derive(Clone, Copy, Default)]
struct Support {
    count: u16,
    diameter: f32,
}
pub(super) struct Fit {
    pub reduction: [u8; AREA],
    /// Zero denotes transparent ink. An opaque scan fades towards the
    /// measured paper on both sides of this ridge, never arbitrary white.
    pub paper: [Rgb; AREA],
    pub uncertain: [bool; AREA],
}
pub(super) struct Hints<'a> {
    paths: Vec<(&'a Trace, Vec2, Vec2)>,
}
impl<'a> Hints<'a> {
    pub fn new(l: &'a Layer) -> Self {
        let mut paths = vec![];
        if l.extra.traces.len() >= 3 {
            for tr in &l.extra.traces {
                if tr.path.len() < 2 || tr.imported_brush.is_some() {
                    continue;
                }
                if tr.brush.tip != Tip::Eraser
                    && (tr.brush.diameter > 32.
                        || !matches!(tr.dynamics.nib, Nib::Round | Nib::Marker | Nib::Chalk))
                {
                    continue;
                }
                let mut lo = Vec2::splat(f32::INFINITY);
                let mut hi = -lo;
                for p in &tr.path {
                    let q = Vec2::new(p.x, p.y);
                    lo = lo.min(q);
                    hi = hi.max(q);
                }
                let pad = Vec2::splat(tr.brush.diameter * 0.9 + 1.);
                paths.push((tr.as_ref(), lo - pad, hi + pad));
            }
        }
        Self { paths }
    }
    fn overlaps(&self, origin: Vec2) -> Vec<Support> {
        let high = origin + Vec2::splat(N as f32);
        let local = |lo: Vec2, hi: Vec2| !hi.cmplt(origin).any() && !lo.cmpgt(high).any();
        if self
            .paths
            .iter()
            .filter(|(tr, lo, hi)| tr.brush.tip != Tip::Eraser && local(*lo, *hi))
            .take(3)
            .count()
            < 3
        {
            return vec![];
        }
        let mut count = vec![Support::default(); N * N];
        let mut seen = vec![0u16; N * N];
        let mut budget = 1_000_000usize;
        for (serial, &(tr, lo, hi)) in self.paths.iter().enumerate() {
            if !local(lo, hi) {
                continue;
            }
            let serial = serial as u16 + 1;
            let radius = |s: Sample| {
                let f = s.pressure.clamp(0., 1.).powf(tr.dynamics.gamma);
                let reach = if tr.brush.tip == Tip::Eraser {
                    0.5
                } else {
                    0.9
                };
                reach * tr.brush.diameter * (tr.dynamics.min_size + (1. - tr.dynamics.min_size) * f)
                    + 0.6
            };
            let mut a = Vec2::new(tr.path[0].x, tr.path[0].y) - origin;
            let mut ra = radius(tr.path[0]);
            for &sample in &tr.path[1..] {
                let b = Vec2::new(sample.x, sample.y) - origin;
                let rb = radius(sample);
                let d = b - a;
                let scale = 1. / d.length_squared().max(1e-5);
                let pad = Vec2::splat(ra.max(rb));
                let min = a.min(b) - pad;
                let max = a.max(b) + pad;
                let x0 = min.x as usize;
                let x1 = (max.x.ceil() as usize).min(N);
                let y0 = min.y as usize;
                let y1 = (max.y.ceil() as usize).min(N);
                let work = (x1.saturating_sub(x0)) * (y1.saturating_sub(y0));
                if work > budget {
                    count.fill(Support::default());
                    return count;
                }
                budget -= work;
                if work > 0 {
                    for y in y0..y1 {
                        for x in x0..x1 {
                            let i = y * N + x;
                            if seen[i] == serial {
                                continue;
                            }
                            let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - a;
                            let t = (p.dot(d) * scale).clamp(0., 1.);
                            let r = ra + t * (rb - ra);
                            if (p - t * d).length_squared() <= r * r {
                                seen[i] = serial;
                                if tr.brush.tip == Tip::Eraser {
                                    count[i] = Support::default();
                                } else {
                                    count[i].count += 1;
                                    count[i].diameter += (r - 0.6) / 0.9;
                                }
                            }
                        }
                    }
                }
                a = b;
                ra = rb;
            }
        }
        count
    }
}

#[derive(Clone, Copy)]
struct Band {
    lo: usize,
    hi: usize,
    center: f32,
    width: f32,
    peak: u8,
    soft: f32,
    nib: f32,
    dense_width: f32,
    fringe: Option<(usize, usize)>,
    uncertain: bool,
    usable: bool,
}
#[inline]
fn at_axis(u: usize, v: usize, transpose: bool) -> usize {
    if transpose { u * N + v } else { v * N + u }
}
// Pencil dust or an antialias fringe can bridge two distinct strands above
// MIN. A trough below one third of *both* peaks is still a separation. Using
// both sides keeps a soft outer ramp or one-sided retrace eligible. It also
// protects a single-pixel hair beside a much heavier stroke in either order.
fn separate_strands(lo: usize, hi: usize, read: impl Fn(usize) -> u8) -> bool {
    let mut peak = 0u8;
    let mut trough = u8::MAX;
    for u in lo..hi {
        let a = read(u);
        if a >= 32 && trough <= a / 3 {
            return true;
        }
        if peak >= 32 && a <= peak / 3 {
            trough = trough.min(a);
        }
        peak = peak.max(a);
    }
    false
}

// A faint isolated sensor speck next to ink should not make the whole
// nine-section window look like two close lines. Change only the temporary
// fitting signal; even the speck itself stays in the artwork. A neighbouring
// pencil pixel in any direction vetoes the exclusion.
fn ignore_isolated_dust(signal: &mut [u8], alpha: &[u8], neutral: &[Rgb]) {
    for y in 1..N - 1 {
        for x in 1..N - 1 {
            let i = y * N + x;
            if !(MIN..=24).contains(&signal[i]) || neutral[i][0] == 0 {
                continue;
            }
            if ring(i)
                .into_iter()
                .all(|q| alpha[q] == 255 && signal[q] < MIN)
            {
                signal[i] = 0;
            }
        }
    }
}

#[inline]
fn ring(i: usize) -> [usize; 8] {
    [
        i - N,
        i - N + 1,
        i + 1,
        i + N + 1,
        i + N,
        i + N - 1,
        i - 1,
        i - N - 1,
    ]
}

// The broad-stroke field can reach into an attached one-pixel lash. If
// the neighbours at half of this pixel's contrast form disjoint arcs, the
// centre is a possible connector. Never thin it, even on a second pass.
// Reading the halo instead of the output tile also protects seam crossings.
fn connects_strokes(signal: &[u8], i: usize, paper: Rgb) -> bool {
    let floor = if paper == [0; 3] {
        0
    } else {
        255 - grey(paper)
    };
    let contrast = signal[i].saturating_sub(floor);
    if contrast < 24 {
        return false;
    }
    let cutoff = floor + contrast.div_ceil(2).max(24);
    let neighbors = ring(i);
    let Some(gap) = neighbors.iter().position(|&q| signal[q] < cutoff) else {
        return false;
    };
    let mut arcs = 0;
    let mut counted = false;
    for step in 1..8 {
        let q = neighbors[(gap + step) % 8];
        if signal[q] < cutoff {
            counted = false;
        } else if !counted && signal[2 * q - i] >= cutoff {
            // Require continuation beyond one sample. An isolated edge
            // wobble also looks like a separate arc on the first ring.
            counted = true;
            arcs += 1;
            if arcs > 1 {
                return true;
            }
        }
    }
    false
}

fn sections(
    signal: &[u8],
    alpha: &[u8],
    hits: &[Support],
    transpose: bool,
    scan: bool,
) -> Vec<Vec<Band>> {
    let mut rows = vec![Vec::new(); HALO - MARGIN];
    rows.reserve(SIDE + 2 * MARGIN);
    for v in HALO - MARGIN..HALO + SIDE + MARGIN {
        let mut row = Vec::<Band>::new();
        let read = |u| signal[at_axis(u, v, transpose)];
        let mut u = 0;
        while u < N {
            if read(u) < MIN {
                u += 1;
                continue;
            }
            let lo = u;
            let mut peak = 0;
            let mut mass = 0u32;
            let mut moment = 0u32;
            let mut support = Support::default();
            while u < N && read(u) >= MIN {
                let a = read(u);
                peak = peak.max(a);
                mass += a as u32;
                moment += a as u32 * (u - lo) as u32;
                if !hits.is_empty() {
                    let candidate = hits[at_axis(u, v, transpose)];
                    if candidate.count > support.count {
                        support = candidate;
                    }
                }
                u += 1;
            }
            let hi = u;
            // Use a local origin and a common subpixel grid so moving an
            // identical contour across a tile does not change a fit decision.
            let center = lo as f32 + (moment as f32 * 2048. / mass as f32).round() / 2048.;
            let width = mass as f32 / peak as f32;
            let mut uncertain = false;
            if let Some(prev) = row.last_mut()
                && lo - prev.hi <= 8
            {
                prev.uncertain = true;
                uncertain = true;
            }
            let usable = lo > 0
                && hi < N
                && hi - lo <= MAX_BAND
                && peak >= 32
                && width >= 1.1
                && (!scan
                    || (alpha[at_axis(lo - 1, v, transpose)] == 255
                        && alpha[at_axis(hi, v, transpose)] == 255));
            if usable && !uncertain && hi - lo >= 3 {
                uncertain = separate_strands(lo, hi, read);
            }
            // A partial earlier pass can leave two faint shoulders around a
            // dark core. Require two samples on *both* sides and a distinct
            // step, so ordinary antialiased edges and soft ramps survive.
            let mut dense_width = 0.;
            let mut fringe = None;
            // Record evidence of a pressure-softened profile. A broad,
            // solid marker or flat fill has no intermediate shoulders.
            let soft = if usable && hi - lo >= 14 && peak < 240 {
                let inv = 1. / peak as f32;
                // Fractional votes avoid an on/off change when just one
                // antialiased pixel crosses the shoulder threshold.
                let count = (lo..hi)
                    .map(|i| {
                        let a = read(i) as f32 * inv;
                        gate((a - 0.055) / 0.14) * gate((0.956 - a) / 0.18)
                    })
                    .sum::<f32>();
                gate((count - 1.6) / 4.)
                    * gate((width - 12.5) / 7.5)
                    * gate((MAX_BAND as f32 + 1. - (hi - lo) as f32) / 6.)
                    * gate((peak as f32 - 42.) / 52.)
                    * gate((240. - peak as f32) / 45.)
            } else {
                0.
            };
            if usable && hi - lo >= 5 && peak >= 120 {
                let core = mul(peak, 205);
                let mut a = lo;
                let mut b = hi;
                while a < hi && read(a) < core {
                    a += 1;
                }
                while b > a && read(b - 1) < core {
                    b -= 1;
                }
                if a >= lo + 2
                    && b + 2 <= hi
                    && b >= a + 2
                    && read(a - 1).abs_diff(read(a - 2)) <= 20
                    && read(b).abs_diff(read(b + 1)) <= 20
                    && read(a - 1).abs_diff(read(b)) <= 32
                    && read(a).saturating_sub(read(a - 1)) >= 50
                    && read(b - 1).saturating_sub(read(b)) >= 50
                    && (a..b).all(|j| read(j) >= core)
                {
                    dense_width = (b - a) as f32;
                } else if b >= a + 3 && (a..b).all(|j| read(j) >= core) {
                    // A light construction stroke may protrude on just one
                    // side of a darker final pass. Require a flat ledge and
                    // a steep transition; leave gradual brush falloff alone.
                    let side = if a == lo {
                        b..hi
                    } else if b == hi {
                        lo..a
                    } else {
                        0..0
                    };
                    if (2..=6).contains(&side.len()) && side.len() <= b - a {
                        let low = side.clone().map(read).min().unwrap();
                        let high = side.map(read).max().unwrap();
                        if low >= 24 && high <= mul(peak, 130) && high - low <= 20 {
                            fringe = Some((a, b));
                        }
                    }
                }
            }
            row.push(Band {
                lo,
                hi,
                center,
                width,
                dense_width,
                fringe,
                peak,
                soft,
                nib: if support.count >= 3 {
                    support.diameter / support.count as f32
                } else {
                    0.
                },
                uncertain,
                usable,
            });
        }
        rows.push(row);
    }
    rows
}

fn gate(x: f32) -> f32 {
    let t = x.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

// Track broad, soft strokes independently of the narrow-line fit. A second
// pencil pass can shift the centroid far enough to invalidate a quadratic,
// even though its faint shoulder continues for many neighbouring sections.
// Fade along the stroke before crossings, narrow gaps and abrupt endpoints.
fn broad_weight(rows: &[Vec<Band>], v: usize, b: Band) -> f32 {
    if b.soft == 0. || b.uncertain || b.nib > 0. {
        return 0.;
    }
    let mut total = b.soft * 5.;
    let mut travel = 0.;
    let mut steps: f32 = 0.;
    for direction in [-1isize, 1] {
        let mut previous = b;
        for k in 1..=4 {
            let row = &rows[(v as isize + direction * k) as usize];
            let Some(&q) = row.iter().find(|q| {
                q.usable
                    && !q.uncertain
                    && (q.center - previous.center).abs() <= 3.5
                    && (q.width - previous.width).abs() < previous.width * 0.35 + 1.
            }) else {
                break;
            };
            total += q.soft * (5 - k) as f32;
            travel += (q.center - previous.center).abs();
            steps += 1.;
            previous = q;
        }
    }
    let perpendicular = gate((1.52 - travel / steps.max(1.)) / 0.52);
    total / 25. * gate(steps / 5.) * perpendicular
}

/// Normalised convolution of confidence and local peak, never of the art.
/// A scanline with a poor centre fit can borrow evidence from its neighbours
/// without painting across a gap, copying colours, or changing the pen path.
#[derive(Clone, Copy, Default)]
struct Vote {
    weight: u8, // 255 marks protected strands and crossings.
    peak: u8,
    paper: Rgb,
}

#[derive(Default)]
struct SoftField {
    votes: Vec<Vote>,
    active: bool,
}
impl SoftField {
    fn record(&mut self, band: Band, v: usize, transpose: bool, broad: f32, paper: Rgb) {
        let weight = if band.uncertain {
            255
        } else {
            (254. * broad).round() as u8
        };
        self.active |= weight > 0 && weight < 255;
        if self.votes.is_empty() {
            self.votes.resize(SPAN * SPAN, Vote::default());
        }
        for u in band.lo.max(PAD)..band.hi.min(PAD + SPAN) {
            let (x, y) = if transpose { (v, u) } else { (u, v) };
            let vote = &mut self.votes[(y - PAD) * SPAN + x - PAD];
            if (weight, band.peak) > (vote.weight, vote.peak) {
                *vote = Vote {
                    weight,
                    peak: band.peak,
                    paper,
                };
            }
        }
    }
    fn finish(self, signal: &[u8], out: &mut Fit) {
        if !self.active {
            return;
        }
        // A separable tent kernel costs two short walks per pixel. Integer
        // sums keep the result axis-symmetric and identical on tile seams.
        let mut horizontal = vec![[0u32; 3]; SPAN * SIDE];
        const NORMAL: f32 = (FADE + 1).pow(4) as f32;
        let tap = |n: usize| (FADE + 1 - n.abs_diff(FADE)) as u32;
        for y in 0..SPAN {
            for x in 0..SIDE {
                let sums = &mut horizontal[y * SIDE + x];
                for n in 0..=2 * FADE {
                    let v = self.votes[y * SPAN + x + n];
                    if v.weight == 255 {
                        sums[2] += tap(n);
                    } else {
                        let w = tap(n) * v.weight as u32;
                        sums[0] += w;
                        sums[1] += w * v.peak as u32;
                    }
                }
            }
        }
        for j in 0..AREA {
            let (x, y) = (j % SIDE, j / SIDE);
            let v = self.votes[(y + FADE) * SPAN + x + FADE];
            if v.peak == 0 || v.weight == 255 || out.uncertain[j] {
                continue;
            }
            let mut sums = [0u32; 3];
            for n in 0..=2 * FADE {
                let a = horizontal[j + n * SIDE];
                for k in 0..3 {
                    sums[k] += tap(n) * a[k];
                }
            }
            let [weight, total, protected] = sums;
            if weight == 0 {
                continue;
            }
            let peak = total as f32 / weight as f32;
            let ink = signal[(y + HALO) * N + x + HALO] as f32;
            let confidence = (weight as f32 / (NORMAL * 215.)).min(1.)
                * gate(1. - protected as f32 / (NORMAL * 0.19));
            let ratio = ink / (0.83 * peak + 0.17 * v.peak as f32);
            // A dense, pressure-tapered final ink is much less likely to be
            // a stray pencil pass than a light build-up of translucent marks.
            let ink_guard = 1. - 0.7 * gate((peak - 143.) / 23.);
            let fade = 185.
                * confidence
                * ink_guard
                * gate((0.98 - ratio) / 0.415)
                * gate((ink - MIN as f32) / 14.);
            let amount = fade.round() as u8;
            if amount > out.reduction[j] {
                out.reduction[j] = amount;
                out.paper[j] = v.paper;
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Treatment {
    // Only use a new silhouette when independent strokes or a sustained,
    // clearly defined secondary contour justify one.
    Consolidate { center: f32, width: f32 },
    // In a raster we have the actual brush profile but no pressure history.
    // Move its two existing edges by fractions of a pixel independently.
    Trim { left: f32, right: f32 },
}

impl Treatment {
    fn reduction(self, b: Band, u: usize, read: impl Fn(usize) -> u8) -> u8 {
        let ink = read(u);
        let target = match self {
            Self::Consolidate { center, width } => {
                let dist = (u as f32 - center).abs();
                (0.5 + width * 0.5 - dist).clamp(0., 1.) * b.peak as f32
            }
            Self::Trim { left, right } => {
                // Interpolate existing adjacent samples, retaining the
                // original soft falloff. A flat interior stays untouched.
                let (step, outer) = if (u as f32) < b.center {
                    (left, read(u - 1))
                } else {
                    (right, read(u + 1))
                };
                let edge = ((u as f32 - b.center).abs() / (b.width * 0.45)).min(1.);
                ink as f32 - step * edge * ink.saturating_sub(outer) as f32
            }
        };
        let fade = ink.saturating_sub(target.round() as u8);
        let amount = ((fade as u32 * 255) / ink as u32) as u8;
        if b.fringe.is_some() {
            amount.min(192)
        } else {
            amount
        }
    }
}

/// Least-squares projection on 1, t and t² for t = -4..4. The centre is
/// the Savitzky–Golay estimate. Pressure taper follows the observed width.
fn fit_ridge(rows: &[Vec<Band>], v: usize, b: Band) -> Option<Treatment> {
    if !b.usable || b.uncertain {
        return None;
    }
    let mut window = [b; 9];
    let mut observations = 1;
    for dir in [-1isize, 1] {
        let mut prev = b;
        for step in 1..=4isize {
            let row = &rows[(v as isize + dir * step) as usize];
            let Some(&curr) = row.iter().find(|q| (q.center - prev.center).abs() <= 2.15) else {
                // A native triple with no continuation has an open tip.
                // Extend just the fit window, never its pixel support.
                if b.nib == 0. || row.iter().any(|q| q.lo < prev.hi && q.hi > prev.lo) {
                    return None;
                }
                for s in step..=4 {
                    window[(4 + dir * s) as usize] = prev;
                }
                break;
            };
            if !curr.usable
                || curr.uncertain
                || (curr.width - prev.width).abs() > 1.5 + 0.18 * b.width
            {
                return None;
            }
            window[(4 + dir * step) as usize] = curr;
            observations += 1;
            prev = curr;
        }
    }
    if observations < 5 {
        return None;
    }
    let mut center = 0.;
    let mut slope = 0.;
    let mut bend = 0.;
    let mut width = 0.;
    let mut width_delta = 0.;
    let mut repeats = 0;
    let mut nib = 0.;
    for (i, q) in window.iter().enumerate() {
        let t = i as f32 - 4.;
        let c = q.center - b.center;
        center += c * (59. - 5. * t * t) / 231.;
        slope += c * t / 60.;
        bend += c * (t * t - 20. / 3.) / 308.;
        width += q.width / 9.;
        width_delta += (b.width - q.width) * (59. - 5. * t * t) / 231.;
        repeats += usize::from(q.nib > 0.);
        nib += q.nib;
    }
    if slope.abs() > 1.15 || bend.abs() > 0.115 || width < 1.5 {
        return None;
    }
    let mut residual = 0.;
    let mut roughness = 0.;
    for (i, q) in window.iter().enumerate() {
        let t = i as f32 - 4.;
        let diff = q.center - b.center - center - t * (slope + bend * t);
        residual += diff * diff;
        roughness += (q.width - width).abs();
    }
    if b.width < width * 0.55 || b.width > width * 1.55 {
        return None;
    }
    if residual > 6. {
        // A broad raster contour can jump back and forth by one pixel
        // about its centre on each scanline. The ordinary quadratic rejects
        // that signal as a corner. Allow only a complete, isolated window
        // of two stable, interleaved tracks. Keep the rejection for tapers,
        // narrow strands, gaps, genuine bends and irregular excursions.
        if observations != 9 || width < 4. || roughness > 1.5 || residual > 9. {
            return None;
        }
        let swing = window[1].center - window[0].center;
        if !(1.5..=2.1).contains(&swing.abs())
            || !window.iter().enumerate().all(|(i, q)| {
                (q.center - window[i % 2].center).abs() <= 0.25 && (q.width - width).abs() <= 0.4
            })
        {
            return None;
        }
        // A symmetric average cancels the alternating component without
        // letting a fitted quadratic overshoot the opposite edge.
        center = 0.25 * (window[3].center + window[5].center - 2. * b.center);
    }
    // A regular, isolated contour is already a finished line. Consolidate
    // strongly only with evidence of three independent overlapping passes.
    let repeated = repeats >= 5;
    if !repeated && let Some((lo, hi)) = b.fringe {
        let side = lo == b.lo;
        if observations == 9
            && window
                .iter()
                .filter(|q| q.fringe.is_some_and(|(a, _)| (a == q.lo) == side))
                .count()
                >= 7
        {
            // Keep every pixel of the dark core, including its true offset.
            return Some(Treatment::Consolidate {
                center: (lo + hi - 1) as f32 * 0.5,
                width: (hi - lo) as f32,
            });
        }
        return None;
    }
    let shoulders = b.dense_width > 0. && window.iter().filter(|q| q.dense_width > 0.).count() >= 6;
    if !repeated && !shoulders && residual <= 6. {
        // A fixed percentage contraction causes white notches whenever
        // detection switches on and off across a taper or intersection.
        // Fit each edge to the neighbouring contour instead. A straight
        // line, linear pressure ramp and smooth quadratic need no trimming.
        if width < 2.2 {
            return None;
        }
        let weight = gate((width - 2.2) / 1.5)
            * gate((1.15 - slope.abs()) / 0.4)
            * gate((0.115 - bend.abs()) / 0.045)
            * gate((b.peak as f32 - 32.) / 64.);
        let trim = |excess: f32| (excess - 0.035).clamp(0., 0.62) * weight;
        let left = trim(0.5 * width_delta + center);
        let right = trim(0.5 * width_delta - center);
        return (left.max(right) > 0.002).then_some(Treatment::Trim { left, right });
    }
    let observed = b.width * 0.6 + width * 0.4;
    let fitted = if repeated {
        // Convert pressure width to the cross-section of this scan axis.
        (nib / repeats as f32 * (1. + slope * slope).sqrt()).clamp(observed * 0.38, observed * 0.88)
    } else if shoulders {
        b.dense_width
    } else {
        observed * 0.85
    };
    Some(Treatment::Consolidate {
        center: b.center + center.clamp(-1., 1.),
        width: fitted.max(1.25),
    })
}

pub(super) fn analyze(l: &Layer, k: u32, [w, h]: [usize; 2], traces: &Hints<'_>) -> Fit {
    let mut out = Fit {
        reduction: [0; AREA],
        paper: [[0; 3]; AREA],
        uncertain: [false; AREA],
    };
    // A solid tile is wider than any eligible ridge in either direction.
    // Large scans often contain many white tiles. Skip the halo, trace
    // rasterisation and auxiliary buffers for them in both preview and commit.
    let Some(tile) = l.tiles.get(&k) else {
        return out;
    };
    let pixels = tile.as_chunks::<4>().0;
    let first = pixels[0];
    let paper_pixel = |[r, g, b, a]: Rgba| a == 255 && r.min(g).min(b) > 255 - MIN;
    let blank = if paper_pixel(first) {
        pixels.iter().copied().all(paper_pixel)
    } else {
        pixels.iter().all(|px| *px == first)
    };
    if blank {
        return out;
    }
    let cols = w.div_ceil(SIDE);
    let x = k as usize % cols * SIDE;
    let y = k as usize / cols * SIDE;
    let mut alpha = vec![0u8; N * N];
    let mut optical = vec![0u8; N * N];
    let mut neutral = Vec::<Rgb>::new();
    let mut coloured = Vec::<bool>::new();
    let mut paper = false;
    let mut transparent = false;
    // Copy contiguous tile runs. Out-of-canvas samples are left empty.
    for yy in y.saturating_sub(HALO)..(y + SIDE + HALO).min(h) {
        let mut xx = x.saturating_sub(HALO);
        while xx < (x + SIDE + HALO).min(w) {
            let (key, j) = at(cols, xx, yy);
            let run = (SIDE - xx % SIDE).min((x + SIDE + HALO).min(w) - xx);
            if let Some(t) = l.tiles.get(&key) {
                let i = (yy + HALO - y) * N + xx + HALO - x;
                for (u, &[r, g, b, a]) in t.as_chunks::<4>().0[j..j + run].iter().enumerate() {
                    alpha[i + u] = a;
                    if a >= MIN && r.max(g).max(b) - r.min(g).min(b) > 28 {
                        if coloured.is_empty() {
                            coloured.resize(N * N, false);
                        }
                        coloured[i + u] = true;
                    }
                    if a == 255 {
                        optical[i + u] = 255 - if r == g && g == b { r } else { grey([r, g, b]) };
                        paper |= optical[i + u] < MIN;
                        if optical[i + u] >= MIN
                            && r.min(g).min(b) >= 205
                            && r.max(g).max(b) - r.min(g).min(b) <= 24
                        {
                            if neutral.is_empty() {
                                neutral.resize(N * N, [0; 3]);
                            }
                            neutral[i + u] = [r, g, b];
                        }
                    } else {
                        transparent = true;
                    }
                }
            } else {
                transparent = true;
            }
            xx += run;
        }
    }
    if paper && !neutral.is_empty() {
        ignore_isolated_dust(&mut optical, &alpha, &neutral);
    }
    let hits = traces.overlaps(Vec2::new(x as f32 - HALO as f32, y as f32 - HALO as f32));
    // The normal white pass preserves even very pale pencil marks. Retry
    // only the darker ink on off-white paper, requiring locally matching
    // paper on both sides and no saturated colour in the candidate band.
    let tinted = (!neutral.is_empty()).then(|| {
        neutral
            .iter()
            .zip(&optical)
            .map(|(c, d)| if c[0] == 0 { *d } else { 0 })
            .collect::<Vec<_>>()
    });
    for (scan, off_white) in [(false, false), (true, false), (true, true)] {
        if off_white && tinted.is_none() || scan && !off_white && !paper || !scan && !transparent {
            continue;
        }
        let signal = if off_white {
            tinted.as_ref().unwrap()
        } else if scan {
            &optical
        } else {
            &alpha
        };
        // Keep paper and transparent channels separate. The winning
        // adjustment and its own paper colour are always installed together.
        let mut field = SoftField::default();
        for transpose in [false, true] {
            let rows = sections(signal, &alpha, &hits, transpose, scan);
            for v in PAD..PAD + SPAN {
                for &b in &rows[v] {
                    if b.hi <= PAD || b.lo >= PAD + SPAN {
                        continue;
                    }
                    let inside = (HALO..HALO + SIDE).contains(&v);
                    let result = if inside { fit_ridge(&rows, v, b) } else { None };
                    let broad = broad_weight(&rows, v, b);
                    let candidate =
                        b.usable && b.nib == 0. && b.width >= 11. && (42..240).contains(&b.peak);
                    if result.is_none() && !candidate && !(b.uncertain && b.usable) {
                        continue;
                    }
                    let mut stock = if scan { [255; 3] } else { [0; 3] };
                    if (off_white || b.fringe.is_some() || candidate)
                        && !coloured.is_empty()
                        && (b.lo..b.hi).any(|u| coloured[at_axis(u, v, transpose)])
                    {
                        continue;
                    }
                    if off_white {
                        if b.lo < 3 || b.hi + 2 >= N {
                            continue;
                        }
                        let left = at_axis(b.lo - 1, v, transpose);
                        let right = at_axis(b.hi, v, transpose);
                        let a = neutral[left];
                        let z = neutral[right];
                        if a[0] == 0
                            || z[0] == 0
                            || (0..3).any(|c| a[c].abs_diff(z[c]) > 8)
                            || (1..=2).any(|offset| {
                                let l = neutral[at_axis(b.lo - 1 - offset, v, transpose)];
                                let r = neutral[at_axis(b.hi + offset, v, transpose)];
                                (0..3).any(|c| a[c].abs_diff(l[c]) > 6 || z[c].abs_diff(r[c]) > 6)
                            })
                        {
                            continue;
                        }
                        stock = std::array::from_fn(|c| a[c].midpoint(z[c]));
                    }
                    if candidate || b.uncertain {
                        field.record(b, v, transpose, broad, stock);
                    }
                    if !inside || result.is_none() && !b.uncertain {
                        continue;
                    }
                    for u in b.lo.max(HALO)..b.hi.min(HALO + SIDE) {
                        let i = at_axis(u, v, transpose);
                        let j = (i / N - HALO) * SIDE + (i % N - HALO);
                        if let Some(treatment) = result {
                            let reduction =
                                treatment.reduction(b, u, |n| signal[at_axis(n, v, transpose)]);
                            if reduction > out.reduction[j] {
                                out.reduction[j] = reduction;
                                out.paper[j] = stock;
                            }
                        } else {
                            out.uncertain[j] = true;
                        }
                    }
                }
            }
        }
        field.finish(signal, &mut out);
    }
    for (j, r) in out.reduction.iter_mut().enumerate() {
        if *r == 0 {
            continue;
        }
        let signal = if out.paper[j] == [0; 3] {
            &alpha
        } else {
            &optical
        };
        let i = (HALO + j / SIDE) * N + HALO + j % SIDE;
        if out.uncertain[j] || connects_strokes(signal, i, out.paper[j]) {
            out.uncertain[j] = true;
            *r = 0;
        }
    }
    out
}
