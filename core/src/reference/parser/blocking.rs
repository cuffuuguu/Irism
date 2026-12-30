//! Keep actor positions consistent across alternate views.
use super::*;

pub(super) fn place(figures: &mut [Figure]) -> f32 {
    let mut edge = 0.;
    let mut right = 0.;
    for (i, f) in figures.iter_mut().enumerate() {
        let extent = |side: f32| {
            let half = if f.pose == Pose::Sit && f.yaw.abs() > 45. {
                0.66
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
            edge += right + a + 0.079;
        }
        f.position.x = edge;
        right = b;
    }
    for f in figures {
        f.position.x -= 0.5 * edge;
    }
    edge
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
