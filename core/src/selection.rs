use crate::*;
use std::sync::Arc;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Combine {
    #[default]
    Replace,
    Add,
    Subtract,
    Intersect,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    pub(crate) rect: [usize; 4],
    // An empty mask is an opaque rectangle. A tight bounding box keeps lasso
    // operations and the undo snapshot independent of the full canvas height.
    values: Arc<Vec<u8>>,
}
impl Selection {
    pub fn bounds(&self) -> [usize; 4] {
        self.rect
    }
    pub fn is_rectangle(&self) -> bool {
        self.values.is_empty()
    }
    pub fn sample(&self, x: usize, y: usize) -> u8 {
        let [l, t, r, b] = self.rect;
        if x < l || y < t || x >= r || y >= b {
            0
        } else if self.values.is_empty() {
            255
        } else {
            self.values[(y - t) * (r - l) + (x - l)]
        }
    }
    pub(crate) fn pixels(
        &self,
        w: usize,
        h: usize,
    ) -> impl Iterator<Item = (usize, usize, u8)> + '_ {
        let [l, t, r, b] = self.rect;
        (t..b.min(h)).flat_map(move |y| {
            (l..r.min(w)).filter_map(move |x| {
                let v = self.sample(x, y);
                (v != 0).then_some((x, y, v))
            })
        })
    }
    pub(crate) fn rect(rect: [usize; 4]) -> Option<Self> {
        (rect[0] < rect[2] && rect[1] < rect[3]).then(|| Self {
            rect,
            values: Arc::default(),
        })
    }
    pub(crate) fn from_mask(w: usize, h: usize, bytes: Vec<u8>) -> Option<Self> {
        Self::trim([0, 0, w, h], bytes)
    }
    pub(crate) fn trim(rect: [usize; 4], mut bytes: Vec<u8>) -> Option<Self> {
        let [l, t, r, b] = rect;
        let w = r - l;
        if w == 0 || b == t || bytes.len() != w * (b - t) {
            return None;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (w, b - t, 0, 0);
        for (y, row) in bytes.chunks_exact(w).enumerate() {
            if let Some(first) = row.iter().position(|&a| a != 0) {
                x0 = x0.min(first);
                y0 = y0.min(y);
                x1 = x1.max(1 + row.iter().rposition(|&a| a != 0).unwrap());
                y1 = y + 1;
            }
        }
        if x1 == 0 {
            return None;
        }
        let trim = [x0 + l, y0 + t, x1 + l, y1 + t];
        if trim != rect {
            for y in y0..y1 {
                bytes.copy_within((y * w + x0)..(y * w + x1), (y - y0) * (x1 - x0))
            }
            bytes.truncate((y1 - y0) * (x1 - x0));
            bytes.shrink_to_fit()
        }
        if bytes.iter().all(|&a| a == 255) {
            return Self::rect(trim);
        }
        Some(Self {
            rect: trim,
            values: Arc::new(bytes),
        })
    }
    pub(crate) fn combine(a: Option<&Self>, b: Option<Self>, mode: Combine) -> Option<Self> {
        if mode == Combine::Replace {
            return b;
        }
        let Some(a) = a else {
            return if mode == Combine::Add { b } else { None };
        };
        let Some(b) = b else {
            return (mode != Combine::Intersect).then(|| a.clone());
        };
        let l = a.rect[0].min(b.rect[0]);
        let t = a.rect[1].min(b.rect[1]);
        let r = a.rect[2].max(b.rect[2]);
        let bot = a.rect[3].max(b.rect[3]);
        let mut values = Vec::with_capacity((r - l) * (bot - t));
        for y in t..bot {
            for x in l..r {
                let (s, d) = (a.sample(x, y), b.sample(x, y));
                values.push(match mode {
                    Combine::Add => s.max(d),
                    Combine::Subtract => mul(s, 255 - d),
                    Combine::Intersect => s.min(d),
                    _ => d,
                });
            }
        }
        Self::trim([l, t, r, bot], values)
    }
}
impl Engine {
    pub fn selection(&self) -> Option<&Selection> {
        if self.quick.is_some() {
            None
        } else {
            self.selection.as_ref()
        }
    }
    pub fn deselect(&mut self) {
        if self.quick.is_some() {
            self.finish_quick_mask(false);
            return;
        }
        self.set_selection(None, Combine::Replace);
    }
    pub fn select_all(&mut self) {
        self.set_selection(
            Selection::rect([0, 0, self.state.w, self.state.h]),
            Combine::Replace,
        );
    }
    pub(crate) fn set_selection(&mut self, b: Option<Selection>, mode: Combine) -> bool {
        if self.is_drawing() || self.quick.is_some() {
            return false;
        }
        let next = Selection::combine(self.selection.as_ref(), b, mode);
        if next.is_none() && self.selection.is_some() {
            self.last_selection = self.selection.take();
        } else if next.is_some() {
            self.last_selection = None;
        }
        self.selection = next;
        true
    }
    pub fn select_rect(&mut self, rect: [i32; 4], ellipse: bool, mode: Combine) -> bool {
        let [a, b, c, d] = rect;
        let w = self.state.w as i32;
        let h = self.state.h as i32;
        let (x0, x1, y0, y1) = (a.min(c), a.max(c), b.min(d), b.max(d));
        let bounds = [
            x0.clamp(0, w) as usize,
            y0.clamp(0, h) as usize,
            x1.clamp(0, w) as usize,
            y1.clamp(0, h) as usize,
        ];
        let mut sel = Selection::rect(bounds);
        if ellipse && sel.is_some() {
            let [l, t, r, bot] = bounds;
            let mut mask = Vec::with_capacity((r - l) * (bot - t));
            let rx = (x1 as f32 - x0 as f32) * 0.5;
            let ry = (y1 as f32 - y0 as f32) * 0.5;
            for y in t..bot {
                for x in l..r {
                    let dx = (x as f32 + 0.5 - x0 as f32) / rx - 1.;
                    let dy = (y as f32 + 0.5 - y0 as f32) / ry - 1.;
                    mask.push(((0.5 + (1. - dx.hypot(dy)) * rx.min(ry)) * 255.).round() as u8)
                }
            }
            sel = Selection::trim(bounds, mask)
        }
        self.set_selection(sel, mode)
    }
    pub fn select_lasso(&mut self, points: &[[f32; 2]], mode: Combine) -> bool {
        if points.len() < 3
            || points.len() > 65536
            || points
                .iter()
                .flatten()
                .any(|v| !v.is_finite() || v.abs() > 1e6)
        {
            return false;
        }
        let mut rect = [self.state.w, self.state.h, 0, 0];
        for &[x, y] in points {
            rect[0] = rect[0].min(x.floor() as usize);
            rect[1] = rect[1].min(y.floor() as usize);
            rect[2] = rect[2].max((x.ceil() as usize).min(self.state.w));
            rect[3] = rect[3].max((y.ceil() as usize).min(self.state.h));
        }
        if Selection::rect(rect).is_none() {
            return self.set_selection(None, mode);
        }
        let [l, t, r, b] = rect;
        let mut mask = vec![0; (r - l) * (b - t)];
        let mut events = vec![Vec::<f32>::new(); b - t];
        let mut a = *points.last().unwrap();
        let mut crossings = 0;
        for &p in points {
            let start = ((a[1].min(p[1]) - 0.5).ceil() as usize).max(t);
            let end = ((a[1].max(p[1]) - 0.5).ceil() as usize).min(b);
            crossings += end.saturating_sub(start);
            if crossings > 16_000_000 {
                return false;
            }
            for y in start..end {
                let f = (y as f32 + 0.5 - a[1]) / (p[1] - a[1]);
                events[y - t].push(a[0] + f * (p[0] - a[0]))
            }
            a = p;
        }
        for (y, xs) in events.iter_mut().enumerate() {
            xs.sort_by(f32::total_cmp);
            for pair in xs.as_chunks::<2>().0 {
                let x0 = ((pair[0] - 0.5).ceil() as usize).clamp(l, r);
                let x1 = ((pair[1] - 0.5).ceil() as usize).clamp(l, r);
                let offset = y * (r - l);
                mask[offset + x0 - l..offset + x1 - l].fill(255)
            }
        }
        self.set_selection(Selection::trim(rect, mask), mode)
    }
    pub fn select_opacity(&mut self, mode: Combine) -> bool {
        self.select_layer_opacity(self.state.active, mode)
    }
    pub(crate) fn select_layer_opacity(&mut self, layer: usize, mode: Combine) -> bool {
        let p = &self.state.page;
        let mut a = vec![0; p.w * p.h];
        for (&k, t) in p.layers[layer].tiles.iter() {
            let l = k as usize % p.cols() * SIDE;
            let top = k as usize / p.cols() * SIDE;
            for y in top..(top + SIDE).min(p.h) {
                for x in l..(l + SIDE).min(p.w) {
                    a[y * p.w + x] = mul(
                        t[4 * ((y - top) * SIDE + x - l) + 3],
                        p.mask_at(layer, x, y),
                    )
                }
            }
        }
        self.set_selection(Selection::from_mask(p.w, p.h, a), mode)
    }
    pub fn invert_selection(&mut self) -> bool {
        let full = Selection::rect([0, 0, self.state.w, self.state.h]);
        self.set_selection(
            Selection::combine(full.as_ref(), self.selection.clone(), Combine::Subtract),
            Combine::Replace,
        )
    }
    pub fn feather(&mut self, radius: usize) -> bool {
        let Some(s) = &self.selection else {
            return false;
        };
        if radius == 0 || radius > 256 {
            return false;
        }
        let [l, t, r, b] = s.rect;
        let l = l.saturating_sub(radius);
        let t = t.saturating_sub(radius);
        let r = (r + radius).min(self.state.w);
        let b = (b + radius).min(self.state.h);
        let w = r - l;
        let h = b - t;
        let mut tmp = vec![0; w * h];
        let mut dst = vec![0; w * h];
        let size = (2 * radius + 1) as u32;
        for y in 0..h {
            let mut sum: u32 = (0..radius.min(w))
                .map(|x| s.sample(l + x, t + y) as u32)
                .sum();
            for x in 0..w {
                if x + radius < w {
                    sum += s.sample(l + x + radius, t + y) as u32
                }
                if x > radius {
                    sum -= s.sample(l + x - radius - 1, t + y) as u32
                }
                tmp[y * w + x] = ((sum + size / 2) / size) as u8
            }
        }
        for x in 0..w {
            let mut sum: u32 = (0..radius.min(h)).map(|y| tmp[y * w + x] as u32).sum();
            for y in 0..h {
                if y + radius < h {
                    sum += tmp[(y + radius) * w + x] as u32
                }
                if y > radius {
                    sum -= tmp[(y - radius - 1) * w + x] as u32
                }
                dst[y * w + x] = ((sum + size / 2) / size) as u8
            }
        }
        self.set_selection(Selection::trim([l, t, r, b], dst), Combine::Replace)
    }
}
