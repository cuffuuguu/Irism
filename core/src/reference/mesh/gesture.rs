//! Plain studio guides aligned with the grip. No pose-specific imported art.
use super::*;

fn grip(f: &Figure, i: usize) -> (Vec3, Vec3) {
    let [_, _, wrist, palm] = ARMS[i].map(|j| f[j]);
    let along = (palm - wrist).try_normalize().unwrap_or(Vec3::Z);
    let basis = f.axes();
    let cut = f.gesture == Gesture3::DrawCut;
    let towards = if cut {
        if i == 0 {
            vec3(-1., 0.47, 0.038)
        } else {
            vec3(-0.785, 0.34, 0.58)
        }
    } else {
        Vec3::Y
    };
    let shaft = (basis * towards)
        .reject_from_normalized(along)
        .try_normalize()
        .unwrap_or_else(|| along.any_orthonormal_vector());
    let mut inward = shaft.cross(along);
    let want = if cut && i == 0 {
        -(basis * Vec3::Y)
    } else {
        (basis * Vec3::X) * if i == 0 { 1. } else { -1. }
    };
    if inward.dot(want) < 0. {
        inward = -inward;
    }
    (shaft, inward)
}
impl Sculpt {
    pub(super) fn action_hand(&mut self, f: &Figure, i: usize) {
        let [_, _, wrist, palm] = ARMS[i].map(|j| f[j]);
        let (dir, inward) = grip(f, i);
        self.closed_hand(wrist, palm, dir, inward);
    }
}
