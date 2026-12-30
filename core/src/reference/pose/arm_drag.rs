use super::*;

impl Figure {
    /// Choose a reachable depth on the pointer ray, in figure-local metres.
    /// A fixed-depth drag can hit the reach limit even though the wrist could
    /// reach the cursor by moving towards or away from the camera.
    pub fn arm_drag_target(&self, j: Joint, eye: Vec3, desired: Vec3) -> Vec3 {
        let Some([root, elbow, wrist, _]) = ARMS.into_iter().find(|a| j == a[2] || j == a[3])
        else { return desired };
        let Some(ray) = (desired - eye).try_normalize() else { return desired };
        let offset = self[j] - self[wrist];
        let centre = self[root] + offset;
        let a = self[root].distance(self[elbow]);
        let b = self[elbow].distance(self[wrist]);
        let radius = a + b - 0.0004;
        let t = (centre - eye).dot(ray);
        if t <= 0. || a.min(b) <= 0.006 { return desired; }
        let nearest = eye + ray * t;
        let d2 = nearest.distance_squared(centre);
        // If the pointer is outside the projected reach sphere, the closest
        // point on its ray still provides a stable direction for the IK clamp.
        let half = (radius * radius - d2).max(0.).sqrt();
        let mut depth = desired.distance(eye);
        // For a hand resting on the chest, aim at the front of the torso
        // instead of pushing the wrist into the sternum.
        let inv = self.axes().inverse();
        let p = inv * (desired - self[Chest]);
        let dz = (inv * ray).z;
        if p.x.abs() < 0.2 && p.y.abs() < 0.23 && p.z < 0.16 && dz.abs() > 0.25 {
            let weight = ((0.20 - p.x.abs()) / 0.08).clamp(0., 1.)
                * ((0.23 - p.y.abs()) / 0.10).clamp(0., 1.);
            depth += weight * (0.16 - p.z) / dz;
        }
        let mut shift = (depth - t).clamp(-half, half);
        let minimum = (a - b).abs() + 0.0111;
        let gap = (minimum * minimum - d2).max(0.).sqrt().min(half);
        if shift.abs() < gap {
            shift = if shift > 0. { gap } else { -gap };
        }
        nearest + ray * shift.max(0.001 - t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dragging_either_blue_handle_to_the_chest_follows_the_pointer() {
        for yaw in [-42., 0., 38.] {
            for [shoulder, elbow, wrist, palm] in ARMS {
                for j in [wrist, palm] {
                    let mut f = Figure::new(Pose::Stand, Gesture3::Relax);
                    f.yaw = yaw;
                    f.position = vec3(-0.22, 0.02, 0.1);
                    f.scale = 0.89;
                    let c = Camera { roll: 12., ..Camera::default() };
                    let project = |f: &Figure, k| c.project(f.world(f[k]), 960, 720).unwrap();
                    let [x, y, depth] = project(&f, j);
                    let [u, v, _] = project(&f, Chest);
                    let desired = f.local(f.world(f[j]) + c.drag_delta(u-x, v-y, depth, 960, 720));
                    let target = f.arm_drag_target(j, f.local(c.eye()), desired);
                    let old = f.clone();
                    assert!(f.move_joint(j, target));
                    let [px, py, _] = project(&f, j);
                    assert!((px-u).hypot(py-v) < 0.1, "{yaw} {j:?}: {px} {py} != {u} {v}");
                    assert!(old[elbow].distance(f[elbow]) > 0.02);
                    for [a,b] in [[shoulder, elbow], [elbow, wrist], [wrist, palm]] {
                        assert!((f[a].distance(f[b]) - old[a].distance(old[b])).abs() < 0.0001);
                    }
                }
            }
        }
    }
}
