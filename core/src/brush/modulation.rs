//! Additional numeric SUT effectors. Flags here refer to *numeric* channels;
//! rotation and orientation fields use a separate enumeration. Angular and
//! velocity calibration remain approximations of the source application.
use super::Sample;
use rusqlite::Row;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Input {
    // No tilt is a perpendicular pen. Keep that the default, even without
    // a pressure-sensitive device or when drawing an import preview.
    inclination: f32,
    slopes: [f32; 2],
    twist: Option<f32>,
    speed: Option<f32>,
}

impl Input {
    pub(crate) fn new(tilt: [f32; 2], speed: Option<f32>) -> Self {
        let slopes = if tilt == [0., 0.] || !tilt.iter().all(|x| x.is_finite()) {
            [0., 0.]
        } else {
            // WinTab and Ink are already converted to degrees from the
            // surface normal in each axis. Combine slopes, not degrees.
            tilt.map(|v| v.clamp(-89.999, 89.999).to_radians().tan())
        };
        Self {
            inclination: if slopes == [0., 0.] {
                0.
            } else {
                slopes[0].hypot(slopes[1]).atan() * std::f32::consts::FRAC_2_PI
            },
            slopes,
            twist: None,
            speed: speed.filter(|v| v.is_finite() && *v >= 0.),
        }
    }
    /// Radians clockwise in canvas coordinates. An upright pen cannot
    /// provide a direction. Its barrel rotation is a separate input.
    pub(crate) fn azimuth(&self) -> Option<f32> {
        let [x, y] = self.slopes;
        (x != 0. || y != 0.).then(|| y.atan2(x))
    }
    pub(crate) fn with_twist(mut self, degrees: Option<f32>) -> Self {
        self.twist = degrees
            .filter(|x| (0.0..360.).contains(x))
            .map(f32::to_radians);
        self
    }
    pub(crate) fn twist(&self) -> Option<f32> {
        self.twist
    }
}

/// Measured in document pixels/ms, matching the stabilization path. An
/// untimed stroke has no velocity channel, distinct from a stationary pen.
pub(super) fn velocity(a: Sample, p: Sample, dist: f32, previous: Option<f32>) -> Option<f32> {
    match p.ms.wrapping_sub(a.ms) {
        0 => previous,
        ms @ 1..=1000 => Some(dist / ms as f32),
        _ => None,
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Motion {
    tilt: Option<Graph>,
    speed: Option<Graph>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Graph {
    min: f32,
    max: f32,
    knots: Vec<[f32; 2]>,
}

fn word(data: &[u8], offset: usize) -> Option<usize> {
    Some(u32::from_be_bytes(data.get(offset..offset.checked_add(4)?)?.try_into().ok()?) as usize)
}

impl Graph {
    fn valid(&self) -> bool {
        (0.0..=1.).contains(&self.min)
            && (self.min..=10.).contains(&self.max)
            && (2..=64).contains(&self.knots.len())
            && self.knots[0][0] == 0.
            && self.knots.last().is_some_and(|p| p[0] == 1.)
            && self.knots.windows(2).all(|pair| pair[0][0] < pair[1][0])
            && self.knots.iter().flatten().all(|v| (0.0..=1.).contains(v))
    }
    fn parse(data: &[u8], min: usize, max: usize) -> Option<Self> {
        let count = word(data, 4)?;
        if word(data, 0)? != 12
            || word(data, 8)? != 16
            || !(2..=64).contains(&count)
            || data.len() != 12 + count * 16
        {
            return None;
        }
        let mut knots = Vec::with_capacity(count);
        for pair in data[12..].chunks_exact(16) {
            let x = f64::from_be_bytes(pair[..8].try_into().ok()?) as f32;
            let y = f64::from_be_bytes(pair[8..].try_into().ok()?) as f32;
            knots.push([x, y]);
        }
        let result = Self {
            min: min as f32 / 100.,
            max: max as f32 / 100.,
            knots,
        };
        result.valid().then_some(result)
    }
    fn at(&self, x: f32) -> f32 {
        let [mut a, mut b] = self.knots[0];
        for &[u, v] in &self.knots[1..] {
            if x <= u {
                let value = b + (v - b) * ((x - a) / (u - a));
                return self.min + (self.max - self.min) * value;
            }
            a = u;
            b = v;
        }
        self.min + (self.max - self.min) * b
    }
}

impl Motion {
    // In both observed headers the pressure and tilt table lengths live
    // at 32 and 36. The 48-byte variant adds a velocity length at 44.
    // Tables may be present but disabled. Always advance by their lengths.
    pub(crate) fn read(row: &Row<'_>, key: &str, partial: &mut bool) -> Self {
        let Some(data) = row.get_ref(key).ok().and_then(|v| v.as_blob().ok()) else {
            return Self::default();
        };
        let flags = word(data, 8).unwrap_or(0);
        if flags & 0x60 == 0 {
            return Self::default();
        }
        let Some(header @ (44 | 48)) = word(data, 0).filter(|v| *v <= data.len()) else {
            *partial = true;
            return Self::default();
        };
        let pressure = word(data, 32).unwrap_or(0);
        let tilt = word(data, 36).unwrap_or(0);
        let speed = if header == 48 {
            word(data, 44).unwrap_or(0)
        } else {
            0
        };
        let mut result = Self::default();
        let tables = || {
            let start = header.checked_add(pressure)?;
            let mid = start.checked_add(tilt)?;
            let end = mid.checked_add(speed)?;
            (end == data.len()).then_some((start, mid, end))
        };
        let Some((start, mid, end)) = tables() else {
            *partial = true;
            return result;
        };
        if flags & 0x20 != 0 {
            result.tilt = Graph::parse(
                &data[start..mid],
                word(data, 16).unwrap(),
                word(data, 40).unwrap(),
            );
            *partial |= result.tilt.is_none();
        }
        if flags & 0x40 != 0 {
            let floor = word(data, 20).unwrap();
            result.speed = if header == 44 && floor <= 100 {
                // Before the third graph, the only control is how far the
                // response may fall as velocity increases.
                Some(Graph {
                    min: floor as f32 / 100.,
                    max: 1.,
                    knots: vec![[0., 1.], [1., 0.]],
                })
            } else {
                Graph::parse(&data[mid..end], floor, 100)
            };
            *partial |= result.speed.is_none();
        }
        result
    }
    pub(crate) fn valid(&self) -> bool {
        self.tilt.as_ref().is_none_or(Graph::valid)
            && self.speed.as_ref().is_none_or(|g| g.valid() && g.max == 1.)
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.tilt.is_none() && self.speed.is_none()
    }
    pub(crate) fn factor(&self, input: Input) -> f32 {
        let incline = self
            .tilt
            .as_ref()
            .map_or(1., |g| g.at(1. - input.inclination));
        // Saturation at 1.6 px/ms uses Irism's existing velocity scale.
        let speed = self
            .speed
            .as_ref()
            .zip(input.speed)
            .map_or(1., |(g, v)| g.at((v / 1.6).min(1.)));
        incline * speed
    }
}
