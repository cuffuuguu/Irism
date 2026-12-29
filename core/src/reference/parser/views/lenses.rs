//! Actor-relative framing. Recompute the focus from the current rig;
//! changes to height or pose do not leave the lens aimed at empty space.
use super::*;
impl Direction {
    pub(super) fn lens(self, s: &Scene, c: &mut Camera, i: usize, base: &Camera) {
        if self.bird {
            c.pitch = [78., 67., 86.][i];
            fit(s, c, 1.12);
        }
        if self.waist && s.figures.len() == 1 {
            let f = &s.figures[0];
            let head = f.world(f[Joint::Head]);
            let hip = f.world(f[Joint::Pelvis]);
            let axis = (head - hip).normalize_or_zero();
            let top = head + axis * (0.154 * f.head_scale() * f.scale);
            let bottom = hip - axis * (0.045 * f.scale);
            c.focus = top.lerp(bottom, 0.5);
            c.fov = if self.wide { 60. } else { [36., 32., 40.][i] };
            let height = (top - bottom).length();
            c.distance = 0.55 * height / (c.fov.to_radians() * 0.5).tan();
        }
        if self.shoulder && s.figures.len() >= 2 {
            let a = &s.figures[0];
            let b = &s.figures[1];
            let near = a.world(a[Joint::Head]);
            let far = b.world(b[Joint::Head]);
            let direction = (far - near).with_y(0.).try_normalize().unwrap_or(Vec3::Z);
            let side = Vec3::Y.cross(direction);
            let sign = if i == 1 { -1. } else { 1. };
            let eye = near + side * (sign * [0.225, 0.245, 0.21][i] * a.scale)
                - direction * [0.455, 0.58, 0.37][i]
                + Vec3::Y * [-0.035, 0.045, -0.085][i];
            c.focus = far + side * sign * 0.095 - Vec3::Y * (0.136 * b.scale);
            let delta = eye - c.focus;
            c.distance = delta.length();
            c.pitch = (delta.y / c.distance).asin().to_degrees();
            c.yaw = delta.x.atan2(delta.z).to_degrees();
            c.fov = if self.wide { 59. } else { [39., 36., 44.][i] };
            if base.roll != 0. {
                c.roll = base.roll;
            }
        }
        if self.tele {
            let span = c.distance * (c.fov.to_radians() * 0.5).tan();
            c.fov = [21., 24., 18.][i];
            c.distance = (span / (c.fov.to_radians() * 0.5).tan()).min(45.);
        }
    }
}
