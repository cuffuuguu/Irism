//! Compositing of a single dirty tile. Clipping runs are isolated so that a
//! semi-transparent base retains its coverage after several clipped strokes.
use crate::*;
#[inline]
pub(crate) fn mul(a: u8, b: u8) -> u8 {
    ((a as u32 * b as u32 + 127) / 255) as u8
}
#[inline]
pub(crate) fn mix(a: u8, b: u8, f: u8) -> u8 {
    ((a as u32 * (255 - f as u32) + b as u32 * f as u32 + 127) / 255) as u8
}
#[inline]
pub(crate) fn over(dst: &mut [u8], rgb: Rgb, a: u32) {
    if a == 0 {
        return;
    }
    if a == 255 || dst[3] == 0 {
        dst[..3].copy_from_slice(&rgb);
        dst[3] = a as u8;
        return;
    }
    if dst[3] == 255 {
        for i in 0..3 {
            dst[i] = mix(dst[i], rgb[i], a as u8)
        }
        return;
    }
    let old = dst[3] as u32 * (255 - a);
    let alpha = a * 255 + old;
    for i in 0..3 {
        dst[i] = ((rgb[i] as u32 * a * 255 + dst[i] as u32 * old + alpha / 2) / alpha) as u8
    }
    dst[3] = ((alpha + 127) / 255) as u8
}
fn light(c: [f32; 3]) -> f32 {
    0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]
}
fn range(c: [f32; 3]) -> (f32, f32) {
    (c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]))
}
fn set_light(c: [f32; 3], l: f32) -> [f32; 3] {
    let d = l - light(c);
    let mut r = c.map(|x| x + d);
    let (n, x) = range(r);
    if n < 0. {
        r = r.map(|v| l + (v - l) * l / (l - n))
    }
    if x > 1. {
        r = r.map(|v| l + (v - l) * (1. - l) / (x - l))
    }
    r
}
fn set_sat(c: [f32; 3], s: [f32; 3]) -> [f32; 3] {
    let (n, m) = range(c);
    let (a, b) = range(s);
    if n == m {
        [0.; 3]
    } else {
        c.map(|v| (v - n) * (b - a) / (m - n))
    }
}
fn divide(x: u8, y: u8) -> u8 {
    let d = u16::from(y.max(1));
    ((u16::from(x) * 255 + d / 2) / d).min(255) as u8
}
fn channels(mode: Blend, b: Rgb, s: Rgb) -> Rgb {
    use Blend::*;
    match mode {
        Normal => return s,
        LighterColor | DarkerColor => {
            // These modes select a whole colour by 8-bit luminosity. Ties
            // favour the source, unlike per-channel Lighten and Darken.
            let luma = |[r, g, b]: Rgb| (30 * r as u16 + 59 * g as u16 + 11 * b as u16 + 50) / 100;
            let (src, base) = (luma(s), luma(b));
            return if (mode == LighterColor && src < base) || (mode == DarkerColor && src > base) {
                b
            } else {
                s
            };
        }
        Hue | Saturation | Color | Luminosity => {
            let a = b.map(|x| x as f32 / 255.);
            let c = s.map(|x| x as f32 / 255.);
            return match mode {
                Hue => set_light(set_sat(c, a), light(a)),
                Saturation => set_light(set_sat(a, c), light(a)),
                Color => set_light(c, light(a)),
                _ => set_light(a, light(c)),
            }
            .map(|v| (v * 255.).round() as u8);
        }
        _ => (),
    }
    std::array::from_fn(|i| {
        let x = b[i];
        let y = s[i];
        match mode {
            Multiply => mul(x, y),
            Screen => 255 - mul(255 - x, 255 - y),
            Darken => x.min(y),
            Lighten => x.max(y),
            Add => x.saturating_add(y),
            Subtract => x.saturating_sub(y),
            LinearBurn => x.saturating_sub(255 - y),
            HardMix => {
                // Match CSP's 8-bit threshold on exactly complementary inputs.
                if x > 255 - y || (x == 255 - y && y < 128) {
                    255
                } else {
                    0
                }
            }
            VividLight if y < 128 => 255 - divide(255 - x, 2 * y),
            VividLight => divide(x, 2 * (255 - y)),
            LinearLight => (x as i16 + 2 * y as i16 - 255).clamp(0, 255) as u8,
            PinLight if y < 128 => x.min(2 * y),
            PinLight => x.max(255 - 2 * (255 - y)),
            Divide => divide(x, y),
            Difference => x.abs_diff(y),
            Exclusion => (x as u32 + y as u32 - (2 * x as u32 * y as u32 + 127) / 255) as u8,
            Overlay | HardLight => {
                let (p, q) = if mode == Overlay { (x, y) } else { (y, x) };
                if p < 128 {
                    mul(2 * p, q)
                } else {
                    255 - mul(2 * (255 - p), 255 - q)
                }
            }
            SoftLight => {
                let a = x as f32 / 255.;
                let b = y as f32 / 255.;
                let m = if a <= 0.25 {
                    ((16. * a - 12.) * a + 4.) * a
                } else {
                    a.sqrt()
                };
                (255.
                    * if b <= 0.5 {
                        a - (1. - 2. * b) * a * (1. - a)
                    } else {
                        a + (2. * b - 1.) * (m - a)
                    })
                .round() as u8
            }
            ColorDodge => {
                if x == 0 {
                    0
                } else {
                    (x as u32 * 255 / (255 - y).max(1) as u32).min(255) as u8
                }
            }
            ColorBurn => {
                if x == 255 {
                    255
                } else {
                    255 - ((255 - x) as u32 * 255 / y.max(1) as u32).min(255) as u8
                }
            }
            _ => y,
        }
    })
}
#[inline]
pub(crate) fn composite_pixel(d: &mut [u8], s: &[u8], alpha: u8, blend: Blend, clip: bool) {
    if alpha == 0 || clip && d[3] == 0 {
        return;
    }
    let rgb = [s[0], s[1], s[2]];
    if !clip && (blend == Blend::Normal || d[3] == 0) {
        over(d, rgb, alpha as u32);
        return;
    }
    let mixed = channels(blend, [d[0], d[1], d[2]], rgb);
    if clip {
        for j in 0..3 {
            d[j] = mix(d[j], mixed[j], alpha)
        }
    } else {
        let source = std::array::from_fn(|j| mix(rgb[j], mixed[j], d[3]));
        over(d, source, alpha as u32)
    }
}
fn paint_tile(dst: &mut [u8], src: &[u8], layer: &Layer, k: u32, clip: bool) {
    let mode = layer.blend;
    let opacity = layer.opacity;
    let use_mask = layer.info.mask && layer.mask_enabled;
    let mask = if use_mask { layer.mask.get(&k) } else { None };
    let fallback = if use_mask { layer.mask_default } else { 255 };
    if mask.is_none() && fallback == 255 && opacity == 255 && mode == Blend::Normal && !clip {
        for (d, s) in dst
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(src.as_chunks::<4>().0)
        {
            if s[3] != 0 {
                over(d, [s[0], s[1], s[2]], s[3] as u32)
            }
        }
        return;
    }
    for (i, (d, s)) in dst
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(src.as_chunks::<4>().0)
        .enumerate()
    {
        if s[3] == 0 {
            continue;
        }
        let a = mul(mul(s[3], opacity), mask.map_or(fallback, |m| m[i]));
        composite_pixel(d, s, a, mode, clip);
    }
}
#[derive(Clone, Copy)]
pub(crate) struct View {
    pub helpers: bool,
    pub top: usize,
}
impl View {
    pub(crate) const EXPORT: Self = Self {
        helpers: false,
        top: usize::MAX,
    };
    pub(crate) const DISPLAY: Self = Self {
        helpers: true,
        top: usize::MAX,
    };
}
impl Page {
    pub(crate) fn compose(&self, k: u32, tmp: &mut [u8], paper: Option<Rgb>, view: View) {
        tmp.fill(0);
        // Only artwork participates in tone correction. Keep the display
        // backdrop out of the adjustment, including on empty tiles.
        if let Some(p) = paper
            && self.layers.iter().any(|l| {
                l.adjustment.is_some() && !l.hidden && (view.helpers || l.role == Role::Artwork)
            })
        {
            self.group_into(None, k, tmp, view);
            for d in tmp.as_chunks_mut::<4>().0 {
                if d[3] != 255 {
                    for j in 0..3 {
                        d[j] = mix(p[j], d[j], d[3]);
                    }
                    d[3] = 255;
                }
            }
            return;
        }
        if let Some(p) = paper {
            if p == [255; 3] {
                tmp.fill(255)
            } else {
                for d in tmp.as_chunks_mut::<4>().0 {
                    *d = [p[0], p[1], p[2], 255]
                }
            }
        }
        self.group_into(None, k, tmp, view);
    }
    pub(crate) fn group_into(&self, parent: Option<u32>, k: u32, dst: &mut [u8], view: View) {
        let mut siblings = self
            .layers
            .iter()
            .enumerate()
            .filter(|(_, l)| l.parent == parent && l.kind != Kind::Cleanup)
            .peekable();
        while let Some((i, l)) = siblings.next() {
            if l.clip
                || l.hidden
                || l.opacity == 0
                || !view.helpers && (l.role != Role::Artwork || l.kind == Kind::Scene)
            {
                continue;
            }
            if let Some(op) = l.adjustment {
                if i <= view.top {
                    op.apply(dst, l, k, self)
                }
                continue;
            }
            let group;
            if l.kind == Kind::Group
                && l.pass_through
                && l.opacity == 255
                && !l.info.mask
                && !siblings.peek().is_some_and(|(_, n)| n.clip)
            {
                self.group_into(Some(l.id), k, dst, view);
                continue;
            }
            let src = if l.kind == Kind::Group {
                group = {
                    let mut t = vec![0; BYTES];
                    self.group_into(Some(l.id), k, &mut t, view);
                    t
                };
                &group[..]
            } else {
                if i > view.top {
                    continue;
                }
                let Some(t) = self.visible_ink(i).get(&k) else {
                    continue;
                };
                &t[..]
            };
            if siblings.peek().is_some_and(|(_, n)| n.clip) {
                let mut base = src.to_vec();
                while let Some((j, cl)) = siblings.next_if(|(_, n)| n.clip) {
                    if j > view.top
                        || cl.hidden
                        || cl.opacity == 0
                        || !view.helpers && (cl.role != Role::Artwork || cl.kind == Kind::Scene)
                    {
                        continue;
                    }
                    if let Some(op) = cl.adjustment {
                        op.apply(&mut base, cl, k, self)
                    } else if cl.kind == Kind::Group {
                        let mut group = vec![0; BYTES];
                        self.group_into(Some(cl.id), k, &mut group, view);
                        paint_tile(&mut base, &group, cl, k, true)
                    } else if let Some(ink) = self.visible_ink(j).get(&k) {
                        paint_tile(&mut base, ink, cl, k, true)
                    }
                }
                paint_tile(dst, &base, l, k, false)
            } else {
                paint_tile(dst, src, l, k, false)
            }
        }
    }
    pub(crate) fn blit(
        &self,
        k: u32,
        buf: &mut [u8],
        tmp: &mut [u8],
        paper: Option<Rgb>,
        view: View,
        bgra: bool,
    ) {
        self.compose(k, tmp, paper, view);
        self.copy_tile(k, buf, tmp, bgra)
    }
    pub(crate) fn copy_tile(&self, k: u32, buf: &mut [u8], tmp: &[u8], bgra: bool) {
        let x = k as usize % self.cols() * SIDE;
        let y = k as usize / self.cols() * SIDE;
        let n = (self.w - x).min(SIDE) * 4;
        for row in 0..(self.h - y).min(SIDE) {
            let j = ((y + row) * self.w + x) * 4;
            let s = row * SIDE * 4;
            let d = &mut buf[j..j + n];
            d.copy_from_slice(&tmp[s..s + n]);
            if bgra {
                for p in d.as_chunks_mut::<4>().0 {
                    p.swap(0, 2)
                }
            }
        }
    }
    pub(crate) fn render_all(&self, paper: Option<Rgb>, view: View) -> Vec<u8> {
        let mut out = vec![0; self.w * self.h * 4];
        let mut tmp = vec![0; BYTES];
        for k in 0..self.span() {
            self.blit(k as u32, &mut out, &mut tmp, paper, view, false)
        }
        out
    }
    /// Delivery pixels never include a reference, guide or practice layer.
    pub fn rgba(&self, white: bool) -> Vec<u8> {
        self.render_all(white.then_some([255; 3]), View::EXPORT)
    }
    pub fn preview(&self, white: bool) -> Vec<u8> {
        self.render_all(white.then_some([255; 3]), View::DISPLAY)
    }
    pub fn eyedropper(&self, x: usize, y: usize, top: usize) -> Rgba {
        if x >= self.w || y >= self.h {
            return [0; 4];
        }
        let (k, j) = at(self.cols(), x, y);
        let mut tmp = vec![0; BYTES];
        self.compose(
            k,
            &mut tmp,
            None,
            View {
                helpers: false,
                top,
            },
        );
        tmp[j * 4..j * 4 + 4].try_into().unwrap()
    }
}
