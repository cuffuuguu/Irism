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
        if s.locks.pose
            || self.anchored()
            || s.figures
                .iter()
                .any(|f| f.peace.iter().any(Option::is_some))
        {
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
            || s.figures.iter().any(|f| {
                matches!(f.pose, Pose::Sit | Pose::Recline)
                    || matches!(
                        f.gesture,
                        Gesture3::Cup | Gesture3::Read | Gesture3::Umbrella
                    )
            })
            || !s.props.is_empty()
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

fn view_gap(x: Camera, y: Camera) -> f32 {
    let turn = ((x.yaw - y.yaw + 180.).rem_euclid(360.) - 180.).abs() / 57.;
    let pitch = (x.pitch - y.pitch).abs() / 33.;
    // A zoom and an opposing dolly can be nearly the same drawing.
    // Compare the projected gate, weight lens-only changes less, and
    // count a lateral reframe even when the lens has not changed.
    let gate = |c: Camera| (c.distance * (c.fov.to_radians() * 0.5).tan()).max(0.001);
    let framing = (gate(x) / gate(y)).ln().abs() / 0.41;
    let lens = (x.fov - y.fov).abs() / 52.;
    let delta = x.focus - y.focus;
    let pan = |c: Camera| {
        let (right, up, _) = c.basis();
        delta.dot(right).hypot(delta.dot(up))
    };
    let shift = pan(x).max(pan(y)) / (gate(x) + gate(y));
    let tilt = (x.roll - y.roll).abs() / 21.;
    (turn * turn
        + pitch * pitch
        + framing * framing
        + lens * lens
        + tilt * tilt
        + 4. * shift * shift)
        .sqrt()
        .min(1.6)
}

fn separation(a: &Scene, b: &Scene) -> f32 {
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
    view_gap(a.camera, b.camera) + pose + light.min(1.) * 0.34
}

/// Draw without replacement. A unit of additional screen-space loss reduces
/// the probability by roughly a factor of three. Discard severe outliers,
/// then recompute novelty against the closest selected shot at each draw.
pub(super) fn pick_three(mut pool: Vec<(Scene, f32)>, entropy: &mut Choice) -> Vec<Scene> {
    pool.retain(|(_, cost)| cost.is_finite());
    let best = pool.iter().map(|r| r.1).fold(f32::INFINITY, f32::min);
    pool.retain(|(_, cost)| *cost <= best + 5. && (*cost < 10. || best >= 10.));
    let mut chosen: Vec<Scene> = Vec::new();
    while chosen.len() < 3 && !pool.is_empty() {
        // A different light cannot stand in for a different view if another
        // readable view is available. When the lens is constrained, retain
        // pose/lighting alternatives instead of inventing a camera move.
        let fresh = |s: &Scene| chosen.iter().all(|p| view_gap(p.camera, s.camera) >= 0.32);
        let has_fresh = pool.iter().any(|(s, cost)| *cost <= best + 1.5 && fresh(s));
        let weights = normalize(
            pool.iter()
                .enumerate()
                .filter(|(_, (s, _))| !has_fresh || fresh(s))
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
            // Camera-only comparisons must never move the actor. This path
            // creates a fresh composition, so re-solve the requested hand in
            // the new lens before testing its readability.
            if proposal
                .figures
                .iter()
                .any(|f| f.peace.iter().any(Option::is_some))
            {
                proposal.aim_signs(base, 1.);
                if free.distance
                    && base.figures.len() == 1
                    && base.camera.distance < 1.65 * base.figures[0].scale
                {
                    proposal.fit_foreground(1.);
                }
            }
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
