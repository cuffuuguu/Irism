//! Restore low-pressure strokes from their support in the reference. No
//! sample with zero coverage can be promoted, and a weak wash is not a wall.
use super::*;

pub(super) const MIN_PRESSURE: u8 = 32;
pub(super) const CANDIDATE: u8 = 249;
const SUPPORTED: u8 = 248;
const _: () = assert!(MAX_HINTS < SUPPORTED as usize);

// A five-station axis with one pixel of transverse tolerance follows
// diagonal stair steps. Both transverse probes must see open paper.
// The read-only predicate ignores the distinction between possible and
// accepted samples, so results do not depend on tile or pixel order.
fn line_axis(map: &[u8], w: usize, h: usize, x: usize, y: usize) -> Option<[usize; 2]> {
    let (x, y) = (x as isize, y as isize);
    let exists = |x: isize, y: isize| (x as usize) < w && (y as usize) < h;
    let ink = |x: isize, y: isize| exists(x, y) && map[y as usize * w + x as usize] != OPEN;
    for (dx, dy) in [(1isize, 0isize), (0, 1), (1, 1), (-1, 1)] {
        // Look for paper *before* reaching the next strand. Testing only
        // distance three loses two parallel strands three pixels apart,
        // and rejects a line with one clear pixel before the canvas edge.
        // Off-canvas space is never evidence of paper.
        let paper = |sign: isize| {
            (1..=3).any(|d| {
                let (u, v) = (x + sign * dy * d, y - sign * dx * d);
                exists(u, v) && !ink(u, v)
            })
        };
        if !paper(-1) || !paper(1) {
            continue;
        }
        let run = |step: isize| {
            let (u, v) = (x + dx * step, y + dy * step);
            [(u, v), (u + dy, v - dx), (u - dy, v + dx)]
                .into_iter()
                .find(|&(a, b)| ink(a, b))
                .map(|(a, b)| b as usize * w + a as usize)
        };
        if run(-1).is_none() || run(1).is_none() {
            continue;
        }
        // At a canvas edge a stroke may end flush against the border.
        // Its end sample is recovered by the one-pixel extension below.
        let endpoint = |s| {
            run(s).or_else(|| {
                (!exists(x + dx * s, y + dy * s)).then_some(y as usize * w + x as usize)
            })
        };
        if let (Some(first), Some(last)) = (endpoint(-2), endpoint(2)) {
            return Some([first, last]);
        }
    }
    None
}

impl Regions {
    pub(super) fn recover_hairlines(&mut self, tiles: &[u32], cols: usize) {
        // No additional full-size plane. Visit only tiles containing faint
        // ink. A single step of hysteresis retains the taper at a junction,
        // without recursively growing into a wash.
        for &key in tiles {
            let x0 = key as usize % cols * SIDE;
            let y0 = key as usize / cols * SIDE;
            for y in y0..(y0 + SIDE).min(self.h) {
                for x in x0..(x0 + SIDE).min(self.w) {
                    let i = y * self.w + x;
                    if !matches!(self.map[i], CANDIDATE | SUPPORTED) {
                        continue;
                    }
                    let Some(ends) = line_axis(&self.map, self.w, self.h, x, y) else {
                        continue;
                    };
                    // Count both observed end samples, or a real three-pixel
                    // break would look five pixels wide to the bridge pass.
                    for j in ends {
                        if self.map[j] == CANDIDATE {
                            self.map[j] = SUPPORTED;
                        }
                    }
                    for row in y.saturating_sub(1)..=(y + 1).min(self.h - 1) {
                        let first = row * self.w + x.saturating_sub(1);
                        let last = row * self.w + (x + 1).min(self.w - 1);
                        for n in &mut self.map[first..=last] {
                            if *n == CANDIDATE {
                                *n = SUPPORTED;
                            }
                        }
                    }
                }
            }
        }
        for &key in tiles {
            let x0 = key as usize % cols * SIDE;
            let y0 = key as usize / cols * SIDE;
            for y in y0..(y0 + SIDE).min(self.h) {
                let first = y * self.w + x0;
                let last = y * self.w + (x0 + SIDE).min(self.w);
                for cell in &mut self.map[first..last] {
                    match *cell {
                        CANDIDATE => *cell = OPEN,
                        SUPPORTED => *cell = INK,
                        _ => {}
                    }
                }
            }
        }
    }
}
