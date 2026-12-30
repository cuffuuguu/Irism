//! CSP's primary spray tip has a size and a pressure response of its own.
//! Keep the authored brush diameter for linked resizing after a library reload.
use super::*;
use rusqlite::Row;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
struct Channel {
    minimum: f32,
    curve: Vec<[f32; 2]>,
    random_minimum: f32,
}

impl Default for Channel {
    fn default() -> Self {
        Self {
            minimum: 1.,
            curve: Vec::new(),
            random_minimum: 1.,
        }
    }
}

impl Channel {
    fn valid(&self) -> bool {
        (0.0..=1.).contains(&self.minimum)
            && (0.0..=1.).contains(&self.random_minimum)
            && (self.curve.is_empty()
                || ((2..=64).contains(&self.curve.len())
                    && self.curve.first().unwrap()[0] == 0.
                    && self.curve.last().unwrap()[0] == 1.
                    && self.curve.iter().flatten().all(|x| (0.0..=1.).contains(x))
                    && self.curve.iter().any(|p| p[1] > 0.)
                    && self.curve.windows(2).all(|w| w[0][0] < w[1][0])))
    }

    fn read(row: &Row<'_>, key: &str, partial: &mut bool) -> Self {
        let mut channel = Self::default();
        let Some(blob) = row.get_ref(key).ok().and_then(|r| r.as_blob().ok()) else {
            return channel;
        };
        let word = |offset: usize| -> Option<u32> {
            Some(u32::from_be_bytes(
                blob.get(offset..offset + 4)?.try_into().ok()?,
            ))
        };
        let header = word(0).unwrap_or(0) as usize;
        if !(20..=256).contains(&header) || !(header..=8192).contains(&blob.len()) {
            *partial = true;
            return channel;
        }
        let flags = word(8).unwrap_or(0);
        // Other dynamics (such as speed) require their own input channels.
        *partial |= flags & !0x90 != 0;
        if flags & 0x80 != 0 {
            if header >= 28
                && let Some(floor) = word(24).filter(|v| *v <= 100)
            {
                channel.random_minimum = floor as f32 / 100.;
            } else {
                *partial = true;
            }
        }
        if flags & 0x10 != 0 {
            if let Some((minimum, curve)) = sut::pressure(row, key) {
                channel.minimum = minimum;
                channel.curve = curve;
                if !channel.valid() || channel.curve.is_empty() && blob.len() > header {
                    *partial = true;
                    channel.minimum = 1.;
                    channel.curve.clear();
                }
            } else {
                *partial = true;
            }
        }
        channel
    }
    fn factor(&self, q: f32) -> f32 {
        let value = self
            .curve
            .windows(2)
            .find(|pair| q <= pair[1][0])
            .map_or(q, |pair| {
                let [x, y] = pair[0];
                let [u, v] = pair[1];
                y + (q - x) / (u - x) * (v - y)
            });
        self.minimum + (1. - self.minimum) * value
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct SpraySettings {
    source_width: f32,
    size: f32,
    linked: bool,
    density: f32,
    bias: f32,
    angle: f32,
    rotation: u16,
    random_angle: f32,
    size_channel: Channel,
    density_channel: Channel,
}

impl Default for SpraySettings {
    fn default() -> Self {
        Self {
            source_width: 100.,
            size: 5.,
            linked: false,
            density: 1.,
            bias: 0.,
            angle: 0.,
            rotation: 1,
            random_angle: 0.,
            size_channel: Channel::default(),
            density_channel: Channel::default(),
        }
    }
}
impl SpraySettings {
    pub(super) fn valid(&self) -> bool {
        (0.01..=1_000_000.).contains(&self.source_width)
            && (0.01..=2048.).contains(&self.size)
            && (1.0..=10.).contains(&self.density)
            && (-1.0..=1.).contains(&self.bias)
            && self.angle.abs() <= 360.
            && self.rotation <= 0x3ff
            && (0.0..=1.).contains(&self.random_angle)
            && self.size_channel.valid()
            && self.density_channel.valid()
    }
}

// The painter only needs this small, pressure-evaluated description. No
// cloning the control curves or texture data at each stamp.
pub(crate) struct SprayGroup {
    pub diameter: f32,
    pub density: f32,
    pub size_floor: f32,
    pub density_floor: f32,
    pub bias: f32,
    pub angle: f32,
    pub random_angle: f32,
    pub radial: bool,
    pub tangential: bool,
    pub follow: bool,
    pub tilt: bool,
}

impl ImportedBrush {
    pub(super) fn load_spray(&mut self, row: &Row<'_>) {
        let number = |key: &str| row.get::<_, f32>(key).ok().filter(|v| v.is_finite());
        self.mapping.spray = None;
        if number("BrushUseSpray").unwrap_or(0.) == 0. {
            return;
        }
        let source_width = number("BrushSize")
            .unwrap_or(self.preset.size)
            .clamp(0.01, 1_000_000.);
        let size = number("BrushSpraySize").unwrap_or(source_width * 0.05);
        let density = number("BrushSprayDensity").unwrap_or(1.);
        let bias = number("BrushSprayBias").unwrap_or(0.);
        let rotation = number("BrushRotationEffectorInSpray").unwrap_or(1.) as u32;
        let random = number("BrushRotationRandomInSpray").unwrap_or(100.);
        let mut partial = number("BrushSprayUseFixedPoint").unwrap_or(0.) != 0.
            || number("BrushSpraySizeUnit").unwrap_or(0.) != 0.
            || !(0.01..=2048.).contains(&size)
            || !(1.0..=10.).contains(&density)
            || bias.abs() > 100.
            || rotation & !0x3d3 != 0;
        self.mapping.spray = Some(SpraySettings {
            source_width,
            size: size.clamp(0.01, 2048.),
            linked: number("BrushSpraySizeSyncBrushSize").unwrap_or(0.) != 0.,
            density: density.clamp(1., 10.),
            bias: (bias / 100.).clamp(-1., 1.),
            angle: number("BrushRotationInSpray").unwrap_or(0.) % 360.,
            rotation: (rotation & 0x3ff) as u16,
            random_angle: if rotation & 0x80 != 0 {
                (random / 100.).clamp(0., 1.)
            } else {
                0.
            },
            size_channel: Channel::read(row, "BrushSpraySizeEffector", &mut partial),
            density_channel: Channel::read(row, "BrushSprayDensityEffector", &mut partial),
        });
        self.partial |= partial;
    }
    pub(crate) fn is_spray(&self) -> bool {
        self.mapping.spray.is_some()
    }

    pub(crate) fn spray_group(&self, diameter: f32, q: f32) -> Option<SprayGroup> {
        let s = self.mapping.spray.as_ref()?;
        let q = q.clamp(0., 1.);
        let scale = if s.linked {
            diameter / s.source_width
        } else {
            1.
        };
        Some(SprayGroup {
            diameter: (s.size * scale * s.size_channel.factor(q)).clamp(0., 2048.),
            density: s.density * s.density_channel.factor(q),
            size_floor: s.size_channel.random_minimum,
            density_floor: s.density_channel.random_minimum,
            bias: s.bias,
            angle: s.angle.to_radians(),
            random_angle: s.random_angle,
            radial: s.rotation & 0x100 != 0,
            tangential: s.rotation & 0x200 != 0,
            follow: s.rotation & 0x40 != 0 && !self.controls().follow,
            tilt: s.rotation & 0x10 != 0,
        })
    }
}

#[cfg(test)]
mod tests;
