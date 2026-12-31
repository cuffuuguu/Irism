//! A sparse continuation of the five raster planes outside the canvas.
//! A signed, fixed-stride key never depends on the current canvas width.
//! The ordinary on-canvas planes stay unchanged, including their hot read paths.
use super::*;
use crate::model::Outside;

const EXTENT: i64 = 1_000_000;
const S: i64 = SIDE as i64;
const BIAS: i64 = EXTENT / S;
const STRIDE: i64 = BIAS * 2 + 1;
pub(crate) const SPAN: usize = (STRIDE * STRIDE) as usize;

fn key(x: i64, y: i64) -> Option<(u32, usize)> {
    if !(-EXTENT..=EXTENT).contains(&x) || !(-EXTENT..=EXTENT).contains(&y) {
        return None;
    }
    let k = (y.div_euclid(S) + BIAS) * STRIDE + x.div_euclid(S) + BIAS;
    Some((k as u32, (y.rem_euclid(S) * S + x.rem_euclid(S)) as usize))
}
fn origin(k: u32) -> [i64; 2] {
    let k = i64::from(k);
    [(k % STRIDE - BIAS) * S, (k / STRIDE - BIAS) * S]
}
fn fetch<const C: usize, const N: usize>(
    plane: &Plane<N>,
    [x, y]: [i64; 2],
    default: u8,
) -> [u8; C] {
    debug_assert_eq!(C, N);
    let Some((k, j)) = key(x, y) else {
        return [default; C];
    };
    plane.get(&k).map_or([default; C], |t| {
        t[j * N..(j + 1) * N].try_into().unwrap_or([default; C])
    })
}
fn store<const C: usize, const N: usize>(
    plane: &mut Plane<N>,
    [x, y]: [i64; 2],
    pixel: [u8; C],
    default: u8,
) -> bool {
    let Some((k, j)) = key(x, y) else {
        return false;
    };
    if C != N {
        return false;
    }
    if !plane.contains_key(&k) {
        if pixel == [default; C] {
            return true;
        }
        if plane.len() >= MAX_TILES {
            return false;
        }
    }
    plane.edit(k, default)[j * N..(j + 1) * N].copy_from_slice(&pixel);
    true
}
fn store_row<const C: usize>(
    grid: &mut Plane<C>,
    x: i32,
    y: i32,
    bytes: &[u8],
    default: u8,
) -> bool {
    if !bytes.len().is_multiple_of(C) {
        return false;
    }
    let count = bytes.len() / C;
    let (x, y) = (i64::from(x), i64::from(y));
    if count > (2 * EXTENT + 1) as usize || x + count as i64 > EXTENT + 1 {
        return false;
    }
    let mut col = 0;
    while col < count {
        let px = x + col as i64;
        let Some((k, j)) = key(px, y) else {
            return false;
        };
        let n = (count - col).min(SIDE - j % SIDE);
        let part = &bytes[col * C..(col + n) * C];
        if grid.contains_key(&k) || part.iter().any(|&v| v != default) {
            if grid.len() >= MAX_TILES && !grid.contains_key(&k) {
                return false;
            }
            grid.edit(k, default)[j * C..(j + n) * C].copy_from_slice(part);
        }
        col += n;
    }
    true
}
#[derive(Clone, Copy)]
#[allow(dead_code)]
pub(crate) enum Channel {
    Tiles,
    Mask,
    Guard,
    Divider,
    Pigment,
}
pub(crate) fn read<const C: usize>(l: &Layer, ch: Channel, pos: [i64; 2], default: u8) -> [u8; C] {
    let o = &l.outside;
    match ch {
        Channel::Tiles => fetch(&o.tiles, pos, default),
        Channel::Mask => fetch(&o.mask, pos, default),
        Channel::Guard => fetch(&o.guard, pos, default),
        Channel::Divider => fetch(&o.divider, pos, default),
        Channel::Pigment => fetch(&o.pigment, pos, default),
    }
}
pub(crate) fn write<const C: usize>(
    l: &mut Layer,
    ch: Channel,
    pos: [i64; 2],
    pixel: [u8; C],
    default: u8,
) -> bool {
    let o = Arc::make_mut(&mut l.outside);
    match ch {
        Channel::Tiles => store(&mut o.tiles, pos, pixel, default),
        Channel::Mask => store(&mut o.mask, pos, pixel, default),
        Channel::Guard => store(&mut o.guard, pos, pixel, default),
        Channel::Divider => store(&mut o.divider, pos, pixel, default),
        Channel::Pigment => store(&mut o.pigment, pos, pixel, default),
    }
}

/// Emit only contiguous, non-default horizontal runs. The per-tile padding
/// overlapping the viewport is never a source of pixels.
fn runs<const C: usize>(grid: &Plane<C>, default: u8, mut f: impl FnMut(i32, i32, &[u8])) {
    for (&k, t) in grid.iter() {
        let [x, y] = origin(k);
        for (row, line) in t.chunks_exact(SIDE * C).enumerate() {
            let mut i = 0;
            while i < SIDE {
                while i < SIDE && line[i * C..(i + 1) * C] == [default; C] {
                    i += 1;
                }
                let a = i;
                while i < SIDE && line[i * C..(i + 1) * C] != [default; C] {
                    i += 1;
                }
                if a < i {
                    f(
                        x as i32 + a as i32,
                        y as i32 + row as i32,
                        &line[a * C..i * C],
                    );
                }
            }
        }
    }
}

fn valid_plane<const C: usize>(plane: &Plane<C>, default: u8, w: usize, h: usize) -> bool {
    plane.iter().all(|(&k, t)| {
        if k as usize >= SPAN || t.len() != C * AREA {
            return false;
        }
        let [x, y] = origin(k);
        let inside_w = (w as i64 - x).clamp(0, S) as usize;
        let inside_h = (h as i64 - y).clamp(0, S) as usize;
        let edge_w = (EXTENT + 1 - x).clamp(0, S) as usize;
        let edge_h = (EXTENT + 1 - y).clamp(0, S) as usize;
        let overlaps = x >= 0 && y >= 0 && inside_w != 0 && inside_h != 0;
        if !overlaps && edge_w == SIDE && edge_h == SIDE {
            return true;
        }
        t.chunks_exact(SIDE * C).enumerate().all(|(row, line)| {
            let prefix = if overlaps && row < inside_h {
                inside_w
            } else {
                0
            };
            let suffix = if row < edge_h { edge_w } else { 0 };
            line[..prefix * C]
                .iter()
                .chain(&line[suffix * C..])
                .all(|v| *v == default)
        })
    })
}
impl Outside {
    pub(crate) fn count(&self) -> usize {
        self.tiles.len()
            + self.pigment.len()
            + self.mask.len()
            + self.guard.len()
            + self.divider.len()
    }
    /// Validate only at the file boundary, never on every brush edit.
    pub(crate) fn valid(&self, l: &Layer, w: usize, h: usize) -> bool {
        valid_plane(&self.tiles, 0, w, h)
            && valid_plane(&self.pigment, 0, w, h)
            && valid_plane(&self.mask, l.mask_default, w, h)
            && valid_plane(&self.guard, l.influence_default(), w, h)
            && valid_plane(&self.divider, 0, w, h)
    }
}
impl Layer {
    pub(crate) fn has_off_canvas(&self) -> bool {
        self.outside.count() != 0
    }
    pub(crate) fn same_outer(&self, other: &Self, mask: bool) -> bool {
        if mask {
            self.outside.mask == other.outside.mask
        } else {
            self.outside.tiles == other.outside.tiles
        }
    }
    #[allow(dead_code)]
    pub(crate) fn read_outer(&self, x: i32, y: i32) -> Rgba {
        read(self, Channel::Tiles, [x.into(), y.into()], 0)
    }
    pub(crate) fn read_outer_mask(&self, x: i32, y: i32) -> u8 {
        read::<1>(self, Channel::Mask, [x.into(), y.into()], self.mask_default)[0]
    }
    pub(crate) fn write_outer(&mut self, x: i32, y: i32, c: Rgba) -> bool {
        write(self, Channel::Tiles, [x.into(), y.into()], c, 0)
    }
    pub(crate) fn write_outer_mask(&mut self, x: i32, y: i32, c: u8) -> bool {
        write(
            self,
            Channel::Mask,
            [x.into(), y.into()],
            [c],
            self.mask_default,
        )
    }
    pub(crate) fn write_outer_row(&mut self, mask: bool, x: i32, y: i32, bytes: &[u8]) -> bool {
        let default = self.mask_default;
        let o = Arc::make_mut(&mut self.outside);
        if mask {
            store_row(&mut o.mask, x, y, bytes, default)
        } else {
            store_row(&mut o.tiles, x, y, bytes, 0)
        }
    }
    pub(crate) fn for_each_outer(&self, mask: bool, f: impl FnMut(i32, i32, &[u8])) {
        if mask {
            runs(&self.outside.mask, self.mask_default, f)
        } else {
            runs(&self.outside.tiles, 0, f)
        }
    }
    pub(crate) fn outer_bounds(&self, mask: bool) -> Option<[i32; 4]> {
        let mut b = [i32::MAX, i32::MAX, i32::MIN, i32::MIN];
        self.for_each_outer(mask, |x, y, v| {
            b[0] = b[0].min(x);
            b[1] = b[1].min(y);
            b[2] = b[2].max(x + (v.len() / if mask { 1 } else { 4 }) as i32);
            b[3] = b[3].max(y + 1);
        });
        (b[0] < b[2]).then_some(b)
    }
}
impl Page {
    pub fn layer_has_off_canvas(&self, i: usize) -> bool {
        self.layers
            .get(i)
            .is_some_and(|l| l.vector_outside || l.has_off_canvas())
    }
    pub(crate) fn refresh_outside_markers(&mut self, old: Option<&Page>) {
        let old = old.filter(|p| (self.w, self.h) == (p.w, p.h));
        for (i, l) in self.layers.iter_mut().enumerate() {
            if old
                .and_then(|p| p.layers.get(i))
                .is_some_and(|prev| Arc::ptr_eq(&l.extra, &prev.extra))
            {
                continue;
            }
            l.vector_outside = l
                .extra
                .vector
                .as_ref()
                .is_some_and(|v| v.extends_beyond(self.w, self.h));
        }
    }
    pub fn has_off_canvas(&self) -> bool {
        self.layers.iter().any(|l| {
            l.has_off_canvas()
                || l.extra
                    .vector
                    .as_ref()
                    .is_some_and(|v| v.extends_beyond(self.w, self.h))
        })
    }

    /// Composite the signed tiles using the same blend, clipping and mask
    /// rules as the visible page. Screen coordinates and live effect caches
    /// are canvas-dependent: do not bake them using an unrelated tile index.
    pub(crate) fn bake_outside(&self, view: View) -> Option<Ink> {
        if !self.has_off_canvas() {
            return Some(Ink::default());
        }
        // Signed exterior keys do not use the page's tile stride. Never
        // shrink or drop an outline by evaluating it in that coordinate space.
        if self.has_borders() {
            return None;
        }
        if self
            .layers
            .iter()
            .any(|l| l.adjustment.is_some() || l.extra.has_pigment || l.kind == Kind::Cleanup)
        {
            return None;
        }
        let mut exterior = self.clone();
        let mut count = 0;
        for (src, l) in self.layers.iter().zip(&mut exterior.layers) {
            if let Some(v) = &src.extra.vector {
                v.rasterize_outer(l, self.w, self.h)?;
            }
            count += l.outside.tiles.len();
            if count > MAX_TILES {
                return None;
            }
            l.tiles = l.outside.tiles.clone();
            l.mask = l.outside.mask.clone();
        }
        Some(exterior.baked_pixels(None, view))
    }
}

// Bounds are calculated only when the command is invoked. The panel badge
// and menu availability never scan pixels.
#[derive(Default)]
struct Content(Option<[i64; 4]>);
impl Content {
    fn include(&mut self, [x, y, r, b]: [i64; 4]) {
        let a = self.0.get_or_insert([x, y, r, b]);
        *a = [a[0].min(x), a[1].min(y), a[2].max(r), a[3].max(b)];
    }
    fn tile(&mut self, [x, y]: [i64; 2], [w, h]: [usize; 2], tile: &[u8]) {
        for (row, line) in tile.chunks_exact(SIDE * 4).take(h).enumerate() {
            let line = line[..w * 4].as_chunks::<4>().0;
            if let Some(a) = line.iter().position(|c| c[3] != 0) {
                let b = line.iter().rposition(|c| c[3] != 0).unwrap();
                let y = y + row as i64;
                self.include([x + a as i64, y, x + b as i64 + 1, y + 1]);
            }
        }
    }
}
impl Engine {
    pub fn can_center_layer(&self) -> bool {
        self.selection().is_none()
            && self.can_transform()
            && self.transform_rows().iter().any(|&i| {
                let l = &self.doc().layers[i];
                if self.independent_mask() {
                    !l.mask.is_empty() || !l.outside.mask.is_empty()
                } else {
                    !l.tint_input().is_empty() || self.doc().layer_has_off_canvas(i)
                }
            })
    }
    /// Move the active stack to the canvas midpoint in a single undo step.
    /// Keep the alignment between all selected layers and attached masks.
    pub fn center_layer(&mut self) -> bool {
        if !self.can_center_layer() {
            return false;
        }
        let page = self.doc();
        let rows = self.transform_rows();
        let mut content = Content::default();
        for &i in &rows {
            let l = &page.layers[i];
            if self.independent_mask() {
                if let Some(b) = super::retained::extent(&l.mask, [page.w, page.h], l.mask_default)
                {
                    content.include(b);
                }
                if let Some(b) = l.outer_bounds(true) {
                    content.include(b.map(i64::from));
                }
                continue;
            }
            if let Some(v) = &l.extra.vector {
                if let Some(b) = v.ink_bounds() {
                    content.include(b.map(i64::from));
                }
                continue;
            }
            for (&k, t) in l.tint_input().iter() {
                let x = k as usize % page.cols() * SIDE;
                let y = k as usize / page.cols() * SIDE;
                content.tile(
                    [x as i64, y as i64],
                    [(page.w - x).min(SIDE), (page.h - y).min(SIDE)],
                    t,
                );
            }
            let outer = if l.extra.has_pigment {
                &l.outside.pigment
            } else {
                &l.outside.tiles
            };
            for (&k, t) in outer.iter() {
                content.tile(origin(k), [SIDE; 2], t);
            }
        }
        // A mask-only folder may also have been dragged entirely off-canvas.
        if content.0.is_none() {
            for i in rows {
                if let Some(b) = page.layers[i].outer_bounds(true) {
                    content.include(b.map(i64::from));
                }
            }
        }
        let Some([l, t, r, b]) = content.0 else {
            return false;
        };
        let dx = (page.w as i64 - l - r).div_euclid(2);
        let dy = (page.h as i64 - t - b).div_euclid(2);
        (dx == 0 && dy == 0) || self.transform(Transform::translate(dx as f64, dy as f64), true)
    }
}

pub(crate) fn integer_shift(tr: Transform) -> Option<[i64; 2]> {
    let m = tr.0;
    if m.x_axis != DVec3::X || m.y_axis != DVec3::Y || m.z_axis.z != 1. {
        return None;
    }
    let [dx, dy, _] = m.z_axis.to_array();
    if dx.fract() != 0. || dy.fract() != 0. {
        return None;
    }
    Some([dx as i64, dy as i64])
}

/// Remap an editable object's freshly rasterized image in the same signed
/// coordinate system as the layer. This replaces *both* cache halves.
pub(crate) fn object_ink(
    ink: Ink,
    src: [usize; 2],
    dst: [usize; 2],
    matrix: DMat3,
) -> Option<(Ink, Ink)> {
    if matrix == DMat3::IDENTITY && src == dst {
        return Some((ink, Ink::default()));
    }
    let mut layer = Layer::new(1, "");
    layer.tiles = ink;
    reproject(&mut layer, src, dst, matrix)?;
    Some((layer.tiles, layer.outside.tiles.clone()))
}
pub(crate) fn object_mask(
    mask: Matte,
    src: [usize; 2],
    dst: [usize; 2],
    matrix: DMat3,
) -> Option<(Matte, Matte)> {
    if matrix == DMat3::IDENTITY && src == dst {
        return Some((mask, Matte::default()));
    }
    let mut layer = Layer::new(1, "");
    layer.info.mask = true;
    layer.mask_default = 0;
    layer.mask = mask;
    reproject(&mut layer, src, dst, matrix)?;
    Some((layer.mask, layer.outside.mask.clone()))
}
fn reproject(layer: &mut Layer, src: [usize; 2], dst: [usize; 2], matrix: DMat3) -> Option<()> {
    let tr = Transform(matrix);
    if !tr.valid() {
        return None;
    }
    Map {
        inv: tr.inverse(),
        mesh: None,
        src,
        dst,
        filter: TransformFilter::Bicubic,
        edge: false,
    }
    .retained_channels(layer)
}

pub(crate) fn has_channel(l: &Layer, ch: Channel) -> bool {
    let o = &l.outside;
    match ch {
        Channel::Tiles => !o.tiles.is_empty(),
        Channel::Mask => !o.mask.is_empty(),
        Channel::Guard => !o.guard.is_empty(),
        Channel::Divider => !o.divider.is_empty(),
        Channel::Pigment => !o.pigment.is_empty(),
    }
}
pub(crate) fn bounds(l: &Layer, ch: Channel) -> Option<[i64; 4]> {
    let o = &l.outside;
    let mut b = [i64::MAX, i64::MAX, i64::MIN, i64::MIN];
    let mut update = |x: i32, y: i32, len: usize| {
        let (x, y) = (i64::from(x), i64::from(y));
        b[0] = b[0].min(x);
        b[1] = b[1].min(y);
        b[2] = b[2].max(x + len as i64);
        b[3] = b[3].max(y + 1);
    };
    match ch {
        Channel::Tiles => runs(&o.tiles, 0, |x, y, v| update(x, y, v.len() / 4)),
        Channel::Pigment => runs(&o.pigment, 0, |x, y, v| update(x, y, v.len() / 4)),
        Channel::Mask => runs(&o.mask, l.mask_default, |x, y, v| update(x, y, v.len())),
        Channel::Guard => runs(&o.guard, l.influence_default(), |x, y, v| {
            update(x, y, v.len())
        }),
        Channel::Divider => runs(&o.divider, 0, |x, y, v| update(x, y, v.len())),
    }
    (b[0] < b[2]).then_some(b)
}
pub(crate) fn clear(l: &mut Layer) {
    l.outside = Arc::default();
}

struct Target<const C: usize> {
    inner: Plane<C>,
    outer: Plane<C>,
    size: [usize; 2],
    default: u8,
}
impl<const C: usize> Target<C> {
    fn paste(
        &mut self,
        tile: &Tile,
        [x, y]: [i64; 2],
        [w, h]: [usize; 2],
        [skip_w, skip_h]: [usize; 2],
    ) -> bool {
        let [dw, dh] = self.size;
        let cols = dw.div_ceil(SIDE);
        let inside = |x: i64, y: i64| (0..dw as i64).contains(&x) && (0..dh as i64).contains(&y);
        // A tile-aligned move, including most right/bottom resizes, reuses
        // immutable buffers; the edge tiles can have pixels on both sides.
        if (skip_w == 0 || skip_h == 0) && w == SIDE && h == SIDE && x % S == 0 && y % S == 0 {
            if inside(x, y) && inside(x + S - 1, y + S - 1) {
                self.inner
                    .insert(at(cols, x as usize, y as usize).0, tile.clone());
                return true;
            }
            if (x + S <= 0 || y + S <= 0 || x >= dw as i64 || y >= dh as i64)
                && let Some((k, _)) = key(x, y)
                && key(x + S - 1, y + S - 1).is_some()
            {
                if tile.iter().any(|&v| v != self.default) {
                    self.outer.insert(k, tile.clone());
                }
                return true;
            }
        }
        for row in 0..h {
            let py = y + row as i64;
            let mut col = if row < skip_h { skip_w } else { 0 };
            while col < w {
                let px = x + col as i64;
                let mut n = (w - col).min((S - px.rem_euclid(S)) as usize);
                if px < dw as i64 {
                    n = n.min((dw as i64 - px) as usize);
                }
                if px <= EXTENT {
                    n = n.min((EXTENT + 1 - px) as usize);
                }
                let j = (row * SIDE + col) * C;
                let src = &tile[j..j + n * C];
                if src.iter().any(|&v| v != self.default) {
                    let (grid, (k, i)) = if inside(px, py) {
                        (&mut self.inner, at(cols, px as usize, py as usize))
                    } else {
                        let Some(outer) = key(px, py) else {
                            return false;
                        };
                        (&mut self.outer, outer)
                    };
                    grid.edit(k, self.default)[i * C..(i + n) * C].copy_from_slice(src);
                }
                col += n;
            }
        }
        true
    }
}
fn translate<const C: usize>(
    inner: &mut Plane<C>,
    outer: &mut Plane<C>,
    src: [usize; 2],
    size: [usize; 2],
    [dx, dy]: [i64; 2],
    default: u8,
) -> bool {
    if inner.is_empty() && outer.is_empty() {
        return true;
    }
    let mut target = Target {
        inner: Plane::default(),
        outer: Plane::default(),
        size,
        default,
    };
    let cols = src[0].div_ceil(SIDE);
    for (&k, t) in inner.iter() {
        let (x, y) = (k as usize % cols * SIDE, k as usize / cols * SIDE);
        if x >= src[0]
            || y >= src[1]
            || !target.paste(
                t,
                [x as i64 + dx, y as i64 + dy],
                [(src[0] - x).min(SIDE), (src[1] - y).min(SIDE)],
                [0; 2],
            )
            || target.inner.len() + target.outer.len() > MAX_TILES
        {
            return false;
        }
    }
    for (&k, t) in outer.iter() {
        let [x, y] = origin(k);
        let exclude = if x >= 0 && y >= 0 {
            [
                src[0].saturating_sub(x as usize).min(SIDE),
                src[1].saturating_sub(y as usize).min(SIDE),
            ]
        } else {
            [0; 2]
        };
        if !target.paste(t, [x + dx, y + dy], [SIDE; 2], exclude)
            || target.inner.len() + target.outer.len() > MAX_TILES
        {
            return false;
        }
    }
    *inner = target.inner;
    *outer = target.outer;
    true
}
pub(crate) fn shift(l: &mut Layer, src: [usize; 2], size: [usize; 2], offset: [i64; 2]) -> bool {
    if offset
        .iter()
        .any(|&v| !(-2 * EXTENT..=2 * EXTENT).contains(&v))
    {
        return false;
    }
    let d = l.influence_default();
    let mask = l.mask_default;
    let o = Arc::make_mut(&mut l.outside);
    (l.extra.vector.is_some() || translate(&mut l.tiles, &mut o.tiles, src, size, offset, 0))
        && translate(&mut l.pigment, &mut o.pigment, src, size, offset, 0)
        && translate(&mut l.mask, &mut o.mask, src, size, offset, mask)
        && translate(&mut l.guard, &mut o.guard, src, size, offset, d)
        && translate(&mut l.divider, &mut o.divider, src, size, offset, 0)
        && l.count() <= MAX_TILES
}
