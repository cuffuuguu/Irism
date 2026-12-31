//! CSP brush-tip order, independent colour controls and paper response.
//! The rasterizer keeps paper in canvas space, even for a rotating tip.
use super::*;
use crate::brush::modulation::{Input, Motion};
use crate::{Rgb, brush::noise, hsv_rgb, rgb_hsv};
use rusqlite::Row;
mod texture;
pub(super) use texture::{TextureDab, TextureResponse};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct PatternSettings {
    order: u8,
    flip: [u8; 2],
    // Keep existing library JSON fields and their order.
    #[serde(flatten)]
    pub(super) paper: TextureResponse,
    colour: Option<Box<Colour>>,
    // Direction is independent of the numeric thickness curve. Profiles
    // imported before this field keep the original generic tilt behavior.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pen_direction: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pen_twist: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(super) horizontal_thickness: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) thickness_overflow: Option<f32>,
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
    #[serde(default, skip_serializing_if = "Motion::is_empty")]
    motion: Motion,
}

impl Response {
    fn valid(&self) -> bool {
        self.motion.valid()
            && self.random.is_none_or(|x| (-1. ..=1.).contains(&x))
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
        let bytes = match row.get_ref(key) {
            Ok(rusqlite::types::ValueRef::Blob(v)) => v,
            Err(_) | Ok(rusqlite::types::ValueRef::Null) => return Self::default(),
            Ok(_) => {
                *partial = true;
                return Self::default();
            }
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
            // Do not accidentally use the adjacent tilt graph as pressure.
            // Older single-curve presets can omit the length word entirely.
            let length = if header >= 36 { word(32) } else { None };
            let matches_table = result.pressure.as_ref().is_some_and(|(_, c)| {
                let len = 12 + 16 * c.len();
                match length {
                    None => true,
                    Some(0) => bytes.len() == header + len && flags & 0x60 == 0,
                    Some(n) => n == len as i32,
                }
            });
            if !result.valid()
                || !matches_table
                || !word(12).is_some_and(|n| (0..=100).contains(&n))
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
        if flags & 0x60 != 0 {
            result.motion = Motion::read(row, key, partial);
        }
        *partial |= flags & !0xf0 != 0;
        result
    }
    fn factor(&self, p: f32, random: f32, input: Input) -> f32 {
        let sensitivity = self.pressure.as_ref().map_or(1., |(floor, points)| {
            let pressure = if p.is_finite() { p.clamp(0., 1.) } else { 0. };
            floor + (1. - floor) * mask::curve(points, pressure)
        });
        sensitivity
            * self.random.map_or(1., |min| min + (1. - min) * random)
            * self.motion.factor(input)
    }
}

impl PatternSettings {
    pub(super) fn valid(&self) -> bool {
        self.order <= 5
            && self
                .thickness_overflow
                .is_none_or(|v| (1.0..=4.).contains(&v))
            && self.flip.iter().all(|v| *v <= 3)
            && self.paper.valid()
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
}

impl ImportedBrush {
    pub(crate) fn csp_pen_direction(&self) -> bool {
        self.mapping
            .pattern
            .as_ref()
            .is_some_and(|p| p.pen_direction)
    }

    pub(crate) fn csp_pen_twist(&self) -> bool {
        self.mapping.pattern.as_ref().is_some_and(|p| p.pen_twist)
    }

    pub(super) fn load_pattern(&mut self, row: &Row<'_>) {
        let value = |key: &str| row.get::<_, f32>(key).ok().filter(|n| n.is_finite());
        let num = |key: &str| value(key).unwrap_or_default();
        let flag = |key: &str| num(key) != 0.;
        let mut partial = false;
        let mut settings = PatternSettings::default();
        let vertical = value("BrushVerticalThicknes").or_else(|| value("BrushVerticalThickness"));
        settings.horizontal_thickness = vertical == Some(0.);
        partial |= vertical.is_some_and(|v| v != 0. && v != 1.);
        if let Some(thickness) = value("BrushThickness") {
            // Keep the source ratio when it exceeds the brush editor's
            // 100% slider. Editing the slider selects its own value.
            if thickness > 100. {
                settings.thickness_overflow = Some(thickness.min(400.) * 0.01);
            }
            partial |= !(5.0..=400.).contains(&thickness);
        }
        let controls = &mut self.mapping.controls;
        if let Some(raw) = value("BrushRotationEffector") {
            // CSP PRO 5.2.2 orientation popup, checked against the selected
            // variants: 0x13 pen direction; 0x23 barrel rotation. Numeric
            // effectors use a different encoding for these same bits.
            let flags = raw as u32;
            partial |= raw != flags as f32 || flags & !0xf3 != 0;
            partial |= (flags & 0x70).count_ones() > 1;
            if flags & 0x20 != 0 {
                settings.pen_twist = true;
                self.partial = true;
                self.mapping.notices.push(BrushNotice::PenRotation);
            }
            controls.follow = flags & 0x40 != 0;
            if flags & 0x10 != 0 {
                settings.pen_direction = true;
                self.preset.dynamics.tilt = true;
            }
            self.mapping.angle_jitter = if flags & 0x80 != 0 {
                let scale = value("BrushRotationRandomScale").unwrap_or(100.);
                partial |= !(0. ..=100.).contains(&scale);
                scale.clamp(0., 100.) * 0.01
            } else {
                0.
            };
        }
        if !self.shapes.is_empty() {
            let order =
                value("BrushPatternOrderType2").unwrap_or_else(|| num("BrushPatternOrderType"));
            if (0. ..=5.).contains(&order) && order.fract() == 0. {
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
            settings.paper = TextureResponse::read(row, "", &mut partial);
            if settings.paper.per_plot() {
                self.preset.dynamics.build_up = true;
            }
            if settings.paper.approximate() {
                self.partial = true;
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
            // A true grayscale tip has a one-byte sub-colour plane. Preview
            // silhouettes without such a channel cannot recover this split.
            if colour.dab.iter().chain(&colour.stroke).any(|&v| v != 0.) {
                lost_colour |= self
                    .shapes
                    .iter()
                    .any(|v| v.inks().is_some_and(|ink| ink.len() == 3 * v.bytes().len()));
            }
            lost_colour |= colour.target == 2
                && self
                    .shapes
                    .iter()
                    .any(|v| !v.inks().is_some_and(|ink| ink.len() == v.bytes().len()));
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

    pub(crate) fn pattern_pair_motion(
        &self,
        rgb: Rgb,
        secondary: Rgb,
        serial: u32,
        pressure: f32,
        seed: u32,
        input: Input,
    ) -> (Rgb, Rgb) {
        let Some(c) = self
            .mapping
            .pattern
            .as_ref()
            .and_then(|s| s.colour.as_deref())
        else {
            return (rgb, secondary);
        };
        let [h, s, v, blend] = std::array::from_fn(|i| {
            let dynamic = c.dynamics[i].factor(pressure, noise(i, 211, serial ^ seed), input);
            let stroke = noise(i, 233, seed);
            c.dab[i] * dynamic + c.stroke[i] * if i == 3 { stroke } else { stroke * 2. - 1. }
        });
        let adjust = |color| {
            let [base, sat, val] = rgb_hsv(color);
            hsv_rgb(base + h, sat + s, val + v)
        };
        let main = if c.target == 2 { rgb } else { adjust(rgb) };
        let sub = if c.target == 1 {
            secondary
        } else {
            adjust(secondary)
        };
        if blend <= 0. {
            return (main, sub);
        }
        (
            std::array::from_fn(|i| {
                (main[i] as f32 + (sub[i] as f32 - main[i] as f32) * blend.min(1.)).round() as u8
            }),
            sub,
        )
    }
}
