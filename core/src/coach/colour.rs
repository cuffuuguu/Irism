use super::*;
use crate::color::{decode_channel, encode_channel};

/// Same relative warm/cool axis as the canvas Temperature preview.
/// Neither skin detection nor a judgement about appropriate colour.
pub fn warmth(rgb: Rgb) -> i16 {
    let [r, g, b] = rgb.map(i16::from);
    (((r - b) as f32 * 0.65 + (g - b) as f32 * 0.2).clamp(-127., 127.)) as i16
}

/// Value is display-encoded grey (0–255). Chroma here means HSV saturation
/// in percent. The interdecile range resists a few stray highlights.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    pub mean: Rgb,
    pub dark: Rgb,
    pub light: Rgb,
    pub value: u8,
    pub saturation: u8,
    pub warmth: i16,
    pub low: u8,
    pub high: u8,
    pub coverage: u8,
    pub edges: u8,
}

/// Estimate light available at the selection boundary. Run once on the
/// bounded study crop, not on every colour-picker update. A two-pass chamfer
/// distance handles narrow contours, disconnected islands and interior holes.
fn neighbour_weights(pixels: &[Rgba], w: usize, mask: &[u8], paper: Rgb) -> Option<Vec<u8>> {
    if w == 0 || mask.len() != pixels.len() || mask.iter().all(|&a| a == 255) {
        return None;
    }
    // A faint antialiased selection can have no fully covered samples.
    let seed = mask.iter().copied().max()?.clamp(1, 128);
    let mut distance: Vec<u16> = mask
        .iter()
        .map(|&a| if a >= seed { 0 } else { u16::MAX / 2 })
        .collect();
    let n = distance.len();
    for reverse in [false, true] {
        for k in 0..n {
            let i = if reverse { n - 1 - k } else { k };
            if distance[i] == 0 {
                continue;
            }
            let x = k % w;
            let previous = |offset| if reverse { i + offset } else { i - offset };
            let mut d = distance[i];
            if x > 0 {
                d = d.min(distance[previous(1)] + 3);
            }
            if k >= w {
                d = d.min(distance[previous(w)] + 3);
                if x > 0 {
                    d = d.min(distance[previous(w + 1)] + 4);
                }
                if x + 1 < w {
                    d = d.min(distance[previous(w - 1)] + 4);
                }
            }
            distance[i] = d;
        }
    }
    let area = mask.iter().map(|&a| u32::from(a)).sum::<u32>() as f32 / 255.;
    let radius = (area.sqrt() / 36.).clamp(1.25, 6.);
    Some(
        distance
            .into_iter()
            .zip(mask)
            .zip(pixels)
            .map(|((d, &a), p)| {
                // Boundary pixels have already blended the two sides. They
                // are not independent evidence of the surrounding colour.
                if a != 0 {
                    return 0;
                }
                let t = (d as f32 / 3. - 1.).max(0.) / radius;
                // White paper and very dark outlines provide little colour evidence.
                // Keep some weight so a genuinely monochrome surround stays neutral.
                let confidence = if p[..3].iter().zip(paper).all(|(&x, y)| x.abs_diff(y) <= 3) {
                    0.12
                } else if p[..3].iter().all(|&v| v <= 20) {
                    0.18
                } else {
                    1.
                };
                ((255 - a) as f32 * confidence / (1. + t * t).powi(2)).round() as u8
            })
            .collect(),
    )
}

impl Reading {
    pub(super) fn measure(
        pixels: &[u8],
        w: usize,
        mask: &[u8],
        invert: bool,
        paper: Rgb,
    ) -> Option<Self> {
        let pixels = pixels.as_chunks::<4>().0;
        let surround;
        let mask = if invert {
            surround = neighbour_weights(pixels, w, mask, paper)?;
            surround.as_slice()
        } else {
            mask
        };
        let mut counts = [0u64; 256];
        let mut sums = [[0u64; 3]; 256];
        let mut total = 0;
        let mut value = 0;
        let mut saturation = 0.;
        let mut temp = 0i64;
        let mut coverage = 0;
        let mut edges = 0;
        let mut pairs = 0;
        let weight = |i: usize| u64::from(mask.get(i).copied().unwrap_or(255));
        let mut row = vec![0; w];
        for (i, &[r, g, b, _]) in pixels.iter().enumerate() {
            let a = weight(i);
            if a == 0 {
                continue;
            }
            let c = [r, g, b];
            let v = grey(c);
            for (valid, other) in [
                (i % w > 0, i.saturating_sub(1)),
                (i >= w, i.saturating_sub(w)),
            ] {
                if valid {
                    let n = a.min(weight(other));
                    pairs += n;
                    if v.abs_diff(row[other % w]) > 28 {
                        edges += n;
                    }
                }
            }
            row[i % w] = v;
            total += a;
            counts[v as usize] += a;
            for (dst, src) in sums[v as usize].iter_mut().zip(c) {
                *dst += a * u64::from(src);
            }
            value += a * u64::from(v);
            saturation += a as f64 * f64::from(rgb_hsv(c)[1]);
            temp += a as i64 * i64::from(warmth(c));
            if c.into_iter().zip(paper).any(|(x, y)| x.abs_diff(y) > 3) {
                coverage += a;
            }
        }
        if total == 0 {
            return None;
        }
        let quantile = |percent: u64| {
            let mut cumulative = 0;
            for (v, n) in counts.iter().enumerate() {
                cumulative += n;
                if cumulative * 100 >= total * percent {
                    return v as u8;
                }
            }
            255
        };
        let average = |lo: u8, hi: u8| {
            let range = lo as usize..=hi as usize;
            let n = counts[range.clone()].iter().sum::<u64>().max(1);
            std::array::from_fn(|j| {
                ((sums[range.clone()].iter().map(|c| c[j]).sum::<u64>() + n / 2) / n) as u8
            })
        };
        Some(Self {
            mean: average(0, 255),
            dark: average(0, quantile(20)),
            light: average(quantile(80), 255),
            value: ((value + total / 2) / total) as u8,
            saturation: (100. * saturation / total as f64).round() as u8,
            warmth: (temp / total as i64) as i16,
            low: quantile(10),
            high: quantile(90),
            coverage: (coverage * 100 / total) as u8,
            edges: (edges * 100 / pairs.max(1)) as u8,
        })
    }
}

/// The lock has a stable reference. Repeated hue changes never use the last
/// rounded RGB result as their next brightness target.
#[derive(Clone, Copy, Debug)]
pub struct Picker {
    pub hsv: [f32; 3],
    pub anchor: Option<Rgb>,
}
impl Picker {
    pub fn new(rgb: Rgb) -> Self {
        Self {
            hsv: rgb_hsv(rgb),
            anchor: None,
        }
    }
    pub fn rgb(self) -> Rgb {
        let [h, s, v] = self.hsv;
        let raw = hsv_rgb(h, s, v);
        self.anchor.map_or(raw, |base| hold_value(raw, base))
    }
    pub fn toggle_lock(&mut self) {
        let current = self.rgb();
        if self.anchor.is_some() {
            *self = Self::new(current);
        } else {
            self.anchor = Some(current)
        }
    }
    pub fn choose(&mut self, c: Rgb) {
        self.hsv = rgb_hsv(c);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColourUse {
    Glaze,
    Shadow,
    Light,
    Bounce,
}
impl ColourUse {
    pub fn title(self, l: Lang) -> &'static str {
        match self {
            Self::Glaze => l.text("藏色", "色味", "Glaze"),
            Self::Shadow => l.text("陰影", "影", "Shadow"),
            Self::Light => l.text("高光", "光", "Light"),
            Self::Bounce => l.text("環境反光", "反射光", "Bounce"),
        }
    }
}
fn blend(a: Rgb, b: Rgb, f: u8) -> Rgb {
    // Blend light in the same linear RGB space used by the value lock.
    let t = f as f32 / 255.;
    std::array::from_fn(|j| {
        encode_channel(decode_channel(a[j]) * (1. - t) + decode_channel(b[j]) * t)
    })
}
impl Study {
    pub fn lighting(&self, light: Option<Rgb>, bounce: Option<Rgb>) -> (Rgb, Rgb) {
        (
            light.unwrap_or(self.local.light),
            bounce.unwrap_or(self.nearby.unwrap_or(self.global).mean),
        )
    }
    /// The palette depends on the artist's guess and observed local light.
    /// Optional references let the artist name a key light and reflected
    /// colour when the brightest and neighbouring pixels are misleading.
    pub fn palette(
        &self,
        guess: Rgb,
        light: Option<Rgb>,
        bounce: Option<Rgb>,
    ) -> [(ColourUse, Rgb); 4] {
        let local = self.local;
        let (key, ambient) = self.lighting(light, bounce);
        let base = blend(local.mean, guess, 126);
        // Reserve tonal headroom for colour at both ends. A patch spanning
        // black ink and white paper should not force achromatic suggestions.
        let shade = local
            .low
            .min(local.value.saturating_sub(24))
            .max(local.value / 6);
        let bright = local
            .high
            .max(local.value.saturating_add(24))
            .min(255 - (255 - local.value) / 6);
        let middle = [local.value; 3];
        let shadow = blend(local.dark, blend(base, ambient, 100), 166);
        let direct = blend(base, key, 133);
        [
            (
                ColourUse::Glaze,
                hold_value(blend(guess, ambient, 50), middle),
            ),
            (ColourUse::Shadow, hold_value(shadow, [shade; 3])),
            (ColourUse::Light, hold_value(direct, [bright; 3])),
            (
                ColourUse::Bounce,
                hold_value(blend(base, ambient, 172), [mix(shade, local.value, 150); 3]),
            ),
        ]
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Aids {
    pub brushes: bool,
    pub lesson: bool,
    pub palette: bool,
    pub analysis: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lesson {
    #[default]
    Glaze,
    Light,
    Focus,
    Independent,
}

impl Lesson {
    pub const ALL: [Self; 4] = [Self::Glaze, Self::Light, Self::Focus, Self::Independent];
    pub fn title(self, l: Lang) -> &'static str {
        match self {
            Self::Glaze => l.text("保持明暗", "明暗を保つ", "Preserve values"),
            Self::Light => l.text("光源與膚色", "光源と肌", "Light on skin"),
            Self::Focus => l.text("視覺重心", "視線の誘導", "Focal point"),
            Self::Independent => l.text("自主練習", "自主練習", "Solo exercise"),
        }
    }
    pub fn practice(
        self,
        l: Lang,
        study: &Study,
        light: Option<Rgb>,
        bounce: Option<Rgb>,
    ) -> &'static str {
        match self {
            Self::Glaze => l.text(
                "藏色筆來回跨過亮暗，灰階裡還看得到暗面的轉折嗎？",
                "明暗の境を往復して塗ります。白黒でも影の起伏が見えますか？",
                "Glaze across the light and shade both ways. Are the folds still clear in grey?",
            ),
            Self::Light => {
                let (key, ambient) = study.lighting(light, bounce);
                let delta = warmth(key) - warmth(ambient);
                if delta > 12 {
                    l.text(
                        "主光較暖。臉頰亮面試暖色，暗面沿輪廓輕帶較冷的環境反光。",
                        "主光が暖かめです。頬の明部に暖色を、影の縁に涼しい反射色を試します。",
                        "The key light is warmer. Try it on the cheek and cooler reflected light along the shaded edge.")
                } else if delta < -12 {
                    l.text(
                        "主光較冷。試著讓亮面帶冷色，靠近周圍物件的暗面帶暖反光。",
                        "主光が涼しめです。頬の明部に寒色を、物に近い影に暖かい反射色を試します。",
                        "The key light is cooler. Try it on the cheek and warmer reflections on the side facing a nearby object.")
                } else {
                    l.text(
                        "主光和反光的冷暖接近。試著微調臉頰的色相，縮小看起伏。",
                        "光と反射の色温度が近いので、頬の色相を少し変え、縮小して形を見ます。",
                        "Light and bounce are close in warmth. Shift the cheek hue slightly and check the form at a distance.")
                }
            }
            Self::Focus => l.text(
                "切換冷暖和飽和度，試色前後的縮圖各先看到哪裡？",
                "暖寒と彩度を切り替え、縮小画像で最初に目が留まる所を比べます。",
                "Compare warmth and saturation. Where does your eye land first in each thumbnail?",
            ),
            Self::Independent => l.text(
                "關閉提示，換題材自行選色。最後用灰階看暗面有幾層。",
                "ヒントを隠し、別の題材で色を選びます。最後に白黒で影の階調を見ます。",
                "Hide hints and try a new subject. Check how many shadow values remain in grey.",
            ),
        }
    }
    pub fn compare(self, l: Lang, guess: Rgb, reading: Reading) -> String {
        let dv = i16::from(grey(guess)) - i16::from(reading.value);
        let dt = warmth(guess) - reading.warmth;
        let ds = (100. * rgb_hsv(guess)[1]).round() as i16 - i16::from(reading.saturation);
        format!(
            "{}   {} {dv:+}   {} {dt:+}   {} {ds:+}%",
            l.text("選色比局部", "選択色と局所の差", "Pick vs area"),
            l.text("明度", "明度", "Value"),
            l.text("冷暖", "暖寒", "Warmth"),
            l.text("飽和", "彩度", "Sat.")
        )
    }
}
