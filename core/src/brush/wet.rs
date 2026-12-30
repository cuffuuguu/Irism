//! Local, distance-based watercolour transport for CSP imports.
//! The reservoir belongs to one arm of one stroke. Its inputs are read from
//! the immutable layer baseline, never from freshly stamped pixels. This
//! avoids feedback that depends on tile order, packet rate or stamp spacing.
use super::*;
use glam::{Vec4, vec4};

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
    samples: [Vec4; CELLS],
    flat: Option<Rgba>,
    step: f32,
}

impl Load {
    pub(super) fn prepare(
        &mut self,
        p: Sample,
        r: f32,
        rgb: Rgb,
        cfg: CspPaint,
        mut read: impl FnMut(f32, f32) -> Rgba,
    ) -> Deposit {
        let distance = self.last.map(|[x, y]| (x - p.x).hypot(y - p.y));
        self.last = Some([p.x, p.y]);
        // E-folding length scales with tip diameter. Pressure-only events
        // change the deposited pigment without flushing the reservoir.
        let retain = if cfg.stretch <= 0. {
            0.
        } else {
            distance.map_or(0., |delta| {
                (-delta / (4. * r * cfg.stretch * cfg.stretch).max(0.01)).exp()
            })
        };
        let mut lifts = [Vec4::ZERO; CELLS];
        let mut total = Vec4::ZERO;
        for (i, lift) in lifts.iter_mut().enumerate() {
            let u = (i % N) as f32 - CENTER;
            let v = (i / N) as f32 - CENTER;
            let scale = SPAN * r / u.hypot(v).max(CENTER);
            let [red, green, blue, alpha] = read(p.x + scale * u, p.y + scale * v);
            let a = alpha as f32 / 255.;
            *lift = vec4(red as f32, green as f32, blue as f32, 1.) * a;
            total += *lift;
        }
        let avg = total / CELLS as f32;
        // Diffuse the samples, not the whole canvas. The short-range part
        // softens local edges before the long-range colour exchange.
        let blur = cfg.bleed.sqrt();
        let pigment = vec4(rgb[0] as f32, rgb[1] as f32, rgb[2] as f32, 0.);
        let mut samples = [Vec4::ZERO; CELLS];
        let mut same = true;
        for i in 0..CELLS {
            let mut local = lifts[i];
            if blur > 0. {
                let left = i - usize::from(i % N != 0);
                let right = i + usize::from(i % N != N - 1);
                let up = if i >= N { i - N } else { i };
                let down = if i + N < CELLS { i + N } else { i };
                let nearby = (lifts[left] + lifts[right] + lifts[up] + lifts[down]) * 0.25;
                local = local.lerp(nearby.lerp(avg, blur), blur);
            }
            let wet = local.lerp(self.paint.0[i], retain);
            self.paint.0[i] = wet;
            // Blend chroma independently of the amount of alpha deposited.
            // On empty paper a low paint amount must never introduce black.
            let a = wet.w.clamp(0., 1.);
            let mut output = if cfg.amount == 0. {
                // An unloaded brush can move underlying pigment, never the
                // foreground swatch. No colour at all on empty paper.
                wet / a.max(1e-7)
            } else {
                pigment + (wet - pigment * a) * (1. - cfg.amount)
            };
            output.w = 255.
                * if cfg.amount == 0. {
                    a
                } else {
                    cfg.density + (1. - cfg.density) * a
                };
            samples[i] = output;
            same &= output == samples[0];
        }
        Deposit {
            flat: same.then(|| rgba(samples[0])),
            samples,
            step: CENTER / (r * SPAN),
        }
    }
}

#[inline]
fn rgba(c: Vec4) -> Rgba {
    (c + Vec4::splat(0.5)).to_array().map(|x| x as u8)
}

impl Deposit {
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
        let (x, fx) = self.axis(dx);
        let (y, fy) = self.axis(dy);
        let i = y * N + x;
        let s = &self.samples;
        rgba(
            s[i].lerp(s[i + N], fy)
                .lerp(s[i + 1].lerp(s[i + N + 1], fy), fx),
        )
    }
    #[inline]
    pub(super) fn apply(&self, dst: &mut [u8], dx: f32, dy: f32, coverage: u8, lock: bool) {
        if coverage == 0 {
            return;
        }
        let value = self.color(dx, dy);
        Self::put(dst, value, coverage, lock);
    }
    #[inline]
    fn put(dst: &mut [u8], mut value: Rgba, coverage: u8, lock: bool) {
        if value[3] == 0 {
            return;
        }
        let old = dst[3];
        // Wet pigment can recolour existing ink without erasing its opacity.
        value[3] = if lock { old } else { old.max(value[3]) };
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
                    rgba(row[j].lerp(row[j + 1], t))
                };
                Self::put(dst, color, a, false);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wet_transport_retains_history_only_within_one_stroke() {
        let p = Sample::new(32., 20., 1.);
        let cfg = CspPaint {
            amount: 0.3,
            density: 0.7,
            stretch: 0.95,
            bleed: 0.3,
        };
        let blank = |_: f32, _: f32| [0, 215, 0, 0];
        let mut load = Load::default();
        load.prepare(p, 22., [200, 0, 0], cfg, |_, _| [0, 0, 250, 255]);
        let end = Sample::new(54., 20., 1.);
        let wet = load
            .prepare(end, 22., [200, 0, 0], cfg, blank)
            .color(0., 0.);
        assert!(wet[2] > 64 && wet[1] == 0);
        let dry = Load::default()
            .prepare(end, 22., [200, 0, 0], cfg, blank)
            .color(0., 0.);
        assert_eq!(dry, [200, 0, 0, 179]);
        let mut mark = [17, 29, 30, 245];
        Load::default()
            .prepare(end, 22., [200, 0, 0], CspPaint { amount: 0., ..cfg }, blank)
            .apply(&mut mark, 0., 0., 255, false);
        assert_eq!(mark, [17, 29, 30, 245]);
    }
    #[test]
    fn csp_stabilization_does_not_depend_on_pen_report_rate() {
        for level in [0.15, 0.6, 1.] {
            let start = Sample::new(4., 5., 0.3).pen(0., 0., u32::MAX - 9);
            let end = Sample::new(36., 21., 0.87).pen(0., 0., 22);
            let expected = smooth(start, start, end, level);
            for intervals in [2, 4, 8, 16] {
                let mut last = start;
                let mut raw = start;
                for i in 1..=intervals {
                    let mut p = start.interp(end, i as f32 / intervals as f32);
                    p.ms = start.ms.wrapping_add(i * 32 / intervals);
                    last = smooth(last, raw, p, level);
                    raw = p;
                }
                assert!((last.x - expected.x).abs() < 0.0001);
                assert!((last.y - expected.y).abs() < 0.0001);
                assert_eq!(last.pressure, end.pressure);
            }
        }
    }
}
