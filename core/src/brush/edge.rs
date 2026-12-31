//! Pigment accumulation on the inside of a stroke. The coverage plane
//! includes all dabs and symmetry copies, including overlaps.
use super::*;

// A live border is a temporary view of a stroke. Subsequent paint and
// pigment pickup must not see the previous preview. Keep only the bare
// tiles that actually entered the filter, including linked glaze output.
#[derive(Default)]
pub(super) struct Live {
    touched: BTreeSet<u32>,
    saved: BTreeMap<u32, (Option<crate::Tile>, Option<crate::Tile>)>,
}

impl Live {
    /// Wet pickup can reach neighbouring tiles before touch() restores them.
    pub(super) fn bare_pixel(&self, key: u32, i: usize, linked: bool) -> Option<Rgba> {
        let (image, pigment) = self.saved.get(&key)?;
        let tile = if linked { pigment } else { image };
        Some(tile.as_ref().map_or([0; 4], |t| t[i * 4..i * 4 + 4].try_into().unwrap()))
    }

    pub(super) fn touch(&mut self, layer: &mut Layer, key: u32) {
        self.restore(layer, key);
        self.touched.insert(key);
    }

    fn restore(&mut self, layer: &mut Layer, key: u32) -> bool {
        let Some((image, pigment)) = self.saved.remove(&key) else {
            return false;
        };
        if let Some(tile) = image {
            layer.tiles.insert(key, tile);
        } else {
            layer.tiles.remove(&key);
        }
        if let Some(tile) = pigment {
            layer.pigment.insert(key, tile);
        }
        true
    }

    fn retain(&mut self, layer: &Layer, key: u32) {
        self.saved.insert(
            key,
            (
                layer.tiles.get(&key).cloned(),
                layer.pigment.get(&key).cloned(),
            ),
        );
    }

    // Changes at a tile edge also affect the neighbouring tile's erosion
    // and blur. Refresh only the neighbourhood of the current packet.
    fn changed(&mut self, page: &Page, reach: usize, mask: &Matte) -> BTreeSet<u32> {
        let cols = page.cols();
        let rows = page.h.div_ceil(SIDE);
        let mut out = BTreeSet::new();
        for &key in &self.touched {
            let (x, y) = (key as usize % cols, key as usize / cols);
            for ty in y.saturating_sub(reach)..=(y + reach).min(rows - 1) {
                for tx in x.saturating_sub(reach)..=(x + reach).min(cols - 1) {
                    let k = (ty * cols + tx) as u32;
                    if mask.contains_key(&k) {
                        out.insert(k);
                    }
                }
            }
        }
        self.touched.clear();
        out
    }
}

struct Window {
    side: usize,
    halo: usize,
    source: Vec<f32>,
    a: Vec<f32>,
    b: Vec<f32>,
}
impl Window {
    fn new(radius: f32, blur: f32) -> Self {
        let halo = radius.ceil() as usize + 2 * (blur * 0.5).ceil() as usize;
        let side = SIDE + 2 * halo;
        Self {
            side,
            halo,
            source: vec![0.; side * side],
            a: vec![0.; side * side],
            b: vec![0.; side * side],
        }
    }

    // A sparse window needs only the bordering tile strips. Clamp to the
    // paper boundary: clipping a wash there should not draw a new contour.
    fn read(&mut self, mask: &Matte, key: u32, w: usize, h: usize) {
        let cols = w.div_ceil(SIDE);
        let ox = (key as usize % cols) * SIDE;
        let oy = (key as usize / cols) * SIDE;
        for (j, row) in self.source.chunks_exact_mut(self.side).enumerate() {
            let y = (oy + j).saturating_sub(self.halo).min(h - 1);
            let mut i = 0;
            while i < row.len() {
                let x = (ox + i).saturating_sub(self.halo).min(w - 1);
                let (block, start) = at(cols, x, y);
                let repeat = ox + i < self.halo || x == w - 1;
                let n = if ox + i < self.halo {
                    self.halo - ox - i
                } else if repeat {
                    row.len() - i
                } else {
                    (SIDE - x % SIDE).min(row.len() - i).min(w - x)
                };
                let part = &mut row[i..i + n];
                if let Some(tile) = mask.get(&block) {
                    if repeat {
                        part.fill(tile[start] as f32);
                    } else {
                        for (v, &m) in part.iter_mut().zip(&tile[start..start + n]) {
                            *v = m as f32;
                        }
                    }
                } else {
                    part.fill(0.);
                }
                i += n;
            }
        }
    }

    fn border(&mut self, radius: f32, blur: f32) {
        let n = self.side;
        self.a.copy_from_slice(&self.source);
        // A grey-scale erosion retains pressure falloff and grain. Alternate
        // axial and diagonal neighbours for an approximately circular kernel.
        let width = radius.ceil() as usize;
        for pass in 1..=width {
            let diagonal = pass % 2 == 0;
            let weight = (radius - (pass - 1) as f32).min(1.);
            for row in pass..n - pass {
                for i in row * n + pass..(row + 1) * n - pass {
                    let a = &self.a;
                    let mut v = a[i].min(a[i - 1]).min(a[i + 1]).min(a[i - n]).min(a[i + n]);
                    if diagonal {
                        v = v
                            .min(a[i - n - 1])
                            .min(a[i - n + 1])
                            .min(a[i + n - 1])
                            .min(a[i + n + 1]);
                    }
                    self.b[i] = a[i] + (v - a[i]) * weight;
                }
            }
            std::mem::swap(&mut self.a, &mut self.b);
        }
        for (v, &original) in self.a.iter_mut().zip(&self.source) {
            *v = (original - *v).max(0.);
        }
        if blur * 0.5 > 0. {
            // Two separable box passes diffuse only the border density.
            // Pixel colours never cross a selection or layer boundary.
            let r = (blur * 0.5).ceil() as usize;
            let fraction = blur * 0.5 - (r - 1) as f32;
            for pass in 0..2 {
                let inset = width + pass * r;
                blur_rows(&self.a, &mut self.b, n, inset, r, fraction);
                blur_rows(&self.b, &mut self.a, n, inset, r, fraction);
            }
        }
    }
}

// Transpose on output so both filter axes can use contiguous reads.
fn blur_rows(src: &[f32], dst: &mut [f32], n: usize, inset: usize, r: usize, fraction: f32) {
    let norm = 1. / ((2 * r - 1) as f32 + 2. * fraction);
    for y in inset..n - inset {
        let row = &src[y * n..(y + 1) * n];
        // The initial sum starts at a different x in each tile. Use a
        // wider accumulator to avoid propagating rounding into adjacent
        // windows and producing one-level seams after byte quantization.
        let mut sum = row[inset..inset + 2 * r]
            .iter()
            .map(|&x| f64::from(x))
            .sum::<f64>();
        for x in inset + r..n - inset - r {
            sum += f64::from(row[x + r]);
            dst[x * n + y] = (sum as f32 - (1. - fraction) * (row[x - r] + row[x + r])) * norm;
            sum -= f64::from(row[x - r]);
        }
    }
}

impl Engine {
    pub(super) fn preview_water_edge(&mut self, s: &mut Stroke) {
        let Some(mut live) = s.edge_live.take() else {
            return;
        };
        if !self.limit_hit
            && !live.touched.is_empty()
            && let Some([radius, blur, ..]) = s.edge_settings(self.state.settings.dpi)
        {
            let halo = radius.ceil() as usize + 2 * (blur * 0.5).ceil() as usize;
            let page = &mut self.state.page;
            let changed = live.changed(page, halo.div_ceil(SIDE), &s.edge_coverage);
            for &key in &changed {
                if live.restore(&mut page.layers[page.active], key) {
                    self.dirty.insert(key);
                }
            }
            self.render_water_edge(s, Some(&changed), Some(&mut live));
        }
        s.edge_live = Some(live);
    }

    pub(super) fn remove_water_edge_preview(&mut self, s: &mut Stroke) {
        if let Some(mut live) = s.edge_live.take() {
            let page = &mut self.state.page;
            while let Some(&key) = live.saved.keys().next() {
                live.restore(&mut page.layers[page.active], key);
                self.dirty.insert(key);
            }
        }
    }

    pub(super) fn finish_water_edge(&mut self, s: &mut Stroke) {
        self.render_water_edge(s, None, None);
    }
    fn render_water_edge(
        &mut self,
        s: &mut Stroke,
        changed: Option<&BTreeSet<u32>>,
        mut live: Option<&mut Live>,
    ) {
        if self.target != Target::Pixels
            || s.brush.tip == Tip::Eraser
            || self.limit_hit
            || s.edge_coverage.is_empty()
        {
            return;
        }
        let Some([radius, blur, opacity, darkness]) = s.edge_settings(self.state.settings.dpi)
        else {
            return;
        };
        let mut window = Window::new(radius, blur);
        let page = &mut self.state.page;
        let (w, h, cols) = (page.w, page.h, page.cols());
        let old = &s.initial.layers[page.active];
        let layer = &mut page.layers[page.active];
        let lock = layer.alpha_lock;
        let linked = layer.extra.has_pigment;
        let baseline = if linked { &old.pigment } else { &old.tiles };
        for &key in changed.unwrap_or(&s.keys) {
            let Some(coverage) = s.edge_coverage.get(&key) else {
                continue;
            };
            if coverage.iter().all(|&v| v == 0) {
                continue;
            }
            let grid = if linked { &layer.pigment } else { &layer.tiles };
            if !grid.contains_key(&key) {
                continue;
            }
            window.read(&s.edge_coverage, key, w, h);
            // Dense washes often cover whole tiles. With a uniform halo
            // erosion and diffusion would both return an empty border.
            if window.source.iter().all(|&v| v == window.source[0]) {
                continue;
            }
            window.border(radius, blur);
            if let Some(live) = live.as_deref_mut() {
                live.retain(layer, key);
            }
            let grid = if linked {
                &mut layer.pigment
            } else {
                &mut layer.tiles
            };
            let tile = grid.edit(key, 0);
            let initial = baseline.get(&key);
            let x0 = key as usize % cols * SIDE;
            let y0 = key as usize / cols * SIDE;
            let size = [(w - x0).min(SIDE), (h - y0).min(SIDE)];
            for y in 0..size[1] {
                let row = (y + window.halo) * window.side + window.halo;
                for x in 0..size[0] {
                    let i = y * SIDE + x;
                    let mask = coverage[i];
                    if mask == 0 {
                        continue;
                    }
                    let rim = window.a[row + x].clamp(0., mask as f32) / 255.;
                    if rim <= 0. {
                        continue;
                    }
                    let j = 4 * i;
                    let pixel = &mut tile[j..j + 4];
                    if pixel[3] == 0 {
                        continue;
                    }
                    let prior = initial.map_or(&[0u8; 4][..], |t| &t[j..j + 4]);
                    if pixel == prior || lock && prior[3] == 0 {
                        continue;
                    }
                    // Reinforce the deposited pigment, not the foreground
                    // swatch: wet pickup may have changed its colour. On
                    // opaque paper this increases contrast against the old
                    // paint. On transparent paper it raises coverage instead.
                    let coverage = mask as f32 / 255.;
                    let boost = opacity * (rim / coverage) * (1. - coverage) * prior[3] as f32
                        / pixel[3] as f32;
                    let vivid = s.dynamics.feel.vivid;
                    let grey = (pixel[0] as f32 + pixel[1] as f32 + pixel[2] as f32) / 3.;
                    for k in 0..3 {
                        let c = pixel[k] as f32;
                        let shade = c + (c - prior[k] as f32) * boost;
                        pixel[k] = if vivid {
                            ((shade + (c - grey) * rim * opacity) * (1. - 0.25 * darkness * rim)).round() as u8
                        } else {
                            (shade * (1. - darkness * rim)).round() as u8
                        };
                    }
                    if !lock {
                        pixel[3] += ((255 - pixel[3]) as f32 * opacity * rim).round() as u8;
                    }
                }
            }
            if linked {
                crate::glaze::preview(
                    layer,
                    &s.initial,
                    &s.tone,
                    &mut s.lookup,
                    key,
                    [0, 0, size[0], size[1]],
                );
            }
            self.dirty.insert(key);
        }
    }
}
