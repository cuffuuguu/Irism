//! Inverse-map transforms. Filter in premultiplied space to avoid dark fringes
//! on a transparent selection. Source pixels remain immutable until commit.
use crate::*;
use glam::{DMat3, DVec2, DVec3};
use std::sync::Arc;
mod mesh;
mod preview;
pub use mesh::{MeshGrid, MeshWarp};
pub use preview::TransformPreview;

#[derive(Clone, Copy, Debug)]
pub struct Transform(DMat3);
impl Transform {
    pub fn translate(dx: f64, dy: f64) -> Self {
        Self(DMat3::from_translation(DVec2::new(dx, dy)))
    }
    pub fn around(center: [f64; 2], offset: [f64; 2], scale: [f64; 2], degrees: f64) -> Self {
        let o = DVec2::from(center);
        Self(
            DMat3::from_translation(o + DVec2::from(offset))
                * DMat3::from_angle(degrees.to_radians())
                * DMat3::from_scale(DVec2::from(scale))
                * DMat3::from_translation(-o),
        )
    }
    /// The four handles are specified in perimeter order, starting at the top left.
    pub fn quad(rect: [usize; 4], handles: [[f64; 2]; 4]) -> Option<Self> {
        let [x0, y0, x1, y1] = rect;
        if x0 >= x1 || y0 >= y1 {
            return None;
        }
        let q = handles.map(DVec2::from);
        if !q
            .iter()
            .all(|p| p.is_finite() && p.abs().max_element() < 1e6)
        {
            return None;
        }
        let cross = |i: usize| {
            let a = q[(i + 1) % 4] - q[i];
            let b = q[(i + 2) % 4] - q[(i + 1) % 4];
            a.perp_dot(b)
        };
        let turn = cross(0).signum();
        if (0..4).any(|i| cross(i) * turn < 1e-6) {
            return None;
        }
        let a = q[1] - q[2];
        let b = q[3] - q[2];
        let c = q[0] - q[1] + q[2] - q[3];
        let u = c.perp_dot(b) / a.perp_dot(b);
        let v = a.perp_dot(c) / a.perp_dot(b);
        let quad = DMat3::from_cols(
            ((1. + u) * q[1] - q[0]).extend(u),
            ((1. + v) * q[3] - q[0]).extend(v),
            q[0].extend(1.),
        );
        let unit = DMat3::from_scale(DVec2::new(1. / (x1 - x0) as f64, 1. / (y1 - y0) as f64))
            * DMat3::from_translation(-DVec2::new(x0 as f64, y0 as f64));
        let map = Self(quad * unit);
        map.valid().then_some(map)
    }
    fn valid(self) -> bool {
        self.0.is_finite() && self.0.determinant().abs() > 1e-10 && self.0.inverse().is_finite()
    }
    pub fn point(self, x: f64, y: f64) -> [f64; 2] {
        let p = self.0 * DVec3::new(x, y, 1.);
        if p.z.abs() < 1e-12 {
            return [f64::INFINITY; 2];
        }
        [p.x / p.z, p.y / p.z]
    }
    fn inverse(self) -> Self {
        Self(self.0.inverse())
    }
    fn aabb(self, src: [usize; 4], w: usize, h: usize) -> [usize; 4] {
        let [l, t, r, b] = src;
        let mut bounds = [w, h, 0, 0];
        let mut side = None;
        for (x, y) in [(l, t), (l, b), (r, t), (r, b)] {
            // A tile-padded source can cross the horizon of a valid quad.
            // Its image is then unbounded, even if its four corners are finite.
            let z = (self.0 * DVec3::new(x as f64, y as f64, 1.)).z;
            if z.abs() < 1e-12 || side.replace(z > 0.).is_some_and(|s| s != (z > 0.)) {
                return [0, 0, w, h];
            }
            let [a, b] = self.point(x as f64, y as f64);
            bounds[0] = bounds[0].min((a.floor() as usize).saturating_sub(1));
            bounds[1] = bounds[1].min((b.floor() as usize).saturating_sub(1));
            bounds[2] = bounds[2].max((a.ceil() as usize).saturating_add(1).min(w));
            bounds[3] = bounds[3].max((b.ceil() as usize).saturating_add(1).min(h))
        }
        bounds
    }
}
#[derive(Clone)]
pub struct Clipboard {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
    pub rgba: Arc<Vec<u8>>,
}
#[derive(Clone, Copy)]
struct Map<'a> {
    inv: Transform,
    mesh: Option<&'a MeshWarp>,
    src: [usize; 2],
    dst: [usize; 2],
    nearest: bool,
    edge: bool,
}
pub(crate) fn warp_lettering<const N: usize>(
    tiles: &Plane<N>,
    src: [usize; 2],
    dst: [usize; 2],
    transform: DMat3,
) -> Plane<N> {
    Map {
        inv: Transform(transform.inverse()),
        mesh: None,
        src,
        dst,
        nearest: false,
        edge: false,
    }
    .warp(tiles, 0)
}
impl Map<'_> {
    fn output_bounds(self, src: [usize; 4]) -> [usize; 4] {
        if let Some(grid) = self.mesh {
            return grid.bounds(self.dst[0], self.dst[1]);
        }
        self.inv.inverse().aabb(src, self.dst[0], self.dst[1])
    }
    fn sample<const C: usize>(
        self,
        input: &Plane<C>,
        x: usize,
        y: usize,
        default: u8,
        selection: Option<&Selection>,
    ) -> ([u8; C], u8) {
        let [w, h] = self.src;
        let center = [x as f64 + 0.5, y as f64 + 0.5];
        let [sx, sy] = if let Some(grid) = self.mesh {
            let [l, t, r, b] = grid.grid().bounds();
            let Some(p) = grid.inverse(center) else {
                // Channels such as a mask can extend beyond the visible ink.
                if selection.is_none() && (!(l..r).contains(&x) || !(t..b).contains(&y)) {
                    return (input.read(w.div_ceil(SIDE), x, y, default), 0);
                }
                return ([default; C], 0);
            };
            // The mapped pixel centre is inside the deformed surface. Clamp
            // the filter footprint, not the geometry, at the outer edge.
            [p[0].clamp(l as f64+0.5,r as f64-0.5),p[1].clamp(t as f64+0.5,b as f64-0.5)]
        } else {
            self.inv.point(center[0], center[1])
        };
        if sx < -0.5 || sy < -0.5 || sx > w as f64 + 0.5 || sy > h as f64 + 0.5 {
            return ([default; C], 0);
        }
        let get = |a: isize, b: isize| {
            if let Some(mesh) = self.mesh {
                let [l, t, r, bot] = mesh.grid().bounds();
                if a < l as isize || a >= r as isize || b < t as isize || b >= bot as isize {
                    return ([default; C], 0);
                }
            }
            let (a, b) = if self.edge {
                (
                    a.clamp(0, w as isize - 1) as usize,
                    b.clamp(0, h as isize - 1) as usize,
                )
            } else {
                if a < 0 || b < 0 || a >= w as isize || b >= h as isize {
                    return ([default; C], 0);
                }
                (a as usize, b as usize)
            };
            let mut c = input.read(w.div_ceil(SIDE), a, b, default);
            let opacity = selection.map_or(255, |sel| sel.sample(a, b));
            if C == 4 {
                c[3] = mul(c[3], opacity)
            }
            (c, opacity)
        };
        if self.nearest {
            return get(sx.floor() as isize, sy.floor() as isize);
        }
        let fx = sx - 0.5;
        let fy = sy - 0.5;
        let ix = fx.floor() as isize;
        let iy = fy.floor() as isize;
        let u = (fx - ix as f64) as f32;
        let v = (fy - iy as f64) as f32;
        if u.abs() < 1e-6 && v.abs() < 1e-6 {
            return get(ix, iy);
        }
        let mut total = [0f32; C];
        let mut sum = 0.;
        for (i, j, f) in [
            (ix, iy, (1. - u) * (1. - v)),
            (ix + 1, iy, u * (1. - v)),
            (ix, iy + 1, (1. - u) * v),
            (ix + 1, iy + 1, u * v),
        ] {
            let (c, a) = get(i, j);
            sum += f * a as f32;
            if C == 4 {
                let weight = f * c[3] as f32;
                for k in 0..3 {
                    total[k] += weight * c[k] as f32
                }
                total[3] += weight
            } else {
                total[0] += c[0] as f32 * f
            }
        }
        if C == 4 {
            if total[3] < 0.5 {
                return ([0; C], sum.round() as u8);
            }
            for k in 0..3 {
                total[k] /= total[3]
            }
        }
        (total.map(|f| f.round() as u8), sum.round() as u8)
    }
    fn warp_bounds<const C: usize>(self, input: &Plane<C>) -> [usize; 4] {
        if input.is_empty() {
            return [0; 4];
        }
        let cols = self.src[0].div_ceil(SIDE);
        let mut src = [self.src[0], self.src[1], 0, 0];
        for &k in input.keys() {
            let x = k as usize % cols * SIDE;
            let y = k as usize / cols * SIDE;
            src[0] = src[0].min(x.saturating_sub(1));
            src[1] = src[1].min(y.saturating_sub(1));
            src[2] = src[2].max((x + SIDE + 1).min(self.src[0]));
            src[3] = src[3].max((y + SIDE + 1).min(self.src[1]))
        }
        let [l, t, r, b] = self.output_bounds(src);
        if self.mesh.is_some() {
            [l.min(src[0]), t.min(src[1]), r.max(src[2]), b.max(src[3])]
        } else {
            [l, t, r, b]
        }
    }
    fn warp<const C: usize>(self, input: &Plane<C>, default: u8) -> Plane<C> {
        let mut result = Plane::default();
        let w = self.dst[0];
        let [l, t, r, b] = self.warp_bounds(input);
        if self.mesh.is_some() {
            use rayon::prelude::*;
            let cols = w.div_ceil(SIDE);
            let tiles: Vec<_> = (t / SIDE..b.div_ceil(SIDE))
                .flat_map(|ty| (l / SIDE..r.div_ceil(SIDE)).map(move |tx| (tx, ty)))
                .collect();
            let sample = |&(tx, ty): &(usize, usize)| {
                let mut buffer = vec![default; AREA * C];
                for y in (ty * SIDE).max(t)..((ty + 1) * SIDE).min(b) {
                    for x in (tx * SIDE).max(l)..((tx + 1) * SIDE).min(r) {
                        let value = self.sample(input, x, y, default, None).0;
                        let j = (y % SIDE * SIDE + x % SIDE) * C;
                        buffer[j..j + C].copy_from_slice(&value);
                    }
                }
                buffer
                    .iter()
                    .any(|&x| x != default)
                    .then(|| ((ty * cols + tx) as u32, Arc::new(buffer)))
            };
            let parts: Vec<_> = match crate::parallel::workers() {
                Some(workers) if tiles.len() >= 8 => {
                    workers.install(|| tiles.par_iter().filter_map(sample).collect())
                }
                _ => tiles.iter().filter_map(sample).collect(),
            };
            result.extend(parts);
            return result;
        }
        for y in t..b {
            for x in l..r {
                let (c, _) = self.sample(input, x, y, default, None);
                if c != [default; C] {
                    result.set(w.div_ceil(SIDE), x, y, c, default)
                }
            }
        }
        result
    }
    fn layer(self, l: &mut Layer) -> bool {
        if let Some(vector) = &mut Arc::make_mut(&mut l.extra).vector {
            let transformed = if let Some(m) = self.mesh {
                vector.mesh_transform(m.grid(), self.dst)
            } else {
                vector.transform(self.inv.inverse(), self.dst)
            };
            let Some(ink) = transformed else {
                return false;
            };
            l.tiles = ink;
        } else {
            l.tiles = self.warp(&l.tiles, 0);
        }
        l.pigment = self.warp(&l.pigment, 0);
        l.mask = self.warp(&l.mask, l.mask_default);
        l.guard = self.warp(&l.guard, l.influence_default());
        l.divider = Self {
            nearest: true,
            ..self
        }
        .warp(&l.divider, 0);
        let forward = self.inv.inverse();
        let point = |x, y| {
            self.mesh
                .map_or_else(|| forward.point(x, y), |m| m.grid().point([x, y]))
        };
        if let Some(flats) = &mut Arc::make_mut(&mut l.extra).flats {
            if self.mesh.is_none() {
                flats.transform(forward);
            } else {
                for hint in &mut flats.hints {
                    for p in &mut Arc::make_mut(hint).path {
                        *p = point(p[0] as f64, p[1] as f64).map(|v| v as f32);
                    }
                }
            }
        }
        if let Some(scene) = &mut Arc::make_mut(&mut l.extra).scene {
            scene.register_resize(self.src, forward);
        }
        if let Some(obj) = &mut Arc::make_mut(&mut l.extra).lettering {
            obj.apply_transform(forward.0);
        }
        for t in &mut Arc::make_mut(&mut l.extra).traces {
            for p in &mut Arc::make_mut(t).path {
                let [x, y] = point(p.x as f64, p.y as f64);
                p.x = x as f32;
                p.y = y as f32;
            }
        }
        true
    }
}
impl Engine {
    pub fn copy(&self, merged: bool) -> Option<Clipboard> {
        if self.is_drawing() {
            return None;
        }
        let d = self.doc();
        let [l, t, r, b] = self.selection().map_or([0, 0, d.w, d.h], Selection::bounds);
        let mut pixels = Vec::with_capacity((r - l) * (b - t) * 4);
        let composite = merged.then(|| d.rgba(false));
        if !merged && d.current().kind == Kind::Group {
            return None;
        }
        for y in t..b {
            for x in l..r {
                let mut c = if let Some(v) = &composite {
                    let offset = (y * d.w + x) * 4;
                    v[offset..offset + 4].try_into().unwrap()
                } else {
                    d.pixel(d.active, x, y)
                };
                c[3] = mul(c[3], self.selection().map_or(255, |s| s.sample(x, y)));
                if c[3] == 0 {
                    c = [0; 4]
                }
                pixels.extend_from_slice(&c)
            }
        }
        Some(Clipboard {
            x: l,
            y: t,
            w: r - l,
            h: b - t,
            rgba: Arc::new(pixels),
        })
    }
    pub fn paste(&mut self, clip: &Clipboard) -> bool {
        let d = self.doc();
        let x = if clip.x < d.w {
            clip.x
        } else {
            d.w.saturating_sub(clip.w) / 2
        };
        let y = if clip.y < d.h {
            clip.y
        } else {
            d.h.saturating_sub(clip.h) / 2
        };
        if self.place_rgba("Paste", clip.w, clip.h, &clip.rgba, x as i32, y as i32) {
            self.deselect();
            true
        } else {
            false
        }
    }
    pub fn can_transform(&self) -> bool {
        let p = self.doc();
        if self.is_drawing() || !p.editable(p.active) {
            return false;
        }
        if self.selection().is_some() {
            (p.current().kind == Kind::Paint || p.layers[p.active].extra.has_pigment)
                && !p.current().alpha_lock
                && !p.glaze_missing(p.active)
        } else {
            let (first, last) = p.cleanup_block(p.active);
            p.layers[first..=last]
                .iter()
                .all(|l| !l.locked && l.kind != Kind::Scene)
        }
    }
    pub fn transform(&mut self, tr: Transform, nearest: bool) -> bool {
        self.warp_transform(tr, nearest, None)
    }
    pub fn can_mesh_transform(&self) -> bool {
        if !self.can_transform() {
            return false;
        }
        let p = self.doc();
        let (first, last) = p.cleanup_block(p.active);
        p.layers[first..=last]
            .iter()
            .all(|l| !matches!(l.kind, Kind::Scene | Kind::Lettering))
    }
    pub fn mesh_transform(&mut self, mesh: &MeshWarp) -> bool {
        let [_, _, r, b] = mesh.grid().bounds();
        if !self.can_mesh_transform()
            || !mesh.grid().changed()
            || r > self.doc().w
            || b > self.doc().h
            || self
                .selection()
                .is_some_and(|s| s.bounds() != mesh.grid().bounds())
        {
            return false;
        }
        self.warp_transform(Transform::translate(0., 0.), false, Some(mesh))
    }
    fn warp_transform(&mut self, tr: Transform, nearest: bool, mesh: Option<&MeshWarp>) -> bool {
        if !tr.valid() || !self.can_transform() {
            return false;
        }
        let sel = self.selection.clone();
        let mut moved = None;
        let ok = self.edit(|d| {
            let p = &mut d.page;
            let (w, h, cols) = (p.w, p.h, p.cols());
            let map = Map {
                inv: tr.inverse(),
                mesh,
                src: [w, h],
                dst: [w, h],
                nearest,
                edge: false,
            };
            if let Some(sel) = &sel {
                let l = &mut p.layers[p.active];
                let ink = if l.extra.has_pigment {
                    &mut l.pigment
                } else {
                    &mut l.tiles
                };
                let input = ink.clone();
                for (x, y, v) in sel.pixels(w, h) {
                    let mut c = input.read(cols, x, y, 0);
                    c[3] = mul(c[3], 255 - v);
                    if c[3] == 0 {
                        c = [0; 4]
                    }
                    ink.set(cols, x, y, c, 0)
                }
                let [a, b, r, bot] = map.output_bounds(sel.bounds());
                let mut next = vec![0; w * h];
                for y in b..bot {
                    for x in a..r {
                        let (c, mask) = map.sample(&input, x, y, 0, Some(sel));
                        next[y * w + x] = mask;
                        if c[3] == 0 {
                            continue;
                        }
                        let mut old = ink.read(cols, x, y, 0);
                        over(&mut old, [c[0], c[1], c[2]], c[3] as u32);
                        ink.set(cols, x, y, old, 0)
                    }
                }
                moved = Selection::from_mask(w, h, next);
                Arc::make_mut(&mut l.extra).traces.clear();
                ink.retain(|_, v| v.iter().any(|&a| a != 0))
            } else {
                let (first, last) = p.cleanup_block(p.active);
                if p.layers[first..=last]
                    .iter()
                    .any(|l| l.locked || l.kind == Kind::Scene)
                {
                    return false;
                }
                for l in &mut p.layers[first..=last] {
                    if !map.layer(l) {
                        return false;
                    }
                }
            }
            true
        });
        if ok {
            self.selection = moved
        }
        ok
    }
    pub fn crop_selection(&mut self) -> bool {
        let Some(s) = &self.selection else {
            return false;
        };
        let [l, t, r, b] = s.bounds();
        self.resize_canvas(r - l, b - t, -(l as i32), -(t as i32))
    }
    pub fn resize_canvas(&mut self, w: usize, h: usize, dx: i32, dy: i32) -> bool {
        self.resize_art(
            w,
            h,
            Transform::translate(dx as f64, dy as f64),
            true,
            false,
        )
    }
    pub fn resample(&mut self, w: usize, h: usize, nearest: bool) -> bool {
        let t = Transform::around(
            [0.; 2],
            [0.; 2],
            [
                w as f64 / self.doc().w as f64,
                h as f64 / self.doc().h as f64,
            ],
            0.,
        );
        self.resize_art(w, h, t, nearest, true)
    }
    fn resize_art(&mut self, w: usize, h: usize, tr: Transform, nearest: bool, edge: bool) -> bool {
        if !shape_ok(w, h) || !tr.valid() {
            return false;
        }
        let ok = self.edit(|d| {
            let p = &mut d.page;
            let map = Map {
                inv: tr.inverse(),
                mesh: None,
                src: [p.w, p.h],
                dst: [w, h],
                nearest,
                edge,
            };
            let mut count = 0;
            for l in &mut p.layers {
                if !map.layer(l) {
                    return false;
                }
                count += l.count();
                if count > MAX_TILES {
                    return false;
                }
            }
            p.w = w;
            p.h = h;
            true
        });
        if ok {
            self.deselect()
        }
        ok
    }
}
