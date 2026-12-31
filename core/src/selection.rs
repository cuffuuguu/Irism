use crate::*;
use rayon::prelude::*;
use std::sync::Arc;
mod refine;
pub use refine::SelectionEdge;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Combine {
    #[default]
    Replace,
    Add,
    Subtract,
    Intersect,
}
#[derive(Clone, Debug)]
pub struct Selection {
    pub(crate) rect: [usize; 4],
    // An empty mask is an opaque rectangle. A tight bounding box keeps lasso
    // operations and the undo snapshot independent of the full canvas height.
    values: Arc<Vec<u8>>,
    pub(crate) carried: Option<Arc<crate::transform::CarriedSelection>>,
}
impl PartialEq for Selection {
    fn eq(&self, other: &Self) -> bool {
        self.rect == other.rect && self.values == other.values
    }
}
impl Eq for Selection {}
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
            carried: None,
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
            carried: None,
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
        let bounds = match mode {
            Combine::Subtract => a.rect,
            Combine::Intersect => [
                a.rect[0].max(b.rect[0]), a.rect[1].max(b.rect[1]),
                a.rect[2].min(b.rect[2]), a.rect[3].min(b.rect[3]),
            ],
            _ => [
                a.rect[0].min(b.rect[0]), a.rect[1].min(b.rect[1]),
                a.rect[2].max(b.rect[2]), a.rect[3].max(b.rect[3]),
            ],
        };
        let [l, t, r, bot] = bounds;
        if l >= r || t >= bot { return None; }
        let mut values = vec![0; (r - l) * (bot - t)];
        let merge = |(i, row): (usize, &mut [u8])| {
            for (x, dst) in (l..r).zip(row) {
                let (s, d) = (a.sample(x, i + t), b.sample(x, i + t));
                *dst = match mode {
                    Combine::Add => s.max(d),
                    Combine::Subtract => mul(s, 255 - d),
                    Combine::Intersect => s.min(d),
                    _ => d,
                };
            }
        };
        if values.len() >= 256 * 1024 && let Some(pool) = crate::parallel::workers() {
            pool.install(|| values.par_chunks_exact_mut(r-l).enumerate().for_each(merge));
        } else {
            values.chunks_exact_mut(r-l).enumerate().for_each(merge);
        }
        Self::trim(bounds, values)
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
            if let Some(previous) = &mut self.last_selection {
                previous.carried = None;
            }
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
        // Enclosure tools (e.g. the flat-colour bucket) require a binary mask.
        self.lasso_coverage::<1>(points,mode)
    }
    pub fn select_lasso_aa(&mut self, points: &[[f32; 2]], mode: Combine) -> bool {
        self.lasso_coverage::<4>(points,mode)
    }
    fn lasso_coverage<const N:usize>(&mut self, points: &[[f32; 2]], mode: Combine) -> bool {
        let Ok(mask) = self.lasso_mask::<N>(points) else {return false};
        self.set_selection(mask, mode)
    }
    fn lasso_mask<const N:usize>(&self, points: &[[f32; 2]]) -> Result<Option<Selection>, ()> {
        if points.len() < 3
            || points.len() > 65536
            || points
                .iter()
                .flatten()
                .any(|v| !v.is_finite() || v.abs() > 1e6)
        {
            return Err(());
        }
        let mut rect = [self.state.w, self.state.h, 0, 0];
        for &[x, y] in points {
            rect[0] = rect[0].min(x.floor() as usize);
            rect[1] = rect[1].min(y.floor() as usize);
            rect[2] = rect[2].max((x.ceil() as usize).min(self.state.w));
            rect[3] = rect[3].max((y.ceil() as usize).min(self.state.h));
        }
        if Selection::rect(rect).is_none() {
            return Ok(None);
        }
        let [l, t, r, b] = rect;
        let mut mask = vec![0; (r - l) * (b - t)];
        // Four vertical subscans with analytic horizontal coverage. A difference
        // row accumulates opaque spans without allocating a supersized mask.
        let mut events=vec![Vec::<f32>::new();N*(b-t)];
        let mut a=*points.last().unwrap();
        let mut crossings=0;
        for &p in points {
            let start=((a[1].min(p[1])*N as f32-0.5).ceil() as usize).max(t*N);
            let end=((a[1].max(p[1])*N as f32-0.5).ceil() as usize).min(b*N);
            crossings+=end.saturating_sub(start);
            if crossings>16_000_000{return Err(());}
            for y in start..end {
                let f=((y as f32+0.5)/N as f32-a[1])/(p[1]-a[1]);
                events[y-t*N].push(a[0]+f*(p[0]-a[0]));
            }
            a=p;
        }
        let scratch = || vec![0f32; r-l+2];
        let raster = |diff: &mut Vec<f32>, (row, sub): (&mut [u8], &mut [Vec<f32>])| {
            diff.fill(0.);
            for xs in sub {
                xs.sort_by(f32::total_cmp);
                for pair in xs.as_chunks::<2>().0 {
                    for (x,sign) in [(pair[0],1.),(pair[1],-1.)]{
                        let x=if N==1{(x-0.5).ceil()}else{x};
                        let x=x.clamp(l as f32,r as f32)-l as f32;
                        let i=x as usize;
                        let part=x-i as f32;
                        diff[i]+=sign*(1.-part);
                        diff[i+1]+=sign*part;
                    }
                }
            }
            let mut value=0.;
            for (dst,delta) in row.iter_mut().zip(diff.iter()){
                value+=delta;
                *dst=(value*(255./N as f32)).round() as u8;
            }
        };
        if mask.len() >= 256 * 1024 && let Some(pool) = crate::parallel::workers() {
            pool.install(|| mask.par_chunks_exact_mut(r-l)
                .zip(events.par_chunks_exact_mut(N)).for_each_init(scratch, raster));
        } else {
            let mut diff = scratch();
            for pair in mask.chunks_exact_mut(r-l).zip(events.chunks_exact_mut(N)) {
                raster(&mut diff, pair);
            }
        }
        Ok(Selection::trim(rect, mask))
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
        self.refine_selection(SelectionEdge::Feather, radius)
    }
}
