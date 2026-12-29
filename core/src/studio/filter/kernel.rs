//! Sparse tiles with a dense table of *references* for constant-time sampling.
//! Kernels read through tile edges. Mixing, blur and resampling are all done
//! with premultiplied coverage, then stored as straight-alpha RGBA.
use super::*;
use glam::Vec4;
use rayon::prelude::*;
use std::{
    f32::consts::{PI, TAU},
    sync::atomic::Ordering,
};

static EMPTY: [Rgba; AREA] = [[0; 4]; AREA];

struct Grid<'a> {
    tiles: Vec<&'a [Rgba]>,
    cols: usize,
    w: usize,
    h: usize,
}

impl<'a> Grid<'a> {
    fn new(d: &'a Snapshot) -> Self {
        let mut tiles = vec![EMPTY.as_slice(); d.span()];
        for (&key, tile) in d.layers[d.active].tiles.iter() {
            tiles[key as usize] = tile.as_chunks::<4>().0;
        }
        Self {
            tiles,
            cols: d.cols(),
            w: d.w,
            h: d.h,
        }
    }
    #[inline]
    fn get(&self, x: usize, y: usize) -> Rgba {
        let (k, j) = at(self.cols, x, y);
        self.tiles[k as usize][j]
    }
    #[inline]
    fn edge(&self, x: i32, y: i32) -> Rgba {
        self.get(
            x.clamp(0, self.w as i32 - 1) as usize,
            y.clamp(0, self.h as i32 - 1) as usize,
        )
    }
    #[inline]
    fn sample(&self, x: f32, y: f32, extend: bool) -> Vec4 {
        let x0 = x.floor() as i32;
        let y0 = y.floor() as i32;
        let u = x - x0 as f32;
        let v = y - y0 as f32;
        let read = |x: i32, y: i32| {
            if !extend && (x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32) {
                Vec4::ZERO
            } else {
                premul(self.edge(x, y))
            }
        };
        let row = |j| {
            if u == 0. {
                read(x0, j)
            } else {
                read(x0, j).lerp(read(x0 + 1, j), u)
            }
        };
        if v == 0. {
            row(y0)
        } else {
            row(y0).lerp(row(y0 + 1), v)
        }
    }
    fn average(&self, x: usize, y: usize, n: usize) -> Rgba {
        let mut s = [0u32; 4];
        let w = n.min(self.w - x);
        let h = n.min(self.h - y);
        for j in y..y + h {
            for i in x..x + w {
                let p = self.get(i, j);
                for c in 0..3 {
                    s[c] += u32::from(p[c]) * u32::from(p[3]);
                }
                s[3] += u32::from(p[3]);
            }
        }
        let count = (w * h) as u32;
        let a = ((s[3] + count / 2) / count) as u8;
        if a == 0 {
            return [0; 4];
        }
        let rgb = |j: usize| ((s[j] + s[3] / 2) / s[3]) as u8;
        [rgb(0), rgb(1), rgb(2), a]
    }
}

#[inline]
fn premul([r, g, b, a]: Rgba) -> Vec4 {
    Vec4::new(r as f32, g as f32, b as f32, 1.) * a as f32
}
#[inline]
fn straight(sum: Vec4, weight: f32) -> Rgba {
    let a = (sum.w / weight).round() as u8;
    if a == 0 {
        return [0; 4];
    }
    let rgb = (sum / sum.w).round();
    [rgb.x as u8, rgb.y as u8, rgb.z as u8, a]
}

fn blend(p: Rgba, mut q: Rgba, mask: u8, strength: i32, lock: bool) -> Rgba {
    if lock {
        if p[3] == 0 || q[3] == 0 {
            return p;
        }
        q[3] = p[3];
    }
    let v = u32::from(mask) * strength as u32;
    const ONE: u32 = 25500;
    if v == ONE {
        return q;
    }
    let a = u32::from(p[3]) * (ONE - v);
    let b = u32::from(q[3]) * v;
    let alpha = ((a + b + ONE / 2) / ONE) as u8;
    if alpha == 0 {
        return [0; 4];
    }
    let ch = |i: usize| ((u32::from(p[i]) * a + u32::from(q[i]) * b + (a + b) / 2) / (a + b)) as u8;
    [ch(0), ch(1), ch(2), alpha]
}

// A deterministic, approximately bell-shaped noise field. Coordinates refer
// to the canvas so changing a selection never moves or re-rolls the grain.
fn grain(x: i32, y: i32) -> f32 {
    let mut v =
        (x as u32).wrapping_mul(0x9e3779b9) ^ (y as u32).wrapping_mul(0x85ebca6b) ^ 0xa511e9b3;
    v = (v ^ (v >> 16)).wrapping_mul(0x7feb352d);
    v = (v ^ (v >> 15)).wrapping_mul(0x846ca68b);
    v ^= v >> 16;
    let [a, b, c, _] = v.to_le_bytes();
    (a as f32 + b as f32 + c as f32 - 382.5) / 255.
}

// Invert the area of a disk clipped by a unit square. Overlapping dots merge
// continuously at high densities and average ink follows the source tone.
fn dot_radius(i: usize) -> f32 {
    let ink = 1. - i as f32 / 255.;
    if ink <= PI * 0.25 {
        return (ink / PI).sqrt();
    }
    let (mut lo, mut hi) = (0.5_f32, 0.5_f32.sqrt());
    for _ in 0..13 {
        let r = (lo + hi) * 0.5;
        let segment = r * r * (0.5 / r).acos() - 0.5 * (r * r - 0.25).sqrt();
        if PI * r * r - 4. * segment < ink {
            lo = r
        } else {
            hi = r
        }
    }
    (lo + hi) * 0.5
}

struct Kernel<'a> {
    job: &'a FilterJob,
    grid: Grid<'a>,
    s: f32,
    c: f32,
    cx: f32,
    cy: f32,
    radius: f32,
    taps: Vec<(i32, i32, f32)>,
    weights: Vec<f32>,
    dots: [f32; 256],
}

impl<'a> Kernel<'a> {
    fn new(job: &'a FilterJob) -> Self {
        let [a, b, c, _] = job.values;
        let [l, t, r, bot] = job
            .selection
            .as_ref()
            .map_or([0, 0, job.source.w, job.source.h], Selection::bounds);
        let cx = (l + r - 1) as f32 * 0.5;
        let cy = (t + bot - 1) as f32 * 0.5;
        let radius = (r - l).min(bot - t) as f32 * 0.005 * b as f32;
        let rotation = match job.effect {
            Wave => c,
            Swirl => a,
            _ => b,
        };
        let (s, c) = (rotation as f32).to_radians().sin_cos();
        let mut taps = vec![];
        let mut weights = vec![];
        if job.effect == Surface {
            for y in -a..=a {
                for x in -a..=a {
                    let d = x * x + y * y;
                    if d <= a * a {
                        taps.push((x, y, (-1.5 * d as f32 / (a * a) as f32).exp()));
                    }
                }
            }
        }
        if matches!(job.effect, Sharpen | Unsharp) {
            let r = if job.effect == Sharpen { 1 } else { a };
            let sigma = (r as f32 * 0.5).max(0.85);
            for k in -r..=r {
                weights.push((-0.5 * (k as f32 / sigma).powi(2)).exp());
            }
        }
        let dots = if job.effect == Dots {
            std::array::from_fn(dot_radius)
        } else {
            [0.; 256]
        };
        Self {
            job,
            grid: Grid::new(&job.source),
            s,
            c,
            cx,
            cy,
            radius,
            taps,
            weights,
            dots,
        }
    }

    // Separable Gaussian for the detail signal. The scratch rows include
    // a halo above and below this tile, never a second canvas-sized bitmap.
    fn rows(&self, [x0, y0, x1, y1]: [usize; 4]) -> Vec<Vec4> {
        if self.weights.is_empty() {
            return vec![];
        }
        let r = (self.weights.len() / 2) as i32;
        let mut tmp = Vec::with_capacity((x1 - x0) * (y1 - y0 + 2 * r as usize));
        for y in y0 as i32 - r..y1 as i32 + r {
            for x in x0..x1 {
                let mut row = Vec4::ZERO;
                for (i, &w) in self.weights.iter().enumerate() {
                    row += premul(self.grid.edge(x as i32 + i as i32 - r, y)) * w;
                }
                tmp.push(row);
            }
        }
        tmp
    }

    fn sharpen(&self, p: Rgba, tmp: &[Vec4], stride: usize) -> Rgba {
        let mut soft = Vec4::ZERO;
        for (i, &w) in self.weights.iter().enumerate() {
            soft += tmp[i * stride] * w;
        }
        let [a, b, c, _] = self.job.values;
        let amount = if self.job.effect == Sharpen { a } else { b } as f32 * 0.01;
        let mut out = p;
        for k in 0..3 {
            let diff = p[k] as f32 - soft[k] / soft.w;
            if diff.abs() >= c as f32 {
                out[k] = (p[k] as f32 + diff * amount).round() as u8;
            }
        }
        out
    }

    fn pixel(&self, x: i32, y: i32, p: Rgba) -> Rgba {
        let [a, b, _, _] = self.job.values;
        let (u, v) = (x as f32, y as f32);
        let rgb = [p[0], p[1], p[2]];
        let mono = |f: f32| [f.round() as u8; 3];
        let map = |f: &dyn Fn(usize, f32) -> f32| {
            std::array::from_fn(|k| f(k, rgb[k] as f32).round() as u8)
        };
        let g = &self.grid;
        let new = match self.job.effect {
            Posterize => {
                let levels = (a - 1) as f32;
                rgb.map(|z| ((z as f32 * levels / 255.).round() * 255. / levels).round() as u8)
            }
            WhiteAlpha => {
                // Unmatte a scan, preserving coloured ink and antialiased
                // edges when recomposited over the original paper.
                let white = a as u32;
                let floor = u32::from(rgb[0].min(rgb[1]).min(rgb[2])).min(white);
                let range = white - floor;
                let alpha = ((u32::from(p[3]) * range + white / 2) / white) as u8;
                if alpha == 0 {
                    return [0; 4];
                }
                let [r, g, b] = rgb.map(|ch| {
                    (((u32::from(ch).min(white) - floor) * 255 + range / 2) / range) as u8
                });
                return [r, g, b, alpha];
            }
            Duotone => {
                let l = grey(rgb) as f32 / 255.;
                let mid = a as f32 * 0.01;
                let f = if l < mid {
                    l / mid * 0.5
                } else {
                    0.5 + 0.5 * (l - mid) / (1. - mid)
                };
                map(&|k, _| self.job.fg[k] as f32 * (1. - f) + self.job.bg[k] as f32 * f)
            }
            Silver => mono(
                127.5
                    + (grey(rgb) as f32 - 127.5) * (1. + a as f32 * 0.01)
                    + grain(x, y) * b as f32,
            ),
            Faded => {
                let t = a as f32 * 0.01;
                let noise = grain(x, y) * b as f32;
                let l = grey(rgb) as f32;
                map(&|k, z| z * (1. - 0.60 * t) + (0.24 * l + [56., 48., 42.][k]) * t + noise)
            }
            SplitTone => {
                let l = grey(rgb) as f32 / 255.;
                let cold = (1. - l) * a as f32;
                let warm = l * b as f32;
                map(&|k, z| z + cold * [-0.20, 0.11, 0.36][k] + warm * [0.32, 0.10, -0.23][k])
            }
            Dots => {
                let l = grey(rgb);
                if l == 0 || l == 255 {
                    [l; 3]
                } else {
                    let pitch = a as f32;
                    let dx =
                        (u * self.c + v * self.s + 0.5 * pitch).rem_euclid(pitch) - 0.5 * pitch;
                    let dy =
                        (v * self.c - u * self.s + 0.5 * pitch).rem_euclid(pitch) - 0.5 * pitch;
                    let dist = (dx * dx + dy * dy).sqrt() - self.dots[l as usize] * pitch;
                    mono(255. * (dist + 0.5).clamp(0., 1.))
                }
            }
            Contour => {
                let l = |i, j| {
                    let [r, g, b, a] = g.edge(x + i, y + j);
                    mul(grey([r, g, b]), a) as f32 + (255 - a) as f32
                };
                let (tl, tr, bl, br) = (l(-1, -1), l(1, -1), l(-1, 1), l(1, 1));
                let dx = 3. * (tr + br - tl - bl) + 10. * (l(1, 0) - l(-1, 0));
                let dy = 3. * (bl + br - tl - tr) + 10. * (l(0, 1) - l(0, -1));
                mono(255. - (dx * dx + dy * dy).sqrt() * a as f32 / 1600.)
            }
            Grain => {
                let d = grain(x / b, y / b) * a as f32;
                map(&|_, z| z + d)
            }
            Canvas => {
                let f = TAU / a as f32;
                let horizontal = (f * v).sin();
                let vertical = (f * u).sin();
                let weave = (f * u * 0.5).cos() * (f * v * 0.5).cos();
                let d = (horizontal * (1. + weave) + vertical * (1. - weave)) * b as f32 * 0.35;
                map(&|_, z| z + d)
            }
            Chroma => {
                let dx = self.c * a as f32;
                let dy = self.s * a as f32;
                let red = g.sample(u - dx, v - dy, true);
                let blue = g.sample(u + dx, v + dy, true);
                // Reconstruct the three channels against neutral white and
                // recover straight colour at the union of their coverages.
                let alpha = red.w.max(blue.w).max(p[3] as f32);
                if alpha < 0.5 {
                    return [0; 4];
                }
                let channel =
                    |value: f32, cover: f32| (255. - (255. * cover - value) / alpha).round() as u8;
                return [
                    channel(red.x, red.w),
                    channel(p[1] as f32 * p[3] as f32, p[3] as f32),
                    channel(blue.z, blue.w),
                    alpha.round() as u8,
                ];
            }
            Surface => {
                let mut sum = Vec4::ZERO;
                let scale = 1. / (3 * b * b) as f32;
                for &(dx, dy, space) in &self.taps {
                    let q = g.edge(x + dx, y + dy);
                    let mut d = 0;
                    for k in 0..3 {
                        let z = i32::from(p[k]) - i32::from(q[k]);
                        d += z * z;
                    }
                    let t = 1. + d as f32 * scale;
                    sum += premul(q) * (space / (t * t));
                }
                map(&|k, _| sum[k] / sum.w)
            }
            Motion => {
                let mut sum = Vec4::ZERO;
                for i in 0..=a {
                    let t = i as f32 - a as f32 * 0.5;
                    sum += g.sample(u + self.c * t, v + self.s * t, true);
                }
                return straight(sum, (a + 1) as f32);
            }
            Wave => {
                let displacement = a as f32 * ((v * self.c - u * self.s) * (TAU / b as f32)).sin();
                return straight(
                    g.sample(u - self.c * displacement, v - self.s * displacement, false),
                    1.,
                );
            }
            Swirl => {
                let (dx, dy) = (u - self.cx, v - self.cy);
                let dist = (dx * dx + dy * dy).sqrt() / self.radius;
                if dist >= 1. {
                    return p;
                }
                let (sn, cs) = (-(a as f32).to_radians() * (1. - dist).powi(2)).sin_cos();
                return straight(
                    g.sample(
                        self.cx + dx * cs - dy * sn,
                        self.cy + dx * sn + dy * cs,
                        false,
                    ),
                    1.,
                );
            }
            Mosaic | Sharpen | Unsharp => unreachable!(),
        };
        [new[0], new[1], new[2], p[3]]
    }

    fn tile(&self, k: usize, rect: [usize; 4], lock: bool) -> Option<(u32, Tile)> {
        let [x0, y0, x1, y1] = rect;
        let original = self.grid.tiles[k];
        let mut out = None;
        let rows = self.rows(rect);
        let block = self.job.values[0] as usize;
        let mut blocks = vec![];
        let stride = if self.job.effect == Mosaic {
            for y in (y0 / block..y1.div_ceil(block)).map(|n| n * block) {
                for x in (x0 / block..x1.div_ceil(block)).map(|n| n * block) {
                    blocks.push(self.grid.average(x, y, block));
                }
            }
            x1.div_ceil(block) - x0 / block
        } else {
            0
        };
        for y in y0..y1 {
            for x in x0..x1 {
                let j = y % SIDE * SIDE + x % SIDE;
                let p = original[j];
                if p[3] == 0 && (lock || !self.spreads()) {
                    continue;
                }
                let mask = self.job.selection.as_ref().map_or(255, |s| s.sample(x, y));
                if mask == 0 {
                    continue;
                }
                let filtered = match self.job.effect {
                    Mosaic => blocks[(y / block - y0 / block) * stride + x / block - x0 / block],
                    Unsharp | Sharpen => {
                        self.sharpen(p, &rows[(y - y0) * (x1 - x0) + x - x0..], x1 - x0)
                    }
                    _ => self.pixel(x as i32, y as i32, p),
                };
                let q = blend(p, filtered, mask, self.job.values[3], lock);
                if q != p {
                    let data = out.get_or_insert_with(|| original.as_flattened().to_vec());
                    data[j * 4..j * 4 + 4].copy_from_slice(&q);
                }
            }
        }
        out.map(|data| (k as u32, Arc::new(data)))
    }

    fn spreads(&self) -> bool {
        matches!(self.job.effect, Mosaic | Wave | Swirl | Chroma | Motion)
    }

    fn touches(&self, rect: [usize; 4], lock: bool) -> bool {
        let [x, y, r, b] = rect;
        let g = &self.grid;
        let populated =
            |i: usize, j: usize| !std::ptr::eq(g.tiles[j * g.cols + i], EMPTY.as_slice());
        if populated(x / SIDE, y / SIDE) {
            return true;
        }
        if lock || !self.spreads() {
            return false;
        }
        if self.job.effect == Swirl {
            return x as f32 <= self.cx + self.radius
                && r as f32 >= self.cx - self.radius
                && y as f32 <= self.cy + self.radius
                && b as f32 >= self.cy - self.radius;
        }
        let d = self.job.values[0] as usize + 1;
        (y.saturating_sub(d) / SIDE..(b + d).min(g.h).div_ceil(SIDE)).any(|j| {
            (x.saturating_sub(d) / SIDE..(r + d).min(g.w).div_ceil(SIDE)).any(|i| populated(i, j))
        })
    }
}

pub(super) fn render(job: &FilterJob, cancelled: &AtomicBool) -> Option<Ink> {
    if job.values[3] == 0 || cancelled.load(Ordering::Relaxed) {
        return None;
    }
    let d = &job.source;
    let layer = &d.layers[d.active];
    let filter = Kernel::new(job);
    let [l, t, r, b] = job
        .selection
        .as_ref()
        .map_or([0, 0, d.w, d.h], Selection::bounds);
    let mut tasks = vec![];
    for y in t / SIDE..b.div_ceil(SIDE) {
        for x in l / SIDE..r.div_ceil(SIDE) {
            let rect = [
                l.max(x * SIDE),
                t.max(y * SIDE),
                r.min((x + 1) * SIDE),
                b.min((y + 1) * SIDE),
            ];
            if filter.touches(rect, layer.alpha_lock) {
                tasks.push((y * d.cols() + x, rect));
            }
        }
    }
    let work = |(k, rect)| {
        if cancelled.load(Ordering::Relaxed) {
            None
        } else {
            filter.tile(k, rect, layer.alpha_lock)
        }
    };
    let changes: Vec<_> = if tasks.len() >= 8
        && let Some(pool) = crate::parallel::workers()
    {
        pool.install(|| tasks.into_par_iter().filter_map(work).collect())
    } else {
        tasks.into_iter().filter_map(work).collect()
    };
    if changes.is_empty() || cancelled.load(Ordering::Relaxed) {
        return None;
    }
    let mut out = layer.tiles.clone();
    for (k, tile) in changes {
        out.insert(k, tile);
        out.compact(k, 0);
    }
    (d.total_tiles() - layer.tiles.len() + out.len() <= MAX_TILES).then_some(out)
}
