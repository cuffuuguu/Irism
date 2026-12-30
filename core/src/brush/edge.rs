//! Pigment accumulation at the inside of a completed stroke. The immutable
//! coverage plane includes all dabs and symmetry copies, including overlaps.
use super::*;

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
    pub(super) fn finish_water_edge(&mut self, s: &mut Stroke) {
        if self.target != Target::Pixels
            || s.brush.tip == Tip::Eraser
            || self.limit_hit
            || s.edge_coverage.is_empty()
        {
            return;
        }
        let Some([radius, blur, opacity, darkness]) = s
            .imported
            .as_ref()
            .and_then(|b| b.water_edge_at(self.state.settings.dpi))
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
        for (&key, coverage) in s.edge_coverage.iter() {
            if !s.keys.contains(&key) || coverage.iter().all(|&v| v == 0) {
                continue;
            }
            let grid = if linked {
                &mut layer.pigment
            } else {
                &mut layer.tiles
            };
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
                    for k in 0..3 {
                        let c = pixel[k] as f32;
                        pixel[k] = ((c + (c - prior[k] as f32) * boost) * (1. - darkness * rim))
                            .round() as u8;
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn preset(opacity: u8, darkness: u8, blur: f32) -> Arc<ImportedBrush> {
        let mut db = rusqlite::Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE Variant(BrushSize REAL, BrushUsePatternImage INTEGER,
            BrushUseWaterEdge INTEGER, BrushWaterEdgeRadius REAL, BrushWaterEdgeAlphaPower INTEGER,
            BrushWaterEdgeValuePower INTEGER,BrushWaterEdgeBlur REAL,BrushWaterEdgeAfterDrag INTEGER);").unwrap();
        db.execute(
            "INSERT INTO Variant VALUES(24,0,1,3,?1,?2,?3,1)",
            rusqlite::params![opacity, darkness, blur],
        )
        .unwrap();
        let bytes = db.serialize("main").unwrap();
        Arc::new(
            decode_brushes(Path::new("edge.sut"), &bytes)
                .unwrap()
                .brushes
                .remove(0),
        )
    }

    fn start(e: &mut Engine, brush: Arc<ImportedBrush>, x: f32, y: f32) {
        let b = Brush {
            diameter: 24.,
            rgb: [128, 82, 50],
            opacity: 128,
            ..Brush::default()
        };
        let d = brush.preset.dynamics;
        assert!(e.begin_imported(b, d, Sample::new(x, y, 1.), Some(brush)));
    }

    #[test]
    fn pen_up_changes_only_the_inside_rim_and_undo_is_one_step() {
        for (alpha, value) in [(40, 0), (0, 50), (40, 50)] {
            let mut e = Engine::new(128, 128, 1).unwrap();
            let brush = preset(alpha, value, 0.);
            assert!(brush.has_water_edge());
            let before = e.doc().encode();
            start(&mut e, brush.clone(), 64.5, 64.5);
            let edge = e.doc().pixel(0, 75, 64);
            let center = e.doc().pixel(0, 64, 64);
            assert_eq!(edge, center);
            e.cancel();
            assert_eq!(before, e.doc().encode());
            start(&mut e, brush, 64.5, 64.5);
            assert!(e.end());
            let finished = e.doc().pixel(0, 75, 64);
            assert_eq!(finished[3] > edge[3], alpha > 0);
            assert_eq!(finished[0] < edge[0], value > 0);
            assert_eq!(e.doc().pixel(0, 64, 64), center);
            assert_eq!(e.doc().pixel(0, 78, 64), [0; 4]);
            assert!(e.undo());
            assert_eq!(e.doc().pixel(0, 75, 64), [0; 4]);
            assert!(!e.can_undo());
            assert!(e.redo());
            assert_eq!(e.doc().pixel(0, 75, 64), finished);
        }
    }

    #[test]
    fn blurred_outline_is_invariant_across_a_four_tile_intersection() {
        let stroke = |o: usize, blur: f32| {
            let mut e = Engine::new(128, 128, 1).unwrap();
            start(&mut e, preset(25, 50, blur), o as f32 + 0.5, o as f32 + 0.5);
            assert!(e.end());
            let mut result = Vec::new();
            for y in o - 14..=o + 14 {
                for x in o - 14..=o + 14 {
                    result.push(e.doc().pixel(0, x, y));
                }
            }
            result
        };
        let tiled = stroke(64, 4.6);
        assert_eq!(tiled, stroke(32, 4.6));
        assert_ne!(tiled, stroke(64, 0.));
    }

    #[test]
    fn hard_selection_and_locked_alpha_remain_intact() {
        let mut e = Engine::from_rgba(128, 32, &[230, 210, 195, 89].repeat(128 * 32)).unwrap();
        assert!(e.alpha_lock(true));
        assert!(e.select_rect([0, 0, 64, 32], false, Combine::Replace));
        start(&mut e, preset(80, 70, 2.), 63.5, 16.5);
        let before = e.doc().pixel(0, 63, 16);
        assert!(e.end());
        assert!(e.doc().pixel(0, 63, 16)[0] < before[0]);
        assert_eq!(e.doc().pixel(0, 63, 16)[3], 89);
        assert_eq!(e.doc().pixel(0, 64, 16), [230, 210, 195, 89]);
    }

    #[test]
    fn overlapping_stamps_have_no_internal_rings() {
        let mut e = Engine::new(160, 64, 1).unwrap();
        start(&mut e, preset(40, 75, 0.), 20.5, 31.5);
        e.push(Sample::new(140.5, 31.5, 1.));
        assert!(e.end());
        for x in 23..138 {
            assert_eq!(e.doc().pixel(0, x, 31), [128, 82, 50, 128]);
            assert!(e.doc().pixel(0, x, 42)[0] < 128);
        }
    }

    #[test]
    fn clipped_coverage_has_no_artificial_canvas_border() {
        let mut full = Matte::default();
        full.edit(0, 0).fill(190);
        let mut window = Window::new(2.4, 4.6);
        window.read(&full, 0, 7, 5);
        window.border(2.4, 4.6);
        for y in 0..5 {
            for x in 0..7 {
                assert_eq!(
                    window.a[(window.halo + y) * window.side + window.halo + x],
                    0.
                );
            }
        }
    }
}
