//! CSP material response shared by local .todb and exported .sut presets.
//! Pressure here has already passed the device and brush gamma curves.
use super::*;
use crate::brush::modulation::{Motion, Input};
use rusqlite::Row;
mod finish;

// Automatic pitch as a fraction of the stamp diameter, from the distances
// between impressions in CSP vector strokes, sparse to dense.
pub(super) fn auto_spacing(mode: u8) -> Option<f32> {
    match mode {
        1 => Some(0.12),
        2 => Some(0.08),
        3 => Some(0.04),
        _ => None,
    }
}

/// Evaluate CSP size and opacity graphs as clamped quadratic B-splines. Interior
/// handles are controls, not samples. Solve the x coordinate of the local
/// Bezier segment analytically, without allocating a flattened curve per dab.
pub(super) fn pressure_curve(points: &[[f32; 2]], q: f32) -> f32 {
    if points.len() < 3 {
        return mask::curve(points, q);
    }
    if q <= points[0][0] { return points[0][1]; }
    let last = points.len() - 1;
    if q >= points[last][0] { return points[last][1]; }
    let mut a = points[0];
    for i in 1..last {
        let b = points[i];
        let next = points[i + 1];
        let c = if i + 1 == last { next } else {
            [(b[0] + next[0]) * 0.5, (b[1] + next[1]) * 0.5]
        };
        if q <= c[0] {
            // Rationalized positive root. This form is stable for linear x too.
            let u = b[0] - a[0];
            let dx = q - a[0];
            let den = u + (u * u + (c[0] - b[0] - u) * dx).max(0.).sqrt();
            let t = if den > 0. { (dx / den).clamp(0., 1.) } else { 0. };
            let s = 1. - t;
            return (s * s * a[1] + 2. * s * t * b[1] + t * t * c[1]).clamp(0., 1.);
        }
        a = c;
    }
    points[last][1]
}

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
        // Keep the flat portions of paint-load and flow curves intact.
        // A dry brush may have an explicit threshold before pigment starts.
        self.floor + (1. - self.floor) * mask::curve(&self.points, q)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub(super) struct CspMapping {
    #[serde(skip_serializing_if="Motion::is_empty")]
    size_motion:Motion,
    #[serde(skip_serializing_if="Motion::is_empty")]
    flow_motion:Motion,
    #[serde(skip_serializing_if="Motion::is_empty")]
    opacity_motion:Motion,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    continuous: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    dual_continuous: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    flow: Option<Response>,
    #[serde(skip_serializing_if = "Option::is_none")]
    flow_jitter: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    opacity_jitter: Option<f32>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    adjust_flow: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    thickness: Option<spray::Channel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    interval: Option<spray::Channel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    extended_spacing: Option<f32>,
    amount: Option<Response>,
    density: Option<Response>,
    stretch: Option<Response>,
    bleed: Option<Response>,
    auto_interval: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    speed_stabilization: Option<u8>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    revision_by_speed: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    revision_by_view_scale: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    taper_by_speed: bool,
    // Preserve independent post-stroke controls. They require the complete
    // path and must never masquerade as live smoothing or pressure.
    post_correction: Option<f32>,
    taper: Option<Taper>,
    blur_link_size: bool,
    water_mode: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    perceptual_level: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    blur_unit: Option<u8>,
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
            && self.size_motion.valid()
            && self.flow_motion.valid()
            && self.opacity_motion.valid()
            && self.speed_stabilization.is_none_or(|mode| mode <= 1)
            && self.water_mode <= 2
            && self.perceptual_level.is_none_or(|v| v <= 4)
            && self.blur_unit.is_none_or(|v| matches!(v, 0 | 2) && self.water_mode == 1 && !self.blur_link_size)
            && self.thickness.as_ref().is_none_or(spray::Channel::valid)
            && self.interval.as_ref().is_none_or(spray::Channel::valid)
            && self
                .extended_spacing
                .is_none_or(|v| (0.001..=10.).contains(&v))
            && [self.flow_jitter, self.opacity_jitter]
                .into_iter()
                .flatten()
                .all(|v| (0.0..=1.).contains(&v))
            && self.post_correction.is_none_or(|n| (0.0..=1.).contains(&n))
            && [
                &self.flow,
                &self.amount,
                &self.density,
                &self.stretch,
                &self.bleed,
            ]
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

    pub(super) fn flow_at(&self, q: f32) -> Option<f32> {
        self.flow
            .as_ref()
            .map(|response| response.at(q.clamp(0., 1.)))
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
    csp.continuous = enabled("BrushContinuousPlot");
    csp.dual_continuous = enabled("UseDualBrush") && enabled("DualContinuousPlot");
    // The primary density curve is independent of the alpha curve and
    // watercolour pigment density. Old presets keep the scalar fallback.
    csp.flow = Response::read(row, "BrushFlowEffector");
    csp.adjust_flow = enabled("BrushAdjustFlowByInterval");
    let mut unsupported = false;
    csp.size_motion=Motion::read(row,"BrushSizeEffector",&mut unsupported);
    csp.opacity_motion=Motion::read(row,"BrushOpacityEffector",&mut unsupported);
    csp.flow_motion=Motion::read(row,"BrushFlowEffector",&mut unsupported);
    brush.mapping.size_jitter =
        sut::jitter(row, "BrushSizeEffector", &mut unsupported).unwrap_or(0.);
    csp.flow_jitter = sut::jitter(row, "BrushFlowEffector", &mut unsupported);
    csp.opacity_jitter = sut::jitter(row, "BrushOpacityEffector", &mut unsupported);
    csp.thickness = spray::Channel::active(row, "BrushThicknessEffector", &mut unsupported);
    let d = &mut brush.preset.dynamics;
    // The manual interval is stale when automatic spacing is selected.
    // Approximate the three density grades as fractions of the current
    // pressure-adjusted diameter so later spacing edits still take effect.
    csp.auto_interval = match number("BrushAutoIntervalType").unwrap_or(0.) as i32 {
        mode @ 1..=3 => mode as u8,
        _ => 0,
    };
    if csp.auto_interval == 0 {
        csp.interval = spray::Channel::active(row, "BrushIntervalEffector", &mut unsupported);
        if let Some(value) = number("BrushInterval").map(|v| v / 100.)
            && value > 0.
            && !(0.01..=1.).contains(&value)
        {
            csp.extended_spacing = Some(value.clamp(0.001, 10.));
            if !(0.001..=10.).contains(&value) {
                brush.partial = true;
                brush.mapping.notices.push(BrushNotice::Spacing);
            }
        }
    }
    if unsupported {
        brush.partial = true;
        brush.mapping.notices.push(BrushNotice::Control);
    }
    d.spacing = auto_spacing(csp.auto_interval).unwrap_or(d.spacing);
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
        if csp.post_correction.is_some_and(|v| v > 0.) {
            csp.revision_by_view_scale = enabled("BrushRevisionByViewScale");
            brush.partial = true;
            brush.mapping.notices.push(BrushNotice::PostCorrection);
        }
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
            let taper = Taper {
                by_ratio,
                start: enabled("BrushUseIn").then(|| extent("BrushInRatio", "BrushInLength")),
                end: enabled("BrushUseOut").then(|| extent("BrushOutRatio", "BrushOutLength")),
                targets: active,
            };
            if (taper.start.unwrap_or(0.) > 0. || taper.end.unwrap_or(0.) > 0.)
                && taper.targets.iter().any(|(_, floor)| *floor < 100)
            {
                csp.taper_by_speed = enabled("BrushInOutBySpeed");
                brush.partial = true;
                brush.mapping.notices.push(BrushNotice::Taper);
            }
            csp.taper = Some(taper);
        }
    }
    if d.nib == Nib::Water && enabled("BrushUseWaterColor") {
        csp.water_mode = match number("BrushWaterColor") {
            Some(0.) => 0,
            Some(2.) => 2,
            _ => 1,
        };
        // The five-step control belongs to perceptual mixing exclusively.
        // A standard brush may retain a dormant value from an earlier edit.
        if number("BrushColorMixingMode") == Some(1.) {
            csp.perceptual_level = Some(match number("BrushLMSLinearity") {
                Some(v @ (0. | 1. | 2. | 3. | 4.)) => v as u8,
                _ => 2,
            });
        }
        csp.blur_link_size = enabled("BrushBlurLinkSize");
        // Modes other than blur retain the previous blur editor value.
        let blur = csp.water_mode == 1;
        if blur && number("BrushBlurLinkSize") == Some(0.) {
            csp.blur_unit = match number("BrushBlurUnit") {
                Some(0.) | None => Some(0),
                Some(2.) => Some(2),
                _ => None,
            };
        }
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
    /// Mixing method, optional perceptual correction, and conversion for
    /// fixed blur in pixels per source unit. Old mappings retain relative blur.
    pub(crate) fn csp_mixer(&self, dpi: u16) -> (u8, Option<u8>, Option<f32>) {
        let Some(c) = &self.mapping.csp else {
            return (1, None, None);
        };
        let fixed = c.blur_unit.map(|unit| if unit == 2 { f32::from(dpi) / 25.4 } else { 1. });
        (c.water_mode, c.perceptual_level, fixed)
    }
    /// The main and auxiliary stamps have independent continuous-plot flags.
    pub fn continuous_plot(&self) -> (bool, bool) {
        self.mapping.csp.as_ref().map_or((false, false), |c| {
            (c.continuous, c.dual_continuous && self.mapping.dual.is_some())
        })
    }
    pub(crate) fn size_motion(&self, input:Input)->f32{
        self.mapping.csp.as_ref().map_or(1.,|c|c.size_motion.factor(input))
    }
    pub(crate) fn csp_axes(&self, aspect: f32, q: f32, serial: u32, input:Input) -> [f32; 2] {
        let pattern = self.mapping.pattern.as_ref();
        let base = if aspect == 1. {
            pattern.and_then(|v| v.thickness_overflow).unwrap_or(aspect)
        } else {
            aspect
        };
        let scale = self.mapping
            .csp
            .as_ref()
            .and_then(|c| c.thickness.as_ref())
            .map_or(base, |curve| (base * curve.at(q, serial, 43,input)).clamp(0.01,4.));
        if pattern.is_some_and(|v| v.horizontal_thickness) {
            [scale, 1.]
        } else {
            [1., scale]
        }
    }

    // The stored slider is bounded to 1–100%. Preserve wider authored gaps
    // while the slider is untouched. Randomness is keyed by stamp index.
    fn interval(&self, d: Dynamics, q: f32, serial: u32, input:Input) -> f32 {
        let Some(c) = &self.mapping.csp else {
            return d.spacing;
        };
        let spacing = if d.spacing == self.preset.dynamics.spacing {
            match (c.auto_interval, d.spacing) {
                // Previously imported presets kept the old auto spacing.
                (1, 0.02) | (2, 0.05) | (3, 0.10) =>
                    auto_spacing(c.auto_interval).unwrap_or(d.spacing),
                _ => c.extended_spacing.unwrap_or(d.spacing),
            }
        } else {
            d.spacing
        };
        spacing
            * c.interval
                .as_ref()
                .map_or(1., |curve| curve.at(q, serial, 47,input))
    }

    pub(crate) fn stamp_flow_motion(&self, q: f32, d: Dynamics, serial: u32, input:Input) -> (f32, f32) {
        let pressure = self.flow_at(q);
        let Some(c) = &self.mapping.csp else {
            return (d.flow, pressure);
        };
        let variation = |depth: Option<f32>, channel| {
            depth.map_or(1., |v| 1. - v * crate::brush::noise(0, channel, serial))
        };
        let f = pressure * variation(c.flow_jitter, 37) * c.flow_motion.factor(input);
        let opacity = variation(c.opacity_jitter, 41) * c.opacity_motion.factor(input);
        if !c.adjust_flow {
            return if f>1. { ((d.flow*f).min(1.),opacity) }else{ (d.flow, f * opacity) };
        }
        // Match the independent secondary stream's transmittance model.
        // At 10% spacing one impression has the nominal flow.
        let flow = (d.flow * f).clamp(0., 1.);
        let flow = if flow > 0. && flow < 1. {
            1. - (1. - flow).powf((self.interval(d, q, serial,input) * 10.).clamp(0.01, 10.))
        } else {
            flow
        };
        (flow, opacity)
    }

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

    pub(crate) fn csp_spacing_motion(&self, d: Dynamics, diameter: f32, q: f32, serial: u32,input:Input) -> f32 {
        let mut width = (diameter * self.size_motion(input)).min(2048.);
        // A spray can lay down particles wider than its scatter radius.
        // Respect hand-set intervals and never increase the stamp count for
        // fine mist by substituting a smaller particle diameter.
        let auto = d.spacing == self.preset.dynamics.spacing
            && self.mapping.csp.as_ref().and_then(|c| auto_spacing(c.auto_interval)).is_some();
        if auto && let Some(group) = self.spray_motion(diameter, q, input) {
            width = width.max(group.diameter);
        }
        (width * self.interval(d, q, serial, input)).max(0.42)
    }
}
