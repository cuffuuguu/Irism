//! Constraint-preserving search over existing pose, gesture, light and
//! lens variables. Nothing here keys on a prompt or a particular sample.
use super::*;
use direction::Direction;

#[derive(Default, Clone, Debug)]
pub(super) struct Plan {
    pub actors: Vec<(bool, bool)>,
    pub poses: Vec<Pose>,
    pub gestures: Vec<Gesture3>,
    pub framing: Direction,
    pub relational: bool,
    pub free_staging: bool,
}

mod priors;
use priors::normalize;
pub use priors::pose_weights;

/// Reproducible PCG RXS-M-XS output for composition sampling. Mixing the
/// output prevents consecutive manually entered seeds sharing the first pose.
pub(super) struct Choice(pub u32);
impl Choice {
    pub fn number(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(747796405).wrapping_add(2891336453);
        let x = ((self.0 >> ((self.0 >> 28) + 4)) ^ self.0).wrapping_mul(277803737);
        x ^ (x >> 22)
    }
    pub fn draw(&mut self) -> f32 {
        (self.number() >> 8) as f32 / 16777216.
    }
    fn pick<T: Copy>(&mut self, rows: &[(T, f32)]) -> Option<T> {
        let mut target = self.draw();
        for &(value, p) in rows {
            if target < p {
                return Some(value);
            }
            target -= p;
        }
        // Rounding of the cumulative probabilities can leave a tiny gap.
        rows.last().map(|r| r.0)
    }
}

impl Interpretation {
    /// Replay just the actor proposal stage, without lens search or rendering.
    pub fn sample_actions(&self, seed: u32) -> Vec<(Pose, Gesture3)> {
        self.draw_actions(&mut Choice(seed))
    }
    fn draw_actions(&self, rng: &mut Choice) -> Vec<(Pose, Gesture3)> {
        let mut actions = Vec::new();
        let mut used = Vec::new();
        if self.plan.framing.varied {
            for (i, &(motion, _)) in self.plan.actors.iter().enumerate() {
                if !motion && let Some(f) = self.scenes.first().and_then(|s| s.figures.get(i)) {
                    used.push(f.pose);
                }
            }
        }
        for (i, &(motion, _)) in self.plan.actors.iter().enumerate() {
            let mut options = self.pose_weights(i);
            if motion && self.plan.framing.varied && options.iter().any(|r| !used.contains(&r.0)) {
                options.retain(|r| !used.contains(&r.0));
                options = normalize(options);
            }
            let Some(pose) = rng.pick(&options) else {
                return vec![];
            };
            let Some(hands) = rng.pick(&self.gesture_weights(i, pose)) else {
                return vec![];
            };
            used.push(pose);
            actions.push((pose, hands));
        }
        actions
    }

    fn vary(&self, s: &mut Scene, rng: &mut Choice) {
        if s.locks.pose || self.anchored() {
            return;
        }
        let actions = self.draw_actions(rng);
        if actions.len() != s.figures.len() {
            return;
        }
        for (f, (pose, hands)) in s.figures.iter_mut().zip(actions) {
            if pose != f.pose {
                let gaze = f.gaze;
                f.set_pose(pose, hands);
                f.gaze = gaze;
            } else if hands != f.gesture {
                f.set_gesture(hands);
            }
        }
        if !self.plan.free_staging
            || !self.plan.framing.varied
            || s.figures.len() < 2
            || self.plan.actors.iter().any(|&(p, g)| !p || !g)
            || s.figures
                .iter()
                .any(|f| matches!(f.pose, Pose::Sit | Pose::Recline) || Prop::handheld(f).is_some())
            || s.props.iter().any(|p| {
                matches!(
                    p.kind,
                    PropKind::Chair
                        | PropKind::Bench
                        | PropKind::Cup
                        | PropKind::Book
                        | PropKind::Umbrella
                )
            })
            || s.figures.windows(2).any(|pair| {
                pair[1].position.x - pair[0].position.x < 0.32 * (pair[0].scale + pair[1].scale)
            })
        {
            return;
        }
        // Keep screen order in the original blocking. Moving figures favour
        // staggered depth and a visible stride. Others favour smaller turns.
        for f in &mut s.figures {
            let moving = matches!(f.pose, Pose::Run | Pose::Walk | Pose::Leap | Pose::Lunge);
            let (depth, turn) = if moving {
                (
                    rng.pick(&[(-0.16, 0.35), (0.15, 0.45), (0., 0.2)]),
                    rng.pick(&[(-14., 0.4), (14., 0.4), (0., 0.2)]),
                )
            } else {
                (
                    rng.pick(&[(0., 0.54), (-0.08, 0.23), (0.08, 0.23)]),
                    rng.pick(&[(0., 0.46), (-7., 0.27), (7., 0.27)]),
                )
            };
            f.position.z += depth.unwrap_or_default();
            f.yaw += turn.unwrap_or_default();
        }
        blocking::place(&mut s.figures);
    }

    fn vary_light(&self, scene: &mut Scene, base: &Scene, rng: &mut Choice) {
        if scene.locks.light || self.plan.framing.moon {
            return;
        }
        let pose = scene.figures.first().map(|f| f.pose);
        let source = if self.free_light {
            rng.pick(&self.light_weights(pose))
                .map(|idx| &self.scenes[idx])
                .unwrap_or(base)
        } else {
            base
        };
        let mut lamp = source.light;
        let orbit = Quat::from_rotation_y((scene.camera.yaw - source.camera.yaw).to_radians());
        lamp.position = lamp.aim + orbit * (lamp.position - lamp.aim);
        if self.free_light {
            // Adjust intensity and fill together. Never jitter the bearing
            // across a forbidden sector or edit the authored colour.
            let ratios = if self.waiting || self.moods.contains(&Mood::Calm) {
                [((0.86, 1.26), 0.58), ((1., 1.), 0.32), ((1.18, 0.83), 0.1)]
            } else if self.moods.contains(&Mood::Tense)
                || matches!(pose, Some(Pose::Run | Pose::Lunge | Pose::Leap))
            {
                [((1.25, 0.74), 0.62), ((1., 1.), 0.26), ((0.88, 1.2), 0.12)]
            } else {
                [((1., 1.), 0.5), ((0.88, 1.18), 0.29), ((1.15, 0.87), 0.21)]
            };
            if let Some((key, fill)) = rng.pick(&ratios) {
                lamp.power = (lamp.power * key).clamp(0., 8.);
                lamp.ambient = (lamp.ambient * fill).clamp(0., 2.);
            }
        }
        scene.light = lamp;
    }
}

fn separation(a: &Scene, b: &Scene) -> f32 {
    let x = a.camera;
    let y = b.camera;
    let turn = ((x.yaw - y.yaw + 180.).rem_euclid(360.) - 180.).abs() / 57.;
    let pitch = (x.pitch - y.pitch).abs() / 33.;
    let framing = (x.distance / y.distance).ln().abs() / 0.55;
    let lens = (x.fov - y.fov).abs() / 24.;
    let tilt = (x.roll - y.roll).abs() / 21.;
    let pose = a
        .figures
        .iter()
        .zip(&b.figures)
        .map(|(f, g)| {
            if f.pose != g.pose {
                1.
            } else if f.gesture != g.gesture {
                0.52
            } else {
                0.
            }
        })
        .sum::<f32>()
        / a.figures.len().max(1) as f32;
    let light = (a.light.position - b.light.position).length() / 3.;
    (turn * turn + pitch * pitch + framing * framing + lens * lens + tilt * tilt)
        .sqrt()
        .min(1.6)
        + pose
        + light.min(1.) * 0.34
}

/// Draw without replacement. A unit of additional screen-space loss reduces
/// the probability by roughly a factor of three. Discard severe outliers,
/// then recompute novelty against the closest selected shot at each draw.
pub(super) fn pick_three(mut pool: Vec<(Scene, f32)>, entropy: &mut Choice) -> Vec<Scene> {
    pool.retain(|(_, cost)| cost.is_finite());
    let best = pool.iter().map(|r| r.1).fold(f32::INFINITY, f32::min);
    pool.retain(|(_, cost)| *cost <= best + 5. && (*cost < 10. || best >= 10.));
    let mut chosen = Vec::new();
    while chosen.len() < 3 && !pool.is_empty() {
        let weights = normalize(
            pool.iter()
                .enumerate()
                .map(|(i, (s, cost))| {
                    let distance = chosen
                        .iter()
                        .map(|prev| separation(s, prev))
                        .fold(1.5_f32, f32::min);
                    let novelty = 0.035 + distance.powi(2);
                    let readability = (-(cost - best) * 1.15).exp();
                    (i, readability * novelty)
                })
                .collect(),
        );
        let Some(index) = entropy.pick(&weights) else {
            break;
        };
        let (scene, _) = pool.swap_remove(index);
        pool.retain(|(other, _)| *other != scene && separation(&scene, other) > 0.09);
        chosen.push(scene);
    }
    chosen
}

/// The artist asks for a new composition, as distinct from moving just
/// the camera. Re-interpret the original description; existing artwork,
/// hand-edits and the selected layer are never read or modified.
pub fn explore_scene(text: &str, seed: u32) -> Result<Interpretation, CompositionIssue> {
    let mut study = interpret_scene(text)?;
    let mut entropy = Choice(seed);
    let free = CameraFreedom::from(&study);
    let allow_motion = study.plan.actors.iter().any(|&(a, b)| a || b) && !study.anchored();
    if !free.direction && !free.elevation && !free.distance && !study.free_light && !allow_motion {
        return Ok(study);
    }
    let mut pool = Vec::new();
    for sample in 0..7 {
        let base = &study.scenes[sample % study.scenes.len()];
        let mut scene = base.clone();
        study.vary(&mut scene, &mut entropy);
        let mut proposals = alternate_views(&scene, free, entropy.number());
        if proposals.is_empty() {
            proposals.push(scene);
        }
        for mut proposal in proposals {
            let c = proposal.camera;
            study.vary_light(&mut proposal, base, &mut entropy);
            if !proposal.valid() {
                continue;
            }
            let loss = views::readability::cost(&proposal, c) + atlas::light_penalty(&proposal);
            pool.push((proposal, loss));
        }
    }
    let choices = pick_three(pool, &mut entropy);
    if !choices.is_empty() {
        study.scenes = choices;
    }
    Ok(study)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shot(yaw: f32, cost: f32) -> (Scene, f32) {
        let mut scene = Scene::default();
        scene.camera.yaw = yaw;
        (scene, cost)
    }

    #[test]
    fn seeded_selection_favours_visibility_without_fixing_the_winner() {
        let pool = vec![shot(0., 0.), shot(58., 1.), shot(-60., 14.), shot(0., 0.)];
        let mut surprise = 0;
        for seed in 0..256 {
            let picks = pick_three(pool.clone(), &mut Choice(seed));
            assert_eq!(picks.len(), 2);
            assert_ne!(picks[0], picks[1]);
            assert!(picks.iter().all(|s| s.camera.yaw >= 0.));
            surprise += usize::from(picks[0].camera.yaw == 58.);
        }
        assert!((1..128).contains(&surprise));
    }

    #[test]
    fn after_the_first_pick_a_new_direction_is_more_likely() {
        let pool = vec![shot(0., 0.), shot(10., 0.), shot(100., 0.)];
        let mut new_angle = 0;
        let mut near = 0;
        for seed in 0..256 {
            let picks = pick_three(pool.clone(), &mut Choice(seed));
            if picks[0].camera.yaw == 0. {
                if picks[1].camera.yaw == 100. {
                    new_angle += 1;
                } else {
                    near += 1;
                }
            }
        }
        assert!(new_angle > near);
    }
}
