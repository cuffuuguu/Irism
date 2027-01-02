//! Global colour changes operate on the stored tint before solving for value.
//! Neither a preview nor a confirmed adjustment overwrites a single dab.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlazeTuning {
    pub hue: i16,
    pub saturation: i16,
    pub warmth: i16,
}

impl GlazeTuning {
    pub fn title(l: Lang) -> &'static str {
        l.text("調整藏色", "明度連動の色を調整", "Adjust glaze colour")
    }
    pub fn valid(self) -> bool {
        (-180..=180).contains(&self.hue)
            && (-100..=100).contains(&self.saturation)
            && (-100..=100).contains(&self.warmth)
    }
    pub fn from_values(v: &[i32]) -> Option<Self> {
        let &[h, s, w] = v else { return None };
        let op = Self {
            hue: h.try_into().ok()?,
            saturation: s.try_into().ok()?,
            warmth: w.try_into().ok()?,
        };
        op.valid().then_some(op)
    }
    pub fn controls(self, l: Lang) -> Vec<ToneControl> {
        vec![
            ToneControl {
                title: l.text("色相 °", "色相 °", "Hue °"),
                min: -180,
                max: 180,
                value: self.hue.into(),
            },
            ToneControl {
                title: l.text("彩度 %", "彩度 %", "Saturation %"),
                min: -100,
                max: 100,
                value: self.saturation.into(),
            },
            ToneControl {
                title: l.text("冷 ↔ 暖", "寒色 ↔ 暖色", "Cool ↔ warm"),
                min: -100,
                max: 100,
                value: self.warmth.into(),
            },
        ]
    }
    pub(crate) fn apply(self, color: Rgb) -> Rgb {
        let [h, s, v] = rgb_hsv(color);
        let sat = self.saturation as f32 * 0.01;
        let s = if sat <= 0. || s == 0. {
            s * (1. + sat)
        } else {
            s + (1. - s) * sat
        };
        let mut c = hsv_rgb(h + self.hue as f32, s, v);
        // Warm and cool endpoints move red and blue in opposite directions.
        // The linear-light value solver below then restores the source Y.
        let shift = self.warmth * 3 / 4;
        c[0] = (c[0] as i16 + shift).clamp(0, 255) as u8;
        c[2] = (c[2] as i16 - shift).clamp(0, 255) as u8;
        c
    }
}

impl Page {
    pub fn glaze_tuning(&self, i: usize) -> Option<GlazeTuning> {
        let extra = &self.layers.get(i)?.extra;
        extra
            .has_pigment
            .then(|| extra.glaze_tuning.unwrap_or_default())
    }

    fn tune_glaze(&mut self, tuning: GlazeTuning, opacity: u8) -> bool {
        if !tuning.valid()
            || !self.unlocked(self.active)
            || self.glaze_source(self.active).is_none()
        {
            return false;
        }
        let l = &mut self.layers[self.active];
        let tuning = (tuning != GlazeTuning::default()).then_some(tuning);
        if l.extra.glaze_tuning == tuning && l.opacity == opacity {
            return false;
        }
        Arc::make_mut(&mut l.extra).glaze_tuning = tuning;
        l.opacity = opacity;
        true
    }
}

impl Engine {
    pub fn apply_glaze_settings(&mut self, tuning: GlazeTuning, opacity: u8) -> bool {
        self.edit(|s| s.page.tune_glaze(tuning, opacity))
    }
}

pub struct GlazePreview {
    page: Page,
    paper: Rgb,
    tone: Tone,
    original: (GlazeTuning, u8),
}
impl GlazePreview {
    pub fn new(e: &Engine, size: usize) -> Option<Self> {
        let doc = e.doc();
        doc.glaze_source(doc.active)?;
        let original = (doc.glaze_tuning(doc.active)?, doc.current().opacity);
        let mut page = doc.page.clone();
        TonePreview::sample(&mut page, e, true, size);
        Some(Self {
            page,
            original,
            paper: doc.settings.paper,
            tone: Tone::new(doc),
        })
    }
    pub fn dimensions(&self) -> (usize, usize) {
        (self.page.w, self.page.h)
    }
    pub fn render(&mut self, settings: Option<(GlazeTuning, u8)>) -> Vec<u8> {
        let (tuning, opacity) = settings.unwrap_or(self.original);
        let old = self.page.clone();
        if self.page.tune_glaze(tuning, opacity) {
            refresh_page(&mut self.page, Some(&old), &self.tone, &mut BTreeSet::new());
        }
        self.page.render_all(Some(self.paper), View::DISPLAY)
    }
}
