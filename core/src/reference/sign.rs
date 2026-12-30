//! Pose constraints for an articulated V sign. The hand is oriented in the
//! actor's own coordinate system and then remains part of the pose, even
//! when an independent observer orbits the subject.
use super::*;
use Joint::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HandSign {
    /// Right, left, in the performer's frame (not the viewer's).
    pub hands: [bool; 2],
    pub forward: bool,
    pub energetic: bool,
}

impl HandSign {
    pub fn apply(self, f: &mut Figure, camera: Camera) -> bool {
        self.fit(f, camera, 1.)
    }
    fn fit(self, f: &mut Figure, camera: Camera, aspect: f32) -> bool {
        let width = (1024. * aspect.clamp(0.1, 10.)).round() as usize;
        let lens = 512f32.min(width as f32 * 0.70);
        if self.hands == [false; 2] {
            if f.peace == [None; 2] {
                return false;
            }
            let mut neutral = f.clone();
            neutral.limb_locks = [false; 4];
            neutral.set_gesture(f.gesture);
            for (side, [_, elbow, wrist, hand]) in ARMS.into_iter().enumerate() {
                if f.peace[side].is_some() {
                    for j in [elbow, wrist, hand] {
                        f[j] = neutral[j];
                    }
                }
            }
            f.peace = [None; 2];
            return true;
        }
        let previous = f.clone();
        let local_eye = f.local(camera.eye());
        let (right, up, _) = camera.basis();
        let inv = Quat::from_rotation_y(-f.yaw.to_radians());
        let (right, up) = (inv * right, inv * up);
        let sign = if self.hands[0] { -1. } else { 1. };
        if self.energetic
            && matches!(f.pose, Pose::Stand | Pose::Balance | Pose::Walk)
            && f.peace == [None; 2]
        {
            let pelvis = f[Pelvis];
            let twist = Quat::from_rotation_z(-sign * 0.17)
                * Quat::from_rotation_x(0.29)
                * Quat::from_rotation_y(-sign * 0.34);
            for j in Joint::ALL.into_iter().take(12).skip(1) {
                f[j] = pelvis + twist * (f[j] - pelvis);
            }
            // Bring the eyes back toward the viewer after the torso leans.
            let neck = f[Neck];
            f[Head] = neck + Quat::from_rotation_x(-0.23) * (f[Head] - neck);
        }
        f.reach = None;
        for (i, [shoulder, elbow, wrist, palm]) in ARMS.into_iter().enumerate() {
            if !self.hands[i] {
                if f.peace[i].is_some() {
                    let mut reset = f.clone();
                    reset.limb_locks = [false; 4];
                    reset.set_gesture(f.gesture);
                    for j in [elbow, wrist, palm] {
                        f[j] = reset[j];
                    }
                }
                f.peace[i] = None;
                continue;
            }
            let side = if i == 0 { -1. } else { 1. };
            let anchor = f[shoulder];
            let a = anchor.distance(f[elbow]);
            let b = f[elbow].distance(f[wrist]);
            if a.min(b) < 0.02 {
                return false;
            }
            let eye = (local_eye - anchor).try_normalize().unwrap_or(Vec3::Z);
            let outward = if right.x < 0. { -side } else { side };
            // Solve several angular offsets. The winning pose is visible
            // beside the face, with an elbow bent down and outwards.
            let mut best = None;
            let mut cost = f32::INFINITY;
            let face = camera.project(f.world(f[Head]), width, 1024);
            let reach = if self.forward {
                if self.energetic { 0.96 } else { 0.89 }
            } else {
                0.53
            };
            for sweep in [0., 0.15, -0.10, 0.27, -0.22, 0.41, -0.35, 0.56] {
                for lift in [0., -0.10, 0.11, 0.23, -0.22] {
                    let d = if self.forward {
                        (eye + right * (outward * (sweep + 0.08)) + up * (0.11 + lift))
                            .normalize_or_zero()
                    } else {
                        (eye * 0.55 + right * (outward * (sweep + 0.22)) + up * (0.53 + lift))
                            .normalize_or_zero()
                    };
                    let goal = anchor + d * ((a + b) * reach);
                    let pole = anchor + vec3(side * 0.43, -0.72, 0.05);
                    let (mid, end) = pose::solve(anchor, goal, pole, a, b);
                    let normal = (local_eye - end).try_normalize().unwrap_or(eye);
                    let tilt = outward * if self.energetic { 0.28 } else { 0.12 };
                    let axis = (up + right * tilt)
                        .reject_from_normalized(normal)
                        .try_normalize()
                        .unwrap_or(Vec3::Y);
                    let center = end + axis * 0.112;
                    let Some([x, y, depth]) = camera.project(f.world(center), width, 1024) else {
                        continue;
                    };
                    let scale = lens * f.scale / (depth * (camera.fov.to_radians() * 0.5).tan());
                    let mut loss = sweep * sweep * 0.9 + lift * lift * 0.9;
                    let border = (x.min(width as f32 - x)).min(y.min(1024. - y));
                    loss += ((0.104 * scale + 28. - border).max(0.) / 100.).powi(2) * 4.;
                    if let Some([u, v, z]) = face {
                        let head = scale * depth / z;
                        let gap = ((x - u).powi(2) + (y - v).powi(2)).sqrt();
                        loss += ((0.147 * head + 0.086 * scale - gap).max(0.) / 100.).powi(2) * 6.;
                        loss += (((x - u) * outward - 0.18 * head - 0.08 * scale) / 512.).powi(2)
                            * 0.35;
                    }
                    if loss < cost {
                        cost = loss;
                        best = Some((mid, end, axis, normal));
                    }
                }
            }
            let Some((mid, end, axis, normal)) = best else {
                return false;
            };
            f[elbow] = mid;
            f[wrist] = end;
            f[palm] = end + axis * HAND;
            f.peace[i] = Some(normal);
        }
        *f != previous && f.valid()
    }
}

impl Scene {
    /// A foreground hand should read beside the face in each new proposal.
    /// This solver is deliberately unavailable to ordinary camera orbit.
    pub(crate) fn aim_signs(&mut self, reference: &Scene, aspect: f32) {
        if self.locks.pose {
            return;
        }
        let cam = self.camera;
        for (i, f) in self.figures.iter_mut().enumerate() {
            let hands = f.peace.map(|v| v.is_some());
            if hands == [false; 2] || f.limb_locks[..2].contains(&true) {
                continue;
            }
            let reach = ARMS
                .into_iter()
                .enumerate()
                .filter(|(k, _)| hands[*k])
                .map(|(_, [a, b, c, _])| {
                    f[a].distance(f[c]) / (f[a].distance(f[b]) + f[b].distance(f[c])).max(0.01)
                })
                .fold(0f32, f32::max);
            let mut next = f.clone();
            let sign = HandSign {
                hands,
                forward: reach > 0.7,
                energetic: reach > 0.92,
            };
            if sign.fit(&mut next, cam, aspect) {
                let gaze = |actor: &Figure, c: Camera| {
                    let v = actor.axes().inverse() * (actor.local(c.eye()) - actor[Head]);
                    v.x.atan2(v.z).to_degrees().clamp(-63., 63.)
                };
                if let Some(old) = reference.figures.get(i)
                    && (old.gaze - gaze(old, reference.camera)).abs() < 7.
                {
                    next.gaze = gaze(&next, cam);
                }
                if next.valid() && next.respects_limb_locks(f) {
                    *f = next;
                }
            }
        }
    }
}
