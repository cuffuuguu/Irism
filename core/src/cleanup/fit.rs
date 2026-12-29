//! A bounded, rotation-symmetric local fit. Scan both axes, follow a single
//! ridge through nine cross sections and solve the least-squares quadratic.
//! Never bridge a transparent gap, shift a stroke into blank space or connect
//! two nearby ridges. Stored traces contribute evidence only, never geometry.
use super::*;
use glam::Vec2;

pub(super) const HALO: usize = 44;
const N: usize = SIDE + 2 * HALO;
const MIN: u8 = 9;
const MAX_BAND: usize = 26;
#[derive(Clone, Copy, Default)]
struct Support {
    count: u16,
    diameter: f32,
}
pub(super) struct Fit {
    pub reduction: [u8; AREA],
    pub scan: [bool; AREA],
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
    nib: f32,
    dense_width: f32,
    uncertain: bool,
    usable: bool,
}
#[inline]
fn at_axis(u: usize, v: usize, transpose: bool) -> usize {
    if transpose { u * N + v } else { v * N + u }
}
fn sections(
    signal: &[u8],
    alpha: &[u8],
    hits: &[Support],
    transpose: bool,
    scan: bool,
) -> Vec<Vec<Band>> {
    let mut rows = vec![Vec::new(); HALO - 4];
    rows.reserve(SIDE + 8);
    for v in HALO - 4..HALO + SIDE + 4 {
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
                moment += a as u32 * u as u32;
                if !hits.is_empty() {
                    let candidate = hits[at_axis(u, v, transpose)];
                    if candidate.count > support.count {
                        support = candidate;
                    }
                }
                u += 1;
            }
            let hi = u;
            let center = moment as f32 / mass as f32;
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
            // A partial earlier pass can leave two faint shoulders around a
            // dark core. Require two samples on *both* sides and a distinct
            // step, so ordinary antialiased edges and soft ramps survive.
            let mut dense_width = 0.;
            if usable && hi - lo >= 6 && peak >= 120 {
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
                }
            }
            row.push(Band {
                lo,
                hi,
                center,
                width,
                dense_width,
                peak,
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

/// Least-squares projection on 1, t and t² for t = -4..4. The centre is
/// the Savitzky–Golay estimate. Pressure taper follows the observed width.
fn fit_ridge(rows: &[Vec<Band>], v: usize, b: Band) -> Option<(f32, f32)> {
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
    let mut repeats = 0;
    let mut nib = 0.;
    for (i, q) in window.iter().enumerate() {
        let t = i as f32 - 4.;
        let c = q.center - b.center;
        center += c * (59. - 5. * t * t) / 231.;
        slope += c * t / 60.;
        bend += c * (t * t - 20. / 3.) / 308.;
        width += q.width / 9.;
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
    if residual > 6. || b.width < width * 0.55 || b.width > width * 1.55 {
        return None;
    }
    // A regular, isolated contour is already a finished line. Consolidate
    // strongly only with evidence of three independent overlapping passes.
    let repeated = repeats >= 5;
    let shoulders = b.dense_width > 0. && window.iter().filter(|q| q.dense_width > 0.).count() >= 6;
    if !repeated && !shoulders && (width < 2.2 || residual < 0.32 && roughness < 3.) {
        return None;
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
    Some((b.center + center.clamp(-1., 1.), fitted.max(1.25)))
}

pub(super) fn analyze(l: &Layer, k: u32, [w, h]: [usize; 2], traces: &Hints<'_>) -> Fit {
    let mut out = Fit {
        reduction: [0; AREA],
        scan: [false; AREA],
        uncertain: [false; AREA],
    };
    let cols = w.div_ceil(SIDE);
    let x = k as usize % cols * SIDE;
    let y = k as usize / cols * SIDE;
    let mut alpha = vec![0u8; N * N];
    let mut optical = vec![0u8; N * N];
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
                    if a == 255 {
                        optical[i + u] = 255 - grey([r, g, b]);
                        paper |= optical[i + u] < MIN;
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
    let hits = traces.overlaps(Vec2::new(x as f32 - HALO as f32, y as f32 - HALO as f32));
    for scan in [false, true] {
        if scan && !paper
            || !scan
                && !transparent
                && x >= HALO
                && y >= HALO
                && x + SIDE + HALO <= w
                && y + SIDE + HALO <= h
        {
            continue;
        }
        let signal = if scan { &optical } else { &alpha };
        for transpose in [false, true] {
            let rows = sections(signal, &alpha, &hits, transpose, scan);
            for v in HALO..HALO + SIDE {
                for &b in &rows[v] {
                    if b.hi <= HALO || b.lo >= HALO + SIDE {
                        continue;
                    }
                    let result = fit_ridge(&rows, v, b);
                    if result.is_none() && !(b.uncertain && b.usable) {
                        continue;
                    }
                    for u in b.lo.max(HALO)..b.hi.min(HALO + SIDE) {
                        let i = at_axis(u, v, transpose);
                        let j = (i / N - HALO) * SIDE + (i % N - HALO);
                        if let Some((center, width)) = result {
                            let dist = (u as f32 - center).abs();
                            let target = ((0.5 + width * 0.5 - dist).clamp(0., 1.) * b.peak as f32)
                                .round() as u8;
                            let reduction = ((signal[i].saturating_sub(target) as u32 * 255)
                                / signal[i] as u32)
                                as u8;
                            if reduction > out.reduction[j] {
                                out.reduction[j] = reduction;
                                out.scan[j] = scan;
                            }
                        } else {
                            out.uncertain[j] = true;
                        }
                    }
                }
            }
        }
    }
    for (r, &uncertain) in out.reduction.iter_mut().zip(&out.uncertain) {
        if uncertain {
            *r = 0;
        }
    }
    out
}
