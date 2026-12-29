//! One byte per canvas pixel, allocated only for an explicit fill. Palette
//! indices include an actual transparent colour distinct from untouched space.
use super::*;
use std::collections::VecDeque;
const OPEN: u8 = 0;
const OUTSIDE: u8 = 252;
const GAP: u8 = 253;
const DIVIDER: u8 = 254;
const INK: u8 = 255;
const THRESHOLD: u8 = 96;

pub(super) struct Regions {
    w: usize,
    h: usize,
    map: Vec<u8>,
    colors: Vec<Rgba>,
    fringe: usize,
    bounds: [usize; 4],
}

impl Regions {
    pub fn new(p: &Page, source: usize, flat: usize, data: &FlatData) -> Self {
        let mut out = Self {
            w: p.w,
            h: p.h,
            map: vec![OPEN; p.w * p.h],
            colors: vec![[0; 4]],
            fringe: data.fringe as usize,
            bounds: [p.w, p.h, 0, 0],
        };
        let cols = p.cols();
        // A direct cleanup reference keeps its own rendition even when
        // hidden. Its mask already modulates the cleanup strength. Only
        // the underlying paint mask still needs to be applied.
        let ink = p.visible_ink(source);
        let line = &p.layers[p.cleanup_block(source).0];
        for (&k, tile) in ink.iter() {
            let mask = (line.info.mask && line.mask_enabled).then(|| line.mask.get(&k));
            out.read_tile(k, cols, |j| {
                let alpha = tile[j * 4 + 3];
                let coverage =
                    mask.map_or(alpha, |m| mul(alpha, m.map_or(line.mask_default, |v| v[j])));
                (coverage >= THRESHOLD).then_some(INK)
            });
        }
        for (&k, tile) in p.layers[flat].divider.iter() {
            out.read_tile(k, cols, |j| (tile[j] >= THRESHOLD).then_some(DIVIDER));
        }
        if data.gap > 0 {
            // Only an ink or divider pixel can be an endpoint. Connections
            // may still cross tile boundaries in the shared temporary map.
            for &key in ink.keys().chain(
                p.layers[flat]
                    .divider
                    .keys()
                    .filter(|k| !ink.contains_key(k)),
            ) {
                out.close_gaps(
                    data.gap as usize,
                    key as usize % cols * SIDE,
                    key as usize / cols * SIDE,
                )
            }
        }
        out
    }
    fn read_tile(&mut self, k: u32, cols: usize, f: impl Fn(usize) -> Option<u8>) {
        let x = k as usize % cols * SIDE;
        let y = k as usize / cols * SIDE;
        for row in 0..(self.h - y).min(SIDE) {
            for col in 0..(self.w - x).min(SIDE) {
                if let Some(v) = f(row * SIDE + col) {
                    self.map[(y + row) * self.w + x + col] = v
                }
            }
        }
    }

    // Bridge aligned endpoints, never the space between two parallel strokes.
    // A bridge itself cannot seed further closures.
    fn close_gaps(&mut self, gap: usize, x0: usize, y0: usize) {
        let (w, h) = (self.w, self.h);
        let ink = |v| v >= DIVIDER;
        for y in y0.max(1)..h.saturating_sub(1).min(y0 + SIDE) {
            for x in x0.max(1)..w.saturating_sub(1).min(x0 + SIDE) {
                let a = y * w + x;
                if !ink(self.map[a]) {
                    continue;
                }
                for (dx, dy) in [(1isize, 0isize), (0, 1), (1, 1), (-1, 1)] {
                    let step = (dy * w as isize + dx) as usize;
                    let side = (dx * w as isize - dy).unsigned_abs();
                    if ink(self.map[a + step])
                        || !ink(self.map[a - step])
                        || (ink(self.map[a - side]) && ink(self.map[a + side]))
                    {
                        continue;
                    }
                    for d in 2..=gap + 1 {
                        let u = x as isize + dx * d as isize;
                        let v = y as isize + dy * d as isize;
                        if u < 1 || u >= w as isize - 1 || v >= h as isize - 1 {
                            break;
                        }
                        let b = a + d * step;
                        if !ink(self.map[b]) {
                            continue;
                        }
                        if ink(self.map[b + step])
                            && !(ink(self.map[b - side]) && ink(self.map[b + side]))
                        {
                            for j in 1..d {
                                self.map[a + j * step] = GAP
                            }
                        }
                        break;
                    }
                }
            }
        }
    }
    fn add(&mut self, c: Rgba) -> u8 {
        self.colors.push(if c[3] == 0 { [0; 4] } else { c });
        (self.colors.len() - 1) as u8
    }
    fn touch(&mut self, left: usize, right: usize, row: usize) {
        self.bounds[0] = self.bounds[0].min(left);
        self.bounds[1] = self.bounds[1].min(row);
        self.bounds[2] = self.bounds[2].max(right);
        self.bounds[3] = self.bounds[3].max(row + 1);
    }
    // Fill each intersected span once. Only explicit clicks or paths that
    // start on the background should recolour the surrounding paper.
    fn flood(&mut self, at: usize, value: u8) {
        if self.map[at] != OPEN {
            return;
        }
        let mut todo = vec![at];
        while let Some(i) = todo.pop() {
            if self.map[i] != OPEN {
                continue;
            }
            let start = i / self.w * self.w;
            let end = start + self.w;
            let mut left = i;
            let mut right = i + 1;
            while left > start && self.map[left - 1] == OPEN {
                left -= 1
            }
            while right < end && self.map[right] == OPEN {
                right += 1
            }
            self.map[left..right].fill(value);
            if value != OUTSIDE {
                self.touch(left - start, right - start, i / self.w);
            }
            for pos in [left.wrapping_sub(self.w), left + self.w] {
                if pos >= self.map.len() {
                    continue;
                }
                let mut inside = false;
                for (j, &label) in self.map[pos..pos + right - left].iter().enumerate() {
                    let open = label == OPEN;
                    if open && !inside {
                        todo.push(pos + j)
                    }
                    inside = open;
                }
            }
        }
    }
    // Interpolate coalesced pen packets. Limit total sample work for
    // excessively long imported paths and never wrap across a row boundary.
    fn samples(
        w: usize,
        h: usize,
        path: &[[f32; 2]],
        budget: &mut usize,
        mut f: impl FnMut(usize),
    ) -> bool {
        let Some(mut prev) = path.first().copied() else {
            return false;
        };
        let mut last = usize::MAX;
        for &[x, y] in path {
            let steps = (x - prev[0]).abs().max((y - prev[1]).abs()).ceil().max(1.) as usize;
            if steps > *budget {
                return false;
            }
            *budget -= steps;
            for s in 1..=steps {
                let t = s as f32 / steps as f32;
                let u = prev[0] + (x - prev[0]) * t;
                let v = prev[1] + (y - prev[1]) * t;
                if u < 0. || v < 0. || u >= w as f32 || v >= h as f32 {
                    continue;
                }
                let j = v as usize * w + u as usize;
                if j != last {
                    f(j);
                    last = j
                }
            }
            prev = [x, y];
        }
        true
    }
    pub fn drag(&mut self, path: &[[f32; 2]], color: Rgba) -> bool {
        let c = self.add(color);
        let mut check_background = true;
        let mut found = false;
        let mut budget = 16_000_000;
        let valid = Self::samples(self.w, self.h, path, &mut budget, |j| {
            if self.map[j] == OPEN && found && check_background {
                // Test the background only when crossing into a second
                // region. A single click never has to flood the outer page.
                if self.map[0] == OPEN {
                    self.flood(0, OUTSIDE);
                    if self.map[self.map.len() - 1] != OUTSIDE {
                        for v in &mut self.map {
                            if *v == OUTSIDE {
                                *v = OPEN
                            }
                        }
                    }
                }
                check_background = false;
            }
            if self.map[j] == OPEN {
                self.flood(j, c)
            }
            found |= self.map[j] == c;
        });
        valid && found
    }
    pub fn enclose(&mut self, area: &Selection, color: Rgba) -> bool {
        let c = self.add(color);
        self.bounds = area.bounds();
        // Discard components connected to the outside of the user's loop.
        // This excludes paper and partly intersected cells in one gesture.
        for (x, y, _) in area.pixels(self.w, self.h) {
            let i = y * self.w + x;
            if self.map[i] != OPEN {
                continue;
            }
            if x == 0
                || y == 0
                || x + 1 == self.w
                || y + 1 == self.h
                || [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]
                    .iter()
                    .any(|&(u, v)| area.sample(u, v) == 0 && self.map[v * self.w + u] == OPEN)
            {
                self.flood(i, OUTSIDE)
            }
        }
        let mut any = false;
        for (x, y, _) in area.pixels(self.w, self.h) {
            let v = &mut self.map[y * self.w + x];
            if *v == OPEN {
                *v = c;
                any = true;
            }
        }
        any
    }

    // Simultaneous wavefronts let several colours and deliberate holes share
    // a large region. A wall always stops propagation, even in the same tile.
    pub fn hints(&mut self, hints: &[Arc<FlatHint>]) -> bool {
        let mut queue = VecDeque::new();
        let mut budget = 16_000_000;
        for h in hints.iter().rev() {
            let c = self.add(h.color);
            if !Self::samples(self.w, self.h, &h.path, &mut budget, |j| {
                if self.map[j] == OPEN {
                    self.map[j] = c;
                    queue.push_back(j as u32)
                }
            }) {
                return false;
            }
        }
        if queue.is_empty() {
            return false;
        }
        let len = self.map.len();
        while let Some(index) = queue.pop_front() {
            let i = index as usize;
            let x = i % self.w;
            self.touch(x, x + 1, i / self.w);
            let c = self.map[i];
            let mut offer = |j: usize| {
                if self.map[j] == OPEN {
                    self.map[j] = c;
                    queue.push_back(j as u32)
                }
            };
            if x > 0 {
                offer(i - 1)
            }
            if x + 1 < self.w {
                offer(i + 1)
            }
            if i >= self.w {
                offer(i - self.w)
            }
            if i + self.w < len {
                offer(i + self.w)
            }
        }
        true
    }

    fn owner(&self, x: usize, y: usize) -> u8 {
        let v = self.map[y * self.w + x];
        if v < OUTSIDE {
            return v;
        }
        let radius = match v {
            INK => self.fringe,
            DIVIDER => SIDE,
            GAP => 1,
            _ => return OPEN,
        };
        // Underpaint only the barrier. Never dilate into a neighbouring
        // unpainted sliver. Divider centres take the nearest side's colour.
        for d in 1..=radius {
            let mut open = false;
            for (u, v) in [
                (x.wrapping_sub(d), y),
                (x, y.wrapping_sub(d)),
                (x + d, y),
                (x, y + d),
            ] {
                if u >= self.w || v >= self.h {
                    continue;
                }
                let k = self.map[v * self.w + u];
                if k > OUTSIDE {
                    continue;
                }
                if k != OPEN && k != OUTSIDE {
                    return k;
                }
                open = true
            }
            if open {
                break;
            }
        }
        OPEN
    }
    pub fn write(&self, layer: &mut Layer, selection: Option<&Selection>) -> bool {
        let cols = self.w.div_ceil(SIDE);
        let [left, top, right, bottom] =
            selection.map_or([0, 0, self.w, self.h], Selection::bounds);
        // Revisit only the extent reached by the gesture plus the maximum
        // possible underpaint. Existing unrelated colour tiles are shared.
        let reach = if layer.divider.is_empty() {
            self.fringe.max(1)
        } else {
            SIDE
        };
        let [l, t, r, b] = self.bounds;
        let (left, top, right, bottom) = (
            left.max(l.saturating_sub(reach)),
            top.max(t.saturating_sub(reach)),
            right.min(r + reach),
            bottom.min(b + reach),
        );
        if left >= right || top >= bottom {
            return false;
        }
        let mut changed = false;
        for ty in top / SIDE..=(bottom - 1) / SIDE {
            for tx in left / SIDE..=(right - 1) / SIDE {
                let k = (ty * cols + tx) as u32;
                let old = layer.tiles.get(&k);
                let guard = layer.guard.get(&k);
                let mut output = None;
                for y in top.max(ty * SIDE)..bottom.min((ty + 1) * SIDE) {
                    for x in left.max(tx * SIDE)..right.min((tx + 1) * SIDE) {
                        let j = y % SIDE * SIDE + x % SIDE;
                        if guard.is_some_and(|g| g[j] != 0) {
                            continue;
                        }
                        let c = self.owner(x, y);
                        if c == OPEN {
                            continue;
                        }
                        let from = old.map_or([0; 4], |p| p[j * 4..j * 4 + 4].try_into().unwrap());
                        let mut to = self.colors[c as usize];
                        if layer.alpha_lock {
                            if from[3] == 0 || to[3] == 0 {
                                continue;
                            }
                            to[3] = from[3];
                        }
                        let a = selection.map_or(255, |s| s.sample(x, y));
                        if a == 0 {
                            continue;
                        }
                        if a != 255 {
                            // Feather colour and opacity in premultiplied space.
                            let alpha = mix(from[3], to[3], a);
                            for j in 0..3 {
                                let v = mix(mul(from[j], from[3]), mul(to[j], to[3]), a);
                                to[j] = ((v as u32 * 255) / alpha.max(1) as u32).min(255) as u8;
                            }
                            to[3] = alpha;
                        }
                        if to == from {
                            continue;
                        }
                        let t = output.get_or_insert_with(|| {
                            old.map_or_else(|| vec![0; BYTES], |v| (**v).clone())
                        });
                        t[j * 4..j * 4 + 4].copy_from_slice(&to);
                    }
                }
                if let Some(t) = output {
                    changed = true;
                    if t.iter().all(|&v| v == 0) {
                        layer.tiles.remove(&k);
                    } else {
                        layer.tiles.insert(k, Arc::new(t));
                    }
                }
            }
        }
        changed
    }
}
