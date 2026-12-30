//! Bounded live viewport for transform tools. Sample the original tiles at
//! destination pixel centres, then let the regular layer/display pipeline
//! handle masks, clipping groups, blend modes and colour management.
use super::*;
use rayon::prelude::*;
use std::io;

struct Grid {
    area: [usize; 4],
    xs: Vec<usize>,
    ys: Vec<usize>,
}

impl Grid {
    fn new(area: [usize; 4], moving: usize) -> Self {
        let [l, t, r, b] = area;
        // Avoid a full second document (and full-size selection) on large
        // pages. Zooming in rebuilds the grid at the visible page resolution.
        let budget = (8_388_608 / moving).min(1_048_576) as f64;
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
        let tile = |i: usize| {
            let (tx, ty) = (x0 / SIDE + i % nx, y0 / SIDE + i / nx);
            let key = (ty * cols + tx) as u32;
            let mut out = base
                .get(&key)
                .map_or_else(|| vec![default; AREA * C], |v| v.as_ref().clone());
            for y in y0.max(ty * SIDE)..y1.min((ty + 1) * SIDE) {
                for x in x0.max(tx * SIDE)..x1.min((tx + 1) * SIDE) {
                    let offset = ((y % SIDE) * SIDE + x % SIDE) * C;
                    let pixel = &mut out[offset..offset + C];
                    let value = sample(self.xs[x], self.ys[y], pixel[..].try_into().unwrap());
                    pixel.copy_from_slice(&value);
                }
            }
            (key, out)
        };
        let result: Vec<_> = match crate::parallel::workers() {
            Some(pool) if count >= 8 => {
                pool.install(|| (0..count).into_par_iter().map(tile).collect())
            }
            _ => (0..count).map(tile).collect(),
        };
        for (key, bytes) in result {
            if bytes.iter().any(|&b| b != default) {
                base.insert(key, Arc::new(bytes));
            } else {
                base.remove(&key);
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
    fn moving<const C: usize>(&self, src: &Plane<C>, map: Map<'_>, default: u8) -> Plane<C> {
        self.raster(
            Plane::default(),
            map.warp_bounds(src),
            default,
            |x, y, _| map.sample(src, x, y, default, None).0,
        )
    }
}

/// Temporary display only. The source is a copy-on-write snapshot and never
/// becomes an undo step. Each frame samples that same original.
pub struct TransformPreview {
    source: Snapshot,
    selection: Option<Selection>,
    cut: Ink,
    stage: Studio,
    grid: Grid,
    pixels: Vec<u8>,
}
impl TransformPreview {
    pub fn new(work: &Studio, area: [usize; 4]) -> Option<Self> {
        let [l, t, r, b] = area;
        let resolved = work.doc().cleanup_export();
        let p = resolved.as_ref().unwrap_or_else(|| work.doc());
        if !work.e.can_transform() || l >= r || t >= b || r > p.w || b > p.h {
            return None;
        }
        let first = p.start(p.active);
        let grid = Grid::new(area, p.active - first + 1);
        let selection = work.e.selection().cloned();
        let mut frame = p.clone();
        frame.w = grid.xs.len();
        frame.h = grid.ys.len();
        let linked = p.layers.iter().any(|l| l.extra.has_pigment);
        for (i, layer) in frame.layers.iter_mut().enumerate() {
            if (first..=p.active).contains(&i) && selection.is_none() && !linked {
                layer.tiles = Plane::default();
                layer.mask = Plane::default();
            } else {
                layer.tiles = grid.stationary(&layer.tiles, p, 0);
                if layer.extra.has_pigment {
                    layer.pigment = grid.stationary(&layer.pigment, p, 0);
                }
                layer.mask = grid.stationary(&layer.mask, p, layer.mask_default);
            }
        }
        let cut = if let Some(sel) = &selection {
            grid.raster(
                frame.layers[p.active].tint_input().clone(),
                sel.bounds(),
                0,
                |x, y, mut c| {
                    c[3] = mul(c[3], 255 - sel.sample(x, y));
                    if c[3] == 0 { [0; 4] } else { c }
                },
            )
        } else {
            Plane::default()
        };
        let pixels = vec![0; frame.w * frame.h * 4];
        let mut stage = Studio::new(Engine::from_snapshot(frame));
        stage.preview = work.preview;
        stage.helpers = work.helpers;
        stage.checkers = work.checkers;
        Some(Self {
            source: p.clone(),
            selection,
            cut,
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
        self.render_mapping(tr, nearest, None)
    }
    pub fn render_mesh(&mut self, mesh: &MeshWarp) -> io::Result<()> {
        self.render_mapping(Transform::translate(0., 0.), false, Some(mesh))
    }
    fn render_mapping(
        &mut self,
        tr: Transform,
        nearest: bool,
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
            nearest,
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
        if let Some(sel) = &self.selection {
            let original = p.layers[p.active].tint_input();
            let ink = self.grid.raster(
                self.cut.clone(),
                map.output_bounds(sel.bounds()),
                0,
                |x, y, mut base| {
                    let (c, _) = map.sample(original, x, y, 0, Some(sel));
                    over(&mut base, [c[0], c[1], c[2]], c[3] as u32);
                    base
                },
            );
            let l = &mut layers[p.active];
            let output = if l.extra.has_pigment {
                &mut l.pigment
            } else {
                &mut l.tiles
            };
            output.diff(&ink, dirty);
            *output = ink;
        } else {
            let range = p.start(p.active)..=p.active;
            for (i, layer) in range.clone().zip(layers[range].iter_mut()) {
                let original = &p.layers[i];
                if original.extra.has_pigment {
                    layer.pigment = self.grid.moving(&original.pigment, map, 0);
                }
                if !original.extra.has_pigment || p.glaze_missing(i) {
                    let ink = self.grid.moving(&original.tiles, map, 0);
                    layer.tiles.diff(&ink, dirty);
                    layer.tiles = ink;
                }
                let mask = self.grid.moving(&original.mask, map, original.mask_default);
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
