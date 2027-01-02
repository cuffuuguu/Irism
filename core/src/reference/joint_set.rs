//! Validate local joint transforms without changing scene or camera state.
use super::*;
use Joint::*;
pub type JointSet = [[f32; 3]; 20];
const EDGES: [(Joint, Joint); 19] = [
    (Pelvis, Chest),
    (Chest, Neck),
    (Neck, Head),
    (Chest, ShoulderR),
    (ShoulderR, ElbowR),
    (ElbowR, WristR),
    (WristR, HandR),
    (Chest, ShoulderL),
    (ShoulderL, ElbowL),
    (ElbowL, WristL),
    (WristL, HandL),
    (Pelvis, HipR),
    (HipR, KneeR),
    (KneeR, AnkleR),
    (AnkleR, ToeR),
    (Pelvis, HipL),
    (HipL, KneeL),
    (KneeL, AnkleL),
    (AnkleL, ToeL),
];
fn validated_figure(points: &JointSet) -> Option<Figure> {
    let mut rig = Figure::new(Pose::Stand, Gesture3::Relax);
    for (j, p) in Joint::ALL.into_iter().zip(points) {
        rig[j] = Vec3::from_array(*p);
    }
    if !rig.valid()
        || EDGES
            .iter()
            .any(|&(a, b)| !(0.015..1.1).contains(&rig[a].distance(rig[b])))
        || rig[ShoulderR].distance(rig[ShoulderL]) < 0.10
        || rig[Neck].distance(rig[Pelvis]) < 0.15
    {
        return None;
    }
    Some(rig)
}
fn install(f: &mut Figure, points: JointSet, pose: Pose) -> bool {
    let Some(rig) = validated_figure(&points) else {
        return false;
    };
    f.pose = pose;
    for j in Joint::ALL {
        f[j] = rig[j];
    }
    true
}
impl Scene {
    pub(super) fn apply_estimate(&mut self, i: usize, points: JointSet, pose: Pose) -> bool {
        if self.locks.pose {
            return false;
        }
        self.figures
            .get_mut(i)
            .is_some_and(|f| install(f, points, pose))
    }
}
