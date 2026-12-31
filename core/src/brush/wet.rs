//! Local, distance-based watercolour transport for CSP imports.
//! The reservoir belongs to one arm of one stroke. All samples for a dab
//! are read before its tiles are painted, including when picking up paint
//! deposited earlier in the same stroke.
use super::*;
use glam::{Vec4, vec4};
mod perceptual;

const N: usize = 7;
const CELLS: usize = N * N;
const CENTER: f32 = (N / 2) as f32;
const SPAN: f32 = 0.93;

/// Exact first-order position filter for a linearly moving stylus. Its
/// time constant is independent of the tablet's report rate. Pressure is
/// kept live; without usable timestamps the caller uses the spatial filter.
pub(super) fn smooth(last: Sample, raw: Sample, mut point: Sample, level: f32) -> Sample {
    let time = point.ms.wrapping_sub(raw.ms) as f32;
    let tau = 35. * level.powf(1.25);
    let keep = (-time / tau).exp();
    let lag = (1. - keep) * tau / time;
    point.x += (last.x - raw.x) * keep - (point.x - raw.x) * lag;
    point.y += (last.y - raw.y) * keep - (point.y - raw.y) * lag;
    point
}

#[derive(Default)]
pub(super) struct Load {
    last: Option<[f32; 2]>,
    // Premultiply during pickup so hidden RGB under empty pixels has no weight.
    paint: Box<Reservoir>,
}

struct Reservoir([Vec4; CELLS]);
impl Default for Reservoir {
    fn default() -> Self {
        Self([Vec4::ZERO; CELLS])
    }
}

pub(super) struct Deposit {
    build_density: u8,
    samples: [Vec4; CELLS],
    foreground: Rgb,
    substrate: [Vec4; CELLS],
    amount: f32,
    perceptual: Option<u8>,
    flat: Option<Rgba>,
    unloaded: bool,
    step: f32,
    axes: Option<[f32; 4]>,
}

/// The reservoir travels with a flattened nib. Sample the paper inside
/// the ellipse, then use its inverse transform to deposit those samples.
/// Circular nibs retain the world-space grid and the fast tile path.
#[derive(Clone, Copy)]
pub(super) struct Footprint {
    radius: f32,
    axes: Option<[f32; 4]>,
    method: u8,
    perceptual: Option<u8>,
    fixed_blur: Option<f32>,
    fine: bool,
}
impl Footprint {
    pub(super) fn new(radius: f32, aspect: f32, cs: f32, sn: f32, reflected: bool) -> Self {
        let k = if reflected { -aspect } else { aspect };
        Self {
            radius,
            axes: (aspect != 1.).then(|| [cs, sn, k, k.recip()]),
            method: 1,
            perceptual: None,
            fixed_blur: None,
            fine: false,
        }
    }

    pub(super) fn with_mixer(mut self, settings: (u8, Option<u8>, Option<f32>)) -> Self {
        (self.method, self.perceptual, self.fixed_blur) = settings;
        self
    }
    pub(super) fn with_quality(mut self, fine: bool) -> Self {
        self.fine = fine;
        self
    }
}

impl Load {
    pub(super) fn prepare(
        &mut self,
        p: Sample,
        tip: Footprint,
        rgb: Rgb,
        cfg: CspPaint,
        mut read: impl FnMut(f32, f32) -> Rgba,
    ) -> Deposit {
        let r = tip.radius;
        let distance = self.last.map(|[x, y]| (x - p.x).hypot(y - p.y));
        self.last = Some([p.x, p.y]);
        // E-folding length scales with tip diameter. Pressure-only events
        // change the deposited pigment without flushing the reservoir.
        let retain = if cfg.stretch <= 0. {
            0.
        } else {
            distance.map_or(0., |delta| {
                let span = if tip.method == 2 {
                    cfg.stretch
                } else {
                    cfg.stretch * cfg.stretch
                };
                (-delta / (4. * r * span).max(0.01)).exp()
            })
        };
        let mut lifts = [Vec4::ZERO; CELLS];
        let mut total = Vec4::ZERO;
        let absolute_blur = tip.fixed_blur.map(|unit| 100. * cfg.bleed * unit);
        let mut pickup = |x: f32, y: f32| {
            let [red, green, blue, alpha] = read(p.x + x, p.y + y);
            let a = alpha as f32 / 255.;
            vec4(red as f32, green as f32, blue as f32, 1.) * a
        };
        for (i, lift) in lifts.iter_mut().enumerate() {
            let u = (i % N) as f32 - CENTER;
            let v = (i / N) as f32 - CENTER;
            let scale = SPAN * r / u.hypot(v).max(CENTER);
            let (x, y) = if let Some([cs, sn, k, _]) = tip.axes {
                (cs * u - sn * v * k, sn * u + cs * v * k)
            } else {
                (u, v)
            };
            *lift = pickup(scale * x, scale * y);
            if tip.fine {
                let step = (r * 0.09).clamp(0.25, 3.);
                let mut sum = *lift * 2.;
                for (du, dv) in [(step, 0.), (-step, 0.), (0., step), (0., -step)] {
                    let (a, b) = (u * scale + du, v * scale + dv);
                    let clip = (SPAN * r / a.hypot(b).max(SPAN * r)).min(1.);
                    let (sx, sy) = if let Some([cs, sn, k, _]) = tip.axes {
                        (cs * a - sn * b * k, sn * a + cs * b * k)
                    } else { (a, b) };
                    sum += pickup(sx * clip, sy * clip);
                }
                *lift = sum / 6.;
            }
            // A fixed running-colour width is in canvas units. Sample
            // nearby paint at that distance without leaving the nib.
            if let Some(width) = absolute_blur.filter(|v| *v > 0.) {
                let mut around = Vec4::ZERO;
                for (du, dv) in [(width, 0.), (-width, 0.), (0., width), (0., -width)] {
                    let (a, b) = (u * scale + du, v * scale + dv);
                    let clip = (SPAN * r / a.hypot(b).max(SPAN * r)).min(1.);
                    let (sx, sy) = if let Some([cs, sn, k, _]) = tip.axes {
                        (cs * a - sn * b * k, sn * a + cs * b * k)
                    } else {
                        (a, b)
                    };
                    around += pickup(sx * clip, sy * clip);
                }
                *lift = perceptual::carry(*lift, around * 0.25, 0.5, tip.perceptual);
            }
            total += *lift;
        }
        let avg = total / CELLS as f32;
        // Diffuse the samples, not the whole canvas. The short-range part
        // softens local edges before the long-range colour exchange.
        let blur = if absolute_blur.is_some() {
            0.
        } else {
            cfg.bleed.sqrt()
        };
        let pigment = vec4(rgb[0] as f32, rgb[1] as f32, rgb[2] as f32, 0.);
        let mut samples = [Vec4::ZERO; CELLS];
        let mut same = true;
        let unloaded = cfg.amount == 0.;
        // Smear has no paint-density slider in CSP. The previous editor
        // value must not unexpectedly make a smear disappear.
        let density = if tip.method == 2 {
            cfg.amount
        } else {
            cfg.density
        };
        for i in 0..CELLS {
            // Blend exchanges paint across the footprint. Running colour
            // keeps the pickups local unless blur is requested. Smear
            // preserves the spatial distribution over a longer drag.
            let mut local = if tip.method == 0 {
                perceptual::carry(lifts[i], avg, 0.5, tip.perceptual)
            } else {
                lifts[i]
            };
            if blur > 0. {
                let left = i - usize::from(i % N != 0);
                let right = i + usize::from(i % N != N - 1);
                let up = if i >= N { i - N } else { i };
                let down = if i + N < CELLS { i + N } else { i };
                let nearby = (lifts[left] + lifts[right] + lifts[up] + lifts[down]) * 0.25;
                local = perceptual::carry(local, nearby.lerp(avg, blur), blur, tip.perceptual);
            }
            let wet = perceptual::carry(local, self.paint.0[i], retain, tip.perceptual);
            self.paint.0[i] = wet;
            // Blend chroma independently of the amount of alpha deposited.
            // On empty paper a low paint amount must never introduce black.
            let a = wet.w.clamp(0., 1.);
            let mut output = if unloaded {
                // Keep the picked-up colour premultiplied through the
                // interpolation of neighbouring cells. Empty cells must
                // not dilute a coloured edge with black.
                wet
            } else {
                loaded(pigment, wet, cfg.amount, tip.perceptual)
            };
            output.w = 255.
                * if unloaded {
                    a
                } else {
                    density + (1. - density) * a
                };
            samples[i] = output;
            same &= output == samples[0];
        }
        Deposit {
            build_density: 0,
            foreground: rgb,
            substrate: self.paint.0,
            amount: cfg.amount,
            perceptual: tip.perceptual,
            flat: same.then(|| rgba(samples[0], unloaded)),
            unloaded,
            samples,
            step: CENTER / (r * SPAN),
            axes: tip.axes,
        }
    }
}

#[inline]
fn loaded(pigment: Vec4, wet: Vec4, amount: f32, perceptual: Option<u8>) -> Vec4 {
    let a = wet.w.clamp(0., 1.);
    if let Some(level) = perceptual
        && a > 1e-6
    {
        return perceptual::mix(
            pigment.truncate(),
            wet.truncate() / a,
            a * (1. - amount),
            level,
        )
        .extend(0.);
    }
    pigment + (wet - pigment * a) * (1. - amount)
}

#[inline]
fn rgba(mut c: Vec4, unloaded: bool) -> Rgba {
    if unloaded {
        let alpha = c.w;
        if alpha < 0.5 {
            return [0; 4];
        }
        c *= 255. / alpha;
        c.w = alpha;
    }
    (c + Vec4::splat(0.5)).to_array().map(|x| x as u8)
}

impl Deposit {
    pub(super) fn with_build_up(mut self, enabled: bool, density: f32) -> Self {
        if enabled && !self.unloaded {
            self.build_density = (255. * density).round() as u8;
        }
        self
    }
    #[inline]
    fn axis(&self, d: f32) -> (usize, f32) {
        let x = (d * self.step + CENTER).clamp(0., (N - 1) as f32);
        let i = (x as usize).min(N - 2);
        (i, x - i as f32)
    }
    #[inline]
    fn color(&self, dx: f32, dy: f32) -> Rgba {
        if let Some(flat) = self.flat {
            return flat;
        }
        self.sampled_color(dx, dy, None)
    }
    #[inline]
    fn sampled_color(&self, dx: f32, dy: f32, tint: Option<Rgb>) -> Rgba {
        let (u, v) = if let Some([cs, sn, _, inverse]) = self.axes {
            (cs * dx + sn * dy, (cs * dy - sn * dx) * inverse)
        } else {
            (dx, dy)
        };
        let (x, fx) = self.axis(u);
        let (y, fy) = self.axis(v);
        let i = y * N + x;
        let s = &self.samples;
        let mut c = s[i]
            .lerp(s[i + N], fy)
            .lerp(s[i + 1].lerp(s[i + N + 1], fy), fx);
        if let Some(tint) = tint {
            // Substitute only the foreground term. The picked-up paint
            // keeps its own hue and alpha even on a multicolour brush tip.
            let w = &self.substrate;
            let under = w[i]
                .lerp(w[i + N], fy)
                .lerp(w[i + 1].lerp(w[i + N + 1], fy), fx);
            let pigment = vec4(tint[0] as f32, tint[1] as f32, tint[2] as f32, 0.);
            let mut replaced = loaded(pigment, under, self.amount, self.perceptual);
            replaced.w = c.w;
            c = replaced;
        }
        rgba(c, self.unloaded)
    }
    #[inline]
    pub(super) fn apply_with_rgb(
        &self,
        dst: &mut [u8],
        dx: f32,
        dy: f32,
        coverage: u8,
        lock: bool,
        tint: Option<Rgb>,
    ) {
        if coverage == 0 {
            return;
        }
        if tint.is_none() || tint == Some(self.foreground) || self.unloaded {
            self.apply(dst, dx, dy, coverage, lock);
        } else {
            self.put(dst, self.sampled_color(dx, dy, tint), coverage, lock);
        }
    }
    #[inline]
    pub(super) fn apply(&self, dst: &mut [u8], dx: f32, dy: f32, coverage: u8, lock: bool) {
        if coverage == 0 {
            return;
        }
        let value = self.color(dx, dy);
        self.put(dst, value, coverage, lock);
    }
    #[inline]
    fn put(&self, dst: &mut [u8], mut value: Rgba, coverage: u8, lock: bool) {
        if value[3] == 0 {
            return;
        }
        let old = dst[3];
        // Wet pigment can recolour existing ink without erasing its opacity.
        // Loaded paint fills a fraction of the remaining transparency.
        // Use the greater of local deposition and transported pigment.
        value[3] = if lock { old } else { (old + mul(255 - old, self.build_density)).max(value[3]) };
        if value[3] == 0 {
            return;
        }
        if coverage == 255 {
            dst.copy_from_slice(&value);
            return;
        }
        let alpha = mix(old, value[3], coverage);
        if alpha == 0 {
            return;
        }
        let f = if old == value[3] {
            coverage
        } else if old == 0 {
            255
        } else {
            let n = value[3] as u32 * coverage as u32;
            let sum = n + old as u32 * (255 - coverage as u32);
            ((n * 255 + sum / 2) / sum) as u8
        };
        for i in 0..3 {
            dst[i] = mix(dst[i], value[i], f)
        }
        dst[3] = alpha;
    }

    /// Same coverage and rounding as the general path, split into independent
    /// tiles by the existing brush worker pool. Only for plain round tips.
    pub(super) fn tile(&self, dab: &crate::parallel::RoundDab, buf: &mut [u8], x: usize, y: usize) {
        let outer = dab.radius + 0.5;
        let feather = (dab.radius * (1. - dab.hardness)).max(0.5);
        let [x0, y0, x1, y1] = dab.bounds;
        let limit = outer * outer;
        for v in y.max(y0)..(y + SIDE).min(y1) {
            let dy = v as f32 + 0.5 - dab.py;
            if dy * dy >= limit {
                continue;
            }
            let (vertical, fraction) = self.axis(dy);
            let slice = vertical * N;
            let row: [Vec4; N] = std::array::from_fn(|i| {
                self.samples[slice + i].lerp(self.samples[slice + N + i], fraction)
            });
            let dx0 = x.max(x0);
            let dx1 = (x + SIDE).min(x1);
            let mut start = dx0;
            let mut end = dx1;
            let run = (limit - dy * dy).sqrt();
            start = start.max((dab.px - run - 0.5).ceil() as usize);
            end = end.min((dab.px + run + 0.5).ceil() as usize);
            if start >= end {
                continue;
            }
            let ix = ((v - y) * SIDE + start - x) * 4;
            let pixels = buf[ix..ix + (end - start) * 4].as_chunks_mut::<4>().0;
            let inner = (outer - 1.).max(0.);
            let full = dab.hardness == 1. && dab.peak >= 254.5;
            for (pos, dst) in pixels.iter_mut().enumerate() {
                let dx = (start + pos) as f32 + 0.5 - dab.px;
                let d2 = dx * dx + dy * dy;
                if d2 >= limit {
                    continue;
                }
                let a = if full && d2 <= inner * inner {
                    255
                } else {
                    let dist = outer - d2.sqrt();
                    let mut f = dab.peak * dist.min(1.);
                    if dab.hardness < 1. {
                        let t = (dist / feather).min(1.);
                        f *= t * t * (3. - 2. * t)
                    }
                    f.round() as u8
                };
                if a == 0 {
                    continue;
                }
                let color = if let Some(flat) = self.flat {
                    flat
                } else {
                    let (j, t) = self.axis(dx);
                    rgba(row[j].lerp(row[j + 1], t), self.unloaded)
                };
                self.put(dst, color, a, false);
            }
        }
    }
}
