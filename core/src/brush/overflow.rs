//! The reference is frozen at pen down. Reveal only tiles the nib visits,
//! never the whole connected component of an unbounded blank background.
use super::*;
use std::collections::VecDeque;
mod margin;

// One bit per pixel, x in the low-to-high bits. Each symmetry arm must
// have its own reachable side, but composition is shared between arms.
type Rows = [u64; SIDE];
type Tiles = BTreeMap<u32, Box<Rows>>;
const _: () = assert!(SIDE == u64::BITS as usize);

pub(crate) struct Fence {
    page: Page,
    start: Sample,
    paper: bool,
    tolerance: u8,
    expand: i8,
    open: Tiles,
    arms: Vec<Arm>,
    allocated: usize,
}

#[derive(Default)]
pub(super) struct Arm {
    visited: BTreeMap<u32, Box<Window>>,
    scaled: Tiles,
    origin: Option<(u32, usize)>,
    last: Option<[usize; 2]>,
}

struct Window {
    exposed: Rows,
    reached: Rows,
}

// Restrict connectivity to the swept neighbourhood. Flooding a complete
// 64px tile would allow a small tip to walk around a distant line ending.
const STEP: usize = 4;

impl Engine {
    pub(crate) fn brush_fence(&self, start: Sample, tolerance:u8, expand:i8) -> Option<Box<Fence>> {
        if tolerance==255 || expand.unsigned_abs()>16 || !start.valid() || start.x<0. || start.y<0.
            || start.x>=self.state.w as f32 || start.y>=self.state.h as f32 {return None;}
        let page = self.brush_reference_page()?;
        let mut gate = Box::new(Fence {
            tolerance, expand,
            page, start, paper: false, open: Tiles::new(), arms: Vec::new(), allocated: 0,
        });
        let (k, i) = at(gate.page.cols(), start.x as usize, start.y as usize);
        gate.decode(k, Some(i));
        (gate.open[&k][i / SIDE] & (1 << (i % SIDE)) != 0).then_some(gate)
    }
}

impl Studio {
    pub fn overflow_title(&self) -> &'static str {
        match self.lang() {
            Lang::Zh => "起筆側防溢",
            Lang::ZhHans => "起笔侧防溢",
            Lang::Ja => "描き始め側に制限",
            Lang::Ko => "시작 영역 고정",
            Lang::En => "Stay on starting side",
        }
    }
    pub fn overflow_warning(&self) -> &'static str {
        match self.lang() {
            Lang::Zh => "起筆側防溢　請標記其他可見線稿為參考圖層，從空白處起筆。",
            Lang::ZhHans => "起笔侧防溢　请将其他可见线稿标记为参考图层，从空白处起笔。",
            Lang::Ja => "別の表示中の線画を参照レイヤーに設定し、線のない場所から描いてください。",
            Lang::Ko => "다른 보이는 선화 레이어를 참조로 지정하고 빈 곳에서 시작하세요.",
            Lang::En => "Mark another visible line layer as reference and start in a blank area.",
        }
    }
}

impl Fence {
    pub(super) fn origin(&self) -> (Sample,u8,i8) { (self.start,self.tolerance,self.expand) }
    fn decode(&mut self, key: u32, initial: Option<usize>) {
        if self.open.contains_key(&key) {
            return;
        }
        let p = &self.page;
        let mut rgba = [0; BYTES];
        p.compose(key, &mut rgba, None, View::DISPLAY);
        let pixels = rgba.as_chunks::<4>().0;
        // A scan with an opaque white background needs a different test
        // from transparent line art. Zero tolerance preserves faint ink.
        let white=|c:Rgba| c[3]==255 && c[..3].iter().all(|&v|v>=255-self.tolerance);
        if let Some(i) = initial {
            self.paper = white(pixels[i]);
        }
        let width = SIDE.min(p.w - (key as usize % p.cols()) * SIDE);
        let height = SIDE.min(p.h - (key as usize / p.cols()) * SIDE);
        let mut rows = Box::new([0; SIDE]);
        for (dst, src) in rows.iter_mut().take(height).zip(pixels.chunks_exact(SIDE)) {
            for (x, pixel) in src[..width].iter().enumerate() {
                let blank = if self.paper { white(*pixel) } else { pixel[3] <= self.tolerance };
                if blank {
                    *dst |= 1 << x;
                }
            }
        }
        self.open.insert(key, rows);
    }

    fn touch(&mut self, arm: usize, key: u32, bounds: [usize; 4]) -> bool {
        // Bound all copies together. Exhaustion cancels the stroke through
        // the regular tile-limit path, never by turning the fence off.
        if !self.arms[arm].visited.contains_key(&key) {
            if self.allocated == MAX_TILES {
                return false;
            }
            self.allocated += 1;
            self.decode(key, None);
            self.arms[arm].visited.insert(key, Box::new(Window {
                exposed: [0; SIDE], reached: [0; SIDE],
            }));
        }
        let cols = self.page.cols();
        let [x0, y0, x1, y1] = bounds;
        let x = key as usize % cols * SIDE;
        let y = key as usize / cols * SIDE;
        let mask = (u64::MAX << x0.saturating_sub(x)) & (u64::MAX >> (x + SIDE).saturating_sub(x1));
        let mut changed = false;
        let lane = &mut self.arms[arm];
        let window = lane.visited.get_mut(&key).unwrap();
        let open = &self.open[&key];
        for j in y0.saturating_sub(y)..(y1 - y).min(SIDE) {
            let add = mask & open[j] & !window.exposed[j];
            changed |= add != 0;
            window.exposed[j] |= add;
        }
        if changed {
            lane.connect(key, cols as u32);
        }
        true
    }

    pub(super) fn prepare(
        &mut self, arm: usize, copy: Option<SymmetryTransform>, p: Sample, bounds: [usize; 4],
    ) -> bool {
        let [x0, y0, x1, y1] = bounds;
        let cols = self.page.cols();
        let cell = |x: usize, y: usize| (y * cols + x) as u32;
        let block = |x: usize, y: usize| [x * STEP, y * STEP, (x + 1) * STEP, (y + 1) * STEP];
        let key = |x: usize, y: usize| cell(x * STEP / SIDE, y * STEP / SIDE);
        if self.arms.len() <= arm {
            self.arms.resize_with(arm + 1, Arm::default);
        }
        if self.arms[arm].origin.is_none() {
            let s = copy.map_or(self.start, |m| m.position(self.start));
            if s.x < 0. || s.y < 0. || s.x >= self.page.w as f32 || s.y >= self.page.h as f32 {
                // An arm whose pen-down is off paper has no starting side.
                return true;
            }
            let (x, y) = (s.x as usize, s.y as usize);
            let origin = at(cols, x, y);
            self.arms[arm].origin = Some(origin);
            self.arms[arm].last = Some([x / STEP, y / STEP]);
            if !self.touch(arm, origin.0, block(x / STEP, y / STEP)) {
                return false;
            }
        }
        let target = [
            (p.x as usize).clamp(x0, x1 - 1) / STEP,
            (p.y as usize).clamp(y0, y1 - 1) / STEP,
        ];
        // Wide spacing and scattered particles can skip tiles. Walk a thin
        // four-connected path between centres instead of allocating their
        // enclosing rectangle or treating a disconnected dab as a new seed.
        let [sx, sy] = self.arms[arm].last.replace(target).unwrap();
        let [tx, ty] = target;
        let steps = sx.abs_diff(tx).max(sy.abs_diff(ty));
        let (mut x, mut y) = (sx, sy);
        for n in 1..=steps {
            let lerp = |a, b| (a * (steps - n) + b * n + steps / 2) / steps;
            let (nx, ny) = (lerp(sx, tx), lerp(sy, ty));
            if nx != x && !self.touch(arm, key(nx, y), block(nx, y)) {
                return false;
            }
            if ny != y && !self.touch(arm, key(nx, ny), block(nx, ny)) {
                return false;
            }
            (x, y) = (nx, ny);
        }
        let footprint = [
            x0 / STEP * STEP, y0 / STEP * STEP, x1.next_multiple_of(STEP), y1.next_multiple_of(STEP),
        ];
        for y in y0 / SIDE..=(y1 - 1) / SIDE {
            for x in x0 / SIDE..=(x1 - 1) / SIDE {
                if !self.touch(arm, cell(x, y), footprint) {
                    return false;
                }
            }
        }
        if self.expand != 0 {
            for y in y0 / SIDE..=(y1 - 1) / SIDE {
                for x in x0 / SIDE..=(x1 - 1) / SIDE {
                    self.margin(arm,cell(x,y));
                }
            }
        }
        true
    }
    pub(super) fn arm(&self, i: usize) -> &Arm { &self.arms[i] }
}

impl Arm {
    pub(super) fn tile(&self, key: u32) -> Option<&Rows> {
        self.scaled.get(&key).map(Box::as_ref).or_else(|| self.reachable(key))
    }
    fn reachable(&self, key:u32) -> Option<&Rows> {
        self.visited.get(&key).map(|tile| &tile.reached)
    }
    pub(super) fn allows(&self, cols: usize, x: usize, y: usize) -> bool {
        let (key, i) = at(cols, x, y);
        self.tile(key).is_some_and(|rows| rows[i / SIDE] & (1 << (i % SIDE)) != 0)
    }

    // A large unobstructed nib can still use the parallel round-dab path.
    pub(super) fn covers(&self, cols: usize, [x0, y0, x1, y1]: [usize; 4]) -> bool {
        for ty in y0 / SIDE..=(y1 - 1) / SIDE {
            let top = y0.saturating_sub(ty * SIDE);
            let bottom = (y1 - ty * SIDE).min(SIDE);
            for tx in x0 / SIDE..=(x1 - 1) / SIDE {
                let Some(rows) = self.tile((ty * cols + tx) as u32) else { return false };
                let left = x0.saturating_sub(tx * SIDE);
                let right = (x1 - tx * SIDE).min(SIDE);
                let mask = (u64::MAX << left) & (u64::MAX >> (SIDE - right));
                if rows[top..bottom].iter().any(|&bits| bits & mask != mask) {
                    return false;
                }
            }
        }
        true
    }

    // Growing the visited area can join two previously separate portions
    // of a tile. Propagate newly reachable edge bits across tile seams.
    fn connect(&mut self, first: u32, cols: u32) {
        let mut queue = VecDeque::from([first]);
        while let Some(k) = queue.pop_front() {
            let here = &self.visited[&k].exposed;
            let old = &self.visited[&k].reached;
            if old.iter().all(|&row| row == u64::MAX) {
                continue;
            }
            let mut bits = *old;
            if let Some((key, i)) = self.origin && k == key {
                bits[i / SIDE] |= 1 << (i % SIDE);
            }
            let left = (k % cols != 0).then(|| k - 1);
            let right = ((k + 1) % cols != 0).then_some(k + 1);
            let up = k.checked_sub(cols);
            let down = Some(k + cols);
            if let Some(v) = up.and_then(|key| self.reachable(key)) {
                bits[0] |= v[SIDE - 1];
            }
            if let Some(v) = self.reachable(k + cols) {
                bits[SIDE - 1] |= v[0];
            }
            if let Some(v) = left.and_then(|key| self.reachable(key)) {
                for y in 0..SIDE { bits[y] |= v[y] >> 63; }
            }
            if let Some(v) = right.and_then(|key| self.reachable(key)) {
                for y in 0..SIDE { bits[y] |= v[y] << 63; }
            }
            let mut work = 0u64;
            for y in 0..SIDE {
                bits[y] &= here[y];
                if bits[y] != old[y] || (k == first && bits[y] != 0) { work |= 1 << y; }
            }
            if work == 0 { continue; }
            while work != 0 {
                let y = work.trailing_zeros() as usize;
                work &= work - 1;
                let mut row = bits[y];
                if here[y] == u64::MAX {
                    row = u64::MAX;
                } else {
                    loop {
                        let next = (row | (row << 1) | (row >> 1)) & here[y];
                        if next == row { break; }
                        row = next;
                    }
                }
                bits[y] = row;
                for j in [y.wrapping_sub(1), y + 1] {
                    if j < SIDE && row & here[j] & !bits[j] != 0 {
                        bits[j] |= row & here[j];
                        work |= 1 << j;
                    }
                }
            }
            if bits == *old { continue; }
            for key in [left, right, up, down].into_iter().flatten() {
                if self.visited.contains_key(&key) { queue.push_back(key); }
            }
            self.invalidate_margin(k,cols);
            self.visited.get_mut(&k).unwrap().reached = bits;
        }
    }
}
