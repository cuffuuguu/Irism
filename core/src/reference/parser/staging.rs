//! Arrange actors and gestures before varying cameras and lights.
use super::*;
use direction::Direction;
use interaction::Interaction;

pub(super) struct Cues<'a> {
    pub cast: &'a actors::Cast,
    pub poses: &'a [Pose],
    pub gestures: &'a [Gesture3],
    pub banned_poses: &'a [Pose],
    pub banned_gestures: &'a [Gesture3],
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
        shelter: bool,
    ) -> Result<Layout, CompositionIssue> {
        let Self {
            cast,
            poses,
            gestures,
            banned_poses,
            banned_gestures,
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
        // "Walk towards one another" specifies travel as well as orientation.
        // A plain "facing" cue can also describe seated or stationary figures.
        let approaching = n == 2
            && !cast.scoped
            && !direction.fight
            && !direction.cabin
            && !direction.shoulder
            && !banned_poses.contains(&Pose::Walk)
            && poses.iter().all(|p| *p == Pose::Walk)
            && matches!(contact, None | Some(Interaction::Talk))
            && has(
                "相向而行|相向走|相向行走|迎面而行|朝彼此走|朝對方走|朝对方走|向かい合って歩|서로를 향해 걷|walking towards each other|walking toward each other|walk towards each other|walk toward each other",
            );
        let fallback = Pose::ALL
            .iter()
            .copied()
            .find(|v| !banned_poses.contains(v))
            .ok_or(CompositionIssue::Pose)?;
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
            } else if approaching {
                Pose::Walk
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
            // idea exploration, even when a gesture implies a held object.
            let anchored = direction.cabin
                || approaching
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
        if approaching {
            base.figures[0].yaw = 90.;
            base.figures[1].yaw = -90.;
        }
        if !direction.fight
            && !direction.shoulder
            && !direction.cabin
            && base.figures.iter().all(|f| f.pose == Pose::Walk)
            && side_by_side_walk(&base.description)
        {
            arrange_walking_group(&mut base);
            if let (Some(a), Some(b)) = (base.figures.first(), base.figures.last()) {
                spread = (a.position.x - b.position.x).abs();
            }
        }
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
        // Furniture and handheld objects are supplied by the artist.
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
