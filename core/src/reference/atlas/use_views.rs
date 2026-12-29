//! Load a bounded set of nearby measured cases once per cast. All candidate
//! camera recommendations are rechecked against the actual posed figures.
use super::*;

pub(in crate::reference) struct Evidence {
    blocks: Vec<(Arc<Block>, f32)>,
}
fn nearest(v: f32, values: &[f32]) -> usize {
    values
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| (v - **a).abs().total_cmp(&(v - **b).abs()))
        .map_or(0, |(i, _)| i)
}
impl Block {
    pub(super) fn at(&self, f: &Figure, c: Camera) -> &Case {
        let pivot = f.world((f[Joint::Pelvis] + f[Joint::Chest]) * 0.5);
        let d = c.eye() - pivot;
        let yaw = (d.x.atan2(d.z).to_degrees() - f.yaw).rem_euclid(360.);
        let pitch = d.y.atan2(d.x.hypot(d.z)).to_degrees();
        let y = (yaw * YAW_STEPS as f32 / 360.).round() as usize % YAW_STEPS;
        let p = nearest(pitch, &PITCH);
        let a = nearest(c.fov, &FOV);
        let i = self.lookup[slot(y, p, a)];
        if let Some(item) = self.cases.get(i as usize) {
            return item;
        }
        // Below-floor and occluded views may have no exact grid entry.
        let metric = |v: &Case| {
            let angle = ((v.camera.yaw - yaw + 180.).rem_euclid(360.) - 180.).abs();
            angle + 1.3 * (pitch - v.camera.pitch).abs() + 0.65 * (c.fov - v.camera.fov).abs()
        };
        self.cases
            .iter()
            .min_by(|a, b| metric(a).total_cmp(&metric(b)))
            .unwrap()
    }
}
impl Evidence {
    pub(in crate::reference) fn new(s: &Scene) -> Option<Self> {
        if s.figures.is_empty() {
            return None;
        }
        let catalog = current()?;
        let mut blocks = Vec::with_capacity(s.figures.len());
        for f in &s.figures {
            let block = match catalog.get(f) {
                Ok(b) => b,
                Err(_) => {
                    catalog.faults.fetch_add(1, Ordering::Relaxed);
                    return None;
                }
            };
            let model = rigs::build(f.pose, f.gesture, rigs::nearest(f));
            // Reduce the influence of a library prior after manual IK edits.
            let delta = Joint::ALL
                .iter()
                .map(|&j| {
                    ((f[j] - f[Joint::Pelvis]) - (model[j] - model[Joint::Pelvis])).length_squared()
                })
                .sum::<f32>()
                / 20.;
            let confidence = (1. + delta * 95.).recip();
            blocks.push((block, confidence));
        }
        Some(Self { blocks })
    }
    pub(in crate::reference) fn penalty(&self, s: &Scene, c: Camera) -> f32 {
        let mut cost = 0f32;
        for (i, (f, (block, trust))) in s.figures.iter().zip(&self.blocks).enumerate() {
            let sample = block.at(f, c);
            let points = &sample.obs.points;
            let mut loss = 0f32;
            for j in Joint::ALL {
                let q = points[j as usize];
                let weight = match j {
                    Joint::Head => 0.94,
                    Joint::HandR | Joint::HandL => {
                        if f.gesture != Gesture3::Relax {
                            0.51
                        } else {
                            0.075
                        }
                    }
                    Joint::KneeR | Joint::KneeL | Joint::ElbowR | Joint::ElbowL => 0.08,
                    _ => 0.018,
                };
                loss += weight * (1. - q.visibility as f32 / 255.);
            }
            let spans = &sample.obs.rows;
            let total = spans.iter().map(|b| b.count as f32).sum::<f32>();
            let area = spans
                .iter()
                .map(|b| (1 + b.right - b.left) as f32)
                .sum::<f32>();
            // An enclosed silhouette makes opposing arms hard to read.
            let aperture = 1. - total / area.max(1.);
            if matches!(f.gesture, Gesture3::Open | Gesture3::Hips | Gesture3::Raise) {
                loss += 0.7 * (0.21 - aperture).max(0.);
            }
            let Some([cx, cy, cz]) = c.project(f.world(f[Joint::Pelvis]), W, H) else {
                continue;
            };
            let pivot = points[Joint::Pelvis as usize];
            let zoom = (sample.camera.fov.to_radians() / 2.).tan()
                / (c.fov.to_radians() / 2.).tan()
                * (pivot.depth as f32 * 0.001 / cz)
                * f.scale;
            let (sn, cs) = c.roll.to_radians().sin_cos();
            // Test other actors' key features against this projected
            // silhouette, attenuating uncertain contacts in hollow spans.
            for (k, other) in s.figures.iter().enumerate() {
                if i == k {
                    continue;
                }
                for j in [Joint::Head, Joint::HandR, Joint::HandL] {
                    let Some([x, y, z]) = c.project(other.world(other[j]), W, H) else {
                        continue;
                    };
                    let a =
                        ((x - cx) * cs + (y - cy) * sn) / zoom + pivot.x as f32 * W as f32 / 65535.;
                    let b = (-(x - cx) * sn + (y - cy) * cs) / zoom
                        + pivot.y as f32 * H as f32 / 65535.;
                    if !(0.0..H as f32).contains(&b) {
                        continue;
                    }
                    let Ok(row) = spans.binary_search_by_key(&(b as u8), |r| r.y) else {
                        continue;
                    };
                    let band = spans[row];
                    if a < band.left as f32 || a >= band.right as f32 + 1. {
                        continue;
                    }
                    let near = cz + (band.near as f32 - pivot.depth as f32) * 0.001 * f.scale;
                    let far = cz + (band.far as f32 - pivot.depth as f32) * 0.001 * f.scale;
                    let occluded = ((z - near) / (far - near).max(0.032)).clamp(0., 1.);
                    loss +=
                        if j == Joint::Head { 2.1 } else { 0.49 } * occluded * band.count as f32
                            / (1 + band.right - band.left) as f32;
                }
            }
            cost += loss * trust;
        }
        cost / (s.figures.len() as f32).sqrt().max(1.)
    }
}
