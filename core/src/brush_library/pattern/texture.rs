//! Resolve sensor and random inputs once per dab. A paper sample is still
//! evaluated per pixel in canvas coordinates, independently for either tip.
use super::{Input, Response, Row, noise};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::brush_library) struct TextureResponse {
    texture: u8,
    brightness: f32,
    contrast: f32,
    stress: bool,
    density: Response,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    per_plot: bool,
}

#[derive(Clone, Copy, Debug)]
pub(in crate::brush_library) struct TextureDab {
    mode: u8,
    gain: f32,
    bias: f32,
    stress: bool,
    density: f32,
}

impl TextureResponse {
    pub(in crate::brush_library) fn read(row: &Row<'_>, prefix: &str, partial: &mut bool) -> Self {
        let key = |field: &str| format!("{prefix}Texture{field}");
        let mut number = |field: &str, lo: f32, hi: f32, integer: bool| {
            let name = key(field);
            if let Ok(v) = row.get::<_, f32>(name.as_str()) {
                if (lo..=hi).contains(&v) && (!integer || v.fract() == 0.) {
                    return v;
                }
                *partial = true;
            } else if row
                .get_ref(name.as_str())
                .is_ok_and(|v| !matches!(v, rusqlite::types::ValueRef::Null))
            {
                *partial = true;
            }
            0.
        };
        Self {
            texture: number("CompositeMode", 0., 9., true) as u8,
            brightness: number("Brightness", -100., 100., false) * 0.01,
            contrast: number("Contrast", -100., 100., false) * 0.01,
            stress: number("StressDensity", 0., 1., true) == 1.,
            per_plot: number("ForPlot", 0., 1., true) == 1.,
            density: Response::read(row, &key("DensityEffector"), false, partial),
        }
    }

    pub(in crate::brush_library) fn valid(&self) -> bool {
        self.texture <= 9
            && self.brightness.abs() <= 1.
            && self.contrast.abs() <= 1.
            && self.density.valid()
            && self.density.random.is_none_or(|n| n >= 0.)
    }

    pub(in crate::brush_library) fn per_plot(&self) -> bool {
        self.per_plot
    }

    // A paper that can raise coverage above that of the untextured
    // stroke needs pigment outside its existing mask. Keep its original
    // approximated per-dab path rather than clipping the blend.
    pub(in crate::brush_library) fn attenuate_stroke(&self) -> bool {
        !self.per_plot && matches!(self.texture, 0..=4 | 9)
    }

    pub(in crate::brush_library) fn approximate(&self) -> bool {
        // The mode names alone do not establish CSP's blending equations.
        // Preserve the import notice until reference strokes are available.
        self.texture > 1
    }

    pub(in crate::brush_library) fn for_dab(
        &self,
        pressure: f32,
        input: Input,
        serial: u32,
        seed: u32,
    ) -> TextureDab {
        let gain = if self.contrast > 0. {
            1. / (1. - self.contrast).max(0.01)
        } else {
            1. + self.contrast
        };
        // Library profiles store B / 100. Applying that value directly to a
        // normalised sample would turn B=70 into a 178.5-level offset and
        // flatten every input when C=-70. Use the editor's ClipBrightness
        // convention: offset by B levels before increasing contrast, after
        // decreasing it. Keep the original fractional B in the profile.
        let offset = self.brightness * (100. / 255.) * gain.max(1.);
        let random = self
            .density
            .random
            .map_or(1., |_| noise(0, 123, serial ^ seed));
        TextureDab {
            mode: self.texture,
            gain,
            bias: 0.5 + offset,
            stress: self.stress,
            density: self.density.factor(pressure, random, input),
        }
    }
}

impl crate::brush_library::mask::CustomDab<'_> {
    /// Rebuild the preview from the pre-stroke pixel and accumulated wet
    /// colour. Using already textured pixels here would fill the grain when
    /// the pen crosses the same spot. Mix in premultiplied alpha so an empty
    /// background cannot tint a partially transparent stroke.
    pub(crate) fn project_wet(
        &self,
        [x, y]: [usize; 2],
        pressure: f32,
        base: &[u8],
        raw: &[u8; 6],
        dst: &mut [u8],
    ) -> u8 {
        let coverage = raw[4];
        let amount = (f32::from(raw[5])
            * self.apply_texture(x, y, f32::from(coverage) / 255., pressure)).round() as u8;
        if amount == 0 {
            dst.copy_from_slice(base);
            return 0;
        }
        if amount >= coverage {
            dst.copy_from_slice(&raw[..4]);
            return coverage;
        }
        let a = u32::from(base[3]) * u32::from(coverage - amount);
        let b = u32::from(raw[3]) * u32::from(amount);
        let sum = a + b;
        let total = u32::from(coverage);
        dst[3] = ((sum + total / 2) / total) as u8;
        if dst[3] == 0 {
            dst.fill(0);
        } else {
            for i in 0..3 {
                dst[i] = ((u32::from(base[i]) * a + u32::from(raw[i]) * b + sum / 2) / sum) as u8;
            }
        }
        amount
    }
}

impl TextureDab {
    #[inline]
    pub(in crate::brush_library) fn apply(self, alpha: f32, value: f32, depth: f32) -> f32 {
        let a = alpha.clamp(0., 1.);
        // Do not saturate individual effects before combining with the
        // user's base density. A tilt gain may legitimately exceed 100%.
        let amount = (depth * self.density).clamp(0., 1.);
        if a == 0. || amount == 0. {
            return a;
        }
        let mut grain = ((value - 0.5) * self.gain + self.bias).clamp(0., 1.);
        if self.stress {
            grain = grain * grain * (3. - 2. * grain);
        }
        let loss = 1. - grain;
        let result = match self.mode {
            0 => a * (1. - loss * loss),
            1 => a * grain,
            2 => (a - loss).max(0.),
            3 => a.min(grain),
            4 => a * (1. - 4. * a * (1. - a) * loss),
            5 | 6 if a < 0.5 => 2. * a * grain,
            5 | 6 => 1. - 2. * (1. - a) * loss,
            7 if loss <= a => 1.,
            7 => a / loss,
            8 if a + grain > 1. => 1.,
            8 => 0.,
            9 => a * (1. - (1. - a) * loss),
            _ => a,
        };
        (a + (result - a) * amount).clamp(0., 1.)
    }
}
