//! Parameterised spatial fills. IRSP stores the parameters next to an
//! ordinary RGBA tile preview so older readers still display the artwork.
//! Geometry is measured in pixel centres, independent of the current view.
use crate::*;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
mod stops;
pub use stops::{FillStop, SpatialStops};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FillShape {
    Solid,
    Linear,
    Radial,
    /// Perpendicular radius as a percentage of the start-to-end distance.
    Ellipse(u16),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FillSpread {
    Extend,
    Repeat,
    Reflect,
    Transparent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpatialFill {
    pub shape: FillShape,
    pub spread: FillSpread,
    pub start: [i32; 2],
    pub end: [i32; 2],
    /// Straight RGBA in the document RGB space.
    pub colors: [Rgba; 2],
}

impl SpatialFill {
    pub fn valid(self) -> bool {
        self.start
            .into_iter()
            .chain(self.end)
            .all(|p| p.unsigned_abs() <= 1_000_000)
            && (self.shape == FillShape::Solid || self.start != self.end)
            && !matches!(self.shape,FillShape::Ellipse(k) if !(1..=1000).contains(&k))
    }
    pub fn sample(self, x: f64, y: f64) -> Rgba {
        self.sample_stops(&SpatialStops::default(), x, y)
    }
    pub fn sample_stops(self, stops: &SpatialStops, x: f64, y: f64) -> Rgba {
        if self.valid() && x.is_finite() && y.is_finite() {
            Ramp::new(self, stops).pixel(x, y)
        } else {
            [0; 4]
        }
    }
}

struct Ramp<'a> {
    spec: SpatialFill,
    stops: &'a SpatialStops,
    dx: f64,
    dy: f64,
    d2: f64,
}
impl<'a> Ramp<'a> {
    fn new(spec: SpatialFill, stops: &'a SpatialStops) -> Self {
        let dx = spec.end[0] as f64 - spec.start[0] as f64;
        let dy = spec.end[1] as f64 - spec.start[1] as f64;
        Self {
            spec,
            stops,
            dx,
            dy,
            d2: (dx * dx + dy * dy).max(1.),
        }
    }
    fn pixel(&self, x: f64, y: f64) -> Rgba {
        let s = self.spec;
        let x = x - s.start[0] as f64;
        let y = y - s.start[1] as f64;
        let u = (x * self.dx + y * self.dy) / self.d2;
        let t = match s.shape {
            FillShape::Solid => 0.,
            FillShape::Linear => u,
            FillShape::Radial => ((x * x + y * y) / self.d2).sqrt(),
            FillShape::Ellipse(k) => {
                let v = (y * self.dx - x * self.dy) / self.d2 * (100. / k as f64);
                (u * u + v * v).sqrt()
            }
        };
        let t = if (0.0..=1.).contains(&t) {
            t
        } else {
            match s.spread {
                FillSpread::Extend => t.clamp(0., 1.),
                FillSpread::Repeat => t.rem_euclid(1.),
                FillSpread::Reflect => 1. - (1. - t.rem_euclid(2.)).abs(),
                FillSpread::Transparent => return [0; 4],
            }
        };
        let out = self.stops.sample(s.colors, t);
        if out[3] == 0 { [0; 4] } else { out }
    }

    // A single scratch tile for validation, even for canvas-sized gradients.
    // Compare every byte before replacing a cache: transforms, colour-space
    // conversion, pixel painting and applying a mask can all change it.
    fn walk(&self, w: usize, h: usize, mut visit: impl FnMut(u32, &[u8]) -> bool) -> bool {
        let cols = w.div_ceil(SIDE);
        let mut bytes = vec![0; BYTES];
        for ty in 0..h.div_ceil(SIDE) {
            let y = ty * SIDE;
            for tx in 0..cols {
                let x = tx * SIDE;
                let nx = SIDE.min(w - x);
                let ny = SIDE.min(h - y);
                if nx != SIDE || ny != SIDE {
                    bytes.fill(0);
                }
                for (j, row) in bytes.chunks_exact_mut(SIDE * 4).take(ny).enumerate() {
                    for (i, p) in row.as_chunks_mut::<4>().0.iter_mut().take(nx).enumerate() {
                        *p = self.pixel((x + i) as f64, (y + j) as f64);
                    }
                }
                if !visit((ty * cols + tx) as u32, &bytes) {
                    return false;
                }
            }
        }
        true
    }
    fn matches(&self, w: usize, h: usize, ink: &Ink) -> bool {
        if self.spec.shape == FillShape::Solid {
            // Solid interiors share one tile. Avoid interpolating every
            // pixel twice when recolouring a canvas-sized background.
            return self.draw(w, h) == *ink;
        }
        self.walk(w, h, |key, data| match ink.get(&key) {
            Some(tile) => tile.as_slice() == data,
            None => data.iter().all(|&v| v == 0),
        })
    }
    fn draw(&self, w: usize, h: usize) -> Ink {
        if self.spec.shape == FillShape::Solid {
            let color = self.spec.colors[0];
            return if color[3] == 0 {
                Ink::default()
            } else {
                Ink::solid(w, h, color)
            };
        }
        let mut tiles = Ink::default();
        self.walk(w, h, |key, bytes| {
            if bytes.iter().any(|&v| v != 0) {
                tiles.insert(key, Arc::new(bytes.to_vec()));
            }
            true
        });
        tiles
    }
}

impl Page {
    pub fn spatial_stops(&self, index: usize) -> Option<&SpatialStops> {
        let extra = &self.layers.get(index)?.extra;
        extra.spatial_fill.map(|_| &extra.spatial_stops)
    }
    pub fn spatial_fill(&self, index: usize) -> Option<SpatialFill> {
        self.layers.get(index)?.extra.spatial_fill
    }
}

impl Engine {
    pub fn add_spatial_fill(&mut self, name: &str, spec: SpatialFill) -> bool {
        self.add_spatial_gradient(name, spec, SpatialStops::default())
    }
    pub fn add_spatial_gradient(
        &mut self,
        name: &str,
        spec: SpatialFill,
        stops: SpatialStops,
    ) -> bool {
        if !stops.valid() {
            return false;
        }
        if !spec.valid() || name.trim().is_empty() || name.len() > 1024 || name.contains('\0') {
            return false;
        }
        let selection = self.selection.clone();
        self.edit(move |s| {
            let available = MAX_TILES.saturating_sub(s.total_tiles());
            let p = &mut s.page;
            let cols = p.cols();
            if !p.parent_unlocked(p.active)
                || p.layer_count() >= MAX_LAYERS
                || cols * p.h.div_ceil(SIDE) > available
            {
                return false;
            }
            let mut layer = p.fresh(name);
            layer.parent = p.current().parent;
            layer.info.mask = true;
            layer.info.mask_enabled = true;
            if let Some(sel) = selection {
                layer.mask_default = 0;
                for (x, y, alpha) in sel.pixels(p.w, p.h) {
                    layer.mask.set(cols, x, y, [alpha], 0);
                }
            }
            if cols * p.h.div_ceil(SIDE) + layer.mask.len() > available {
                return false;
            }
            layer.tiles = Ramp::new(spec, &stops).draw(p.w, p.h);
            Arc::make_mut(&mut layer.extra).spatial_fill = Some(spec);
            Arc::make_mut(&mut layer.extra).spatial_stops = stops;
            p.insert_new_layer(p.active + 1, layer);
            true
        }) && self.set_target(Target::Mask)
    }

    pub fn edit_spatial_fill(&mut self, spec: SpatialFill) -> bool {
        let stops = self
            .doc()
            .spatial_stops(self.doc().active())
            .cloned()
            .unwrap_or_default();
        self.edit_spatial_gradient(spec, stops)
    }
    pub fn edit_spatial_gradient(&mut self, spec: SpatialFill, stops: SpatialStops) -> bool {
        if !spec.valid() || !stops.valid() {
            return false;
        }
        self.edit(|s| {
            let i = s.active();
            let Some(previous) = s.spatial_fill(i) else {
                return false;
            };
            let layer = &s.layers[i];
            let (w, h) = (s.w, s.h);
            if previous == spec && layer.extra.spatial_stops == stops
                || !s.editable(i)
                || layer.alpha_lock
                || !layer.outside.tiles.is_empty()
                || w.div_ceil(SIDE) * h.div_ceil(SIDE)
                    > MAX_TILES.saturating_sub(s.total_tiles() - layer.tiles.len())
                || !Ramp::new(previous, &layer.extra.spatial_stops).matches(w, h, &layer.tiles)
            {
                return false;
            }
            let layer = &mut s.layers[i];
            layer.tiles = Ramp::new(spec, &stops).draw(w, h);
            Arc::make_mut(&mut layer.extra).spatial_fill = Some(spec);
            Arc::make_mut(&mut layer.extra).spatial_stops = stops;
            true
        })
    }
}
