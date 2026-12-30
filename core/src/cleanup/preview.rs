use super::*;
use std::collections::BTreeMap;

type ProofKey = (u128, u64, usize, u32, Option<Selection>);

#[derive(Default, Copy, Clone)]
struct PreviewPixel {
    raw: Rgba,
    reduction: u8,
    paper: Rgb,
    guard: u8,
    opacity: u8,
    mask: u8,
    selection: u8,
}
/// Immutable white-paper proof of the selected ink before committing an
/// effect. The dialog can change strength repeatedly without re-fitting or
/// installing a temporary edit in the live undo chain.
pub struct CleanupPreview {
    pub width: usize,
    pub height: usize,
    pixels: Vec<PreviewPixel>,
    override_strength: Option<u8>,
    revision: ProofKey,
}
fn revision(e: &Engine) -> ProofKey {
    let p = e.doc();
    (
        p.id(),
        p.version(),
        p.page_index(),
        p.current().id,
        e.selection().cloned(),
    )
}
impl CleanupPreview {
    pub fn is_current(&self, e: &Engine) -> bool {
        !e.is_drawing() && !e.quick_mask() && self.revision == revision(e)
    }
    pub fn bgra_percent(&self, percent: f32, original: bool) -> Vec<u8> {
        self.bgra(
            cleanup_percent(percent, self.override_strength.is_some()),
            original,
        )
    }
    pub fn bgra(&self, strength: u8, original: bool) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.pixels.len() * 4);
        for p in &self.pixels {
            let mut rgb = p.raw;
            if !original {
                let (guard, strength) = if let Some(base) = self.override_strength {
                    (mix(p.guard, strength, p.selection), base)
                } else {
                    (p.guard, strength)
                };
                let a = ((guard as u32 * strength as u32 + 63) / 127).min(255) as u8;
                apply_pixel(
                    &mut rgb,
                    p.reduction,
                    p.paper,
                    mul(mul(a, p.opacity), p.mask),
                );
            }
            let [r, g, b, a] = rgb;
            out.extend([mix(255, b, a), mix(255, g, a), mix(255, r, a), 255]);
        }
        out
    }
}
impl Engine {
    pub fn cleanup_preview(&self, local: bool) -> Option<CleanupPreview> {
        if self.is_drawing() || self.quick_mask() {
            return None;
        }
        let p = self.doc();
        let fx = p.cleanup_index(p.active);
        let src = fx.map_or(p.active, |i| i.saturating_sub(1));
        let ink = &p.layers[src];
        let effect = fx.map(|i| &p.layers[i]);
        if ink.kind != Kind::Paint || !p.visible(src) || fx.is_some_and(|i| !p.editable(i)) {
            return None;
        }
        let sel = if local { Some(self.selection()?) } else { None };
        let [left, top, right, bottom] = if let Some(s) = sel.or_else(|| fx.and(self.selection())) {
            s.bounds()
        } else {
            let mut b = [p.w, p.h, 0, 0];
            for &k in ink.tiles.keys() {
                let x = k as usize % p.cols() * SIDE;
                let y = k as usize / p.cols() * SIDE;
                b[0] = b[0].min(x);
                b[1] = b[1].min(y);
                b[2] = b[2].max((x + SIDE).min(p.w));
                b[3] = b[3].max((y + SIDE).min(p.h));
            }
            if b[2] == 0 { [0, 0, p.w, p.h] } else { b }
        };
        let scale = ((right - left) as f64 / 960.)
            .max((bottom - top) as f64 / 640.)
            .max(1.);
        let width = (((right - left) as f64 / scale).round() as usize).max(1);
        let height = (((bottom - top) as f64 / scale).round() as usize).max(1);
        let xmap: Vec<_> = (0..width)
            .map(|i| left + i * (right - left) / width)
            .collect();
        let ymap: Vec<_> = (0..height)
            .map(|j| top + j * (bottom - top) / height)
            .collect();
        let mut pixels = vec![PreviewPixel::default(); width * height];
        let traces = fit::Hints::new(ink);
        let jobs: Vec<_> = ink
            .tiles
            .keys()
            .copied()
            .filter(|&key| {
                let x0 = key as usize % p.cols() * SIDE;
                let y0 = key as usize / p.cols() * SIDE;
                x0 < right && y0 < bottom && x0 + SIDE > left && y0 + SIDE > top
            })
            .collect();
        for batch in jobs.chunks(64) {
            // Only a bounded strip of candidates exists at once. The pool
            // reads the same immutable source as the eventual commit.
            let calculate = |&key: &u32| (key, fit::analyze(ink, key, [p.w, p.h], &traces));
            let fits: Vec<_> = if batch.len() >= 4
                && let Some(pool) = crate::parallel::workers()
            {
                pool.install(|| batch.par_iter().map(calculate).collect())
            } else {
                batch.iter().map(calculate).collect()
            };
            for (key, fit) in fits {
                let tile = &ink.tiles[&key];
                let x0 = key as usize % p.cols() * SIDE;
                let y0 = key as usize / p.cols() * SIDE;
                let xr =
                    xmap.partition_point(|&x| x < x0)..xmap.partition_point(|&x| x < x0 + SIDE);
                let yr =
                    ymap.partition_point(|&y| y < y0)..ymap.partition_point(|&y| y < y0 + SIDE);
                if xr.is_empty() || yr.is_empty() {
                    continue;
                }
                for j in yr {
                    let y = ymap[j];
                    for i in xr.clone() {
                        let x = xmap[i];
                        let q = (y - y0) * SIDE + x - x0;
                        let (guard, opacity, mask) = if let Some(l) = effect {
                            let mask = if l.info.mask && l.mask_enabled {
                                l.mask.get(&key).map_or(l.mask_default, |t| t[q])
                            } else {
                                255
                            };
                            (
                                l.guard.get(&key).map_or(l.influence_default(), |t| t[q]),
                                l.opacity,
                                mask,
                            )
                        } else {
                            (
                                sel.map_or(CLEANUP_NEUTRAL, |s| {
                                    mul(s.sample(x, y), CLEANUP_NEUTRAL)
                                }),
                                255,
                                255,
                            )
                        };
                        pixels[j * width + i] = PreviewPixel {
                            raw: tile.as_chunks::<4>().0[q],
                            reduction: fit.reduction[q],
                            paper: fit.paper[q],
                            guard,
                            opacity,
                            mask,
                            selection: sel.map_or(0, |s| s.sample(x, y)),
                        };
                    }
                }
            }
        }
        Some(CleanupPreview {
            pixels,
            width,
            height,
            revision: revision(self),
            override_strength: effect.filter(|_| local).map(|fx| fx.strength),
        })
    }
    /// During a brush stroke the committed rendition stays intact outside the
    /// dab. Modified source pixels are shown immediately without a curve fit.
    /// For an influence brush the fit is constant and cached once per tile.
    pub(crate) fn preview_cleanup_stroke(
        &mut self,
        initial: &Snapshot,
        cache: &mut BTreeMap<u32, Vec<u8>>,
        coverage: &Matte,
        a: Sample,
        b: Sample,
        diameter: f32,
    ) {
        let p = &mut self.state.page;
        let Some(i) = p.cleanup_index(p.active) else {
            return;
        };
        let influence = self.target == Target::Influence && p.active == i;
        if p.layers[i].hidden || !influence && (p.active == i || self.target != Target::Pixels) {
            return;
        }
        let radius = diameter * 0.5 + 1.;
        let left = (a.x.min(b.x) - radius).floor() as usize;
        let top = (a.y.min(b.y) - radius).floor() as usize;
        let right = ((a.x.max(b.x) + radius).ceil() as usize).min(p.w);
        let bottom = ((a.y.max(b.y) + radius).ceil() as usize).min(p.h);
        if left >= right || top >= bottom {
            return;
        }
        let shape = [p.w, p.h];
        let cols = p.cols();
        let (before, after) = p.layers.split_at_mut(i);
        let (src, fx) = (&before[i - 1], &mut after[0]);
        let old_src = &initial.layers[i - 1];
        // One dab can touch several tiles. Build the trace index once only
        // when an influence tile is absent from the stroke cache.
        let hints = std::cell::OnceCell::new();
        for ty in top / SIDE..=(bottom - 1) / SIDE {
            for tx in left / SIDE..=(right - 1) / SIDE {
                let k = (ty * cols + tx) as u32;
                if !self.dirty.contains(&k) {
                    continue;
                }
                let Some(raw) = src.tiles.get(&k) else {
                    continue;
                };
                let original = old_src.tiles.get(&k);
                let touch = coverage.get(&k);
                let shown = initial.layers[i].tiles.get(&k);
                if !influence && original.is_some_and(|old| Arc::ptr_eq(old, raw)) {
                    continue;
                }
                let fit = if influence {
                    Some(cache.entry(k).or_insert_with(|| {
                        let data =
                            fit::analyze(src, k, shape, hints.get_or_init(|| fit::Hints::new(src)));
                        let mut bytes = Vec::with_capacity(AREA * 4);
                        bytes.extend_from_slice(&data.reduction);
                        bytes.extend_from_slice(data.paper.as_flattened());
                        bytes
                    }))
                } else {
                    None
                };
                let mut live = fx
                    .tiles
                    .remove(&k)
                    .unwrap_or_else(|| Arc::new(vec![0; BYTES]));
                let pixels = Arc::make_mut(&mut live).as_chunks_mut::<4>().0;
                for y in top.max(ty * SIDE)..bottom.min((ty + 1) * SIDE) {
                    for x in left.max(tx * SIDE)..right.min((tx + 1) * SIDE) {
                        let j = y % SIDE * SIDE + x % SIDE;
                        let mut c = raw.as_chunks::<4>().0[j];
                        if let Some(f) = &fit {
                            apply_pixel(
                                &mut c,
                                f[j],
                                f[AREA..].as_chunks::<3>().0[j],
                                amount(fx, k, j, fx.strength),
                            );
                        } else if original.map_or([0; 4], |t| t.as_chunks::<4>().0[j]) == c {
                            let alpha = touch.map_or(0, |t| t[j]);
                            if alpha == 0 {
                                continue;
                            }
                            let start = shown.map_or([0; 4], |t| t.as_chunks::<4>().0[j]);
                            c = manual::blend_pixel(start, c, alpha);
                        }
                        pixels[j] = c;
                    }
                }
                fx.tiles.insert(k, live);
            }
        }
    }
    pub(crate) fn finish_cleanup_preview(&mut self, initial: &Snapshot) {
        let p = &mut self.state.page;
        if let Some(i) = p.cleanup_index(p.active) {
            p.layers[i].tiles = initial.layers[i].tiles.clone();
        }
    }
}
