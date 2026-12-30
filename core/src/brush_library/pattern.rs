//! CSP brush-tip order, independent colour controls and paper response.
//! The rasterizer keeps paper in canvas space, even for a rotating tip.
use super::*;
use crate::{Rgb, brush::noise, hsv_rgb, rgb_hsv};
use rusqlite::Row;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct PatternSettings {
    order: u8,
    flip: [u8; 2],
    texture: u8,
    brightness: f32,
    contrast: f32,
    stress: bool,
    density: Response,
    colour: Option<Box<Colour>>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Colour {
    dab: [f32; 4],
    stroke: [f32; 4],
    dynamics: [Response; 4],
    target: u8,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Response {
    pressure: Option<(f32, Vec<[f32; 2]>)>,
    random: Option<f32>,
}

impl Response {
    fn valid(&self) -> bool {
        self.random.is_none_or(|x| (-1. ..=1.).contains(&x))
            && self.pressure.as_ref().is_none_or(|(floor, curve)| {
                (0. ..=1.).contains(floor)
                    && (2..=64).contains(&curve.len())
                    && curve[0][0] == 0.
                    && curve[curve.len() - 1][0] == 1.
                    && curve.windows(2).all(|p| p[0][0] < p[1][0])
                    && curve.iter().flatten().all(|v| (0. ..=1.).contains(v))
            })
    }
    fn read(row: &Row<'_>, key: &str, signed: bool, partial: &mut bool) -> Self {
        let Some(bytes) = row.get_ref(key).ok().and_then(|v| v.as_blob().ok()) else {
            return Self::default();
        };
        let word = |i: usize| {
            bytes
                .get(i..i + 4)
                .map(|b| i32::from_be_bytes(b.try_into().unwrap()))
        };
        let header = word(0).unwrap_or_default() as usize;
        if !(20..=256).contains(&header) || !(header..=8192).contains(&bytes.len()) {
            *partial = true;
            return Self::default();
        }
        let flags = word(8).unwrap_or(0);
        let mut result = Self::default();
        if flags & 0x10 != 0 {
            result.pressure = sut::pressure(row, key);
            if !result.valid()
                || result
                    .pressure
                    .as_ref()
                    .is_none_or(|(_, c)| c.iter().all(|p| p[1] == 0.))
            {
                result.pressure = None;
                *partial = true;
            }
        }
        if flags & 0x80 != 0 {
            let low = if signed { -100 } else { 0 };
            if header >= 28
                && let Some(minimum) = word(24).filter(|v| (low..=100).contains(v))
            {
                result.random = Some(minimum as f32 * 0.01);
            } else {
                *partial = true;
            }
        }
        *partial |= flags & !0x90 != 0;
        result
    }
    fn factor(&self, p: f32, random: f32) -> f32 {
        let sensitivity = self.pressure.as_ref().map_or(1., |(floor, points)| {
            let pressure = if p.is_finite() { p.clamp(0., 1.) } else { 0. };
            floor + (1. - floor) * mask::curve(points, pressure)
        });
        sensitivity * self.random.map_or(1., |min| min + (1. - min) * random)
    }
}

impl PatternSettings {
    pub(super) fn valid(&self) -> bool {
        self.order <= 5
            && self.flip.iter().all(|v| *v <= 3)
            && self.texture <= 9
            && self.brightness.abs() <= 1.
            && self.contrast.abs() <= 1.
            && self.density.valid()
            && self.colour.as_deref().is_none_or(|c| {
                c.target <= 2
                    && c.dynamics.iter().all(Response::valid)
                    && [&c.dab, &c.stroke].into_iter().all(|v| {
                        v[0].abs() <= 360.
                            && v[1].abs() <= 1.
                            && v[2].abs() <= 1.
                            && (0. ..=1.).contains(&v[3])
                    })
            })
    }

    // The random checkbox remains an override for imported cycling modes.
    // A fixed shuffle for one-pass brushes gives the same answer in the
    // cursor, the renderer and every symmetry copy, in any query order.
    pub(super) fn frame(&self, serial: u32, n: usize, random: bool) -> (usize, bool, bool) {
        let index = serial.saturating_sub(1) as usize;
        let order = if random && self.order != 5 {
            3
        } else if !random && matches!(self.order, 3 | 5) {
            if self.order == 5 { 4 } else { 0 }
        } else {
            self.order
        };
        let backwards = order == 1 && (index / n) % 2 == 1;
        let slot = match order {
            1 if backwards => n - 1 - index % n,
            2 => index.min(n - 1),
            3 => (noise(0, 17, serial) * n as f32) as usize % n,
            5 => {
                let mut slots = std::array::from_fn::<usize, 64, _>(|i| i);
                for i in (1..n).rev() {
                    let j = (noise(i, 117, n as u32) * (i + 1) as f32) as usize;
                    slots.swap(i, j.min(i));
                }
                slots[index % n]
            }
            _ => index % n,
        };
        (slot, backwards, order >= 4 && index >= n)
    }
    pub(super) fn flips(&self, serial: u32, reverse: bool) -> [bool; 2] {
        std::array::from_fn(|i| match self.flip[i] {
            2 => noise(i, 121, serial) < 0.5,
            3 => reverse,
            _ => false,
        })
    }
    pub(super) fn density_noise(&self, serial: u32) -> f32 {
        self.density.random.map_or(1., |_| noise(0, 123, serial))
    }
    // The native application does not publish its compositing equations.
    // Operate on coverage, retaining the transparent silhouette and keeping
    // continuous transitions as the user reduces the paper amount to zero.
    pub(super) fn texture(&self, alpha: f32, value: f32, depth: f32, p: f32, random: f32) -> f32 {
        let amount = (depth * self.density.factor(p, random)).clamp(0., 1.);
        let contrast = if self.contrast > 0. {
            1. / (1. - self.contrast).max(0.01)
        } else {
            1. + self.contrast
        };
        let mut grain = ((value - 0.5) * contrast + 0.5 + self.brightness).clamp(0., 1.);
        if self.stress {
            grain = grain * grain * (3. - 2. * grain);
        }
        let a = alpha;
        let loss = 1. - grain;
        let result = match self.texture {
            0 => a * (1. - loss * loss),              // normal, softer falloff
            1 => a * grain,                           // multiply
            2 => (a - loss).max(0.),                  // subtract
            3 => a.min(grain),                        // compare
            4 => a * (1. - 4. * a * (1. - a) * loss), // outline
            5 | 6 => {
                if a < 0.5 {
                    2. * a * grain
                } else {
                    1. - 2. * (1. - a) * loss
                }
            } // overlay
            7 => (a / loss.max(1. / 255.)).min(1.),   // dodge
            8 => {
                if a + grain > 1. {
                    1.
                } else {
                    0.
                }
            } // hard mix
            9 => a * (1. - (1. - a) * loss),          // height
            _ => a,
        };
        (a + (result - a) * amount).clamp(0., 1.)
    }
}

impl ImportedBrush {
    pub(super) fn load_pattern(&mut self, row: &Row<'_>) {
        let value = |key: &str| row.get::<_, f32>(key).ok().filter(|n| n.is_finite());
        let num = |key: &str| value(key).unwrap_or_default();
        let flag = |key: &str| num(key) != 0.;
        let mut partial = false;
        let mut settings = PatternSettings::default();
        let controls = &mut self.mapping.controls;
        let flags = num("BrushRotationEffector") as u32;
        if value("BrushRotationEffector").is_some() {
            controls.follow = flags & 0x40 != 0;
            if flags & 0x10 != 0 {
                self.preset.dynamics.tilt = true;
            }
            partial |= flags & 0x20 != 0;
            self.mapping.angle_jitter = if flags & 0x80 != 0 {
                value("BrushRotationRandomScale")
                    .unwrap_or(100.)
                    .clamp(0., 100.)
                    * 0.01
            } else {
                0.
            };
        }
        if !self.shapes.is_empty() {
            let order =
                value("BrushPatternOrderType2").unwrap_or_else(|| num("BrushPatternOrderType"));
            if (0. ..=5.).contains(&order) {
                settings.order = order as u8;
            } else {
                partial = true;
            }
            controls.random_tips = matches!(settings.order, 3 | 5);
            let old = num("BrushPatternReverse") as u8;
            settings.flip = [
                "BrushPatternReverseHorizontal",
                "BrushPatternReverseVertical",
            ]
            .map(|key| num(key) as u8);
            if value("BrushPatternReverseHorizontal").is_none() {
                settings.flip[0] = old & 1;
            }
            if value("BrushPatternReverseVertical").is_none() {
                settings.flip[1] = (old >> 1) & 1;
            }
            for flip in &mut settings.flip {
                if *flip > 3 {
                    *flip = 0;
                    partial = true;
                }
            }
            controls.reverse_x = settings.flip[0] == 1;
            controls.reverse_y = settings.flip[1] == 1;
        }
        if self.grain.is_some() {
            let mode = num("TextureCompositeMode");
            if (0. ..=9.).contains(&mode) {
                settings.texture = mode as u8;
            } else {
                partial = true;
            }
            settings.stress = flag("TextureStressDensity");
            settings.brightness = num("TextureBrightness").clamp(-100., 100.) * 0.01;
            settings.contrast = num("TextureContrast").clamp(-100., 100.) * 0.01;
            settings.density = Response::read(row, "TextureDensityEffector", false, &mut partial);
            if flag("TextureForPlot") {
                self.preset.dynamics.build_up = true;
            }
            if mode > 1. {
                self.mapping.notices.push(BrushNotice::TextureDynamics);
            }
        }
        let per_tip = flag("BrushChangePatternColor");
        let per_stroke = flag("BrushChangeStrokeColor");
        let mut lost_colour = self.shapes.iter().any(Mask::lost_colour);
        if per_tip || per_stroke {
            let mut colour = Colour::default();
            let values = |keys: [&str; 4]| {
                let [h, s, v, m] = keys.map(num);
                [
                    h.clamp(-360., 360.),
                    s.clamp(-100., 100.) * 0.01,
                    v.clamp(-100., 100.) * 0.01,
                    m.clamp(0., 100.) * 0.01,
                ]
            };
            if per_tip {
                colour.dab = values([
                    "BrushHueChange",
                    "BrushSaturationChange",
                    "BrushValueChange",
                    "BrushSubColor",
                ]);
                for (i, key) in [
                    "BrushHueChangeEffector",
                    "BrushSaturationChangeEffector",
                    "BrushValueChangeEffector",
                    "BrushSubColorEffector",
                ]
                .into_iter()
                .enumerate()
                {
                    if colour.dab[i] != 0. {
                        colour.dynamics[i] = Response::read(row, key, i != 3, &mut partial);
                    }
                }
            }
            if per_stroke {
                colour.stroke = values([
                    "BrushStrokeHueChange",
                    "BrushStrokeSaturationChange",
                    "BrushStrokeValueChange",
                    "BrushStrokeSubColor",
                ]);
            }
            colour.target = num("BrushChangeColorTarget").clamp(0., 2.) as u8;
            // A single-channel tip cannot identify its original sub-colour pixels.
            lost_colour |= colour.target == 2 && !self.shapes.is_empty();
            settings.colour = Some(Box::new(colour));
        }
        if lost_colour {
            self.partial = true;
            self.mapping.notices.push(BrushNotice::Colour);
        }
        if partial {
            self.partial = true;
            self.mapping.notices.push(BrushNotice::Control);
        }
        self.mapping.pattern = Some(settings);
    }

    pub(crate) fn pattern_color(
        &self,
        rgb: Rgb,
        secondary: Rgb,
        serial: u32,
        pressure: f32,
    ) -> Rgb {
        self.vary_colour(rgb, secondary, serial, pressure, 0)
    }
    pub(crate) fn pattern_color_seeded(
        &self,
        rgb: Rgb,
        secondary: Rgb,
        serial: u32,
        pressure: f32,
        seed: u32,
    ) -> Rgb {
        if seed == 0 {
            self.pattern_color(rgb, secondary, serial, pressure)
        } else {
            self.vary_colour(rgb, secondary, serial, pressure, seed)
        }
    }
    fn vary_colour(&self, rgb: Rgb, secondary: Rgb, serial: u32, pressure: f32, seed: u32) -> Rgb {
        let Some(c) = self
            .mapping
            .pattern
            .as_ref()
            .and_then(|s| s.colour.as_deref())
        else {
            return rgb;
        };
        let [h, s, v, blend] = std::array::from_fn(|i| {
            let dynamic = c.dynamics[i].factor(pressure, noise(i, 211, serial ^ seed));
            let stroke = noise(i, 233, seed);
            c.dab[i] * dynamic + c.stroke[i] * if i == 3 { stroke } else { stroke * 2. - 1. }
        });
        let adjust = |color| {
            let [base, sat, val] = rgb_hsv(color);
            hsv_rgb(base + h, sat + s, val + v)
        };
        let main = if c.target == 2 { rgb } else { adjust(rgb) };
        if blend <= 0. {
            return main;
        }
        let sub = if c.target == 1 {
            secondary
        } else {
            adjust(secondary)
        };
        std::array::from_fn(|i| {
            (main[i] as f32 + (sub[i] as f32 - main[i] as f32) * blend.min(1.)).round() as u8
        })
    }
}

#[cfg(test)]
mod tests;
