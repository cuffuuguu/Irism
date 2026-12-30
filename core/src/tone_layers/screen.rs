//! A procedural black ink layer. Coordinates are document pixels, never
//! tile or viewport coordinates. Only the settings and user mask are saved.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenTone {
    pub lpi: u16,
    pub angle: i16,
    pub density: u8,
    pub phase_x: i32,
    pub phase_y: i32,
    // A detached Page is renderable without its parent Snapshot. Bind at
    // insertion/edit time and update all sheets when the print DPI changes.
    dpi: u16,
}

impl Default for ScreenTone {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl ScreenTone {
    pub const DEFAULT: Self = Self::new(60, 45, 30, 0, 0);
    pub const fn new(lpi: u16, angle: i16, density: u8, phase_x: i32, phase_y: i32) -> Self {
        Self {
            lpi,
            angle,
            density,
            phase_x,
            phase_y,
            dpi: 300,
        }
    }
    pub fn dpi(self) -> u16 {
        self.dpi
    }
    pub(super) fn valid(self) -> bool {
        (1..=9600).contains(&self.dpi)
            && (1..=200).contains(&self.lpi)
            && (-180..=180).contains(&self.angle)
            && self.density <= 100
            && (-4096..=4096).contains(&self.phase_x)
            && (-4096..=4096).contains(&self.phase_y)
    }
    pub(super) fn controls(self, l: Lang) -> Vec<ToneControl> {
        let control = |title, value, min, max| ToneControl {
            title,
            value,
            min,
            max,
        };
        let labels = match l {
            Lang::Zh => [
                "網線數 (lpi)",
                "網點角度 °",
                "網點濃度 %",
                "相位 X (px)",
                "相位 Y (px)",
            ],
            Lang::ZhHans => [
                "网线数 (lpi)",
                "网点角度 °",
                "网点浓度 %",
                "相位 X (px)",
                "相位 Y (px)",
            ],
            Lang::Ja => [
                "線数 (lpi)",
                "角度 °",
                "濃度 %",
                "位相 X (px)",
                "位相 Y (px)",
            ],
            Lang::Ko => [
                "망점 선 수 (lpi)",
                "각도 °",
                "농도 %",
                "위상 X (px)",
                "위상 Y (px)",
            ],
            Lang::En => [
                "Frequency (lpi)",
                "Angle °",
                "Density %",
                "Phase X (px)",
                "Phase Y (px)",
            ],
        };
        vec![
            control(labels[0], self.lpi.into(), 1, 200),
            control(labels[1], self.angle.into(), -180, 180),
            control(labels[2], self.density.into(), 0, 100),
            control(labels[3], self.phase_x, -4096, 4096),
            control(labels[4], self.phase_y, -4096, 4096),
        ]
    }

    pub(super) fn apply(self, pixels: &mut [u8], layer: &Layer, k: u32, page: &Page) {
        if self.density == 0 {
            return;
        }
        let mask = layer.info.mask && layer.mask_enabled;
        let matte = if mask { layer.mask.get(&k) } else { None };
        let fallback = if mask { layer.mask_default } else { 255 };
        if matte.is_none() && fallback == 0 {
            return;
        }
        let x0 = k as usize % page.cols() * SIDE;
        let y0 = k as usize / page.cols() * SIDE;
        let tile_w = (page.w - x0).min(SIDE);
        let tile_h = (page.h - y0).min(SIDE);
        let grid = Grid::new(self);
        for y in 0..tile_h {
            for x in 0..tile_w {
                let i = y * SIDE + x;
                let px = &mut pixels[i * 4..i * 4 + 4];
                let opacity = mul(layer.opacity, matte.map_or(fallback, |m| m[i]));
                if opacity == 0 || (layer.clip && px[3] == 0) {
                    continue;
                }
                let a = mul(opacity, grid.coverage(x0 + x, y0 + y));
                composite_pixel(px, &[0; 3], a, layer.blend, layer.clip);
            }
        }
    }
}

// Radius that covers the requested fraction of a unit square. Beyond pi/4
// the circles touch; subtract the four circular segments outside the cell.
fn radius(area: f64) -> f64 {
    use std::f64::consts::{FRAC_1_SQRT_2, PI};
    if area <= PI / 4. {
        return (area / PI).sqrt();
    }
    let (mut lo, mut hi) = (0.5, FRAC_1_SQRT_2);
    for _ in 0..20 {
        let r = (lo + hi) * 0.5;
        let cap = r * r * (0.5 / r).acos() - 0.5 * (r * r - 0.25).sqrt();
        if PI * r * r - 4. * cap < area {
            lo = r;
        } else {
            hi = r;
        }
    }
    hi
}

struct Grid {
    tone: ScreenTone,
    u: f64,
    v: f64,
    r2: f64,
    inner: f64,
    outer: f64,
    samples: [(f64, f64); 16],
}

impl Grid {
    fn new(tone: ScreenTone) -> Self {
        let freq = tone.lpi as f64 / tone.dpi as f64;
        let (s, c) = f64::from(tone.angle.rem_euclid(90)).to_radians().sin_cos();
        let (u, v) = (c * freq, s * freq);
        let r = radius(tone.density as f64 / 100.);
        let edge = freq * std::f64::consts::FRAC_1_SQRT_2;
        Self {
            tone,
            u,
            v,
            r2: r * r,
            inner: (r - edge).max(0.).powi(2),
            outer: (r + edge).powi(2),
            samples: std::array::from_fn(|i| {
                let x = ((i % 4) as f64 - 1.5) * 0.25;
                let y = ((i / 4) as f64 - 1.5) * 0.25;
                (x * u + y * v, y * u - x * v)
            }),
        }
    }
    #[inline]
    fn dist2(a: f64, b: f64) -> f64 {
        let (x, y) = (a - a.round(), b - b.round());
        x * x + y * y
    }
    fn coverage(&self, x: usize, y: usize) -> u8 {
        if self.tone.density == 100 {
            return 255;
        }
        // Sub-Nyquist grids resolve to their area average instead of false
        // low-frequency patterns (e.g. 200 lpi on a 72 dpi document).
        if self.tone.lpi * 2 > self.tone.dpi {
            return ((self.tone.density as u16 * 255 + 50) / 100) as u8;
        }
        let x = x as f64 + 0.5 - self.tone.phase_x as f64;
        let y = y as f64 + 0.5 - self.tone.phase_y as f64;
        let (a, b) = (x * self.u + y * self.v, y * self.u - x * self.v);
        let dist = Self::dist2(a, b);
        if dist < self.inner {
            return 255;
        }
        if dist > self.outer {
            return 0;
        }
        let mut hits = 0u16;
        for &(dx, dy) in &self.samples {
            hits += u16::from(Self::dist2(a + dx, b + dy) <= self.r2);
        }
        ((hits * 255 + 8) / 16) as u8
    }
}

impl ToneAdjustment {
    pub(super) fn at_dpi(mut self, dpi: u16) -> Self {
        if let Self::Screen(ref mut t) = self {
            t.dpi = dpi;
        }
        self
    }
    pub(super) fn at_origin(mut self, origin: [usize; 2]) -> Self {
        if let Self::Screen(ref mut t) = self {
            t.phase_x -= origin[0] as i32;
            t.phase_y -= origin[1] as i32;
        }
        self
    }
}

impl Page {
    pub(crate) fn has_screen(&self) -> bool {
        self.layers
            .iter()
            .any(|l| matches!(l.adjustment, Some(ToneAdjustment::Screen(_))))
    }
    fn screen_dpi(&mut self, dpi: u16) {
        for l in &mut self.layers {
            if let Some(ToneAdjustment::Screen(ref mut t)) = l.info.adjustment {
                t.dpi = dpi;
            }
        }
    }
}
impl Snapshot {
    pub(crate) fn sync_screen_dpi(&mut self) {
        let dpi = self.settings.dpi;
        self.page.screen_dpi(dpi);
        for other in &mut self.others {
            if other.has_screen() {
                Arc::make_mut(other).screen_dpi(dpi);
            }
        }
    }
}

// A 1:1 source crop keeps the screen frequency and phase intact. Prefer the
// selected or revealed area, even for a small off-centre lasso or saved mask.
pub(super) fn preview_origin(
    page: &Page,
    e: &Engine,
    edit: bool,
    w: usize,
    h: usize,
) -> [usize; 2] {
    let mut x = page.w / 2;
    let mut y = page.h / 2;
    if !edit {
        if let Some(sel) = e.selection() {
            let [l, t, r, b] = sel.bounds();
            (x, y) = ((l + r) / 2, (t + b) / 2);
            if sel.sample(x, y) == 0
                && let Some((sx, sy, _)) = sel.pixels(page.w, page.h).next()
            {
                (x, y) = (sx, sy);
            }
        }
    } else if page.mask_at(page.active, x, y) == 0 {
        let cols = page.cols();
        if let Some((sx, sy)) = page.layers[page.active]
            .mask
            .iter()
            .find_map(|(&key, tile)| {
                let i = tile.iter().position(|&a| a != 0)?;
                Some((
                    key as usize % cols * SIDE + i % SIDE,
                    key as usize / cols * SIDE + i / SIDE,
                ))
            })
        {
            (x, y) = (sx, sy);
        }
    }
    [
        x.saturating_sub(w / 2).min(page.w - w),
        y.saturating_sub(h / 2).min(page.h - h),
    ]
}
