//! Offline painting studies. The only path back to the editor transfers tool
//! settings the artist accepted. All marks and history belong to another Engine.
use crate::*;
use std::sync::atomic::{AtomicBool, Ordering};

mod brushes;
mod colour;
pub use brushes::*;
pub use colour::*;

/// A lasso can leave Studio on a non-paint tool. Recover its last nib without
/// selecting a new tool in the artwork or modifying a stored favourite.
fn painting_tool(work: &Studio) -> Tool {
    if work.tool.paints() {
        return work.tool;
    }
    match work.brush.tip {
        Tip::Pencil => Tool::Pencil,
        Tip::Eraser => Tool::Erase,
        Tip::Ink => match work.dynamics.nib {
            Nib::Round => Tool::Ink,
            Nib::Flat => Tool::Flat,
            Nib::Water => Tool::Water,
            Nib::Marker => Tool::Marker,
            Nib::Glaze => Tool::Glaze,
            Nib::Chalk => Tool::Chalk,
            Nib::Airbrush => Tool::Airbrush,
            Nib::Spray => Tool::Spray,
            Nib::Blur => Tool::Blur,
            Nib::Smudge => Tool::Smudge,
        },
    }
}

/// Deliberately leaves the foreground colour and device calibration alone.
pub fn accept_brush(work: &mut Studio, pad: &Studio) -> bool {
    if work.busy() || pad.busy() || !pad.tool.paints() {
        return false;
    }
    let rgb = work.brush.rgb;
    work.choose(pad.tool);
    work.copy_trial_tip(pad, false);
    work.brush = Brush { rgb, ..pad.brush };
    work.dynamics = pad.dynamics;
    true
}

fn practice(work: &Studio, mut engine: Engine) -> Studio {
    let doc = work.doc();
    engine.state.settings = doc.settings.clone();
    engine.state.rgb_profile = doc.rgb_profile.clone();
    let mut pad = Studio::new(engine);
    pad.prefs = work.prefs.clone();
    pad.tool = painting_tool(work);
    pad.copy_trial_tip(work, true);
    pad.brush = work.brush;
    pad.dynamics = work.dynamics;
    pad.bg = work.bg;
    pad
}

pub fn blank_pad(work: &Studio) -> Studio {
    practice(work, Engine::new(720, 420, 1).unwrap())
}

/// Rows of opaque RGBA pixels sampled in document space. All grids are
/// bounded even on very long pages. A crop includes the immediate neighbours.
#[derive(Clone)]
pub struct Grid {
    xs: Vec<usize>,
    ys: Vec<usize>,
    pixels: Vec<u8>,
}

impl Grid {
    pub fn width(&self) -> usize {
        self.xs.len()
    }
    pub fn height(&self) -> usize {
        self.ys.len()
    }
    pub fn rgba(&self) -> &[u8] {
        &self.pixels
    }

    fn new([l, t, r, b]: [usize; 4], cw: usize, ch: usize) -> Self {
        let factor = (cw as f64 / (r - l) as f64)
            .min(ch as f64 / (b - t) as f64)
            .min(1.);
        let coords = |start: usize, size: usize| -> Vec<usize> {
            let n = ((factor * size as f64).round() as usize).max(1);
            (0..n)
                .map(|i| start + (2 * i + 1) * size / (2 * n))
                .collect()
        };
        let xs = coords(l, r - l);
        let ys = coords(t, b - t);
        Self {
            pixels: vec![0; xs.len() * ys.len() * 4],
            xs,
            ys,
        }
    }

    // The two grids share a tile traversal, even with many layers.
    fn read_tile(&mut self, x: usize, y: usize, tile: &[u8]) {
        let w = self.width();
        let left = self.xs.partition_point(|&v| v < x);
        let right = self.xs.partition_point(|&v| v < x + SIDE);
        let top = self.ys.partition_point(|&v| v < y);
        let bottom = self.ys.partition_point(|&v| v < y + SIDE);
        for row in top..bottom {
            for col in left..right {
                let dest = (row * w + col) * 4;
                let src = ((self.ys[row] - y) * SIDE + self.xs[col] - x) * 4;
                self.pixels[dest..dest + 4].copy_from_slice(&tile[src..src + 4]);
            }
        }
    }
}

pub struct Study {
    pub crop: Grid,
    pub page: Grid,
    pub local: Reading,
    pub nearby: Option<Reading>,
    pub global: Reading,
    /// Dimensions of the original focus area, in document pixels.
    pub size: [usize; 2],
    pub selected: bool,
    preview_scale: f32,
    mask: Vec<u8>,
    contour: Vec<(usize, u8)>,
    projection: Vec<(usize, usize)>,
    paper: Rgb,
}

impl Study {
    /// Safe to run on a worker with a cheap snapshot and cloned selection.
    /// Skips auxiliary layers by using the same view as art-only export.
    pub fn capture(
        doc: &Snapshot,
        selection: Option<&Selection>,
        stop: &AtomicBool,
    ) -> Option<Self> {
        let whole = [0, 0, doc.w, doc.h];
        let [l, t, r, b] = selection.map_or(whole, Selection::bounds);
        if l >= r || t >= b || r > doc.w || b > doc.h || stop.load(Ordering::Relaxed) {
            return None;
        }
        let pad_x = ((r - l) / 5).max(6);
        let pad_y = ((b - t) / 5).max(6);
        let bounds = [
            l.saturating_sub(pad_x),
            t.saturating_sub(pad_y),
            (r + pad_x).min(doc.w),
            (b + pad_y).min(doc.h),
        ];
        let mut crop = Grid::new(bounds, 720, 480);
        let mut page = Grid::new(whole, 280, 180);
        let paper = doc.settings.paper;
        let mut tile = vec![0; BYTES];
        let mut needed = vec![false; doc.span()];
        for g in [&crop, &page] {
            for &y in &g.ys {
                for &x in &g.xs {
                    needed[at(doc.cols(), x, y).0 as usize] = true;
                }
            }
        }
        for (k, keep) in needed.into_iter().enumerate() {
            if !keep {
                continue;
            }
            if stop.load(Ordering::Relaxed) {
                return None;
            }
            let x = k % doc.cols() * SIDE;
            let y = k / doc.cols() * SIDE;
            doc.compose(k as u32, &mut tile, Some(paper), View::EXPORT);
            crop.read_tile(x, y, &tile);
            page.read_tile(x, y, &tile);
        }
        let mut mask = Vec::with_capacity(crop.width() * crop.height());
        for &y in &crop.ys {
            for &x in &crop.xs {
                mask.push(selection.map_or(255, |s| s.sample(x, y)));
            }
        }
        // An extremely thin selection can fall between all sampled points.
        // Never silently broaden such a selection to the whole picture.
        let local = Reading::measure(crop.rgba(), crop.width(), &mask, false, paper)?;
        let nearby = Reading::measure(crop.rgba(), crop.width(), &mask, true, paper);
        let global = Reading::measure(page.rgba(), page.width(), &[], false, paper)?;
        let mut contour = Vec::new();
        if selection.is_some() {
            let w = crop.width();
            for (i, &m) in mask.iter().enumerate() {
                if m >= 128
                    && (i % w == 0
                        || i % w == w - 1
                        || i < w
                        || i + w >= mask.len()
                        || [i - 1, i + 1, i - w, i + w]
                            .into_iter()
                            .any(|j| mask[j] < 128))
                {
                    contour.push((
                        4 * i,
                        if ((i % w + i / w) / 3).is_multiple_of(2) {
                            240
                        } else {
                            25
                        },
                    ));
                }
            }
        }
        let [x0, y0, x1, y1] = bounds;
        let mut projection = Vec::new();
        for (j, &y) in page.ys.iter().enumerate() {
            if !(y0..y1).contains(&y) {
                continue;
            }
            let sy = (2 * (y - y0) + 1) * crop.height() / (2 * (y1 - y0));
            for (i, &x) in page.xs.iter().enumerate() {
                if !(x0..x1).contains(&x) {
                    continue;
                }
                let sx = (2 * (x - x0) + 1) * crop.width() / (2 * (x1 - x0));
                let src = sy * crop.width() + sx;
                if mask[src] != 0 && selection.is_none_or(|s| s.sample(x, y) != 0) {
                    projection.push(((j * page.width() + i) * 4, src * 4));
                }
            }
        }
        Some(Self {
            preview_scale: (crop.width() as f32 / (bounds[2] - bounds[0]) as f32)
                .min(crop.height() as f32 / (bounds[3] - bounds[1]) as f32)
                .min(1.0),
            crop,
            page,
            local,
            nearby,
            global,
            mask,
            contour,
            projection,
            paper,
            size: [r - l, b - t],
            selected: selection.is_some(),
        })
    }

    /// A flattened *copy* supports real mixing, blur and glaze on the study,
    /// including when the original artwork is locked, grouped, or has masks.
    pub fn pad(&self, work: &Studio) -> Studio {
        let (w, h) = (self.crop.width(), self.crop.height());
        let mut e = Engine::from_rgba(w, h, self.crop.rgba()).unwrap();
        if self.selected {
            e.selection = Selection::from_mask(w, h, self.mask.clone());
        }
        practice(work, e)
    }

    /// Keep the UI and the accepted brush in document pixels. The stroke
    /// engine captures a copy of the scaled brush at pen-down.
    pub fn begin_trial(&self, pad: &mut Studio, point: Sample, eraser: bool) -> bool {
        let diameter = pad.brush.diameter;
        pad.brush.diameter = (diameter * self.preview_scale).max(0.25);
        let started = pad.begin(point, eraser, None);
        pad.brush.diameter = diameter;
        started
    }

    /// The caller supplies rendered, opaque RGBA from the trial, without any
    /// view filter. Never resample the unchanged parts of the page thumbnail.
    pub fn after(&self, trial: &[u8]) -> Option<Grid> {
        if trial.len() != self.crop.rgba().len() {
            return None;
        }
        let mut out = self.page.clone();
        for &(dest, src) in &self.projection {
            if trial[src..src + 4] != self.crop.rgba()[src..src + 4] {
                out.pixels[dest..dest + 4].copy_from_slice(&trial[src..src + 4]);
            }
        }
        Some(out)
    }

    pub fn read_trial(&self, trial: &[u8]) -> Option<Reading> {
        if trial.len() != self.crop.rgba().len() {
            return None;
        }
        Reading::measure(trial, self.crop.width(), &self.mask, false, self.paper)
    }

    /// Display-only copy of the selection border, including holes. Accepts
    /// either RGBA or BGRA because the dash colours are neutral.
    pub fn outline(&self, display: &mut [u8]) {
        if display.len() == self.crop.rgba().len() {
            for &(i, v) in &self.contour {
                display[i..i + 3].fill(v);
            }
        }
    }
}
