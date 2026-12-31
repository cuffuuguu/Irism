//! Perceptual wheel. All distances are device pixels measured from the top
//! left of the square. The colour of the outer ring identifies a hue; only
//! the interior is a slice at the current lightness.
use crate::{
    Rgb,
    spectrum::{from_lch, harmony_offsets, max_chroma, to_lch},
    spectrum_map::ColourCluster,
};
use std::{cell::RefCell, f32::consts::FRAC_1_SQRT_2};

#[derive(Clone, Copy)]
pub struct Disc<'a> {
    pub size: i32,
    pub lch: [f32; 3],
    pub harmony: u8,
    pub clusters: &'a [ColourCluster],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Hit {
    Hue(f32),
    Field { hue: f32, ratio: f32 },
    Cluster(Rgb),
    Harmony(f32),
}

const MAX_SIZE: i32 = 2048;
const STEPS: usize = 1440;
const DARK: Rgb = [24, 28, 35];
const WHITE: Rgb = [255; 3];
// Even-sized surfaces have four nearest pixel centres at √½ from the centre.
const NEUTRAL: f32 = 0.75;
type Point = [f32; 2];

#[derive(Clone, Copy)]
struct Geometry {
    center: f32,
    outer: f32,
    band: f32,
    field: f32,
    unit: f32,
}

impl Geometry {
    fn new(size: i32) -> Self {
        let s = size.clamp(1, MAX_SIZE) as f32;
        // Keep a pen-sized hue target and two separate selection marks on
        // the compact dock. At 400 px this matches the 188/179/163 design.
        let unit = (s / 400.).max(0.48).min(s / 160.);
        let outer = s * 0.47;
        let band = 18. * unit;
        Self {
            center: s * 0.5,
            outer,
            band,
            field: outer - band - 7. * unit,
            unit,
        }
    }
    fn rim(self) -> f32 {
        self.outer - self.band * 0.5
    }
    fn point(self, h: f32, r: f32) -> Point {
        let (s, c) = (h - 30.).to_radians().sin_cos();
        [self.center + s * r, self.center - c * r]
    }
    fn radius(self, [x, y]: Point) -> f32 {
        (x - self.center).hypot(y - self.center)
    }
}

fn hue(dx: f32, dy: f32) -> f32 {
    (dx.atan2(-dy).to_degrees() + 30.).rem_euclid(360.) % 360.
}
fn dist([x, y]: Point, [u, v]: Point) -> f32 {
    (x - u).hypot(y - v)
}
fn chroma_ratio([l, c, h]: [f32; 3]) -> f32 {
    let max = max_chroma(l, h);
    if max > 1e-6 {
        (c / max).clamp(0., 1.)
    } else {
        0.
    }
}

#[derive(Clone, Copy)]
struct Dot {
    center: Point,
    radius: f32,
    rgb: Rgb,
}

struct Markers {
    field: Point,
    rim: Point,
    harmonies: Vec<(Point, f32)>,
    dots: Vec<Dot>,
}

impl Markers {
    fn new(disc: Disc<'_>, geo: Geometry) -> Self {
        let [_, _, h] = disc.lch;
        let field = geo.point(h, geo.field * chroma_ratio(disc.lch));
        let rim = geo.point(h, geo.rim());
        let harmonies = harmony_offsets(disc.harmony)
            .iter()
            .map(|&offset| {
                let angle = (h + offset).rem_euclid(360.);
                (geo.point(angle, geo.rim()), angle)
            })
            .collect();
        let mut dots: Vec<Dot> = Vec::new();
        // Prune overlapping dots by weight before masking the selection:
        // moving the pen must not reshuffle the remaining artwork samples.
        let mut ranked: Vec<_> = disc
            .clusters
            .iter()
            .take(32)
            .filter(|p| p.weight.is_finite() && p.weight > 0.)
            .collect();
        ranked.sort_by(|a, b| b.weight.total_cmp(&a.weight));
        for cluster in ranked {
            let lch = to_lch(cluster.rgb);
            let radius = (4.6 + 23. * cluster.weight.min(1.).sqrt()) * geo.unit;
            let center = geo.point(
                lch[2],
                (geo.field * chroma_ratio(lch)).min(geo.field - radius - geo.unit),
            );
            if dots
                .iter()
                .any(|d| dist(center, d.center) < radius + d.radius + 2. * geo.unit)
            {
                continue;
            }
            dots.push(Dot {
                center,
                radius,
                rgb: cluster.rgb,
            });
        }
        dots.retain(|d| dist(d.center, field) > d.radius + 17. * geo.unit);
        Self {
            field,
            rim,
            harmonies,
            dots,
        }
    }
}

impl Disc<'_> {
    pub fn hit(self, x: f32, y: f32) -> Option<Hit> {
        if !(1..=MAX_SIZE).contains(&self.size) || !x.is_finite() || !y.is_finite() {
            return None;
        }
        let geo = Geometry::new(self.size);
        let p = [x, y];
        let r = geo.radius(p);
        let markers = Markers::new(self, geo);
        // Prefer the nearest mark when compact palettes have overlapping
        // pen targets. Keep the current hue handle available for drags.
        let target = (13. * geo.unit).max(10.).min(geo.outer * 0.23);
        if let Some((_, angle)) = markers
            .harmonies
            .iter()
            .map(|&(pt, angle)| (dist(p, pt), angle))
            .filter(|&(d, _)| d <= target && d < dist(p, markers.rim) && d < dist(p, markers.field))
            .min_by(|a, b| a.0.total_cmp(&b.0))
        {
            return Some(Hit::Harmony(angle));
        }
        if r > geo.outer + 1. {
            return None;
        }
        if let Some((_, rgb)) = markers
            .dots
            .iter()
            .map(|d| (dist(p, d.center), d))
            .filter(|&(distance, d)| {
                distance <= (d.radius + geo.unit).max(target) && distance < dist(p, markers.field)
            })
            .map(|(distance, d)| (distance, d.rgb))
            .min_by(|a, b| a.0.total_cmp(&b.0))
        {
            return Some(Hit::Cluster(rgb));
        }
        let boundary = (geo.field + geo.outer - geo.band) * 0.5;
        // At the gamut limit the selected field handle projects into the
        // gap. Its outer half still starts a chroma drag, not a hue drag.
        let rim = r > boundary && dist(p, markers.field) > dist(p, markers.rim).min(11. * geo.unit);
        Some(self.drag(x, y, rim))
    }

    /// Keep the gesture begun at pen-down even over another control or a dot.
    pub fn drag(self, x: f32, y: f32, rim: bool) -> Hit {
        let geo = Geometry::new(self.size);
        let (dx, dy) = (x - geo.center, y - geo.center);
        let radius = dx.hypot(dy);
        // No hue exists at the centre. Preserve the artist's last direction.
        let (angle, ratio) = if !radius.is_finite() || radius < NEUTRAL {
            (self.lch[2], 0.)
        } else {
            (hue(dx, dy), (radius / geo.field).min(1.))
        };
        if rim {
            Hit::Hue(angle)
        } else {
            Hit::Field { hue: angle, ratio }
        }
    }

    /// The callback receives one packed, top-down, opaque BGRA surface.
    /// Each UI thread retains at most two 2048×2048 rasters (32 MiB).
    pub fn draw(self, bg: Rgb, blit: impl FnOnce(&[u8])) {
        if !(1..=MAX_SIZE).contains(&self.size) {
            return;
        }
        thread_local! { static SURFACE:RefCell<Cache>=RefCell::new(Cache::default()); }
        SURFACE.with(|cell| {
            let mut cache = cell.borrow_mut();
            let geo = Geometry::new(self.size);
            cache.render(self, geo, bg);
            blit(&cache.present);
        });
    }
}

#[derive(Default)]
struct Cache {
    key: Option<(i32, u32, Rgb)>,
    selection: Option<([f32; 3], u8)>,
    samples: Vec<ColourCluster>,
    base: Vec<u8>,
    present: Vec<u8>,
}

impl Cache {
    fn render(&mut self, disc: Disc<'_>, geo: Geometry, bg: Rgb) {
        let [l, c, h] = disc.lch;
        let key = (disc.size, l.to_bits(), bg);
        let samples = &disc.clusters[..disc.clusters.len().min(32)];
        let selection = Some((disc.lch, disc.harmony));
        if self.key != Some(key) {
            let bytes = 4 * disc.size as usize * disc.size as usize;
            if self.base.capacity() < bytes {
                self.base = Vec::with_capacity(bytes);
                self.present = Vec::with_capacity(bytes);
            }
            self.base.resize(bytes, 0);
            self.present.resize(bytes, 0);
            gradient(&mut self.base, disc.size as usize, geo, l, bg);
            self.key = Some(key);
        } else if self.selection == selection && self.samples == samples {
            return;
        }
        self.selection = selection;
        self.samples.clear();
        self.samples.extend_from_slice(samples);
        self.present.copy_from_slice(&self.base);
        let mut canvas = Surface {
            buf: &mut self.present,
            size: disc.size,
        };
        let markers = Markers::new(disc, geo);
        let u = geo.unit;
        let mut start = markers.rim;
        for &(pt, _) in &markers.harmonies {
            canvas.guide(start, pt, u);
            start = pt;
        }
        if markers.harmonies.len() > 1 {
            canvas.guide(start, markers.rim, u)
        }
        for (pt, angle) in markers.harmonies {
            let candidate = from_lch(l, c.min(max_chroma(l, angle)), angle);
            canvas.marker(pt, 8. * u, candidate, u, true, false);
        }
        for d in markers.dots {
            canvas.marker(d.center, d.radius, d.rgb, u, false, true);
        }
        let active = from_lch(l, c, h);
        canvas.focus(markers.field, u);
        canvas.marker(markers.rim, 9.5 * u, active, u, false, false);
        canvas.marker(markers.field, 11.5 * u, active, u, false, false);
    }
}

fn mix(pixel: &mut [u8], rgb: Rgb, alpha: f32) {
    if alpha <= 0. {
        return;
    }
    let [r, g, b] = rgb;
    if alpha >= 1. {
        pixel.copy_from_slice(&[b, g, r, 255]);
    } else {
        let a = (alpha * 255.).round() as u32;
        for (dst, src) in pixel.iter_mut().zip([b, g, r]) {
            *dst = ((u32::from(*dst) * (255 - a) + u32::from(src) * a + 127) / 255) as u8;
        }
    }
}

fn gradient(buf: &mut [u8], size: usize, geo: Geometry, l: f32, bg: Rgb) {
    // The bright outer ring must stay visible when the canvas colour
    // approaches white or black. It never changes the active lightness.
    static HUES: std::sync::LazyLock<Vec<Rgb>> = std::sync::LazyLock::new(|| {
        (0..STEPS)
            .map(|i| {
                let h = i as f32 * 360. / STEPS as f32;
                let v = 0.735 + 0.135 * (h - 4.).to_radians().sin();
                from_lch(v, max_chroma(v, h), h)
            })
            .collect()
    });
    // Only search the gamut boundary once per quarter degree. Interpolate
    // across 359.75° → 0° in the same way as every other pair.
    let limits: Vec<_> = (0..STEPS)
        .map(|i| max_chroma(l, i as f32 * 360. / STEPS as f32))
        .collect();
    for (j, row) in buf.chunks_exact_mut(4 * size).enumerate() {
        let y = j as f32 + 0.5 - geo.center;
        for (i, pixel) in row.chunks_exact_mut(4).enumerate() {
            let x = i as f32 + 0.5 - geo.center;
            let r = (x * x + y * y).sqrt();
            let field = geo.field - r + 0.5;
            let band = (geo.outer - r).min(r - geo.outer + geo.band) + 0.5;
            pixel.copy_from_slice(&[bg[2], bg[1], bg[0], 255]);
            if field <= 0. && band <= 0. {
                continue;
            }
            let h = hue(x, y);
            let t = h * (STEPS as f32 / 360.);
            let index = (t as usize) % STEPS;
            if field > 0. {
                // Highly saturated blue can leave and then re-enter the
                // gamut. Do not interpolate across a jump in the boundary:
                // that would display a different colour from a click here.
                let left = limits[index];
                let delta = limits[(index + 1) % STEPS] - left;
                let c = if delta.abs() > 0.003 {
                    max_chroma(l, h)
                } else {
                    left + delta * t.fract()
                };
                let ratio = if r < NEUTRAL {
                    0.
                } else {
                    (r / geo.field).min(1.)
                };
                mix(pixel, from_lch(l, c * ratio, h), field)
            } else {
                mix(pixel, HUES[t.round() as usize % STEPS], band)
            }
        }
    }
}

struct Surface<'a> {
    buf: &'a mut [u8],
    size: i32,
}
impl Surface<'_> {
    fn patch(&mut self, [x, y]: Point, ext: f32, mut paint: impl FnMut(&mut [u8], f32, f32)) {
        let range =
            |p: f32| ((p - ext).floor() as i32).max(0)..((p + ext).ceil() as i32).min(self.size);
        for j in range(y) {
            for i in range(x) {
                let at = ((j * self.size + i) * 4) as usize;
                paint(
                    &mut self.buf[at..at + 4],
                    i as f32 + 0.5 - x,
                    j as f32 + 0.5 - y,
                )
            }
        }
    }
    fn marker(&mut self, pt: Point, r: f32, rgb: Rgb, u: f32, diamond: bool, small: bool) {
        let stroke = if small {
            (1.2 * u).max(0.72)
        } else {
            (1.65 * u).max(0.94)
        };
        self.patch(
            pt,
            if diamond { r * 1.42 + 1. } else { r + 1. },
            |pixel, x, y| {
                let d = if diamond {
                    (x.abs() + y.abs()) * FRAC_1_SQRT_2
                } else {
                    (x * x + y * y).sqrt()
                };
                let t = r - d + 0.5;
                mix(pixel, DARK, t);
                mix(pixel, WHITE, t - stroke);
                mix(pixel, rgb, t - 2. * stroke);
            },
        );
    }
    // Four outward ticks distinguish the selected paint from a similarly
    // sized sample, even on a neutral wheel. The central colour stays clear.
    fn focus(&mut self, pt: Point, u: f32) {
        let half = (0.84 * u).max(0.6);
        self.patch(pt, 17. * u + 1., |pixel, x, y| {
            let side = x.abs().min(y.abs());
            let along = x.abs().max(y.abs());
            let d = (17. * u - along).min(along - 10. * u).min(half - side);
            mix(pixel, DARK, (1.25 + d).min(1.));
            mix(pixel, WHITE, d + 0.5);
        })
    }
    fn guide(&mut self, a: Point, b: Point, u: f32) {
        let len = dist(a, b);
        if len < 1. {
            return;
        }
        let dx = (b[0] - a[0]) / len;
        let dy = (b[1] - a[1]) / len;
        let half = (2. * u).max(1.);
        let width = (0.68 * u).max(0.43);
        let count = (len / (half * 4.)).round().max(1.) as usize;
        for i in 0..count {
            let s = len * (i as f32 + 0.5) / count as f32;
            let mid = [a[0] + s * dx, a[1] + s * dy];
            self.patch(mid, half + width * 2. + 1., |pixel, x, y| {
                let end = half - (x * dx + y * dy).abs() + 0.5;
                let side = (x * dy - y * dx).abs();
                mix(
                    pixel,
                    DARK,
                    0.45 * (2. * width + 0.5 - side).min(end + 0.4).min(1.),
                );
                mix(pixel, WHITE, 0.93 * (width + 0.5 - side).min(end).min(1.));
            })
        }
    }
}
