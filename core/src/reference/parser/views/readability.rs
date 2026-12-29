//! Measure silhouettes at screen scale before committing a free camera.
//! This stage sees no words, no image files and no scene-specific templates.
use super::*;
use glam::{Vec2, vec2};
fn line_distance(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let d = b - a;
    p.distance(a + d * ((p - a).dot(d) / d.length_squared().max(1e-9)).clamp(0., 1.))
}
struct Lens {
    eye: Vec3,
    x: Vec3,
    y: Vec3,
    forward: Vec3,
    focal: f32,
}
impl Lens {
    fn new(camera: Camera) -> Self {
        let (x, y, forward) = camera.basis();
        Self {
            eye: camera.eye(),
            x,
            y,
            forward,
            focal: 0.5 / (camera.fov.to_radians() * 0.5).tan(),
        }
    }
    fn at(&self, p: Vec3) -> (Vec2, f32) {
        let d = p - self.eye;
        let k = self.focal / self.forward.dot(d).max(0.015);
        (vec2(self.x.dot(d), self.y.dot(d)) * k, k)
    }
}
fn obscured(prop: &Prop, eye: Vec3, target: Vec3) -> bool {
    if prop.asset.is_some() {
        return false;
    }
    let (size, centroid) = match prop.kind {
        PropKind::Box => (Vec3::splat(0.3), Vec3::Y * 0.3),
        PropKind::Wall => (vec3(1.245, 1.23, 0.045), Vec3::Y * 1.23),
        PropKind::Table => (vec3(0.67, 0.024, 0.3555), Vec3::Y * 0.73),
        _ => return false,
    };
    let inv = (Quat::from_rotation_y(prop.yaw.to_radians())
        * Quat::from_rotation_x(prop.pitch.to_radians())
        * Quat::from_rotation_z(prop.roll.to_radians()))
    .conjugate();
    let p = inv * (eye - prop.position) / prop.scale - centroid;
    let ray = inv * (target - eye) / prop.scale;
    let (mut lo, mut hi) = (0.001f32, 0.993f32);
    for axis in 0..3 {
        if ray[axis].abs() < 1e-7 {
            if p[axis].abs() > size[axis] {
                return false;
            }
        } else {
            let a = (-size[axis] - p[axis]) / ray[axis];
            let b = (size[axis] - p[axis]) / ray[axis];
            lo = lo.max(a.min(b));
            hi = hi.min(a.max(b));
        }
    }
    lo < hi
}
/// Penalise clipped eyes and extremities, foreshortened actions, occluded
/// subjects and mergers of separate faces. Units are relative to frame height.
pub(in crate::reference::parser) fn cost(s: &Scene, c: Camera) -> f32 {
    let lens = Lens::new(c);
    let mut loss = 0f32;
    let mut heads = [(Vec2::ZERO, 0.); 6];
    for (index, f) in s.figures.iter().enumerate() {
        let head = f.world(f[Joint::Head]);
        let (face, scale) = lens.at(head);
        let r = scale * f.scale * 0.117 * f.head_scale();
        let over = |q: Vec2, m: f32| {
            let d = q.abs() + Vec2::splat(m) - vec2(0.685, 0.485);
            d.max(Vec2::ZERO).length()
        };
        loss += over(face, r) * 240.;
        for &(other, radius) in &heads[..index] {
            loss += ((r + radius) * 1.32 - face.distance(other)).max(0.) * 125.;
        }
        heads[index] = (face, r);
        if s.props.iter().any(|p| obscured(p, lens.eye, head)) {
            loss += 12.;
        }
        let project = |j| lens.at(f.world(f[j])).0;
        for j in [Joint::WristR, Joint::WristL, Joint::ToeL, Joint::ToeR] {
            loss += over(project(j), r * 0.24) * 6.;
        }
        let extension = |shoulder, wrist| project(shoulder).distance(project(wrist)) / r.max(0.002);
        for (i, [shoulder, _, wrist, hand]) in ARMS.into_iter().enumerate() {
            if matches!(
                f.gesture,
                Gesture3::DrawCut
                    | Gesture3::Strike
                    | Gesture3::Counter
                    | Gesture3::Wave
                    | Gesture3::WaveLeft
                    | Gesture3::Point
            ) {
                let visible = extension(shoulder, wrist);
                loss += (1.48 - visible).max(0.) * 0.55;
                let dist = line_distance(face, project(wrist), project(hand)) / r.max(0.002);
                loss += (1.12 - dist).max(0.) * 1.35;
            }
            if f.gesture == Gesture3::DrawCut {
                let tip = lens.at(mesh::draw_cut_ends(f)[i]).0;
                let grip = project(hand);
                let clearance = line_distance(face, grip, tip) / r.max(0.002);
                loss += (1.24 - clearance).max(0.) * 7.;
                loss += over(tip, 0.022) * 65.;
                let fraction = tip.distance(grip);
                loss += ((if i == 0 { 0.32 } else { 0.135 }) - fraction).max(0.) * 8.;
                if i == 1 {
                    let d = project(Joint::Chest);
                    let hip = project(Joint::Pelvis);
                    loss += (r * 1.15 - line_distance(grip, d, hip)).max(0.) * 7.;
                }
            }
        }
    }
    loss
}

/// Do a local search only on axes that are genuinely open. Keep the
/// authored initial shot whenever no measurable overlap is improved.
pub(super) fn clear_view(s: &Scene, c: Camera, allowed: CameraFreedom, pad: f32) -> Camera {
    let mut best = c;
    let initial = cost(s, c);
    if initial < 0.004 || !(allowed.direction || allowed.elevation) {
        return best;
    }
    let mut best_loss = initial;
    for dy in [0., -9., 9., -21., 21., -34., 34.] {
        for dp in [0., -8., 9., 19.] {
            if dy == 0. && dp == 0.
                || !allowed.direction && dy != 0.
                || !allowed.elevation && dp != 0.
            {
                continue;
            }
            let mut test = c;
            test.yaw += dy;
            test.pitch = (test.pitch + dp).clamp(-55., 74.);
            if allowed.distance {
                fit(s, &mut test, pad);
            }
            if test.eye().y < 0.04 {
                continue;
            }
            let loss = cost(s, test) + dy.abs() * 0.006 + dp.abs() * 0.009;
            if loss < best_loss {
                best = test;
                best_loss = loss;
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn narrow_obstacle_blocks_only_its_line_of_sight() {
        let mut p = Prop::new(PropKind::Box, vec3(0., 0.8, 0.7));
        p.yaw = 33.;
        p.scale = vec3(0.75, 1., 0.18);
        assert!(obscured(&p, vec3(0., 1., 2.), vec3(0., 1., 0.)));
        assert!(!obscured(&p, vec3(2., 1., 2.), vec3(2., 1., 0.)));
        assert!(!obscured(&p, vec3(0., 1., 2.), vec3(0., 1., 1.)));
    }
    #[test]
    fn optional_search_reduces_occlusion_without_changing_authored_axes() {
        let s = compose_scenes("兩人站立").unwrap().remove(0);
        let c = Camera {
            yaw: 90.,
            pitch: 0.,
            ..s.camera
        };
        let mut freedom = CameraFreedom {
            direction: true,
            elevation: false,
            distance: true,
            roll: false,
        };
        let better = clear_view(&s, c, freedom, 1.12);
        assert!(cost(&s, better) < cost(&s, c));
        assert_eq!(better.pitch, c.pitch);
        assert_eq!(better.roll, c.roll);
        freedom.direction = false;
        assert_eq!(clear_view(&s, c, freedom, 1.12), c);
    }
}
