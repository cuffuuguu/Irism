use super::*;

pub(super) fn unlocked(v: &[bool; 4]) -> bool {
    *v == [false; 4]
}
pub(super) fn neutral(v: &[f32; 4]) -> bool {
    *v == [0.; 4]
}

const CHAINS: [[Joint; 4]; 4] = [ARMS[0], ARMS[1], LEGS[0], LEGS[1]];
impl Figure {
    pub fn set_limb_locks(&mut self, locks: [bool; 4]) -> bool {
        if locks == self.limb_locks {
            return false;
        }
        self.limb_locks = locks;
        true
    }
    pub fn joint_locked(&self, j: Joint) -> bool {
        match j {
            Pelvis => self.limb_locks.contains(&true),
            Chest => self.limb_locks[..2].contains(&true),
            Neck | Head => false,
            _ => self.limb_locks[(j as usize - 4) / 4],
        }
    }
    /// Check against the committed rig, not the replacement rig's own flags.
    pub fn respects_limb_locks(&self, before: &Self) -> bool {
        if self.limb_locks != before.limb_locks {
            return false;
        }
        for (i, chain) in CHAINS.iter().enumerate() {
            if !before.limb_locks[i] {
                continue;
            }
            if self.position != before.position
                || self.scale != before.scale
                || self.yaw != before.yaw
                || self.limb_roll[i] != before.limb_roll[i]
                || chain.iter().any(|&j| self[j] != before[j])
                || i < 2
                    && (self.peace[i] != before.peace[i]
                        || self.reach != before.reach
                        || self.gesture != before.gesture)
            {
                return false;
            }
        }
        true
    }
    /// Delta in rig metres, pitch/yaw/axial roll in degrees. Rotate the
    /// endpoint about its wrist or ankle without re-solving an untouched IK
    /// chain. Commit a combined translation and rotation as one transaction.
    pub fn adjust_limb(&mut self, index: usize, delta: Vec3, angles: Vec3) -> bool {
        let Some(&[_, _, pivot, tip]) = CHAINS.get(index) else {
            return false;
        };
        if self.limb_locks[index] || !finite(delta, 5.) || !finite(angles, 3600.) {
            return false;
        }
        let mut next = self.clone();
        if delta != Vec3::ZERO && !next.move_joint(pivot, self[pivot] + delta) {
            return false;
        }
        if angles.x != 0. || angles.y != 0. {
            let offset = next[tip] - next[pivot];
            let Some(axis) = offset.try_normalize() else {
                return false;
            };
            let lateral = (Vec3::X - axis * axis.x).try_normalize().unwrap_or(Vec3::Z);
            let vertical = axis.cross(lateral).normalize_or_zero();
            let turn = Quat::from_axis_angle(vertical, angles.y.to_radians())
                * Quat::from_axis_angle(lateral, angles.x.to_radians());
            next[tip] = next[pivot] + turn * offset;
            if index < 2 {
                next.peace[index] = next.peace[index].map(|v| (turn * v).normalize_or_zero());
            }
        }
        if angles.z != 0. {
            next.limb_roll[index] =
                (self.limb_roll[index] + angles.z + 180.).rem_euclid(360.) - 180.;
        }
        if next == *self || !next.valid() || !next.respects_limb_locks(self) {
            return false;
        }
        *self = next;
        true
    }
}
