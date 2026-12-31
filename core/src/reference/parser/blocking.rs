//! Keep actor positions consistent across alternate views.
use super::*;

pub(super) fn place(figures: &mut [Figure]) -> f32 {
    place_row(figures, false)
}

// Spacing and eye lines are independent cues. In particular, looking in
// different directions does not require different poses or a back-to-back
// arrangement. Keep lens distance and proximity to a prop out of this rule.
pub(super) const NEAR: &str = "緊靠彼此|紧靠彼此|互相靠近|彼此靠近|靠在一起|挨在一起|緊挨|紧挨|肩靠肩|肩併肩|肩並肩|肩并肩|靠近坐|靠近站|靠得很近|坐得很近|站得很近|坐得近|站得近|挨著坐|挨着坐|挨著站|挨着站|寄り添|身を寄せ|ぴったり並|肩を寄せ|近くに並|close together|close to each other|close to one another|shoulder to shoulder|shoulder-to-shoulder|huddled together|가까이 붙|붙어 앉|붙어앉|바짝 붙|서로 가까이";
pub(super) const DIVERGE: &str = "看向不同方向|看向不同的方向|看不同方向|望向不同方向|望向不同的方向|視線分開|视线分开|視線朝不同方向|视线朝不同方向|各看一邊|各看一边|看向相反方向|看向相反的方向|望向相反方向|別々の方向を見|違う方向を見|異なる方向を見|反対方向を見|違う方を見|別々の方を見|違う方向を向|別々の方向を向|looking in different directions|looking in opposite directions|looking different ways|looking opposite ways|looking away from each other|look in different directions|look in opposite directions|look away from each other|gazing in different directions|다른 방향을 보|다른 방향을 바라|반대 방향을 보|다른 곳을 보|다른 곳을 바라";

pub(super) fn place_row(figures: &mut [Figure], near: bool) -> f32 {
    let mut edge = 0.;
    let mut right = 0.;
    for (i, f) in figures.iter_mut().enumerate() {
        let extent = |side: f32| {
            let half = if f.pose == Pose::Sit && f.yaw.abs() > 45. {
                0.66
            } else if near {
                // Allow space for the seat and both hips at the current scale.
                let hips = f[Joint::HipL].distance(f[Joint::HipR]) * 0.5;
                let seat = hips + 0.10 * f.limb_thickness(0.17, true) + 0.036;
                if f.pose == Pose::Sit {
                    seat.clamp(0.235, 0.31)
                } else {
                    0.23
                }
            } else {
                0.326
            };
            Joint::ALL
                .iter()
                .map(|&j| {
                    let offset = f.world(f[j]) - f.position;
                    side * offset.x + 0.062 * f.scale
                })
                .fold(half * f.scale.max(0.9), f32::max)
        };
        let (a, b) = (extent(-1.), extent(1.));
        if i > 0 {
            edge += right + a + if near { 0.014 } else { 0.079 };
        }
        f.position.x = edge;
        right = b;
    }
    for f in figures {
        f.position.x -= 0.5 * edge;
    }
    edge
}

/// Face outwards relative to the group's axis, not a particular camera.
/// Keep explicit torso rotations and head pitch intact for every candidate.
pub(super) fn fan_out(figures: &mut [Figure]) {
    let n = figures.len();
    if n < 2 {
        return;
    }
    for (i, f) in figures.iter_mut().enumerate() {
        let u = 2. * i as f32 / (n - 1) as f32 - 1.;
        let direction = Quat::from_rotation_y((u * 49. - f.yaw).to_radians()) * Vec3::Z;
        let local = f.axes().inverse() * direction;
        f.gaze = local.x.atan2(local.z).to_degrees().clamp(-68., 68.);
    }
}

/// Rank a few off-axis views by their worst pair of projected head clearances.
/// Explicit camera directions always bypass this choice.
pub(super) fn heading(figures: &[Figure], mut cam: Camera, i: usize) -> f32 {
    let choices = [
        [24., 15., 32., 6., -22.],
        [-8., 3., -17., 18., -27.],
        [-31., -22., -13., -5., 28.],
    ];
    let mut best = (f32::NEG_INFINITY, 0.);
    for (rank, yaw) in choices[i].into_iter().enumerate() {
        cam.yaw = yaw;
        let mut clearance = 2.0f32;
        for (j, a) in figures.iter().enumerate() {
            let head = |f: &Figure| cam.project(f.world(f[Joint::Head]), 1200, 850);
            let Some([ax, ay, ad]) = head(a) else {
                clearance = 0.;
                break;
            };
            for b in &figures[..j] {
                let Some([bx, by, bd]) = head(b) else {
                    clearance = 0.;
                    break;
                };
                let lens = 425. / (0.5 * cam.fov.to_radians()).tan();
                let diameter = 0.145 * lens * (a.scale / ad + b.scale / bd);
                clearance = clearance.min((ax - bx).hypot(ay - by) / diameter.max(1.));
            }
        }
        let score = clearance - 0.08 * rank as f32;
        if score > best.0 {
            best = (score, yaw);
        }
    }
    best.1
}
