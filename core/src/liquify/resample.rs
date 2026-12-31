//! Compute one sampling footprint per dirty destination tile. All paint and
//! mask channels use the same coordinates, selection weights and edge rules.
use super::*;
use targets::Channel;

const FROZEN: u32 = u32::MAX;

struct Tap {
    dst: usize,
    coverage: f32,
    wx: [f32; 4],
    wy: [f32; 4],
    // Each address packs a local source-tile slot and its pixel index.
    addresses: [u32; 16],
}

fn weights(t: f32) -> [f32; 4] {
    let t2 = t * t;
    let t3 = t2 * t;
    [
        -0.5 * t + t2 - 0.5 * t3,
        1. - 2.5 * t2 + 1.5 * t3,
        0.5 * t + 2. * t2 - 1.5 * t3,
        -0.5 * t2 + 0.5 * t3,
    ]
}

struct Footprint {
    keys: Vec<u32>,
    taps: Vec<Tap>,
}
impl Footprint {
    fn new(session: &LiquifySession, key: u32) -> Self {
        let mut keys = Vec::new();
        let mut taps = Vec::new();
        let Some(field) = &session.field[key as usize] else {
            return Self { keys, taps };
        };
        let doc = &session.source;
        let cols = doc.cols();
        let selection = session.preview.e.selection.as_ref();
        let left = key as usize % cols * SIDE;
        let top = key as usize / cols * SIDE;
        let mut slots = BTreeMap::new();
        let mut last = (u32::MAX, 0);
        for (dst, &offset) in field.iter().enumerate() {
            if offset == Vec2::ZERO {
                continue;
            }
            let (x, y) = (left + dst % SIDE, top + dst / SIDE);
            let coverage = selection.map_or(255, |s| s.sample(x, y));
            if coverage == 0 {
                continue;
            }
            let target = Vec2::new(x as f32, y as f32) + offset;
            let (i, j) = (target.x.floor() as i32, target.y.floor() as i32);
            let mut addresses = [FROZEN; 16];
            for row in 0..4 {
                let yy = (j + row as i32 - 1).clamp(0, doc.h as i32 - 1) as usize;
                for col in 0..4 {
                    let xx = (i + col as i32 - 1).clamp(0, doc.w as i32 - 1) as usize;
                    if selection.is_some_and(|s| s.sample(xx, yy) == 0) {
                        continue;
                    }
                    let (k, pixel) = at(cols, xx, yy);
                    if last.0 != k {
                        let base = *slots.entry(k).or_insert_with(|| {
                            let base = (keys.len() * AREA) as u32;
                            keys.push(k);
                            base
                        });
                        last = (k, base);
                    }
                    addresses[row * 4 + col] = last.1 + pixel as u32;
                }
            }
            taps.push(Tap {
                dst,
                coverage: coverage as f32 / 255.,
                wx: weights(target.x - i as f32),
                wy: weights(target.y - j as f32),
                addresses,
            });
        }
        Self { keys, taps }
    }

    fn tile<const C: usize>(&self, key: u32, source: &Plane<C>, default: u8) -> Option<Tile> {
        if source.is_empty() {
            return None;
        }
        let original = source.get(&key);
        if self.taps.is_empty() {
            return original.cloned();
        }
        let tiles: Vec<_> = self
            .keys
            .iter()
            .map(|k| source.get(k).map(|t| t.as_chunks::<C>().0))
            .collect();
        if original.is_none() && tiles.iter().all(Option::is_none) {
            return None;
        }
        let mut bytes = original.map_or_else(|| vec![default; AREA * C], |v| v.as_ref().clone());
        let out = bytes.as_chunks_mut::<C>().0;
        for tap in &self.taps {
            // The buffer begins as an exact source tile, and every
            // destination pixel occurs at most once.
            let origin = out[tap.dst];
            let read = |address: u32| {
                if address == FROZEN {
                    return origin;
                }
                let i = address as usize;
                tiles[i / AREA].map_or([default; C], |t| t[i % AREA])
            };
            if C == 4 {
                let premul =
                    |p: [u8; C]| Vec4::new(p[0] as f32, p[1] as f32, p[2] as f32, 1.) * p[3] as f32;
                let mut sum = Vec4::ZERO;
                let mut lo = Vec4::splat(f32::MAX);
                let mut hi = Vec4::ZERO;
                for (n, &address) in tap.addresses.iter().enumerate() {
                    let c = premul(read(address));
                    sum += c * (tap.wx[n % 4] * tap.wy[n / 4]);
                    if matches!(n, 5 | 6 | 9 | 10) {
                        lo = lo.min(c);
                        hi = hi.max(c);
                    }
                }
                // Clamp ringing to the central four input pixels and mix
                // the feather only once, after all displacement strokes.
                let q = premul(origin).lerp(sum.clamp(lo, hi), tap.coverage);
                if q.w < 0.5 {
                    out[tap.dst] = [0; C];
                } else {
                    let rgb = (q / q.w).round();
                    out[tap.dst].copy_from_slice(&[
                        rgb.x as u8,
                        rgb.y as u8,
                        rgb.z as u8,
                        q.w.round() as u8,
                    ]);
                }
            } else {
                // Mask coverage is scalar, never premultiplied by paint.
                let (mut lo, mut hi, mut sum) = (255f32, 0f32, 0f32);
                for (n, &address) in tap.addresses.iter().enumerate() {
                    let c = read(address)[0] as f32;
                    sum += c * (tap.wx[n % 4] * tap.wy[n / 4]);
                    if matches!(n, 5 | 6 | 9 | 10) {
                        lo = lo.min(c);
                        hi = hi.max(c);
                    }
                }
                let a = origin[0] as f32;
                out[tap.dst][0] = (a + (sum.clamp(lo, hi) - a) * tap.coverage).round() as u8;
            }
        }
        if original.is_some_and(|t| **t == bytes) {
            return original.cloned();
        }
        bytes.iter().any(|&v| v != default).then(|| Arc::new(bytes))
    }
}

type Output = (u32, Vec<(Channel, Option<Tile>)>);

fn replace<const C: usize>(plane: &mut Plane<C>, key: u32, tile: Option<Tile>) {
    if plane.get(&key) == tile.as_ref() {
        return;
    }
    if let Some(t) = tile {
        plane.insert(key, t);
    } else {
        plane.remove(&key);
    }
}

impl LiquifySession {
    fn render_tile(&self, key: u32) -> Output {
        let kernel = Footprint::new(self, key);
        let tiles = self
            .targets
            .channels
            .iter()
            .map(|&channel| {
                let tile = match channel {
                    Channel::Paint(i) => kernel.tile(key, &self.source.layers[i].tiles, 0),
                    Channel::Mask(i) => {
                        let l = &self.source.layers[i];
                        kernel.tile(key, &l.mask, l.mask_default)
                    }
                };
                (channel, tile)
            })
            .collect();
        (key, tiles)
    }

    fn discard_oversize_preview(&mut self) {
        let e = &mut self.preview.e;
        e.state = self.source.clone();
        e.limit_hit = true;
        e.invalidate();
    }

    pub(super) fn flush(&mut self) {
        if self.dirty.is_empty() {
            return;
        }
        if self.preview.e.limit_hit {
            self.dirty.extend(
                self.field
                    .iter()
                    .enumerate()
                    .filter_map(|(k, field)| field.as_ref().map(|_| k as u32)),
            );
            self.preview.e.limit_hit = false;
        }
        let linked =
            self.source.has_cleanup() || self.source.layers.iter().any(|l| l.extra.has_pigment);
        let previous = linked.then(|| self.preview.e.state.clone());
        let keys: Vec<_> = std::mem::take(&mut self.dirty).into_iter().collect();
        // Do not hold a layer × canvas result array. Even a deep folder
        // needs at most one output tile per channel per job in this batch.
        let batch = (512 / self.targets.channels.len()).clamp(1, 64);
        for group in keys.chunks(batch) {
            let render = |&key: &u32| self.render_tile(key);
            let jobs: Vec<_> = if group.len() >= 4
                && let Some(pool) = crate::parallel::workers()
            {
                pool.install(|| group.par_iter().map(render).collect())
            } else {
                group.iter().map(render).collect()
            };
            let e = &mut self.preview.e;
            for (key, tiles) in jobs {
                for (channel, tile) in tiles {
                    match channel {
                        Channel::Paint(i) => replace(&mut e.state.layers[i].tiles, key, tile),
                        Channel::Mask(i) => replace(&mut e.state.layers[i].mask, key, tile),
                    }
                }
                e.dirty.insert(key);
            }
            if e.state.total_tiles() > self.tile_limit {
                self.discard_oversize_preview();
                return;
            }
        }
        if let Some(previous) = previous {
            let e = &mut self.preview.e;
            // Mirror Engine::edit for dependent layers, preserving the
            // original pen samples, links and masks on unrelated layers.
            let mut dirty = BTreeSet::new();
            e.refresh_cleanup(&previous, &mut dirty);
            crate::glaze::refresh(&mut e.state, &previous, &mut dirty);
            e.dirty.extend(dirty);
            if e.state.total_tiles() > self.tile_limit {
                self.discard_oversize_preview();
            }
        }
    }
}
