//! All stamp geometry and stochastic controls are evaluated once per dab.
//! The brush engine owns the independent stamp clock and stroke buffers.
use super::*;
use crate::brush::modulation::Input;
use crate::brush::noise;
use crate::brush::ribbon::Slice;
use std::f32::consts::TAU;

#[derive(Clone, Copy, Default)]
struct Particle<'a> {
    stamp: Option<&'a Mask>,
    center: [f32; 2],
    matrix: [f32; 4],
    radius: f32,
    edge: f32,
}

pub(crate) struct DualDab<'a> {
    particles: [Particle<'a>; 32],
    strip: Option<Slice>,
    strip_flip: [f32; 2],
    frame: Option<(u8, f32, f32)>,
    grain: Option<Grain<'a>>,
    rgb: bool,
    count: usize,
    radius: f32,
    flow: f32,
    hardness: f32,
    aa: u8,
}

struct Grain<'a> {
    mask: &'a Mask,
    texture: pattern::TextureDab,
    scale: f32,
    depth: f32,
    sc: [f32; 2],
    invert: bool,
    per_plot: bool,
}
impl Grain<'_> {
    fn value(&self, x: f32, y: f32) -> f32 {
        let [s, c] = self.sc;
        let grain = self
            .mask
            .paper_sample(x * c + y * s, y * c - x * s, self.scale);
        if self.invert { 1. - grain } else { grain }
    }
}
#[inline]
fn sample(mask: &Mask, x: f32, y: f32) -> f32 {
    if x.abs() >= 1. || y.abs() >= 1. {
        return 0.;
    }
    let [w, h] = mask.size();
    let x = ((x + 1.) * 0.5 * w as f32 - 0.5).clamp(0., (w - 1) as f32);
    let y = ((y + 1.) * 0.5 * h as f32 - 0.5).clamp(0., (h - 1) as f32);
    let (i, j) = (x as usize, y as usize);
    let (fx, fy) = (x - i as f32, y - j as f32);
    let pixels = mask.bytes();
    let row = |j: usize| {
        let offset = j * w;
        let a = pixels[offset + i] as f32;
        a + (pixels[offset + (i + 1).min(w - 1)] as f32 - a) * fx
    };
    let a = row(j);
    (a + (row((j + 1).min(h - 1)) - a) * fy) / 255.
}

#[inline]
fn sample_tip(mask:&Mask,u:f32,v:f32,aa:u8,matrix:[f32;4],strip:bool)->f32{
    match aa {
        0 | 1 => {
            if u.abs()>=1. || v.abs()>=1. {return 0.;}
            let [w,h]=mask.size();
            let x=(((u+1.)*0.5*w as f32) as usize).min(w-1);
            let y=(((v+1.)*0.5*h as f32) as usize).min(h-1);
            // Sampling a texel without filtering must not binarize the
            // artist's translucent material or erase a pale secondary nib.
            let nearest=mask.bytes()[y*w+x] as f32 /255.;
            if aa==0 {nearest}else{(nearest+sample(mask,u,v))*0.5}
        }
        3 if !strip=>{
            // Evaluate four offsets in screen pixels through the local tip
            // transform. A ribbon has its own continuous UV interpolation.
            let [a,b,c,d]=matrix;
            let (x,y,xx,yy)=(0.35*(a+b),0.35*(c+d),0.35*(a-b),0.35*(c-d));
            (sample(mask,u-x,v-y)+sample(mask,u+x,v+y)+sample(mask,u-xx,v-yy)+sample(mask,u+xx,v+yy))*0.25
        }
        _=>sample(mask,u,v),
    }
}

impl DualDab<'_> {
    #[inline]
    pub(crate) fn radius(&self) -> f32 {
        self.radius
    }

    pub(crate) fn with_strip(mut self, strip: Option<Slice>) -> Self {
        self.strip = strip;
        self
    }

    /// Orientation, length of one material repeat, and radius across the path.
    pub(crate) fn strip_frame(&self) -> Option<(u8, f32, f32)> {
        self.frame
    }

    #[inline]
    pub(crate) fn paint(
        &self,
        dx: f32,
        dy: f32,
        xy: [usize; 2],
        main: crate::Rgb,
        sub: crate::Rgb,
    ) -> (f32, Option<crate::Rgb>) {
        let mut sum = 0.;
        let mut rgb = [0.; 3];
        let grain = self
            .grain
            .as_ref()
            .map(|g| (g, g.value(xy[0] as f32, xy[1] as f32)));
        for p in &self.particles[..self.count] {
            let (x, y) = (dx - p.center[0], dy - p.center[1]);
            // The engine projects a ribbon slice into tangent space. Read
            // one continuous UV interval, rather than re-stamping its centre.
            let (u, v, edge) = if let Some(strip) = self.strip {
                let mut uv = (0., 0.);
                let edge = strip.coverage(x, y, self.hardness, |u, v| {
                    uv = (u * self.strip_flip[0], v * self.strip_flip[1]);
                    1.
                });
                if edge <= 0. {
                    continue;
                }
                (
                    uv.0,
                    uv.1,
                    if self.aa != 0 {
                        edge
                    } else {
                        (edge >= 0.5) as u8 as f32
                    },
                )
            } else {
                if x.abs() > p.radius || y.abs() > p.radius {
                    continue;
                }
                let [a, b, c, d] = p.matrix;
                (x * a + y * b, x * c + y * d, 1.)
            };
            let alpha = if let Some(mask) = p.stamp {
                sample_tip(mask,u,v,self.aa,p.matrix,self.strip.is_some())
            } else {
                let r = (u * u + v * v).sqrt();
                let aa = p.edge;
                if self.hardness >= 1. && self.aa==0 {
                    (r <= 1.) as u8 as f32
                } else {
                    ((1. + aa * 0.5 - r) / (1. - self.hardness).max(aa).max(0.0001)).clamp(0., 1.)
                }
            };
            let mut a = alpha * self.flow * edge;
            if let Some((g, value)) = grain
                && g.per_plot
            {
                a = g.texture.apply(a, value, g.depth);
            }
            if a <= 0. {
                continue;
            }
            if self.rgb {
                let c = p
                    .stamp
                    .and_then(|m| m.ink_at((u + 1.) * 0.5, (v + 1.) * 0.5, main, sub))
                    .unwrap_or(main);
                for i in 0..3 {
                    rgb[i] = rgb[i] * (1. - a) + c[i] as f32 * a;
                }
            }
            sum += (1. - sum) * a;
            if sum >= 1. && !self.rgb {
                break;
            }
        }
        let color = (self.rgb && sum > 0.).then(|| rgb.map(|c| (c / sum).round() as u8));
        if let Some((g, value)) = grain
            && !g.per_plot
        {
            sum = g.texture.apply(sum, value, g.depth)
        }
        (sum.clamp(0., 1.), color)
    }
}

impl ImportedBrush {
    pub(crate) fn dual_ribbon(&self) -> bool {
        self.mapping.dual.as_ref().is_some_and(|d| d.ribbon)
    }

    pub(crate) fn dual_step_motion(&self, diameter: f32, q: f32, input: Input) -> Option<f32> {
        let d = self.mapping.dual.as_ref()?;
        let controls = self.controls();
        if controls.dual_depth <= 0. || d.flow <= 0. || !diameter.is_finite() || diameter <= 0. {
            return None;
        }
        let diameter = d.diameter(diameter, controls.dual_scale, q, input);
        Some((diameter * d.interval * d.interval_curve.at(q, input)).max(0.42))
    }

    pub(crate) fn dual_mask_motion(
        &self,
        diameter: f32,
        q: f32,
        serial: u32,
        heading: f32,
        input: Input,
        stroke_seed: u32,
    ) -> Option<super::DualDab<'_>> {
        let step = self.dual_step_motion(diameter, q, input)?;
        let d = self.mapping.dual.as_ref()?;
        let control = self.controls();
        let nominal = d.diameter(diameter, control.dual_scale, q, input);
        let size = nominal * d.size_curve.variation(serial, 101);
        let mut flow = d.flow * d.flow_curve.at(q, input) * d.flow_curve.variation(serial, 102);
        if d.adjust_flow && !d.ribbon && flow > 0. && flow < 1. {
            flow = 1. - (1. - flow).powf((step / nominal.max(0.1) * 10.).clamp(0.01, 10.));
        }
        let mut dab = DualDab {
            rgb: d.rgb,
            grain: d
                .texture
                .as_ref()
                .zip(self.dual_grain.as_ref())
                .map(|(t, m)| {
                    let (s, c) = t.rotate.to_radians().sin_cos();
                    Grain {
                        mask: m,
                        texture: t
                            .response
                            .for_dab(q, input, serial, stroke_seed ^ 0x497512f1),
                        scale: t.scale,
                        depth: t.depth,
                        sc: [s, c],
                        invert: t.invert,
                        per_plot: t.response.per_plot(),
                    }
                }),
            particles: [Particle::default(); 32],
            strip: None,
            strip_flip: [1.; 2],
            frame: None,
            count: 0,
            radius: 0.,
            flow: flow.clamp(0., 1.),
            hardness: d.hardness,
            aa: d.aa,
        };
        // Transparent sections still traverse material along the path.
        if size <= 0. || (flow <= 0. && !d.ribbon) {
            return Some(dab);
        }
        let count = d.spray.as_ref().map_or(1, |s| {
            (s.density as f32
                * s.density_curve.at(q, input)
                * s.density_curve.variation(serial, 104))
            .round()
            .clamp(1., 32.) as usize
        });
        let base_angle = control.dual_angle.to_radians()
            + if d.azimuth {
                input.azimuth().unwrap_or(0.)
            } else {
                0.
            }
            + if d.twist {
                input.twist().unwrap_or(0.)
            } else {
                0.
            }
            + if d.follow && !d.ribbon && heading.is_finite() {
                heading
            } else {
                0.
            };
        for i in 0..count {
            let seed = serial.wrapping_add(0x7f4a7c15u32.wrapping_mul(i as u32)) ^ stroke_seed;
            let index = serial.saturating_sub(1) as usize * count + i;
            let mut backwards = false;
            let mask = if d.pattern {
                let n = self.dual_frames.len() + 1;
                if d.order >= 4 && index >= n {
                    break;
                }
                let slot = match d.order {
                    1 if (index / n) % 2 != 0 => {
                        backwards = true;
                        n - 1 - index % n
                    }
                    2 => index.min(n - 1),
                    3 => (noise(i, 131, seed) * n as f32) as usize % n,
                    5 => {
                        let mut slots = std::array::from_fn::<usize, 64, _>(|i| i);
                        for n in (1..n).rev() {
                            let r = (noise(n, 132, stroke_seed) * (n + 1) as f32) as usize;
                            slots.swap(n, r.min(n));
                        }
                        slots[index]
                    }
                    _ => index % n,
                };
                Some(if slot == 0 {
                    self.secondary.as_ref()?
                } else {
                    self.dual_frames.get(slot - 1)?
                })
            } else {
                None
            };
            let [w, h] = mask.map_or([1, 1], Mask::size);
            let longest = w.max(h) as f32;
            let (center, width) = if let Some(s) = &d.spray {
                let factor = if s.linked {
                    size / (d.base * self.mapping.controls.dual_scale).max(0.01)
                } else {
                    1.
                };
                let width = (s.size
                    * factor
                    * s.size_curve.at(q, input)
                    * s.size_curve.variation(seed, 105))
                .min(2048.);
                // Uniform disc by default. Positive bias concentrates particles
                // near the stroke axis; negative bias favours the perimeter.
                let r = noise(77, 106, seed).powf(0.5 * 4f32.powf(s.bias)) * size * 0.5;
                let (sin, cos) = (TAU * noise(77, 107, seed)).sin_cos();
                ([r * cos, r * sin], width)
            } else {
                ([0., 0.], size)
            };
            if width <= 0. {
                continue;
            }
            let thick =
                (d.thickness * d.aspect_curve.at(q, input) * d.aspect_curve.variation(seed, 108))
                    .clamp(0.01, 4.);
            let axis = |n: usize| if n == d.vertical as usize { thick } else { 1. };
            let rx = (width * 0.5 * w as f32 / longest * axis(0)).clamp(0.05, 1024.);
            let ry = (width * 0.5 * h as f32 / longest * axis(1)).clamp(0.05, 1024.);
            let flip = |n: usize| {
                if d.flip[n] == 1
                    || d.flip[n] == 2 && noise(n, 109, seed) >= 0.5
                    || d.flip[n] == 3 && backwards
                {
                    -1.
                } else {
                    1.
                }
            };
            let angle = base_angle + TAU * (noise(77, 110, seed) - 0.5) * d.spin;
            if d.ribbon {
                let turn = if h > w && angle.abs() < 1e-5 {
                    3
                } else {
                    ((angle / std::f32::consts::FRAC_PI_2).round() as i32).rem_euclid(4) as u8
                };
                // Preserve the material aspect ratio. Size controls the strip
                // width; thickness modifies whichever bitmap axis CSP specifies.
                let (along, across, cross_pixels) = if turn % 2 == 0 {
                    (rx, ry, h)
                } else {
                    (ry, rx, w)
                };
                let scale = longest / cross_pixels as f32;
                dab.strip_flip = [flip(0), flip(1)];
                dab.frame = Some((
                    turn,
                    (2. * along * scale).max(1.),
                    (across * scale).clamp(0.5, 1024.),
                ));
            }
            let (s, c) = angle.sin_cos();
            let (kx, ky) = (flip(0) / rx, flip(1) / ry);
            let aa = [0., 0.5, 1., 2.][d.aa as usize];
            let radius = if mask.is_some() {
                rx.hypot(ry)+if d.aa==3{0.5}else{0.}
            } else {
                rx.max(ry) + aa
            };
            dab.particles[dab.count] = Particle {
                stamp: mask,
                center,
                matrix: [c * kx, s * kx, -s * ky, c * ky],
                radius,
                edge: (aa / rx.min(ry)).min(2.),
            };
            dab.count += 1;
            dab.radius = dab
                .radius
                .max(center[0].abs().max(center[1].abs()) + radius);
        }
        Some(dab)
    }

    pub(crate) fn dual_has_inks(&self) -> bool {
        self.mapping
            .dual
            .as_ref()
            .is_some_and(|d| d.rgb || self.shapes.iter().any(|m| m.inks().is_some()))
    }

    // Combine paint and coverage separately: Apply RGB off must never turn
    // a coloured secondary stamp into pigment, including on later contacts.
    pub(crate) fn dual_pigment(
        &self,
        primary: crate::Rgb,
        secondary: crate::Rgb,
        p: u8,
        s: u8,
    ) -> crate::Rgb {
        let Some(d) = &self.mapping.dual else {
            return primary;
        };
        if !d.rgb || s == 0 {
            return primary;
        }
        if p == 0 {
            return secondary;
        }
        let effective = self.controls().dual_depth * (s as f32 / 255.);
        let strength = if d.mode == 0 {
            // Normal uses straight RGB at the output of two alpha plates.
            // The primary may be translucent at the very edge of a stroke.
            let opacity = effective + (p as f32 / 255.) * (1. - effective);
            effective / opacity.max(f32::EPSILON)
        } else {
            effective
        };
        std::array::from_fn(|i| {
            let a = primary[i] as f32 / 255.;
            let b = secondary[i] as f32 / 255.;
            let mixed = if d.mode == 0 {
                b
            } else {
                operator(d.mode, a, b)
            };
            ((a + (mixed - a) * strength) * 255.).round() as u8
        })
    }
    pub(crate) fn dual_height(&self) -> bool {
        self.mapping
            .dual
            .as_ref()
            .is_some_and(|d| d.mode == 12 && !d.darken)
    }

    #[inline]
    pub(crate) fn dual_subtracts(&self) -> bool {
        self.mapping
            .dual
            .as_ref()
            .is_some_and(|d| matches!(d.mode, 3 | 12))
    }

    #[inline]
    pub(crate) fn dual_outside(&self) -> bool {
        self.mapping.dual.as_ref().is_some_and(|d| {
            d.flow > 0. && self.controls().dual_depth > 0. && matches!(d.mode, 0 | 2 | 5 | 6)
        })
    }

    #[inline]
    pub(crate) fn dual_combine(&self, primary: f32, secondary: f32) -> f32 {
        let Some(d) = &self.mapping.dual else {
            return primary;
        };
        if d.flow == 0. {
            return primary;
        }
        let p = primary.clamp(0., 1.);
        let s = secondary.clamp(0., 1.);
        let mixed = operator(d.mode, p, s);
        (p + (mixed - p) * self.controls().dual_depth).clamp(0., 1.)
    }
}

fn operator(mode: u8, p: f32, s: f32) -> f32 {
    match mode {
        0 | 6 => p + s - p * s, // source-over and screen have identical alpha
        1 => p * s,
        2 => (p + s).min(1.),
        3 => (p - s).max(0.),
        4 => p.min(s),
        5 => p.max(s),
        7 => {
            if p <= 0.5 {
                2. * p * s
            } else {
                1. - 2. * (1. - p) * (1. - s)
            }
        }
        8 => (p / (1. - s).max(f32::EPSILON)).min(1.),
        9 => (1. - (1. - p) / s.max(f32::EPSILON)).max(0.),
        10 => (p + s - 1.).max(0.),
        11 => (p + s > 1.) as u8 as f32,
        12 => p * (1. - s),
        _ => p,
    }
}
