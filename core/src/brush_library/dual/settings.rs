use super::*;
use rusqlite::Row;

// Preserve an inactive channel as constant. Random is independent of pen
// pressure, evaluated per stamp, never while computing the next interval.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Response {
    floor: f32,
    random: f32,
    points: Vec<[f32; 2]>,
}
impl Default for Response {
    fn default() -> Self {
        Self {
            floor: 1.,
            random: 0.,
            points: vec![],
        }
    }
}
impl Response {
    fn read(row: &Row<'_>, key: &str, unsupported: &mut bool) -> Self {
        let Some((floor, points)) = sut::pressure(row, key) else {
            return Self::default();
        };
        let Ok(data) = row
            .get_ref(key)
            .and_then(|r| r.as_blob().map_err(Into::into))
        else {
            return Self::default();
        };
        let word = |at: usize| {
            data.get(at..at + 4)
                .map(|b| u32::from_be_bytes(b.try_into().unwrap()))
                .unwrap_or(0)
        };
        let flags = word(8);
        *unsupported |= flags & !(0x10 | 0x80) != 0;
        let random = if flags & 0x80 != 0 && word(0) >= 28 {
            1. - word(24).min(100) as f32 / 100.
        } else {
            0.
        };
        let out = Self {
            floor,
            random,
            points,
        };
        if out.valid() {
            out
        } else {
            *unsupported = true;
            Self::default()
        }
    }
    fn valid(&self) -> bool {
        (0.0..=1.).contains(&self.floor)
            && (0.0..=1.).contains(&self.random)
            && self.points.len() <= 64
            && self.points.iter().flatten().all(|v| (0.0..=1.).contains(v))
            && self.points.windows(2).all(|p| p[0][0] < p[1][0])
    }
    pub(super) fn at(&self, q: f32) -> f32 {
        let q = if q.is_finite() { q.clamp(0., 1.) } else { 0. };
        if self.floor == 1. {
            return 1.;
        }
        let mut v = q;
        let mut prev = [0., 0.];
        for &[x, y] in &self.points {
            if x >= q {
                v = if x == prev[0] {
                    y
                } else {
                    prev[1] + (y - prev[1]) * (q - prev[0]) / (x - prev[0])
                };
                break;
            }
            prev = [x, y];
            v = y;
        }
        self.floor + (1. - self.floor) * v
    }
    pub(super) fn variation(&self, seed: u32, channel: usize) -> f32 {
        if self.random == 0. {
            1.
        } else {
            1. - self.random * crate::brush::noise(71, channel, seed)
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct DualSettings {
    pub(in crate::brush_library) pattern: bool,
    pub(super) mode: u8,
    pub(super) base: f32,
    pub(super) linked: bool,
    pub(super) hardness: f32,
    pub(super) aa: u8,
    pub(super) thickness: f32,
    pub(super) vertical: bool,
    pub(super) flip: [u8; 2],
    pub(super) follow: bool,
    pub(super) spin: f32,
    pub(super) flow: f32,
    pub(super) adjust_flow: bool,
    pub(super) interval: f32,
    pub(super) size_curve: Response,
    pub(super) flow_curve: Response,
    pub(super) aspect_curve: Response,
    pub(super) interval_curve: Response,
    pub(super) spray: Option<Spray>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Spray {
    pub(super) size: f32,
    pub(super) linked: bool,
    pub(super) density: u8,
    pub(super) bias: f32,
    pub(super) size_curve: Response,
    pub(super) density_curve: Response,
}
impl Default for DualSettings {
    fn default() -> Self {
        Self {
            pattern: false,
            mode: 1,
            base: 64.,
            linked: true,
            hardness: 1.,
            aa: 2,
            thickness: 1.,
            vertical: true,
            flip: [0; 2],
            follow: false,
            spin: 0.,
            flow: 1.,
            adjust_flow: false,
            interval: 0.1,
            size_curve: Response::default(),
            flow_curve: Response::default(),
            aspect_curve: Response::default(),
            interval_curve: Response::default(),
            spray: None,
        }
    }
}
impl DualSettings {
    pub(in crate::brush_library) fn valid(&self) -> bool {
        self.mode <= 12
            && (0.25..=2048.).contains(&self.base)
            && self.aa <= 3
            && self.flip.iter().all(|&x| x <= 2)
            && (0.01..=4.).contains(&self.thickness)
            && (0.001..=10.).contains(&self.interval)
            && [self.spin, self.flow, self.hardness]
                .iter()
                .all(|v| (0.0..=1.).contains(v))
            && [
                &self.size_curve,
                &self.flow_curve,
                &self.aspect_curve,
                &self.interval_curve,
            ]
            .iter()
            .all(|c| c.valid())
            && self.spray.as_ref().is_none_or(|s| {
                (0.1..=2048.).contains(&s.size)
                    && (1..=32).contains(&s.density)
                    && (-1.0..=1.).contains(&s.bias)
                    && s.size_curve.valid()
                    && s.density_curve.valid()
            })
    }

    pub(super) fn diameter(&self, nominal: f32, scale: f32, q: f32) -> f32 {
        let d = if self.linked { nominal } else { self.base };
        (d * scale * self.size_curve.at(q)).clamp(0., 2048.)
    }
}

impl ImportedBrush {
    pub(in crate::brush_library) fn load_dual(&mut self, row: &Row<'_>, second: Option<Mask>) {
        let get = |key: &str| row.get::<_, f32>(key).ok().filter(|n| n.is_finite());
        if get("UseDualBrush").unwrap_or(0.) == 0. {
            return;
        }
        let number = |key: &str, fallback: f32| get(key).unwrap_or(fallback);
        let on = |key: &str| number(key, 0.) != 0.;
        let pct = |key: &str, default: f32| (number(key, default) / 100.).clamp(0., 1.);
        self.mapping.notices.retain(|n| {
            !matches!(
                n,
                BrushNotice::DualMissing | BrushNotice::DualMultiply | BrushNotice::DualScatter
            )
        });
        self.secondary = None;
        self.mapping.secondary = None;
        self.mapping.dual = None;
        let pattern = match get("DualUsePatternImage") {
            Some(0.) => false,
            _ if second
                .as_ref()
                .is_some_and(|m| m.bytes().iter().any(|&a| a != 0)) =>
            {
                true
            }
            _ => {
                self.mapping.notices.push(BrushNotice::DualMissing);
                self.partial = true;
                return;
            }
        };
        let mut unsupported = on("DualRibbon") || on("DualSizeUnit") || on("DualContinuousPlot");
        let mut note = |n| {
            if !self.mapping.notices.contains(&n) {
                self.mapping.notices.push(n);
            }
            self.partial = true;
        };
        let mode = number("DualBrushCompositeMode", 1.);
        if !(0.0..=12.).contains(&mode) || mode.fract() != 0. || mode == 12. {
            note(BrushNotice::Blend);
        }
        if on("ChangeRGBByDual") {
            note(BrushNotice::Colour);
        }
        if row
            .get_ref("DualTextureImage")
            .ok()
            .and_then(|v| v.as_blob().ok())
            .is_some_and(|b| b.len() > 8 && b.iter().any(|&x| x != 0))
        {
            note(BrushNotice::TextureDynamics);
        }
        let interval = match number("DualAutoIntervalType", 0.) as i32 {
            1 => 0.02,
            2 => 0.05,
            3 => 0.10,
            _ => (number("DualInterval", 10.) / 100.).clamp(0.001, 10.),
        };
        let size = number("DualSize", self.preset.size).clamp(0.25, 2048.);
        let scale = size / self.preset.size;
        if !(0.05..=10.).contains(&scale) {
            note(BrushNotice::Size);
        }
        let spray = on("DualUseSpray").then(|| {
            if on("DualSprayUseFixedPoint") || number("DualSprayDensity", 1.) > 32. {
                note(BrushNotice::DualScatter);
            }
            Spray {
                size: number("DualSpraySize", size).clamp(0.1, 2048.),
                linked: on("DualSpraySizeSyncBrushSize"),
                density: number("DualSprayDensity", 1.).clamp(1., 32.) as u8,
                bias: (number("DualSprayBias", 0.) / 100.).clamp(-1., 1.),
                size_curve: Response::read(row, "DualSpraySizeEffector", &mut unsupported),
                density_curve: Response::read(row, "DualSprayDensityEffector", &mut unsupported),
            }
        });
        let (angle, rotation, jitter) = if spray.is_some() {
            (
                "DualRotationInSpray",
                "DualRotationEffectorInSpray",
                "DualRotationRandomInSpray",
            )
        } else {
            (
                "DualRotation",
                "DualRotationEffector",
                "DualRotationRandomScale",
            )
        };
        let rotation = number(rotation, number("DualRotationEffector", 0.)) as u32;
        unsupported |= rotation & 0x30 != 0;
        let settings = DualSettings {
            pattern,
            mode: if mode.fract() == 0. && (0.0..=12.).contains(&mode) {
                mode as u8
            } else {
                1
            },
            base: self.preset.size,
            linked: number("SyncDualBrushSize", 1.) != 0.,
            hardness: pct("DualHardness", 100.),
            aa: number("DualAntiAlias", 2.).clamp(0., 3.) as u8,
            thickness: (number("DualThickness", 100.) / 100.).clamp(0.01, 4.),
            vertical: number("DualVerticalThicknes", number("DualVerticalThickness", 1.)) != 0.,
            flip: ["DualPatternReverseHorizontal", "DualPatternReverseVertical"]
                .map(|k| number(k, 0.).clamp(0., 2.) as u8),
            follow: rotation & 0x40 != 0,
            spin: if rotation & 0x80 != 0 {
                pct(jitter, 100.)
            } else {
                0.
            },
            flow: pct("DualFlow", 100.),
            adjust_flow: on("DualAdjustFlowByInterval"),
            interval,
            size_curve: Response::read(row, "DualSizeEffector", &mut unsupported),
            flow_curve: Response::read(row, "DualFlowEffector", &mut unsupported),
            aspect_curve: Response::read(row, "DualThicknessEffector", &mut unsupported),
            interval_curve: if on("DualAutoIntervalType") {
                Response::default()
            } else {
                Response::read(row, "DualIntervalEffector", &mut unsupported)
            },
            spray,
        };
        if unsupported {
            note(BrushNotice::Control);
        }
        let m = &mut self.mapping.controls;
        m.dual_depth = 1.;
        m.dual_angle = number(angle, number("DualRotation", 0.)) % 360.;
        m.dual_scale = scale.clamp(0.05, 10.);
        if pattern {
            self.secondary = second;
        }
        self.mapping.dual = Some(settings);
    }
}
