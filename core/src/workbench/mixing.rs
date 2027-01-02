//! Scratch pad with a separate undo stack. An artist's red/yellow/blue
//! colour model approximates paint mixing without a pigment database.
use crate::Rgb;
pub const PAD_SIDE: i32 = 384;
pub const BLANK: u32 = 0x00faf8f1;

#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub enum MixMode {
    #[default]
    Paint,
    Smear,
    Pick,
}
#[derive(Default)]
pub struct MixPad {
    pub pixels: Vec<u32>,
    pub mode: MixMode,
    undo: Vec<Vec<u32>>,
    redo: Vec<Vec<u32>>,
    pending: Option<Vec<u32>>,
    last: Option<(i32, i32)>,
    carried: Option<Rgb>,
}

fn model(channels: [f32; 3], to_ryb: bool) -> [f32; 3] {
    let white = channels.into_iter().fold(f32::INFINITY, f32::min);
    let mut c = channels.map(|v| v - white);
    let max = c.into_iter().fold(0., f32::max);
    // Extract yellow from red+green, or green from yellow+blue.
    let (a, b) = if to_ryb { (0, 1) } else { (1, 2) };
    let mut secondary = c[a].min(c[b]);
    c[a] -= secondary;
    c[b] -= secondary;
    if to_ryb {
        if c[1] > 0. && c[2] > 0. {
            c[1] *= 0.5;
            c[2] *= 0.5;
        }
        c = [c[0], secondary + c[1], c[2] + c[1]];
    } else {
        if secondary > 0. && c[2] > 0. {
            secondary *= 2.;
            c[2] *= 2.;
        }
        c = [c[0] + c[1], secondary + c[1], c[2]];
    }
    let peak = c.into_iter().fold(0., f32::max);
    if peak == 0. {
        return channels;
    }
    c.map(|v| (white + v * max / peak).clamp(0., 255.))
}

pub fn pigment(a: Rgb, b: Rgb, alpha: f32) -> Rgb {
    if alpha <= 0. {
        return a;
    }
    if alpha >= 1. || a == b {
        return b;
    }
    let a = model(a.map(f32::from), true);
    let b = model(b.map(f32::from), true);
    let result = std::array::from_fn(|i| a[i] * (1. - alpha) + b[i] * alpha);
    model(result, false).map(|c| c.round() as u8)
}
fn pixel(x: i32, y: i32) -> usize {
    (y * PAD_SIDE + x) as usize
}
impl MixPad {
    pub fn can_undo(&self) -> bool {
        self.pending.is_none() && !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        self.pending.is_none() && !self.redo.is_empty()
    }
    pub fn begin(&mut self) {
        self.pending = Some(self.pixels.clone());
        if self.pixels.is_empty() {
            self.pixels = vec![BLANK; (PAD_SIDE * PAD_SIDE) as usize];
        }
        self.last = None;
        self.carried = None;
    }
    pub fn end(&mut self, cancel: bool) {
        if let Some(before) = self.pending.take() {
            if cancel || before.is_empty() && self.pixels.iter().all(|&p| p == BLANK) {
                self.pixels = before;
            } else if before != self.pixels {
                self.redo.clear();
                if self.undo.len() == 8 {
                    self.undo.remove(0);
                }
                self.undo.push(before);
            }
        }
        self.last = None;
        self.carried = None;
    }
    pub fn undo(&mut self) {
        if self.pending.is_none()
            && let Some(before) = self.undo.pop()
        {
            self.redo.push(std::mem::replace(&mut self.pixels, before));
        }
    }
    pub fn redo(&mut self) {
        if self.pending.is_none()
            && let Some(after) = self.redo.pop()
        {
            self.undo.push(std::mem::replace(&mut self.pixels, after));
        }
    }
    pub fn clear(&mut self) {
        if self.pixels.is_empty() {
            return;
        }
        self.begin();
        self.pixels.clear();
        self.end(false);
    }
    pub fn sample(&self, x: i32, y: i32) -> Option<Rgb> {
        let [alpha, r, g, b] = self.pixels.get(pixel(x, y))?.to_be_bytes();
        (alpha != 0).then_some([r, g, b])
    }
    pub fn stroke(&mut self, pos: Option<(i32, i32)>, color: Rgb, diameter: u8, pressure: f32) {
        let old = std::mem::replace(&mut self.last, pos);
        let Some((x, y)) = pos else {
            self.carried = None;
            return;
        };
        if old == pos {
            return;
        }
        let (ox, oy) = old.unwrap_or((x, y));
        let radius = (diameter as f32 * 0.5 * pressure.clamp(0.15, 1.)).max(2.);
        let dist = ((x - ox) as f32).hypot((y - oy) as f32);
        let steps = (dist / (radius * 0.4)).ceil().max(1.) as i32;
        for n in 1..=steps {
            self.dab(
                ox + (x - ox) * n / steps,
                oy + (y - oy) * n / steps,
                radius,
                color,
            );
        }
    }
    fn dab(&mut self, x: i32, y: i32, radius: f32, fg: Rgb) {
        let brush = if self.mode == MixMode::Smear {
            let underneath = self.sample(x, y);
            self.carried = match (self.carried, underneath) {
                (Some(a), Some(b)) => Some(pigment(a, b, 0.17)),
                (a, b) => a.or(b),
            };
            let Some(color) = self.carried else {
                return;
            };
            color
        } else {
            fg
        };
        let n = radius.ceil() as i32;
        for v in (y - n).max(0)..=(y + n).min(PAD_SIDE - 1) {
            for u in (x - n).max(0)..=(x + n).min(PAD_SIDE - 1) {
                let d2 = ((x - u).pow(2) + (y - v).pow(2)) as f32;
                if d2 >= radius * radius {
                    continue;
                }
                let alpha = ((radius - d2.sqrt()) * 0.6).min(1.);
                let [r, g, b] = match self.sample(u, v) {
                    Some(base) if self.mode == MixMode::Smear => pigment(base, brush, alpha * 0.44),
                    Some(base) => pigment(base, brush, alpha * 0.82),
                    None => brush,
                };
                self.pixels[pixel(u, v)] = u32::from_be_bytes([255, r, g, b]);
            }
        }
    }
}

pub fn intermediate([tl, tr, bl, br]: [Rgb; 4], x: f32, y: f32) -> Rgb {
    std::array::from_fn(|i| {
        let upper = tl[i] as f32 * (1. - x) + tr[i] as f32 * x;
        let lower = bl[i] as f32 * (1. - x) + br[i] as f32 * x;
        (upper * (1. - y) + lower * y).round() as u8
    })
}
pub fn neighbors(axes: usize) -> (usize, usize) {
    [(0, 2), (0, 1), (1, 2)][axes.min(2)]
}
pub fn span(range: usize) -> [f32; 3] {
    let factor = [0.5, 1., 2.][range.min(2)];
    [30. * factor, 0.25 * factor, 0.25 * factor]
}
pub fn approximate(mut hsv: [f32; 3], axes: usize, range: usize, x: f32, y: f32) -> Rgb {
    let (u, v) = neighbors(axes);
    let limits = span(range);
    hsv[u] += (2. * x - 1.) * limits[u];
    hsv[v] += (1. - 2. * y) * limits[v];
    crate::hsv_rgb(hsv[0], hsv[1], hsv[2])
}
