//! Inverse-map transforms. Filter in premultiplied space to avoid dark fringes
//! on a transparent selection. Source pixels remain immutable until commit.
use crate::*;
use glam::{DMat3, DVec2, DVec3};
use std::sync::Arc;
mod filter;
mod mask;
mod mesh;
pub use filter::TransformFilter;
mod carried;
pub(crate) use carried::CarriedSelection;
pub(crate) mod off_canvas;
mod preview;
mod retained;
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
        // Avoid losing an integer nudge for dimensions where
        // width * (1 / width) is slightly below 1 in floating point.
        let delta = q[0] - DVec2::new(x0 as f64, y0 as f64);
        if [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
            .map(|(x, y)| DVec2::new(x as f64, y as f64) + delta)
            == q
        {
            return Some(Self::translate(delta.x, delta.y));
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
    filter: TransformFilter,
    edge: bool,
}

/// Rejoin matching cut edges before compositing the part that overlaps
/// unselected paint. A half-covered pixel cut from an opaque layer leaves
/// half a pixel behind. Source-over alone would turn the two halves into 75%.
fn rejoin(base: &mut Rgba, cut: u8, ink: Rgba, coverage: u8) {
    let [r, g, b, alpha] = ink;
    if matches!(cut, 0 | 255)
        || matches!(coverage, 0 | 255)
        || matches!(alpha, 0 | 255)
        || base[3] == 0
    {
        over(base, [r, g, b], alpha as u32);
        return;
    }
    // Only the excess coverage can occlude the residual paint. Its
    // opacity within the incoming mask is alpha / coverage.
    let units = (255 - cut) as u64 * coverage as u64;
    let occluded = coverage.saturating_sub(cut) as u64 * alpha as u64;
    let old = base[3] as u64 * (units - occluded);
    let new = alpha as u64 * units;
    let total = old + new;
    for k in 0..3 {
        base[k] = ((base[k] as u64 * old + ink[k] as u64 * new + total / 2) / total) as u8;
    }
    base[3] = ((total + units / 2) / units).min(255) as u8;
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
        self.sample_signed(input, [x as i64, y as i64], default, selection, None)
    }
    fn sample_signed<const C: usize>(
        self,
        input: &Plane<C>,
        [x, y]: [i64; 2],
        default: u8,
        selection: Option<&Selection>,
        outside: Option<&dyn Fn([i64; 2]) -> [u8; C]>,
    ) -> ([u8; C], u8) {
        let [w, h] = self.src;
        let center = [x as f64 + 0.5, y as f64 + 0.5];
        let [sx, sy] = if let Some(grid) = self.mesh {
            let [l, t, r, b] = grid.grid().bounds();
            let Some(p) = grid.inverse(center) else {
                // Channels such as a mask can extend beyond the visible ink.
                if selection.is_none()
                    && (0..w as i64).contains(&x)
                    && (0..h as i64).contains(&y)
                    && (!(l..r).contains(&(x as usize)) || !(t..b).contains(&(y as usize)))
                {
                    return (
                        input.read(w.div_ceil(SIDE), x as usize, y as usize, default),
                        0,
                    );
                }
                return ([default; C], 0);
            };
            // The mapped pixel centre is inside the deformed surface. Clamp
            // the filter footprint, not the geometry, at the outer edge.
            [
                p[0].clamp(l as f64 + 0.5, r as f64 - 0.5),
                p[1].clamp(t as f64 + 0.5, b as f64 - 0.5),
            ]
        } else {
            self.inv.point(center[0], center[1])
        };
        if (outside.is_none()
            && self.filter != TransformFilter::Area
            && (sx < -0.5 || sy < -0.5 || sx > w as f64 + 0.5 || sy > h as f64 + 0.5))
            || !(sx.abs() < i32::MAX as f64 && sy.abs() < i32::MAX as f64)
        {
            return ([default; C], 0);
        }
        // A matte's implicit default is an actual sample. Only a selected
        // cutout has zero coverage beyond its support.
        let blank = (
            [default; C],
            if C == 1 && selection.is_none() {
                255
            } else {
                0
            },
        );
        let get = |a: isize, b: isize| {
            if let Some(mesh) = self.mesh {
                let [l, t, r, bot] = mesh.grid().bounds();
                if a < l as isize || a >= r as isize || b < t as isize || b >= bot as isize {
                    return blank;
                }
            }
            let (a, b) = if self.edge && outside.is_none() {
                (
                    a.clamp(0, w as isize - 1) as usize,
                    b.clamp(0, h as isize - 1) as usize,
                )
            } else {
                if a < 0 || b < 0 || a >= w as isize || b >= h as isize {
                    if let Some(read) = outside {
                        return (read([a as i64, b as i64]), 255);
                    }
                    return blank;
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
        if self.filter == TransformFilter::Nearest {
            return get(sx.floor() as isize, sy.floor() as isize);
        }
        if self.filter == TransformFilter::Area
            && let Some(value) = self.area_sample(center, [sx, sy], &get)
        {
            return value;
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
        // Catmull-Rom in premultiplied light for artwork transforms.
        // Keep explicit image-size bilinear and nearest-neighbour modes.
        let weights = |t: f32| {
            if self.filter == TransformFilter::Bilinear {
                return [0., 1. - t, t, 0.];
            }
            let u = 1. - t;
            [
                -0.5 * t * u * u,
                1. - 2.5 * t * t + 1.5 * t * t * t,
                1. - 2.5 * u * u + 1.5 * u * u * u,
                -0.5 * u * t * t,
            ]
        };
        let wx = weights(u);
        for (dy, ay) in weights(v).into_iter().enumerate() {
            if ay == 0. {
                continue;
            }
            for (dx, ax) in wx.into_iter().enumerate() {
                let f = ax * ay;
                if f == 0. {
                    continue;
                }
                let (i, j) = (ix + dx as isize - 1, iy + dy as isize - 1);
                let (c, a) = get(i, j);
                sum += f * a as f32;
                if C == 4 {
                    let weight = f * c[3] as f32;
                    for k in 0..3 {
                        total[k] += weight * c[k] as f32
                    }
                    total[3] += weight
                } else {
                    total[0] += c[0] as f32 * a as f32 * f
                }
            }
        }
        if C == 4 {
            if total[3] < 0.5 {
                return ([0; C], sum.round() as u8);
            }
            for k in 0..3 {
                total[k] /= total[3]
            }
        } else {
            total[0] /= sum.max(f32::EPSILON);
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
        if input.is_empty() {
            return Plane::default();
        }
        filter::render_tiles(self.dst, self.warp_bounds(input), default, |x, y| {
            self.sample(input, x, y, default, None).0
        })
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
        }
        if self.retained_channels(l).is_none() {
            return false;
        }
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
    /// Pixel selections target only explicitly selected paint layers. Whole
    /// layer edits include folder contents and the source/cleanup pair once,
    /// even when both a folder and its child are in the layer selection.
    pub(crate) fn transform_rows(&self) -> Vec<usize> {
        if self.independent_mask() {
            return vec![self.doc().active];
        }
        let mut rows = self.selected_layers();
        if self.selection().is_none() {
            let p = self.doc();
            let mut end = p.layer_count();
            let mut blocks = Vec::new();
            for &i in rows.iter().rev() {
                if i < end {
                    let (first, last) = p.cleanup_block(i);
                    blocks.extend((first..=last).rev());
                    end = first;
                }
            }
            blocks.reverse();
            rows = blocks;
        }
        rows
    }
    pub fn can_transform(&self) -> bool {
        let p = self.doc();
        if self.is_drawing() || self.quick_mask() {
            return false;
        }
        if self.independent_mask() {
            return p.editable(p.active)
                && !p.position_locked(p.active)
                && p.current().mask_enabled;
        }
        if self.selection().is_some() {
            self.selected_layers().iter().all(|&i| {
                let l = &p.layers[i];
                (l.kind == Kind::Paint || l.extra.has_pigment)
                    && p.editable(i)
                    && !p.position_locked(i)
                    && !l.alpha_lock
                    && !p.glaze_missing(i)
            })
        } else {
            self.selected_layers().iter().all(|&i| p.editable(i))
                && self.transform_rows().iter().all(|&i| {
                    let l = &p.layers[i];
                    !l.locked && !p.position_locked(i) && l.kind != Kind::Scene
                })
        }
    }
    pub fn transform(&mut self, tr: Transform, nearest: bool) -> bool {
        self.transform_filtered(tr, TransformFilter::legacy(nearest))
    }
    pub fn transform_filtered(&mut self, tr: Transform, filter: TransformFilter) -> bool {
        self.warp_transform(tr, filter, None)
    }
    pub fn can_mesh_transform(&self) -> bool {
        if !self.can_transform() || self.mesh_crosses_canvas() {
            return false;
        }
        if self.independent_mask() {
            return true;
        }
        let p = self.doc();
        self.transform_rows().iter().all(|&i| {
            let l = &p.layers[i];
            !matches!(l.kind, Kind::Scene | Kind::Lettering)
        })
    }
    pub fn mesh_crosses_canvas(&self) -> bool {
        let rows = self.transform_rows();
        let mask = self.independent_mask();
        !mask && self.carried_selection(&rows).is_some()
            || self.selection().is_none()
                && rows
                    .iter()
                    .any(|&i| self.doc().layers[i].mesh_outside(mask))
    }
    pub fn mesh_transform(&mut self, mesh: &MeshWarp) -> bool {
        self.mesh_transform_filtered(mesh, TransformFilter::Bicubic)
    }
    pub fn mesh_transform_filtered(&mut self, mesh: &MeshWarp, filter: TransformFilter) -> bool {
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
        self.warp_transform(Transform::translate(0., 0.), filter, Some(mesh))
    }
    fn warp_transform(
        &mut self,
        tr: Transform,
        filter: TransformFilter,
        mesh: Option<&MeshWarp>,
    ) -> bool {
        if !tr.valid() || !self.can_transform() {
            return false;
        }
        let rows = self.transform_rows();
        let mask_only = self.independent_mask();
        let previous = if mask_only {
            None
        } else {
            self.carried_selection(&rows).cloned()
        };
        let (tr, sel) = if let Some(carry) = &previous {
            (Transform(tr.0 * carry.offset.0), Some(carry.mask.clone()))
        } else {
            (tr, self.selection.clone())
        };
        let mut carry = None;
        let mut moved = None;
        let ok = self.edit(|d| {
            let p = &mut d.page;
            let (w, h, cols) = (p.w, p.h, p.cols());
            let map = Map {
                inv: tr.inverse(),
                mesh,
                src: [w, h],
                dst: [w, h],
                filter,
                edge: false,
            };
            if mask_only {
                let l = &mut p.layers[p.active];
                if let Some(sel) = &sel {
                    let Some(value) = map.mask_selection(l, sel) else {
                        return false;
                    };
                    moved = value;
                    return true;
                }
                return map.mask_layer(l);
            }
            if let Some(sel) = &sel {
                if let Some(previous) = &previous {
                    previous.restore(p, &rows);
                }
                if mesh.is_none() {
                    carry = CarriedSelection::capture(p, &rows, sel, tr);
                }
                // The transformed selection mask is common to every layer.
                let [a, b, r, bot] = map.output_bounds(sel.bounds());
                let (a, b) = (a.min(r), b.min(bot));
                let mut next = vec![0; (r - a) * (bot - b)];
                for &i in &rows {
                    let l = &mut p.layers[i];
                    if !map.retain_selection(l, sel) {
                        return false;
                    }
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
                    for y in b..bot {
                        for x in a..r {
                            let (c, mask) = map.sample(&input, x, y, 0, Some(sel));
                            next[(y - b) * (r - a) + x - a] = mask;
                            if c[3] == 0 {
                                continue;
                            }
                            let mut old = ink.read(cols, x, y, 0);
                            rejoin(&mut old, sel.sample(x, y), c, mask);
                            ink.set(cols, x, y, old, 0)
                        }
                    }
                    Arc::make_mut(&mut l.extra).traces.clear();
                    ink.retain(|_, v| v.iter().any(|&a| a != 0));
                }
                moved = Selection::trim([a, b, r, bot], next);
            } else {
                for &i in &rows {
                    if !map.art_only(&mut p.layers[i]) {
                        return false;
                    }
                }
            }
            true
        });
        if ok {
            if let (Some(carry), Some(mask)) = (carry, &mut moved) {
                carry.attach(self.doc(), &rows, mask);
            }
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
            TransformFilter::Nearest,
            false,
            None,
        )
    }
    pub fn resample(&mut self, w: usize, h: usize, nearest: bool) -> bool {
        self.resample_dpi(w, h, nearest, None)
    }
    pub fn resample_dpi(&mut self, w: usize, h: usize, nearest: bool, dpi: Option<u16>) -> bool {
        self.resample_filtered(
            w,
            h,
            if nearest {
                TransformFilter::Nearest
            } else {
                TransformFilter::Bilinear
            },
            dpi,
        )
    }
    pub fn resample_filtered(
        &mut self,
        w: usize,
        h: usize,
        filter: TransformFilter,
        dpi: Option<u16>,
    ) -> bool {
        if dpi.is_some_and(|v| !(1..=9600).contains(&v)) {
            return false;
        }
        if let Some(v) = dpi
            && (w, h) == (self.doc().width(), self.doc().height())
        {
            return self.dpi(v);
        }
        let t = Transform::around(
            [0.; 2],
            [0.; 2],
            [
                w as f64 / self.doc().w as f64,
                h as f64 / self.doc().h as f64,
            ],
            0.,
        );
        self.resize_art(w, h, t, filter, true, dpi)
    }
    fn resize_art(
        &mut self,
        w: usize,
        h: usize,
        tr: Transform,
        filter: TransformFilter,
        edge: bool,
        dpi: Option<u16>,
    ) -> bool {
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
                filter,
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
            if let Some(v) = dpi
                && d.settings.dpi != v
            {
                d.settings.dpi = v;
                d.sync_screen_dpi();
            }
            true
        });
        if ok {
            self.deselect()
        }
        ok
    }
}
