//! Resolve physical spacing before attaching hand props. Camera alternatives
//! share the very same arrangement, including the points of support.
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

pub(super) fn seats(scene: &mut Scene, kind: PropKind) {
    // A stander between two sitters breaks the run. Never span that gap
    // with a plank, and never discard a requested front/back row or yaw.
    let figures = &scene.figures;
    let mut start = 0;
    while start < figures.len() {
        let f = &figures[start];
        if f.pose != Pose::Sit {
            start += 1;
            continue;
        }
        let mut end = start;
        if kind == PropKind::Bench && f.yaw == 0. {
            while let Some(g) = figures.get(end + 1) {
                if g.pose != Pose::Sit
                    || g.yaw != 0.
                    || (g.position.z - f.position.z).abs() > 0.02
                    || (g.scale - f.scale).abs() > 0.105
                {
                    break;
                }
                end += 1;
            }
        }
        let last = &figures[end];
        let mut p = Prop::new(kind, f.world(vec3(0., 0., 0.076)));
        // Seated poses already keep the pelvis at seat height across stature edits.
        p.position.y = 0.;
        p.scale = vec3(f.scale, 1., f.scale);
        p.yaw = f.yaw;
        if kind == PropKind::Bench {
            let width = last.position.x - f.position.x;
            p.position.x += width * 0.5;
            let desired = (width + 0.85 * f.scale) / 2.28;
            p.scale.x = if start == 0 && end + 1 == figures.len() {
                desired.max(1.)
            } else {
                desired
            };
        }
        scene.props.push(p);
        start = end + 1;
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
