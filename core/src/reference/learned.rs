//! V5 returns local joint hypotheses. Heading, contact, materials and
//! camera are document state. Never let a skeleton replace those fields.
use super::*;
use Joint::*;
pub type JointSet = [[f32; 3]; 20];
pub type Hypotheses = [JointSet; 4];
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
fn arm(j: Joint) -> bool {
    matches!(j, ElbowL | WristL | HandL | ElbowR | WristR | HandR)
}
fn direction(f: &Figure, a: Joint, b: Joint) -> Vec3 {
    (f[b] - f[a]).normalize_or_zero()
}
fn body_distance(a: &Figure, b: &Figure) -> f32 {
    let mut loss = 3. * (a[Pelvis].y - b[Pelvis].y).powi(2);
    for (i, j) in EDGES {
        if arm(j) {
            continue;
        }
        loss += direction(a, i, j).distance_squared(direction(b, i, j))
            * match j {
                ToeL | ToeR => 0.25,
                Chest | Neck => 1.5,
                _ => 1.,
            };
    }
    loss
}
fn mirrored(f: &Figure) -> Figure {
    let mut copy = f.clone();
    let flip = |v: Vec3| vec3(-v.x, v.y, v.z);
    for (a, b) in [
        (ShoulderR, ShoulderL),
        (ElbowR, ElbowL),
        (WristR, WristL),
        (HandR, HandL),
        (HipR, HipL),
        (KneeR, KneeL),
        (AnkleR, AnkleL),
        (ToeR, ToeL),
    ] {
        copy[a] = flip(f[b]);
        copy[b] = flip(f[a]);
    }
    for j in [Pelvis, Chest, Neck, Head] {
        copy[j] = flip(f[j]);
    }
    copy
}
/// A geometry-only diagnostic independent from the semantic label on the rig.
pub fn closest_body(f: &Figure) -> Pose {
    let mirror = mirrored(f);
    Pose::ALL
        .into_iter()
        .map(|pose| {
            let template = Figure::new(pose, Gesture3::Relax);
            (
                pose,
                body_distance(f, &template).min(body_distance(&mirror, &template)),
            )
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap()
        .0
}
pub fn predicted_figure(points: &JointSet) -> Option<Figure> {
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
    let Some(rig) = predicted_figure(&points) else {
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
    /// Rank actual model candidates using explicit constraints only. A bare
    /// default Stand must never bias unknown action descriptions toward standing.
    pub fn estimate_edit(
        &self,
        i: usize,
        batch: &Hypotheses,
        body_hint: bool,
        arms_only: bool,
        contacts: bool,
    ) -> Option<SceneEdit> {
        if self.locks.pose {
            return None;
        }
        let f = self.figures.get(i)?;
        let mut best = None;
        let mut cost = f32::INFINITY;
        for points in batch {
            let Some(mut rig) = predicted_figure(points) else {
                continue;
            };
            if rig.shape() != f.shape() && !rig.set_shape(f.shape()) {
                continue;
            }
            let mut score = if body_hint && !arms_only {
                body_distance(&rig, f)
            } else {
                0.
            };
            if f.gesture != Gesture3::Relax || contacts {
                for (a, b) in [(ShoulderR, WristR), (ShoulderL, WristL)] {
                    score += direction(f, a, b).distance_squared(direction(&rig, a, b));
                }
            }
            let lowest = Joint::ALL
                .into_iter()
                .map(|j| rig[j].y)
                .fold(f32::INFINITY, f32::min);
            score += 100. * lowest.min(0.).powi(2);
            if score < cost {
                cost = score;
                best = Some(rig);
            }
        }
        let rig = best?;
        let pose = if arms_only || body_hint {
            f.pose
        } else {
            closest_body(&rig)
        };
        let mut out = f.clone();
        if !arms_only {
            out[Pelvis] = rig[Pelvis];
        }
        let signed=f.peace.iter().any(Option::is_some);
        let rotate = f.axes() * rig.axes().inverse();
        for (a, b) in EDGES {
            if arms_only && !arm(b) {
                continue;
            }
            let mut v = direction(&rig, a, b);
            if arms_only {
                v = rotate * v;
            }
            // Bound a large disagreement using the specified joint chain.
            // Retain the inferred direction for every unconstrained bone.
            let expected = direction(f, a, b);
            let dot = v.dot(expected);
            if signed && matches!(b, Chest | Neck | Head | ShoulderL | ShoulderR) {
                // Camera-relative targets are solved against these sockets.
                // Preserve their pitch and twist when applying a proposal.
                v=expected;
            } else if arm(b) && (f.gesture != Gesture3::Relax || contacts) && dot < 0.88 {
                v = v
                    .lerp(expected, if contacts { 0.88 } else { 0.72 })
                    .normalize_or_zero();
            } else if body_hint && !arm(b) && dot < 0.55 {
                v = v.lerp(expected, 0.6).normalize_or_zero();
            }
            out[b] = out[a] + v * f[b].distance(f[a]);
        }
        if !arms_only {
            let floor = Joint::ALL
                .into_iter()
                .map(|j| out[j].y)
                .fold(f32::INFINITY, f32::min);
            let offset = if pose == Pose::Leap {
                (-floor).max(0.)
            } else {
                0.03 - floor
            };
            for j in Joint::ALL {
                out[j].y += offset;
            }
        }
        if contacts || f.reach.is_some() {
            for hand in [HandR, HandL] {
                out.move_joint(hand, f[hand]);
            }
        }
        // The 20-joint network has no fingers. Keep the solved wrist chain
        // and the artist's explicit reach when transferring a body candidate.
        for (side,[shoulder,elbow,wrist,hand]) in ARMS.into_iter().enumerate() {
            if f.peace[side].is_some() {
                let delta=out[shoulder]-f[shoulder];
                for j in [elbow,wrist,hand]{out[j]=f[j]+delta;}
            }
        }
        let points = Joint::ALL.map(|j| out[j].to_array());
        predicted_figure(&points)?;
        Some(SceneEdit::Estimate(i, points, pose))
    }
}
