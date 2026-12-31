//! Temporary topology for one fill. Synthetic bridges separate the flood
//! regions, then share their coverage with the adjacent paint. Real ink and
//! divider pixels never enter that second wavefront.
use super::*;

const DIR: [(i32, i32); 8] = [
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];
const QUEUED: u8 = 251;
const _: () = assert!(MAX_HINTS < RETAIN as usize);

fn neighbours(i: usize, w: usize) -> [usize; 4] {
    [i - 1, i + 1, i - w, i + w]
}

impl Regions {
    // A line that almost reaches the canvas edge has no opposing endpoint.
    // Extend only a free, straight tip backed by three real samples. Collect
    // first so a virtual seal can never supply evidence for a second seal.
    pub(super) fn seal_canvas_edges(&mut self) {
        if self.w < 3 || self.h < 3 {
            return;
        }
        let mut seals = Vec::new();
        let mut probe = |start: usize, step: isize, across: usize, depth: usize| {
            let at = |d: usize| start.wrapping_add_signed(step * d as isize);
            for d in 0..=self.gap.min(depth - 3) {
                let tip = at(d);
                if self.map[tip] == OPEN {
                    continue;
                }
                if d > 0
                    && self.map[tip] >= DIVIDER
                    && self.map[at(d + 1)] >= DIVIDER
                    && self.map[at(d + 2)] >= DIVIDER
                    && self.map[tip - across] < DIVIDER
                    && self.map[tip + across] < DIVIDER
                    // A diagonal neighbour toward the edge means a continuous
                    // stair-stepped contour, not a free tip. Extending every
                    // step would close the slit between two parallel lines.
                    && self.map[at(d - 1) - across] == OPEN
                    && self.map[at(d - 1) + across] == OPEN
                {
                    seals.push((start, step, d));
                }
                break;
            }
        };
        let stride = self.w as isize;
        for x in 1..self.w - 1 {
            probe(x, stride, 1, self.h);
            probe((self.h - 1) * self.w + x, -stride, 1, self.h);
        }
        for y in 1..self.h - 1 {
            probe(y * self.w, 1, self.w, self.w);
            probe((y + 1) * self.w - 1, -1, self.w, self.w);
        }
        for (start, step, len) in seals {
            // A one-pixel temporary divider can inherit adjacent paint at the
            // perimeter. Interior GAP traversal requires four neighbours.
            for d in 0..len {
                let cell = &mut self.map[start.wrapping_add_signed(step * d as isize)];
                if *cell == OPEN {
                    *cell = DIVIDER;
                }
            }
        }
    }

    pub(super) fn close_gaps(&mut self, gap: usize, x0: usize, y0: usize) {
        if self.w < 3 || self.h < 3 {
            return;
        }
        let w = self.w;
        let step = DIR.map(|(x, y)| (x + y * w as i32) as isize);
        for y in y0.max(1)..(self.h - 1).min(y0 + SIDE) {
            for x in x0.max(1)..(w - 1).min(x0 + SIDE) {
                let a = y * w + x;
                if self.map[a] < DIVIDER {
                    continue;
                }
                let has =
                    |i: usize, d: usize| self.map[i.wrapping_add_signed(step[d % 8])] >= DIVIDER;
                // Reject interiors and straight runs. In particular a pair
                // of close parallel strokes isn't a set of opposing tips.
                if (has(a, 0) && has(a, 4)) || (has(a, 2) && has(a, 6)) {
                    continue;
                }
                let tip = |i: usize, d: usize| {
                    !has(i, d)
                        && !has(i, d + 7)
                        && !has(i, d + 1)
                        && !(has(i, d + 2) && has(i, d + 6))
                };
                let mut best = None;
                let mut cost = i32::MAX;
                for (k, (dx, dy)) in DIR.into_iter().enumerate() {
                    if !has(a, k + 4) || !tip(a, k) {
                        continue;
                    }
                    // Constant angular fan; work is linear in gap even at
                    // large settings. Never inspect a square around a pixel.
                    for tilt in [0i32, 1, -1, 2, -2, 3, -3] {
                        let vx = dx * 7 - dy * tilt;
                        let vy = dy * 7 + dx * tilt;
                        let div = vx.abs().max(vy.abs());
                        for t in 2..=gap as i32 + 1 {
                            let u = (vx * t + div / 2).div_euclid(div);
                            let v = (vy * t + div / 2).div_euclid(div);
                            let d2 = u * u + v * v;
                            // One pixel of allowance for rasterised end
                            // caps, not a full diagonal's extra reach.
                            if d2 > (gap as i32 + 2).pow(2) - 1 || d2 > cost {
                                break;
                            }
                            let bx = x as i32 + u;
                            let by = y as i32 + v;
                            if bx < 1 || by < 1 || bx >= w as i32 - 1 || by >= self.h as i32 - 1 {
                                break;
                            }
                            let b = by as usize * w + bx as usize;
                            if self.map[b] < DIVIDER {
                                continue;
                            }
                            // The first obstruction ends the ray even if
                            // it's not a plausible match. Don't skip a line.
                            let facing = has(b, k)
                                && !(has(b, k + 2) && has(b, k + 6))
                                && (tilt == 0 || tip(b, k + 4));
                            let junction = tilt == 0
                                && !has(a, k + 2)
                                && !has(a, k + 6)
                                && has(b, k + 2)
                                && has(b, k + 6);
                            let score = d2 + tilt.abs() * 2;
                            if (facing || junction) && score < cost {
                                cost = score;
                                best = Some((vx, vy, div, t));
                            }
                            break;
                        }
                    }
                }
                if let Some((vx, vy, div, t)) = best {
                    self.bridged = true;
                    for j in 1..t {
                        let u = (vx * j + div / 2).div_euclid(div);
                        let v = (vy * j + div / 2).div_euclid(div);
                        let b = a.wrapping_add_signed((u + v * w as i32) as isize);
                        if self.map[b] == OPEN {
                            self.map[b] = GAP;
                        }
                    }
                }
            }
        }
    }

    // A cluster of bridges can cut out a tiny wedge at a corner. Only
    // reconsider small components with a substantial *synthetic* boundary.
    // Mark all examined pixels immediately, even when aborting a large
    // component, so no pixel is enumerated repeatedly for nearby tips.
    fn pocket(&mut self, seed: usize, work: &mut Vec<usize>) {
        let max_span = self.gap * 2 + 1;
        // The two sides of an acute corner can enclose an almost complete
        // diamond two gap widths across. Allow for rasterised returns.
        let cap = (3 * self.gap * self.gap).max(3);
        let mut xmin = seed % self.w;
        let mut xmax = xmin;
        let mut ymin = seed / self.w;
        let mut ymax = ymin;
        let mut rim = 0;
        let mut synthetic = 0;
        work.clear();
        work.push(seed);
        self.map[seed] = OUTSIDE;
        let mut j = 0;
        while j < work.len() {
            let i = work[j];
            j += 1;
            let (x, y) = (i % self.w, i / self.w);
            if x == 0 || y == 0 || x + 1 == self.w || y + 1 == self.h {
                return;
            }
            xmin = xmin.min(x);
            xmax = xmax.max(x);
            ymin = ymin.min(y);
            ymax = ymax.max(y);
            if xmax - xmin >= max_span || ymax - ymin >= max_span {
                return;
            }
            for n in neighbours(i, self.w) {
                match self.map[n] {
                    OPEN => {
                        self.map[n] = OUTSIDE;
                        work.push(n);
                        if work.len() > cap {
                            return;
                        }
                    }
                    OUTSIDE => {}
                    GAP => {
                        synthetic += 1;
                        rim += 1;
                    }
                    _ => rim += 1,
                }
            }
        }
        if synthetic == 0 || (work.len() > 4 && (synthetic < 2 || synthetic * 5 < rim)) {
            return;
        }
        // A previous aborted search may border this one. That is an open
        // channel, never a pocket. Temporarily distinguish our own visits.
        for &i in work.iter() {
            self.map[i] = QUEUED;
        }
        let open = work.iter().any(|&i| {
            neighbours(i, self.w)
                .iter()
                .any(|&n| self.map[n] == OUTSIDE)
        });
        for &i in work.iter() {
            self.map[i] = if open { OUTSIDE } else { GAP };
        }
    }

    pub(super) fn resolve_bridges(&mut self, layer: &Layer) {
        if self.w < 3 || self.h < 3 {
            return;
        }
        let [l, t, r, b] = self.bounds;
        let reach = 2 * self.gap + 2;
        let x0 = l.saturating_sub(reach).max(1);
        let x1 = (r + reach).min(self.w - 1);
        let y0 = t.saturating_sub(reach).max(1);
        let y1 = (b + reach).min(self.h - 1);
        let mut work = Vec::new();
        for y in y0..y1 {
            for i in y * self.w + x0..y * self.w + x1 {
                if self.map[i] != GAP {
                    continue;
                }
                for n in neighbours(i, self.w) {
                    if self.map[n] == OPEN {
                        self.pocket(n, &mut work);
                    }
                }
            }
        }
        let cols = self.w.div_ceil(SIDE);
        let mut queue = VecDeque::new();
        // Competing fronts from painted and unpainted regions divide a
        // thick bridge. Only the painted side receives coverage.
        for y in y0..y1 {
            for i in y * self.w + x0..y * self.w + x1 {
                if self.map[i] != GAP {
                    continue;
                }
                let mut border = false;
                for n in neighbours(i, self.w) {
                    let label = self.map[n];
                    if label == OPEN || label == OUTSIDE {
                        border = true;
                    } else if label < RETAIN {
                        self.map[i] = QUEUED;
                        queue.push_back((i as u32, n as u32));
                        break;
                    }
                }
                if self.map[i] == GAP && border {
                    self.map[i] = QUEUED;
                    queue.push_back((i as u32, u32::MAX));
                }
            }
        }
        let w = self.w;
        let at = |i: usize| layer.tiles.read(cols, i % w, i / w, 0);
        for _ in 0..reach {
            if queue.is_empty() {
                break;
            }
            for _ in 0..queue.len() {
                let (i, parent) = queue.pop_front().unwrap();
                let i = i as usize;
                let x = i % self.w;
                let y = i / self.w;
                let label = if parent == u32::MAX {
                    OUTSIDE
                } else {
                    let old = at(i);
                    if (old[3] != 0
                        && !self.owned_by(&layer.tiles, &layer.guard, i, parent as usize, old))
                        || layer.guard.read(cols, x, y, 0)[0] != 0
                    {
                        RETAIN
                    } else {
                        self.map[parent as usize]
                    }
                };
                self.map[i] = label;
                if label == RETAIN {
                    continue;
                }
                if label < RETAIN {
                    self.touch(x, x + 1, y);
                }
                for n in neighbours(i, self.w) {
                    if self.map[n] == GAP {
                        self.map[n] = QUEUED;
                        queue.push_back((
                            n as u32,
                            if label == OUTSIDE { u32::MAX } else { i as u32 },
                        ));
                    }
                }
            }
        }
        for (i, _) in queue {
            self.map[i as usize] = OUTSIDE;
        }
    }
}
