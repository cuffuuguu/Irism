//! CSP material response shared by local .todb and exported .sut presets.
//! Pressure here has already passed the device and brush gamma curves.
use super::*;
use rusqlite::Row;
mod finish;

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Response {
    floor: f32,
    points: Vec<[f32; 2]>,
}
impl Response {
    fn read(row: &Row<'_>, key: &str) -> Option<Self> {
        let (floor, points) = sut::pressure(row, key)?;
        // An inactive pressure channel is constant, not a linear ramp.
        // Do not turn missing/truncated control blocks or dormant all-zero
        // editor points into a pressure ramp. A real falling curve may end
        // at zero and is still meaningful when other knots are nonzero.
        let channel = Self { floor, points };
        (floor < 1. && channel.valid()).then_some(channel)
    }
    fn valid(&self) -> bool {
        (0.0..=1.).contains(&self.floor)
            && (2..=64).contains(&self.points.len())
            && self.points[0][0] == 0.
            && self.points.last().is_some_and(|p| p[0] == 1.)
            && self.points.iter().any(|p| p[1] > 0.)
            && self.points.windows(2).all(|pair| pair[0][0] < pair[1][0])
            && self.points.iter().flatten().all(|v| (0.0..=1.).contains(v))
    }
    fn at(&self, q: f32) -> f32 {
        let mut last = [0., 0.];
        for &[x, y] in &self.points {
            if q <= x {
                let value = if x == last[0] {
                    y
                } else {
                    last[1] + (y - last[1]) * ((q - last[0]) / (x - last[0]))
                };
                return self.floor + (1. - self.floor) * value;
            }
            last = [x, y];
        }
        self.floor + (1. - self.floor) * last[1]
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub(super) struct CspMapping {
    amount: Option<Response>,
    density: Option<Response>,
    stretch: Option<Response>,
    bleed: Option<Response>,
    auto_interval: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    speed_stabilization: Option<u8>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    revision_by_speed: bool,
    // Preserve independent post-stroke controls. They require the complete
    // path and must never masquerade as live smoothing or pressure.
    post_correction: Option<f32>,
    taper: Option<Taper>,
    blur_link_size: bool,
    water_mode: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Taper {
    by_ratio: bool,
    start: Option<f32>,
    end: Option<f32>,
    targets: Vec<(u32, u8)>,
}

impl CspMapping {
    pub(super) fn valid(&self) -> bool {
        self.auto_interval <= 3
            && self.speed_stabilization.is_none_or(|mode| mode <= 1)
            && self.water_mode <= 2
            && self.post_correction.is_none_or(|n| (0.0..=1.).contains(&n))
            && [&self.amount, &self.density, &self.stretch, &self.bleed]
                .into_iter()
                .flatten()
                .all(Response::valid)
            && self.taper.as_ref().is_none_or(|t| {
                t.targets.len() <= 64
                    && t.targets.iter().all(|(_, n)| *n <= 100)
                    && [t.start, t.end]
                        .into_iter()
                        .flatten()
                        .all(|v| v.is_finite() && v >= 0. && (!t.by_ratio || v <= 100.))
            })
    }
}

fn targets(row: &Row<'_>) -> Vec<(u32, u8)> {
    let Ok(data) = row.get::<_, Vec<u8>>("BrushInOutTarget") else {
        return vec![];
    };
    let Some(header) = data.get(..12) else {
        return vec![];
    };
    let word = |b: &[u8]| u32::from_be_bytes(b[..4].try_into().unwrap());
    if word(header) != 12 || word(&header[8..]) != 12 {
        return vec![];
    }
    data[12..]
        .chunks_exact(12)
        .take((word(&header[4..]) as usize).min(64))
        .filter(|b| word(&b[4..]) != 0)
        .map(|b| (word(b), word(&b[8..]).min(100) as u8))
        .collect()
}

pub(super) fn configure(row: &Row<'_>, brush: &mut ImportedBrush) {
    let number = |key: &str| row.get::<_, f32>(key).ok().filter(|x| x.is_finite());
    let enabled = |key: &str| number(key).is_some_and(|v| v != 0.);
    let pct = |key: &str, default: f32| (number(key).unwrap_or(default) / 100.).clamp(0., 1.);
    let mut csp = CspMapping::default();
    let d = &mut brush.preset.dynamics;
    // The manual interval is stale when automatic spacing is selected.
    // Approximate the three density grades as fractions of the current
    // pressure-adjusted diameter so later spacing edits still take effect.
    csp.auto_interval = match number("BrushAutoIntervalType").unwrap_or(0.) as i32 {
        mode @ 1..=3 => mode as u8,
        _ => 0,
    };
    d.spacing = match csp.auto_interval {
        1 => 0.02,
        2 => 0.05,
        3 => 0.10,
        _ => d.spacing,
    };
    if enabled("FlickerReductionBySpeed") {
        csp.speed_stabilization = match number("FlickerReductionBySpeedType") {
            Some(1.) => Some(1),
            Some(0.) | None => Some(0),
            _ => None,
        };
    }
    if enabled("BrushUseRevision") {
        csp.post_correction = Some(pct("BrushRevision", 0.));
        csp.revision_by_speed = enabled("BrushRevisionBySpeed");
        brush.partial |= csp.post_correction.is_some_and(|v| v > 0.);
    }
    if enabled("BrushUseIn") || enabled("BrushUseOut") {
        let active = targets(row);
        if !active.is_empty() {
            let by_ratio = number("BrushInOutType") == Some(1.);
            let extent = |ratio: &str, length: &str| {
                if by_ratio {
                    pct(ratio, 0.) * 100.
                } else {
                    number(length).unwrap_or(0.).max(0.)
                }
            };
            csp.taper = Some(Taper {
                by_ratio,
                start: enabled("BrushUseIn").then(|| extent("BrushInRatio", "BrushInLength")),
                end: enabled("BrushUseOut").then(|| extent("BrushOutRatio", "BrushOutLength")),
                targets: active,
            });
            brush.partial = true;
        }
    }
    if d.nib == Nib::Water && enabled("BrushUseWaterColor") {
        csp.water_mode = number("BrushWaterColor").unwrap_or(1.).clamp(0., 2.) as u8;
        csp.blur_link_size = enabled("BrushBlurLinkSize");
        // Modes other than blur retain the previous blur editor value.
        let blur = csp.water_mode == 1;
        brush.mapping.controls.csp = Some(CspPaint {
            amount: pct("BrushMixColor", 100.),
            density: pct("BrushMixAlpha", 100.),
            stretch: pct("BrushMixColorExtension", 0.),
            bleed: if blur { pct("BrushBlur", 0.) } else { 0. },
        });
        csp.amount = Response::read(row, "BrushMixColorEffector");
        csp.density = Response::read(row, "BrushMixAlphaEffector");
        csp.stretch = Response::read(row, "BrushMixColorExtensionEffector");
        if blur {
            csp.bleed = Response::read(row, "BrushBlurEffector");
        }
    }
    brush.mapping.csp = Some(csp);
}

impl ImportedBrush {
    pub(crate) fn csp_paint_at(&self, q: f32) -> Option<CspPaint> {
        let mut paint = self.controls().csp?;
        let Some(mapping) = self.mapping.csp.as_ref() else {
            return Some(paint);
        };
        let pressure = if q.is_finite() { q.clamp(0., 1.) } else { 0. };
        let apply = |value: f32, channel: &Option<Response>| {
            (value * channel.as_ref().map_or(1., |r| r.at(pressure))).clamp(0., 1.)
        };
        paint.amount = apply(paint.amount, &mapping.amount);
        paint.density = apply(paint.density, &mapping.density);
        paint.stretch = apply(paint.stretch, &mapping.stretch);
        paint.bleed = apply(paint.bleed, &mapping.bleed);
        Some(paint)
    }

    /// CSP auto-interval grades were resolved at load time. Keep subpixel
    /// strokes bounded without overriding a subsequent manual spacing edit.
    pub(crate) fn csp_spacing(&self, d: Dynamics, diameter: f32) -> f32 {
        (diameter * d.spacing).max(0.42)
    }
}

#[cfg(test)]
mod tests;
