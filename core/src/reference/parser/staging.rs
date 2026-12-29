//! Build the shared action and prop layout before varying cameras and lights.
use super::*;
use direction::Direction;
use interaction::Interaction;

pub(super) struct Cues<'a> {
    pub cast: &'a actors::Cast,
    pub poses: &'a [Pose],
    pub gestures: &'a [Gesture3],
    pub banned_poses: &'a [Pose],
    pub banned_gestures: &'a [Gesture3],
    pub excluded: &'a [PropKind],
    pub direction: Direction,
    pub contact: Option<Interaction>,
    pub no_up: bool,
    pub waiting: bool,
    pub leaning_wall: bool,
    pub looking_back: bool,
    pub knocking: bool,
}

pub(super) struct Layout {
    pub base: Scene,
    pub direction: Direction,
    pub spread: f32,
    pub sit: bool,
    pub shelter: bool,
    pub subject: f32,
    pub flexibility: Vec<(bool, bool)>,
}

impl Cues<'_> {
    pub(super) fn arrange(
        self,
        mut base: Scene,
        t: &Words,
        mut props: Vec<PropKind>,
    ) -> Result<Layout, CompositionIssue> {
        let Self {
            cast,
            poses,
            gestures,
            banned_poses,
            banned_gestures,
            excluded,
            direction,
            contact,
            no_up,
            waiting,
            leaning_wall,
            looking_back,
            knocking,
        } = self;
        let n = cast.actors.len();
        let has = |group: &str| phrase(t, group).is_some();
        let shelter = props.contains(&PropKind::Shelter);
        let fallback = Pose::ALL
            .iter()
            .copied()
            .find(|v| !banned_poses.contains(v))
            .ok_or(CompositionIssue::Pose)?;
        if shelter && !props.contains(&PropKind::Plane) && !excluded.contains(&PropKind::Plane) {
            props.push(PropKind::Plane)
        }
        if direction.cabin
            && !props.contains(&PropKind::Bench)
            && !props.contains(&PropKind::Chair)
            && !excluded.contains(&PropKind::Chair)
        {
            props.push(PropKind::Chair);
        }
        let mut handled = Vec::new();
        let mut assigned = vec![Gesture3::Relax; n];
        if cast.scoped {
            for (arms, a) in assigned.iter_mut().zip(&cast.actors) {
                *arms = a.arms.unwrap_or(Gesture3::Relax)
            }
        } else if gestures.len() == 1 && poses.len() == n && n > 1 && !has(actors::TOGETHER) {
            let pose_hits = POSES.iter().filter_map(|&(_, keys)| phrase(t, keys));
            let gesture_hit = GESTURES
                .iter()
                .find(|(g, _)| *g == gestures[0])
                .and_then(|(_, keys)| phrase(t, keys))
                .unwrap_or(t.len());
            let owner = pose_hits
                .filter(|&idx| idx <= gesture_hit)
                .count()
                .saturating_sub(1)
                .min(n - 1);
            assigned[owner] = gestures[0];
        } else if gestures.len() == 1 {
            assigned.fill(gestures[0]);
        } else {
            assigned[..gestures.len()].copy_from_slice(gestures);
        }
        let mut flexibility = Vec::with_capacity(n);
        for (j, arms) in assigned.into_iter().enumerate() {
            let pose = if cast.scoped {
                cast.actors[j].pose.unwrap_or(fallback)
            } else {
                poses.get(j).or(poses.first()).copied().unwrap_or(fallback)
            };
            let unspecified = if cast.scoped {
                cast.actors[j].pose.is_none()
            } else {
                poses.is_empty()
            };
            let varied = [
                Pose::Balance,
                Pose::Walk,
                Pose::Stand,
                Pose::Lunge,
                Pose::Squat,
                Pose::Stretch,
            ];
            let proposal = if arms == Gesture3::DrawCut {
                Pose::DrawCut
            } else if direction.fight {
                if j == 0 { Pose::Lunge } else { Pose::Walk }
            } else if direction.cabin {
                Pose::Sit
            } else if direction.varied {
                varied[j]
            } else {
                pose
            };
            let pose = if unspecified && !banned_poses.contains(&proposal) {
                proposal
            } else {
                pose
            };
            let proposed_arms = if direction.fight {
                if j == 0 {
                    Gesture3::Strike
                } else {
                    Gesture3::Counter
                }
            } else if direction.varied {
                [
                    Gesture3::Hips,
                    Gesture3::Relax,
                    Gesture3::Wave,
                    Gesture3::Point,
                    Gesture3::Fold,
                    Gesture3::Raise,
                ][j]
            } else {
                arms
            };
            let arms = if arms == Gesture3::Relax && !banned_gestures.contains(&proposed_arms) {
                proposed_arms
            } else {
                arms
            };
            // Explicit cues and contact-related decisions are immutable during
            // idea exploration. Props held by hands must stay registered.
            let anchored = direction.cabin
                || direction.fight
                || direction.moon
                || knocking
                || leaning_wall
                || looking_back
                || cast.actors[j].tilt.is_some()
                || matches!(
                    arms,
                    Gesture3::Cup | Gesture3::Read | Gesture3::Umbrella | Gesture3::DrawCut
                );
            let free_arms = if cast.scoped {
                cast.actors[j].arms.is_none()
            } else {
                gestures.is_empty()
            };
            flexibility.push((unspecified && !anchored, free_arms && !anchored));
            let mut f = Figure::new(pose, arms);
            cast.actors[j].apply(&mut f);
            if direction.moon && cast.actors[j].tilt.is_none() && !no_up {
                direction.aim_at_moon(&mut f);
            }
            if waiting && cast.actors[j].tilt.is_none() {
                f.gaze = -21.
            }
            if looking_back {
                f.gaze = 78.
            }
            if knocking && f.gesture == Gesture3::Point {
                let wrist = f[Joint::ShoulderR] + f.axes() * vec3(-0.044, 0.045, 0.317);
                f.move_joint(Joint::WristR, wrist);
            }
            base.figures.push(f);
        }
        let mut spread = blocking::place(&mut base.figures);
        direction.arrange(&mut base.figures);
        if let Some(mode) = contact {
            if direction.fight && !matches!(mode, interaction::Interaction::Talk) {
                return Err(CompositionIssue::Gesture);
            }
            if !direction.fight {
                interaction::arrange(mode, &mut base.figures)?;
                if let (Some(a), Some(b)) = (base.figures.first(), base.figures.last()) {
                    spread = (a.position.x - b.position.x).abs();
                }
            }
        }
        if n == 1 && shelter {
            base.figures[0].position.x = 0.133;
        }
        let seated = base.figures.iter().filter(|f| f.pose == Pose::Sit).count();
        let sit = seated > 0;
        let all_seated = sit && seated == n;
        if sit && !props.contains(&PropKind::Bench) && !props.contains(&PropKind::Chair) {
            let seat = if shelter || (all_seated && n > 1) {
                PropKind::Bench
            } else {
                PropKind::Chair
            };
            if !excluded.contains(&seat) {
                props.push(seat);
            }
        }
        for f in &base.figures {
            if let Some(p) = Prop::handheld(f) {
                handled.push(p.kind);
                base.props.push(p)
            }
        }
        for kind in props {
            if handled.contains(&kind) {
                continue;
            }
            use PropKind::*;
            if sit && matches!(kind, Chair | Bench) {
                blocking::seats(&mut base, kind);
                continue;
            }
            let at = match kind {
                Chair | Bench => vec3(0., 0., -0.497),
                Shelter => vec3(0., 0., 0.097),
                Plane => vec3(0., 0., 0.),
                Wall if leaning_wall => vec3(0., 0., -0.235),
                Wall | Window => vec3(0., 0., -0.83),
                Table => vec3(0., 0., 0.931),
                Steps => vec3(-0.62, 0., -0.419),
                Platform => vec3(0.844, 0., -0.72),
                Book | Cup => vec3(
                    0.547,
                    if has("桌|机|テーブル|table|desk") {
                        0.824
                    } else {
                        0.079
                    },
                    0.97,
                ),
                Umbrella => vec3(-0.673, 0.179, 0.126),
                _ => vec3(if n == 0 { 0. } else { 0.581 + spread * 0.5 }, 0., 0.062),
            };
            let mut p = Prop::new(kind, at);
            match kind {
                Bench => p.scale.x = (spread / 2. + 0.42).max(1.),
                Shelter => p.scale.x = (spread / 2.4 + 0.39).max(1.),
                Plane if shelter => {
                    p.scale = vec3(8., 1., 7.);
                    p.tint = [89, 103, 115]
                }
                _ => {}
            }
            base.props.push(p);
        }

        base.props.sort_by_key(|p| p.kind as usize);
        direction.set(&mut base);
        let subject = if n == 0 {
            0.48
        } else if all_seated {
            0.706
        } else if poses.contains(&Pose::Recline) {
            0.238
        } else {
            0.907
        };

        Ok(Layout {
            base,
            direction,
            spread,
            sit,
            shelter,
            subject,
            flexibility,
        })
    }
}
