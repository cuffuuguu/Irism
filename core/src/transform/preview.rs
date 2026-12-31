//! Bounded live viewport for transform tools. Sample the original tiles at
//! destination pixel centres, then let the regular layer/display pipeline
//! handle masks, clipping groups, blend modes and colour management.
use super::*;
use off_canvas::Channel;
use rayon::prelude::*;
use std::io;

struct Grid {
    area: [usize; 4],
    xs: Vec<usize>,
    ys: Vec<usize>,
}

impl Grid {
    fn new(area: [usize; 4], moving: usize, viewport: usize) -> Self {
        let [l, t, r, b] = area;
        // Avoid a full second document (and full-size selection) on large
        // pages. Zooming in rebuilds the grid at the visible page resolution.
        let budget = (8_388_608 / moving).min(viewport.clamp(1_048_576, 4_194_304)) as f64;
        let scale = (budget / ((r - l) * (b - t)) as f64).sqrt().min(1.);
        let axis = |start: usize, end: usize| {
            let n = ((end - start) as f64 * scale).round().max(1.) as usize;
            (0..n)
                .map(|i| start + (2 * i + 1) * (end - start) / (2 * n))
                .collect()
        };
        Self {
            area,
            xs: axis(l, r),
            ys: axis(t, b),
        }
    }
    fn raster<const C: usize>(
        &self,
        mut base: Plane<C>,
        [l, t, r, b]: [usize; 4],
        default: u8,
        sample: impl Fn(usize, usize, [u8; C]) -> [u8; C] + Sync,
    ) -> Plane<C> {
        let x0 = self.xs.partition_point(|&x| x < l);
        let x1 = self.xs.partition_point(|&x| x < r);
        let y0 = self.ys.partition_point(|&y| y < t);
        let y1 = self.ys.partition_point(|&y| y < b);
        if x0 >= x1 || y0 >= y1 {
            return base;
        }
        let cols = self.xs.len().div_ceil(SIDE);
        let nx = x1.div_ceil(SIDE) - x0 / SIDE;
        let count = nx * (y1.div_ceil(SIDE) - y0 / SIDE);
        let prior = base.clone();
        let tile = |i: usize| {
            let (tx, ty) = (x0 / SIDE + i % nx, y0 / SIDE + i / nx);
            let key = (ty * cols + tx) as u32;
            let old = prior.get(&key);
            let mut out: Option<Vec<u8>> = None;
            for y in y0.max(ty * SIDE)..y1.min((ty + 1) * SIDE) {
                for x in x0.max(tx * SIDE)..x1.min((tx + 1) * SIDE) {
                    let offset = ((y % SIDE) * SIDE + x % SIDE) * C;
                    let pixel =
                        old.map_or([default; C], |t| t[offset..offset + C].try_into().unwrap());
                    let value = sample(self.xs[x], self.ys[y], pixel);
                    if value != pixel {
                        let buf = out.get_or_insert_with(|| {
                            old.map_or_else(|| vec![default; AREA * C], |t| t.as_ref().clone())
                        });
                        buf[offset..offset + C].copy_from_slice(&value);
                    }
                }
            }
            out.map(|t| (key, t))
        };
        let pool = crate::parallel::workers().filter(|_| count >= 8);
        for from in (0..count).step_by(128) {
            let end = (from + 128).min(count);
            let result: Vec<_> = match pool {
                Some(pool) => {
                    pool.install(|| (from..end).into_par_iter().filter_map(tile).collect())
                }
                None => (from..end).filter_map(tile).collect(),
            };
            for (key, bytes) in result {
                if bytes.iter().any(|&b| b != default) {
                    base.insert(key, Arc::new(bytes));
                } else if base.contains_key(&key) {
                    base.remove(&key);
                }
            }
        }
        base
    }
    fn stationary<const C: usize>(&self, src: &Plane<C>, doc: &Snapshot, default: u8) -> Plane<C> {
        if src.is_empty() || (self.xs.len() == doc.w && self.ys.len() == doc.h) {
            return src.clone();
        }
        let [l, t, r, b] = self.area;
        if self.xs.len() == r - l
            && self.ys.len() == b - t
            && l.is_multiple_of(SIDE)
            && t.is_multiple_of(SIDE)
        {
            // A zoomed viewport can share entire source tiles. This also
            // keeps the checkerboard anchored to the canvas while panning.
            let mut result = Plane::default();
            let cols = self.xs.len().div_ceil(SIDE);
            for y in t / SIDE..b.div_ceil(SIDE) {
                for x in l / SIDE..r.div_ceil(SIDE) {
                    if let Some(tile) = src.get(&((y * doc.cols() + x) as u32)) {
                        result.insert(((y - t / SIDE) * cols + x - l / SIDE) as u32, tile.clone());
                    }
                }
            }
            return result;
        }
        self.raster(Plane::default(), self.area, default, |x, y, _| {
            src.read(doc.cols(), x, y, default)
        })
    }
    fn moving<const C: usize>(
        &self,
        layer: &Layer,
        channel: Channel,
        src: &Plane<C>,
        map: Map<'_>,
        default: u8,
    ) -> Plane<C> {
        let external = off_canvas::has_channel(layer, channel);
        if !external && src.is_empty() {
            return Plane::default();
        }
        if map.mesh.is_none()
            && let Some([dx, dy]) = off_canvas::integer_shift(map.inv.inverse())
        {
            let [w, h] = map.src;
            let cols = w.div_ceil(SIDE);
            if !external && let Some(shared) = self.aligned(src, map.src, [dx, dy]) {
                return shared;
            }
            let bounds = if external {
                self.area
            } else {
                map.warp_bounds(src)
            };
            if dx.abs() > 2_000_000 || dy.abs() > 2_000_000 {
                return Plane::default();
            }
            return self.raster(Plane::default(), bounds, default, |x, y, _| {
                let px = x as i64 - dx;
                let py = y as i64 - dy;
                if px >= 0 && py >= 0 && px < w as i64 && py < h as i64 {
                    src.read(cols, px as usize, py as usize, default)
                } else if external {
                    off_canvas::read(layer, channel, [px, py], default)
                } else {
                    [default; C]
                }
            });
        }
        if external && map.mesh.is_none() {
            let read = |pos| off_canvas::read(layer, channel, pos, default);
            return self.raster(Plane::default(), self.area, default, |x, y, _| {
                map.sample_signed(src, [x as i64, y as i64], default, None, Some(&read))
                    .0
            });
        }
        self.raster(
            Plane::default(),
            map.warp_bounds(src),
            default,
            |x, y, _| map.sample(src, x, y, default, None).0,
        )
    }

    fn aligned<const C: usize>(
        &self,
        src: &Plane<C>,
        [w, h]: [usize; 2],
        [dx, dy]: [i64; 2],
    ) -> Option<Plane<C>> {
        let [l, t, r, b] = self.area;
        if self.xs.len() != r - l
            || self.ys.len() != b - t
            || dx.abs_diff(0) > 2_000_000
            || dy.abs_diff(0) > 2_000_000
        {
            return None;
        }
        let (left, top) = (l as i64 - dx, t as i64 - dy);
        let side = SIDE as i64;
        if left % side != 0 || top % side != 0 {
            return None;
        }
        if [l, t, r, b] == [0, 0, w, h] && dx == 0 && dy == 0 {
            return Some(src.clone());
        }
        let cols = self.xs.len().div_ceil(SIDE);
        let mut shared = Plane::default();
        for ty in 0..self.ys.len().div_ceil(SIDE) {
            let y = top + ty as i64 * side;
            if !(0..h as i64).contains(&y) {
                continue;
            }
            for tx in 0..cols {
                let x = left + tx as i64 * side;
                if !(0..w as i64).contains(&x) {
                    continue;
                }
                let key = (y as usize / SIDE * w.div_ceil(SIDE) + x as usize / SIDE) as u32;
                if let Some(tile) = src.get(&key) {
                    // Never expose padding from the last row or column.
                    if x as usize + (self.xs.len() - tx * SIDE).min(SIDE) > w
                        || y as usize + (self.ys.len() - ty * SIDE).min(SIDE) > h
                    {
                        return None;
                    }
                    shared.insert((ty * cols + tx) as u32, tile.clone());
                }
            }
        }
        Some(shared)
    }
}

/// Temporary display only. The source is a copy-on-write snapshot and never
/// becomes an undo step. Each frame samples that same original.
pub struct TransformPreview {
    source: Snapshot,
    mask_only: bool,
    selection: Option<Selection>,
    carried_offset: Option<Transform>,
    rows: Vec<usize>,
    cuts: Vec<Ink>,
    stage: Studio,
    grid: Grid,
    pixels: Vec<u8>,
}
impl TransformPreview {
    pub fn new(work: &Studio, area: [usize; 4]) -> Option<Self> {
        Self::for_viewport(work, area, 1_048_576)
    }
    /// Bound live previews to visible device pixels and the layer budget.
    pub fn for_viewport(work: &Studio, area: [usize; 4], viewport: usize) -> Option<Self> {
        let [l, t, r, b] = area;
        let mut rows = work.e.transform_rows();
        let mask_only = work.e.independent_mask();
        let carried = if mask_only {
            None
        } else {
            work.e.carried_selection(&rows)
        };
        let uncut = carried.map(|c| {
            let mut source = work.doc().clone();
            c.restore(&mut source.page, &rows);
            source
        });
        let source = uncut.as_ref().unwrap_or_else(|| work.doc());
        let resolved = source.cleanup_export();
        let p = resolved.as_ref().unwrap_or(source);
        if !work.e.can_transform() || l >= r || t >= b || r > p.w || b > p.h {
            return None;
        }
        // Cleanup is baked into its source for display, which shifts every
        // subsequent layer index. Map by stable ID before sampling the frame.
        if resolved.is_some() {
            rows = rows
                .into_iter()
                .filter_map(|i| p.find(work.doc().layers[i].id))
                .collect();
        }
        if rows.is_empty() {
            return None;
        }
        let grid = Grid::new(area, rows.len(), viewport);
        let selection = carried
            .map(|c| &c.mask)
            .or_else(|| work.e.selection())
            .cloned();
        let mut frame = p.clone();
        frame.w = grid.xs.len();
        frame.h = grid.ys.len();
        let linked = p.layers.iter().any(|l| l.extra.has_pigment);
        for (i, layer) in frame.layers.iter_mut().enumerate() {
            if !mask_only && selection.is_none() && !linked && rows.binary_search(&i).is_ok() {
                layer.tiles = Plane::default();
                layer.mask = if layer.mask_unlinked {
                    grid.stationary(&layer.mask, p, layer.mask_default)
                } else {
                    Plane::default()
                };
            } else {
                layer.tiles = grid.stationary(&layer.tiles, p, 0);
                if layer.extra.has_pigment {
                    layer.pigment = grid.stationary(&layer.pigment, p, 0);
                }
                layer.mask = grid.stationary(&layer.mask, p, layer.mask_default);
            }
        }
        let mut cuts = Vec::new();
        if !mask_only && let Some(sel) = &selection {
            for &i in &rows {
                cuts.push(grid.raster(
                    frame.layers[i].tint_input().clone(),
                    sel.bounds(),
                    0,
                    |x, y, mut c| {
                        c[3] = mul(c[3], 255 - sel.sample(x, y));
                        if c[3] == 0 { [0; 4] } else { c }
                    },
                ));
            }
        }
        let pixels = vec![0; frame.w * frame.h * 4];
        let mut stage = Studio::new(Engine::from_snapshot(frame));
        stage.preview = work.preview;
        stage.helpers = work.helpers;
        stage.checkers = work.checkers;
        Some(Self {
            source: p.clone(),
            mask_only,
            selection,
            carried_offset: carried.map(|c| c.offset),
            rows,
            cuts,
            stage,
            grid,
            pixels,
        })
    }
    pub fn area(&self) -> [usize; 4] {
        self.grid.area
    }
    pub fn surface(&self) -> (&[u8], usize, usize) {
        (&self.pixels, self.grid.xs.len(), self.grid.ys.len())
    }

    pub fn render(&mut self, tr: Transform, nearest: bool) -> io::Result<()> {
        self.render_filtered(tr, TransformFilter::legacy(nearest))
    }
    pub fn render_filtered(&mut self, tr: Transform, filter: TransformFilter) -> io::Result<()> {
        let tr = self
            .carried_offset
            .map_or(tr, |offset| Transform(tr.0 * offset.0));
        self.render_mapping(tr, filter, None)
    }
    pub fn render_mesh(&mut self, mesh: &MeshWarp) -> io::Result<()> {
        self.render_mesh_filtered(mesh, TransformFilter::Bicubic)
    }
    pub fn render_mesh_filtered(
        &mut self,
        mesh: &MeshWarp,
        filter: TransformFilter,
    ) -> io::Result<()> {
        if self.carried_offset.is_some()
            || self.selection.is_none()
                && self
                    .rows
                    .iter()
                    .any(|&i| self.source.layers[i].mesh_outside(self.mask_only))
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        self.render_mapping(Transform::translate(0., 0.), filter, Some(mesh))
    }
    fn render_mapping(
        &mut self,
        tr: Transform,
        filter: TransformFilter,
        mesh: Option<&MeshWarp>,
    ) -> io::Result<()> {
        if !tr.valid() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let p = &self.source;
        let map = Map {
            inv: tr.inverse(),
            mesh,
            src: [p.w, p.h],
            dst: [p.w, p.h],
            filter,
            edge: false,
        };
        let previous = self
            .stage
            .e
            .state
            .layers
            .iter()
            .any(|l| l.extra.has_pigment)
            .then(|| self.stage.e.state.clone());
        let layers = &mut self.stage.e.state.layers;
        let dirty = &mut self.stage.e.dirty;
        if self.mask_only {
            let i = self.rows[0];
            let original = &p.layers[i];
            let mask = if let Some(sel) = &self.selection {
                self.grid.raster(
                    Plane::default(),
                    self.grid.area,
                    original.mask_default,
                    |x, y, _| [map.sample_mask(original, sel, [x as i64, y as i64]).0],
                )
            } else {
                self.grid.moving(
                    original,
                    Channel::Mask,
                    &original.mask,
                    map,
                    original.mask_default,
                )
            };
            layers[i].mask.diff(&mask, dirty);
            layers[i].mask = mask;
        } else if let Some(sel) = &self.selection {
            let bounds = map.output_bounds(sel.bounds());
            for (&i, cut) in self.rows.iter().zip(&self.cuts) {
                let original = p.layers[i].tint_input();
                let ink = self.grid.raster(cut.clone(), bounds, 0, |x, y, mut base| {
                    let (c, mask) = map.sample(original, x, y, 0, Some(sel));
                    rejoin(&mut base, sel.sample(x, y), c, mask);
                    base
                });
                let l = &mut layers[i];
                let output = if l.extra.has_pigment {
                    &mut l.pigment
                } else {
                    &mut l.tiles
                };
                output.diff(&ink, dirty);
                *output = ink;
            }
        } else {
            for &i in &self.rows {
                let layer = &mut layers[i];
                let original = &p.layers[i];
                if original.extra.has_pigment {
                    layer.pigment =
                        self.grid
                            .moving(original, Channel::Pigment, &original.pigment, map, 0);
                }
                if !original.extra.has_pigment || p.glaze_missing(i) {
                    // Raster tiles cover only the current canvas. Retained
                    // vector nodes may return from beyond its edge.
                    let ink = if let Some(mut drawing) = original.extra.vector.clone() {
                        let rendered = if let Some(m) = mesh {
                            drawing.mesh_transform(m.grid(), map.dst)
                        } else {
                            drawing.transform(map.inv.inverse(), map.dst)
                        }
                        .ok_or(io::ErrorKind::InvalidInput)?;
                        self.grid.stationary(&rendered, p, 0)
                    } else {
                        self.grid
                            .moving(original, Channel::Tiles, &original.tiles, map, 0)
                    };
                    layer.tiles.diff(&ink, dirty);
                    layer.tiles = ink;
                }
                if original.mask_unlinked {
                    continue;
                }
                let mask = self.grid.moving(
                    original,
                    Channel::Mask,
                    &original.mask,
                    map,
                    original.mask_default,
                );
                layer.mask.diff(&mask, dirty);
                layer.mask = mask;
            }
        }
        if let Some(previous) = previous {
            crate::glaze::refresh(&mut self.stage.e.state, &previous, dirty);
        }
        self.stage.render(&mut self.pixels, true)?;
        Ok(())
    }

    /// Display BGRA at a document-space pixel. Outside the viewport the host
    /// may fall back to its unmodified screen buffer.
    pub fn bgra(&self, x: usize, y: usize) -> Option<u32> {
        let [l, t, r, b] = self.grid.area;
        if !(l..r).contains(&x) || !(t..b).contains(&y) {
            return None;
        }
        let w = self.grid.xs.len();
        let ix = (2 * (x - l) + 1) * w / (2 * (r - l));
        let iy = (2 * (y - t) + 1) * self.grid.ys.len() / (2 * (b - t));
        let j = 4 * (iy * w + ix);
        Some(u32::from_le_bytes(
            self.pixels[j..j + 4].try_into().unwrap(),
        ))
    }
}
