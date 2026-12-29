//! Authored relative frequencies, not learned confidence. Sample posture first,
//! then hands conditional on posture. Zero support is removed before drawing.
use super::*;

pub(super) fn normalize<T>(mut rows: Vec<(T, f32)>) -> Vec<(T, f32)> {
    rows.retain(|(_, w)| w.is_finite() && *w > 0.);
    let total: f32 = rows.iter().map(|r| r.1).sum();
    for (_, w) in &mut rows {
        *w /= total;
    }
    rows.sort_by(|a, b| b.1.total_cmp(&a.1));
    rows
}

pub fn pose_weights(text: &str, actor: usize) -> Result<Vec<(Pose, f32)>, CompositionIssue> {
    let study = interpret_scene(text)?;
    if actor >= study.plan.actors.len() {
        return Err(CompositionIssue::Count);
    }
    Ok(study.pose_weights(actor))
}

impl Interpretation {
    fn still(&self) -> bool {
        self.moods.contains(&Mood::Quiet) || self.moods.contains(&Mood::Calm)
    }
    fn active(&self) -> bool {
        self.plan.framing.dynamic || self.moods.contains(&Mood::Tense)
    }
    pub(super) fn anchored(&self) -> bool {
        let h = self.plan.framing;
        self.plan.relational || h.cabin || h.fight || h.moon
    }
    /// Normalized proposal priors, before group uniqueness and visibility
    /// tests. A fixed actor has unit mass. Forbidden values are absent.
    pub fn pose_weights(&self, actor: usize) -> Vec<(Pose, f32)> {
        use Pose::*;
        let Some(s) = self.scenes.first() else {
            return vec![];
        };
        let Some(f) = s.figures.get(actor) else {
            return vec![];
        };
        let banned = &self.plan.poses;
        if s.locks.pose || self.anchored() || !self.plan.actors.get(actor).is_some_and(|a| a.0) {
            return if banned.contains(&f.pose) {
                vec![]
            } else {
                vec![(f.pose, 1.)]
            };
        }
        let h = self.plan.framing;
        // Do not invent seated support, ground contact or held equipment.
        // Waiting shifts weight to a resting leg. A portrait prioritizes a
        // stable silhouette. A moving street scene favours a walking stride.
        let options = [
            Stand, Balance, Lean, Walk, Squat, Kneel, Stretch, Lunge, Run, Leap,
        ];
        let weights = if self.waiting {
            [39., 45., 10., 3., 1., 0.5, 1.5, 0., 0., 0.]
        } else if h.portrait || h.close {
            [42., 36., 14., 3., 1., 1., 2., 0.5, 0.3, 0.2]
        } else if self.active() {
            [4., 7., 5., 11., 6., 3., 5., 19., 26., 14.]
        } else if self.still() {
            [35., 31., 12., 14., 2., 2., 2., 1., 0.6, 0.4]
        } else if h.street {
            [16., 20., 7., 35., 3., 2., 3., 3., 9., 2.]
        } else {
            [22., 21., 10., 17., 5., 3., 7., 6., 6., 3.]
        };
        let mut rows = Vec::new();
        for (pose, mut weight) in options.into_iter().zip(weights) {
            if banned.contains(&pose) {
                continue;
            }
            if h.low && matches!(pose, Lunge | Leap | Run) {
                weight *= 1.6;
            }
            if !self.plan.actors[actor].1 {
                // A planted stance supports a punch or outstretched arm.
                if matches!(
                    f.gesture,
                    Gesture3::Strike | Gesture3::Counter | Gesture3::Point
                ) && matches!(pose, Lunge | Balance | Stand)
                {
                    weight *= 2.5;
                }
                if matches!(f.gesture, Gesture3::Fold | Gesture3::Hips)
                    && matches!(pose, Stand | Balance)
                {
                    weight *= 2.;
                }
            }
            rows.push((pose, weight));
        }
        let rows = normalize(rows);
        if rows.is_empty() && !banned.contains(&f.pose) {
            vec![(f.pose, 1.)]
        } else {
            rows
        }
    }

    /// Hand proposals conditional on the selected pose. Holding a requested
    /// object is never changed by an unconstrained gesture draw.
    pub fn gesture_weights(&self, actor: usize, pose: Pose) -> Vec<(Gesture3, f32)> {
        use Gesture3::*;
        let Some(s) = self.scenes.first() else {
            return vec![];
        };
        let Some(f) = s.figures.get(actor) else {
            return vec![];
        };
        let banned = &self.plan.gestures;
        if s.locks.pose || self.anchored() || !self.plan.actors.get(actor).is_some_and(|a| a.1) {
            return if banned.contains(&f.gesture) {
                vec![]
            } else {
                vec![(f.gesture, 1.)]
            };
        }
        let hands = [Relax, Fold, Hips, Point, Open, Raise, Wave, WaveLeft];
        let weights = match pose {
            Pose::Run | Pose::Leap | Pose::Lunge | Pose::Stretch => {
                if self.active() {
                    [30., 0., 0., 26., 26., 14., 2., 2.]
                } else {
                    [44., 0., 0., 17., 21., 12., 3., 3.]
                }
            }
            Pose::Sit | Pose::Kneel | Pose::Squat | Pose::Recline | Pose::Lean => {
                if self.waiting || self.still() {
                    [74., 24., 0., 2., 0., 0., 0., 0.]
                } else {
                    [56., 23., 0., 9., 4., 0., 4., 4.]
                }
            }
            _ if self.waiting => [63., 24., 7., 2., 0., 0., 2., 2.],
            _ if self.still() || self.plan.framing.portrait => [51., 28., 12., 3., 2., 0., 2., 2.],
            _ if self.moods.contains(&Mood::Warm) => [34., 6., 8., 5., 15., 4., 14., 14.],
            _ => [33., 15., 15., 12., 9., 4., 6., 6.],
        };
        normalize(
            hands
                .into_iter()
                .zip(weights)
                .filter(|(g, _)| !banned.contains(g))
                .collect(),
        )
    }

    /// Light candidates are restricted to the parser's already validated
    /// setups. The index refers to the source scene in this interpretation.
    pub fn light_weights(&self, pose: Option<Pose>) -> Vec<(usize, f32)> {
        let moving = matches!(pose, Some(Pose::Run | Pose::Leap | Pose::Lunge));
        let mut rows = Vec::new();
        for (i, s) in self.scenes.iter().enumerate() {
            if !self.free_light || s.locks.light || self.plan.framing.moon {
                return vec![(i, 1.)];
            }
            let local = Quat::from_rotation_y(-s.camera.yaw.to_radians())
                * (s.light.position - s.light.aim);
            let rim = local.z < 0.;
            let high = local.y > local.x.abs().max(local.z.abs());
            let mut weight = if self.waiting || self.still() || self.plan.framing.portrait {
                if rim {
                    1.
                } else if high {
                    5.
                } else {
                    4.
                }
            } else if moving || self.active() {
                if rim { 5. } else { 1.5 }
            } else if s.environment == Environment::Night || s.rain {
                if high {
                    4.
                } else if rim {
                    3.
                } else {
                    1.
                }
            } else if rim {
                2.
            } else {
                3.
            };
            if self.moods.contains(&Mood::Warm) && s.light.warmth > 0. {
                weight *= 1.6;
            }
            rows.push((i, weight));
        }
        normalize(rows)
    }
}
