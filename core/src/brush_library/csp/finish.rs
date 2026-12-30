//! Brush post-processing operates in document arc length. A stylus packet
//! remains a packet: changing the path never changes its pressure or tilt.
use super::*;

const SIZE: u32 = 1001;
const OPACITY: u32 = 112;

fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl Taper {
    fn active(&self) -> bool {
        (self.start.unwrap_or_default() > 0. || self.end.unwrap_or_default() > 0.)
            && self
                .targets
                .iter()
                .any(|&(id, n)| matches!(id, SIZE | OPACITY) && n < 100)
    }

    fn envelope(&self, distance: f32, total: f32) -> [f32; 2] {
        let extent = |len: Option<f32>| {
            let len = len.unwrap_or(0.);
            if self.by_ratio {
                total * (len / 100.)
            } else {
                len
            }
        };
        let mut start = extent(self.start);
        let mut end = extent(self.end);
        // On a short stroke the two ramps meet at full strength, retaining
        // the relative in/out lengths. A near-tap keeps its original mark.
        if start + end > total {
            let fraction = f64::from(start) / (f64::from(start) + f64::from(end));
            start = (f64::from(total) * fraction) as f32;
            end = total - start;
        }
        let position = distance.clamp(0., total);
        let ramp = if position < start {
            smoothstep(position / start)
        } else if total - position < end {
            smoothstep((total - position) / end)
        } else {
            return [1.; 2];
        };
        let fade = (1. - ramp) * smoothstep((total - 1.) * 0.5);
        let mut out = [1.; 2];
        for &(id, floor) in &self.targets {
            let channel = match id {
                SIZE => 0,
                OPACITY => 1,
                _ => continue,
            };
            out[channel] = 1. - fade * (1. - floor as f32 / 100.);
        }
        out
    }
}

impl ImportedBrush {
    /// Speed is in document pixels per millisecond. The two responses
    /// approximate fast-stroke reduction and slow-stroke reinforcement.
    pub(crate) fn csp_stabilizer(&self, level: f32, speed: f32) -> f32 {
        if !speed.is_finite() || speed < 0. || level <= 0. {
            return level;
        }
        let Some(mode) = self
            .mapping
            .csp
            .as_ref()
            .and_then(|m| m.speed_stabilization)
        else {
            return level;
        };
        let fast = smoothstep((speed - 0.05) / 1.55);
        match mode {
            0 => level * (1. - 0.65 * fast),
            1 => level + level * (1. - level) * 0.8 * (1. - fast),
            _ => level,
        }
        .clamp(0., 1.)
    }

    /// Independent size and opacity multipliers. Evaluate at the actual
    /// stamp distance on the corrected path, after the pressure response.
    pub(crate) fn csp_envelope(&self, distance: f32, total: f32) -> [f32; 2] {
        if total <= 1. || !total.is_finite() || !distance.is_finite() {
            return [1.; 2];
        }
        self.mapping
            .csp
            .as_ref()
            .and_then(|m| m.taper.as_ref())
            .map_or([1.; 2], |t| t.envelope(distance, total))
    }

    /// Return a path only if the renderer should replay it. Taper alone
    /// requests a replay even for a long line made from just two events.
    pub(crate) fn csp_finish(&self, path: &[Sample], diameter: f32) -> Option<Vec<Sample>> {
        let mapping = self.mapping.csp.as_ref()?;
        let amount = mapping.post_correction.unwrap_or(0.);
        let taper = mapping.taper.as_ref().is_some_and(Taper::active);
        if (!taper && (amount <= 0. || path.len() < 3))
            || !(2..=crate::MAX_POINTS).contains(&path.len())
            || !diameter.is_finite()
            || diameter <= 0.
            || path.iter().any(|p| !p.valid())
        {
            return None;
        }
        let mut arc = Vec::with_capacity(path.len());
        let mut total = 0f64;
        arc.push(total);
        for pair in path.windows(2) {
            let [p, q] = [pair[0], pair[1]];
            total += f64::from(q.x - p.x).hypot(f64::from(q.y - p.y));
            arc.push(total);
        }
        if total <= 1. {
            return None;
        }
        let mut result = path.to_vec();
        if amount <= 0. || path.len() == 2 {
            return Some(result);
        }
        let window = (diameter as f64 * 0.4 + 3.).clamp(4., 32.) * (0.45 + amount as f64);
        let mut changed = false;
        for i in 1..path.len() - 1 {
            let at = arc[i];
            let radius = window.min(at).min(total - at);
            if radius < 0.25 {
                continue;
            }
            let center = [path[i].x as f64, path[i].y as f64];
            let delta = |s: f64| {
                let pos = position(path, &arc, s);
                [pos[0] - center[0], pos[1] - center[1]]
            };
            let left = delta(at - radius);
            let right = delta(at + radius);
            let lengths = left[0].hypot(left[1]) * right[0].hypot(right[1]);
            if lengths < 1e-8 {
                continue;
            }
            let alignment = -(left[0] * right[0] + left[1] * right[1]) / lengths;
            // Respect corners and reversals. A noisy line still has aligned
            // tangents over its whole window, unlike a deliberate turn.
            let corner = smoothstep(((alignment - 0.05) / 0.7) as f32);
            if corner == 0. {
                continue;
            }
            let mut strength = amount.sqrt() * corner * smoothstep((radius * 0.5) as f32);
            if mapping.revision_by_speed {
                let a = arc.partition_point(|&s| s < at - radius);
                let b = arc.partition_point(|&s| s <= at + radius).saturating_sub(1);
                let elapsed = path[b].ms.wrapping_sub(path[a].ms);
                if (1..=1000).contains(&elapsed) {
                    let speed = (arc[b] - arc[a]) as f32 / elapsed as f32;
                    strength *= 1. - 0.45 * smoothstep(speed / 1.8);
                }
            }
            // Four symmetric pairs of triangular-kernel samples. Their
            // positions depend on length, not on the number of packets.
            let mut offset = [0.; 2];
            for j in 1..=4 {
                let span = radius * j as f64 / 4.;
                let a = delta(at - span);
                let b = delta(at + span);
                for k in 0..2 {
                    offset[k] += (a[k] + b[k]) * (5 - j) as f64 / 20.;
                }
            }
            let x = (center[0] + offset[0] * strength as f64) as f32;
            let y = (center[1] + offset[1] * strength as f64) as f32;
            if (x - path[i].x).abs().max((y - path[i].y).abs()) > 1e-5 {
                result[i].x = x;
                result[i].y = y;
                changed = true;
            }
        }
        (changed || taper).then_some(result)
    }
}

fn position(path: &[Sample], arc: &[f64], distance: f64) -> [f64; 2] {
    let i = arc.partition_point(|&v| v <= distance);
    if i == 0 || i == path.len() {
        let p = path[i.saturating_sub(1)];
        return [p.x as f64, p.y as f64];
    }
    let a = path[i - 1];
    let b = path[i];
    let t = (distance - arc[i - 1]) / (arc[i] - arc[i - 1]);
    [
        a.x as f64 + (b.x - a.x) as f64 * t,
        a.y as f64 + (b.y - a.y) as f64 * t,
    ]
}
