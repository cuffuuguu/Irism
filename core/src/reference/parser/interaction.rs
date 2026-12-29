//! Relative placement and contact in world metres. This runs after the
//! individual rigs have their heights, gestures, depth and orientation.
use super::*;
use Joint::*;

pub(super) const HANDS: &str = "牽手|牵手|手牽手|手牵手|手拉手|拉著手|拉着手|牽著手|牵着手|牽著彼此的手|牵着彼此的手|牽著對方的手|牵着对方的手|牽住對方的手|牵住对方的手|牽著他的手|牽著她的手|牵着他的手|牵着她的手|拉著彼此的手|拉着彼此的手|十指交扣|十指緊扣|十指紧扣|手をつな|手を繋|手を取り合|手をとりあ|手を結|手を握り合|손을 잡|손잡고|손잡은|손을 맞잡|손 맞잡|holding hands|hold hands|holds hands|hand in hand|hand-in-hand|join hands|joining hands|linked hands|joining their hands|holding his hand|holding her hand|holding each other’s hand|holding each other's hand|holding each other's hands|holding each other’s hands";
pub(super) const TALK: &str = "面對面|面对面|相對而立|相对而立|相向而立|對視|对视|交談|交谈|互相聊天|聊天|對談|对谈|談話|谈话|面と向か|向かい合|向き合|話し合|会話|談笑|おしゃべり|마주 보|마주보|대화|이야기를 나누|face to face|face-to-face|facing each other|face each other|facing one another|looking at each other|talking to each other|talking together|chatting|in conversation|having a conversation|conversing";
pub(super) const BACK: &str = "背對背|背对背|背靠背|背中合わせ|背を向け合|등을 맞대|등을 맞댄|등 맞대|back to back|back-to-back|backs together";
pub(super) const SHOULDER: &str = "搭肩|勾肩搭背|勾肩|搭著肩|搭着肩|搭在肩上|搭在對方肩上|搭在对方肩上|搭在另一人的肩上|搭在對方的肩膀|搭在对方的肩膀|搭著對方的肩|搭着对方的肩|手放在肩上|手放在對方肩上|手放在对方肩上|攬肩|揽肩|摟著肩|搂着肩|手搭肩膀|手搭在肩膀|肩を組|肩に手を置|肩に手をかけ|肩を抱|어깨동무|어깨에 손을|어깨를 감싸|arm around the shoulder|arm around the shoulders|arms around shoulders|arms around each other's shoulders|arms around each other’s shoulders|hand on shoulder|hand on the shoulder|hand on the other person's shoulder|hand on the other's shoulder|hand on her shoulder|hand on his shoulder|arm around her shoulders|arm around his shoulders|arm over the shoulder|hand on the other’s shoulder|hand on the other shoulder|arms over each other’s shoulders|arms round each other's shoulders";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Interaction {
    Hands,
    Talk,
    Back,
    Shoulder,
}

pub(super) fn choose(t: &Words) -> Result<Option<Interaction>, CompositionIssue> {
    use Interaction::*;
    let contact = one(
        t,
        &[(Hands, HANDS), (Shoulder, SHOULDER)],
        CompositionIssue::Gesture,
    )?;
    let direction = one(t, &[(Talk, TALK), (Back, BACK)], CompositionIssue::Pose)?;
    // Explicit facing is already assigned by the actor parser. Preserve
    // that yaw when e.g. two figures are holding hands face to face.
    if contact.is_some() && direction == Some(Back) {
        return Err(CompositionIssue::Pose);
    }
    if direction == Some(Talk) {
        phrase(
            t,
            "談天|说话|說話|talking|talk|talks|conversation|speaking|and talking|互相|彼此|お互いに|서로",
        );
        // An explicit side-by-side arrangement takes precedence over the
        // default blocking for chat, e.g. two people chatting on a bench.
        if phrase(
            t,
            "並肩|並排|并肩|并排|横並び|並んで|나란히|side by side|side-by-side",
        )
        .is_some()
        {
            return Ok(contact);
        }
    }
    Ok(contact.or(direction))
}

fn world(f: &Figure, j: Joint) -> Vec3 {
    f.world(f[j])
}
fn available(f: &Figure, side: usize) -> bool {
    match f.gesture {
        Gesture3::Relax => true,
        Gesture3::Wave | Gesture3::Point | Gesture3::Umbrella => side == 1,
        Gesture3::WaveLeft => side == 0,
        _ => false,
    }
}

// The hand is an additional rigid segment beyond the analytical wrist IK.
// Put its tip at the contact, then swivel the elbow about the shoulder-to-
// wrist line without changing the lengths or the position of the wrist.
fn reach(f: &mut Figure, side: usize, target: Vec3, direction: Vec3, pole: Vec3) -> bool {
    let [root, elbow, wrist, hand] = ARMS[side];
    let palm = f.local(target);
    let wrist_target = f.local(target - direction * (f[wrist].distance(f[hand]) * f.scale));
    f.move_joint(wrist, wrist_target);
    if f[wrist].distance(wrist_target) > 0.00005 {
        return false;
    }
    let axis = (f[wrist] - f[root]).normalize_or_zero();
    let old = f[elbow] - f[root];
    let local_pole = Quat::from_rotation_y(-f.yaw.to_radians()) * pole;
    if let Some(outward) = local_pole.reject_from_normalized(axis).try_normalize() {
        f[elbow] =
            f[root] + axis * old.dot(axis) + outward * old.reject_from_normalized(axis).length();
    }
    f.move_joint(hand, palm);
    world(f, hand).distance(target) < 0.0001
}

fn arm_reach(f: &Figure, index: usize) -> f32 {
    let [a, b, c, d] = ARMS[index];
    (f[a].distance(f[b]) + f[b].distance(f[c]) + f[c].distance(f[d]) - 0.012) * f.scale
}

// Pick the height in the intersection of the two reach spheres nearest
// the natural resting height. Try a point in front of the hips first and
// fall back towards the line of the shoulders for very unequal heights.
fn shared_target(a: Vec3, b: Vec3, ra: f32, rb: f32) -> Option<Vec3> {
    let avg = (ra + rb) * 0.5;
    let low = (a.y + b.y) * 0.5 - 0.83 * avg;
    for z in [0.18, 0.08, 0.] {
        for fraction in [0.5, ra / (ra + rb), 0.36, 0.64] {
            let p = a.lerp(b, fraction) + Vec3::Z * (z * avg);
            let height = |o: Vec3, r: f32| {
                let h2 = r * r - (p - o).with_y(0.).length_squared();
                (h2 >= 0.).then(|| h2.sqrt())
            };
            let (Some(ha), Some(hb)) = (height(a, ra), height(b, rb)) else {
                continue;
            };
            let bottom = (a.y - ha).max(b.y - hb);
            let top = (a.y + ha).min(b.y + hb);
            if bottom <= top {
                let q = p.with_y(low.clamp(bottom, top));
                if q.distance(a) > 0.27 * ra && q.distance(b) > 0.27 * rb {
                    return Some(q);
                }
            }
        }
    }
    None
}

fn hold(left: &mut Figure, right: &mut Figure) -> Result<(), CompositionIssue> {
    // With opposing yaw use the pair of hands on the camera-facing side.
    let (i, j) = if left.yaw > 60. && right.yaw < -60. {
        (0, 1)
    } else {
        (1, 0)
    };
    if !available(left, i) || !available(right, j) {
        return Err(CompositionIssue::Gesture);
    }
    let a = world(left, ARMS[i][0]);
    let b = world(right, ARMS[j][0]);
    let q = shared_target(a, b, arm_reach(left, i), arm_reach(right, j))
        .ok_or(CompositionIssue::Pose)?;
    for (f, side, root, sign) in [(left, i, a, 1.), (right, j, b, -1.)] {
        let dir = (q - root).normalize();
        let palm = (dir + Vec3::X * (0.14 * sign)).normalize();
        // Most of the elbow's travel is behind the wrist as the hands meet.
        let pole = vec3(sign * 0.36, -0.15, -1.);
        if !reach(f, side, q, palm, pole) {
            return Err(CompositionIssue::Pose);
        }
    }
    Ok(())
}

fn shoulder(a: &mut Figure, b: &Figure, i: usize) -> bool {
    let orientation = Quat::from_rotation_y(b.yaw.to_radians()) * b.axes();
    let up = orientation * Vec3::Y;
    let forward = orientation * Vec3::Z;
    let target = world(b, ARMS[1 - i][0])
        + b.scale * (up * (0.048 * b.limb_thickness(0.1, false)) + forward * 0.016);
    let facing = (forward - up * 0.17).normalize();
    reach(a, i, target, facing, -forward + up * 0.35)
}

fn spacing(figures: &mut [Figure], mode: Interaction) {
    let center = (figures[0].position.x + figures[figures.len() - 1].position.x) * 0.5;
    let radius = |f: &Figure| {
        let shoulder = 0.186 * f.shape().shoulders;
        let half = match mode {
            Interaction::Shoulder => shoulder + 0.119 * f.build.sqrt(),
            Interaction::Hands => shoulder + 0.183 * f.build.sqrt(),
            Interaction::Back => 0.154 * f.build.sqrt(),
            Interaction::Talk => unreachable!(),
        };
        half * f.scale
    };
    figures[0].position.x = 0.;
    for i in 1..figures.len() {
        let left = &figures[i - 1];
        let right = &figures[i];
        figures[i].position.x = left.position.x + radius(left) + radius(right);
    }
    let shift = center - figures[figures.len() - 1].position.x * 0.5;
    for f in figures {
        f.position.x += shift;
    }
}

fn conversation(figures: &mut [Figure]) {
    let n = figures.len();
    for (i, f) in figures.iter_mut().enumerate() {
        if f.yaw == 0. {
            if n == 2 {
                f.yaw = if i == 0 { 90. } else { -90. };
            } else {
                let u = 2. * i as f32 / (n - 1) as f32 - 1.;
                f.yaw = -u * 67.;
                if f.position.z == 0. {
                    f.position.z = 0.28 * u * u;
                }
                if f.gaze == 0. {
                    f.gaze = if u < 0. { 22. } else { -22. };
                }
            }
        }
    }
    // Facing sitters need clearance for two sets of knees and feet.
    blocking::place(figures);
}

pub(super) fn arrange(mode: Interaction, figures: &mut [Figure]) -> Result<(), CompositionIssue> {
    use Interaction::*;
    if figures.len() < 2 {
        return Err(CompositionIssue::Count);
    }
    if figures.len() > 6 {
        return Err(CompositionIssue::Capacity);
    }
    let mut cast = figures.to_vec();
    match mode {
        Talk => conversation(&mut cast),
        Back => {
            if cast.len() != 2 {
                return Err(CompositionIssue::Count);
            }
            for (f, yaw) in cast.iter_mut().zip([-90., 90.]) {
                if f.yaw == 0. {
                    f.yaw = yaw;
                }
            }
            spacing(&mut cast, mode);
        }
        Hands | Shoulder => {
            spacing(&mut cast, mode);
            for i in 1..cast.len() {
                let (before, after) = cast.split_at_mut(i);
                let (left, right) = (&mut before[i - 1], &mut after[0]);
                if mode == Hands {
                    hold(left, right)?;
                    continue;
                }
                let l = available(left, 1);
                let r = available(right, 0);
                if !l && !r {
                    return Err(CompositionIssue::Gesture);
                }
                let prefer_left = world(left, ShoulderL).y >= world(right, ShoulderR).y - 0.06;
                // Try the taller person's hand first. The recipient can be
                // holding a prop: only the arm actually used must be free.
                let try_arm = |from: &mut Figure, to: &Figure, side: usize| {
                    if !available(from, side) {
                        return false;
                    }
                    let mut candidate = from.clone();
                    if !shoulder(&mut candidate, to, side) {
                        return false;
                    }
                    *from = candidate;
                    true
                };
                let ok = [prefer_left, !prefer_left].into_iter().any(|use_left| {
                    if use_left {
                        try_arm(left, right, 1)
                    } else {
                        try_arm(right, left, 0)
                    }
                });
                if !ok {
                    return Err(CompositionIssue::Pose);
                }
            }
        }
    }
    figures.clone_from_slice(&cast);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use Interaction::*;

    #[test]
    fn interaction_terms_work_inside_larger_instructions() {
        for (mode, aliases) in [
            (
                Hands,
                [
                    "牽著手散步",
                    "两人手拉手",
                    "手を繋いで歩く",
                    "둘이 손을 잡고",
                    "two people holding hands",
                ],
            ),
            (
                Shoulder,
                [
                    "一起搭肩",
                    "勾肩搭背",
                    "肩を組んだ二人",
                    "어깨동무",
                    "arm around her shoulders",
                ],
            ),
            (
                Talk,
                [
                    "面對面交談",
                    "两人面对面",
                    "向き合って会話",
                    "마주 보고 대화",
                    "chatting face to face",
                ],
            ),
            (
                Back,
                [
                    "背對背",
                    "两人背靠背",
                    "背中合わせ",
                    "등을 맞대고",
                    "standing back-to-back",
                ],
            ),
        ] {
            for text in aliases {
                assert_eq!(choose(&Words::new(text.into())), Ok(Some(mode)), "{text}");
            }
        }
        assert_eq!(
            choose(&Words::new("背對背又面對面".into())),
            Err(CompositionIssue::Pose)
        );
        assert_eq!(
            choose(&Words::new("牽手又搭肩".into())),
            Err(CompositionIssue::Gesture)
        );
        assert_eq!(choose(&Words::new("handbag in hand".into())), Ok(None));
    }

    #[test]
    fn walking_chain_meets_in_world_space_without_moving_the_other_hands() {
        let mut cast: Vec<_> = [1., 0.89, 1.08, 0.96, 1.11, 0.91]
            .into_iter()
            .enumerate()
            .map(|(i, scale)| {
                let mut f = Figure::new(
                    if i % 2 == 0 { Pose::Walk } else { Pose::Stand },
                    Gesture3::Relax,
                );
                if i % 2 == 0 {
                    f.set_shape(BodyShape::MALE);
                }
                f.garment.kind = GarmentKind::LongSleeve;
                f.scale = scale;
                f.style = if i % 2 == 0 {
                    ModelStyle::Anime
                } else {
                    ModelStyle::Natural
                };
                f.face.cheek = 0.04 * i as f32;
                f
            })
            .collect();
        cast[0].set_gesture(Gesture3::Wave);
        cast[5].set_gesture(Gesture3::WaveLeft);
        let original = cast.clone();
        arrange(Hands, &mut cast).unwrap();
        for pair in cast.windows(2) {
            assert!(world(&pair[0], HandL).distance(world(&pair[1], HandR)) < 0.0001);
            assert!(pair[0].position.x < pair[1].position.x);
        }
        for (a, b) in original.iter().zip(&cast) {
            assert_eq!(
                (a.garment, a.face, a.style, a.shape(), a.pose, a.gesture),
                (b.garment, b.face, b.style, b.shape(), b.pose, b.gesture)
            );
            for [s, e, w, h] in ARMS {
                for (u, v) in [(s, e), (e, w), (w, h)] {
                    assert!((a[u].distance(a[v]) - b[u].distance(b[v])).abs() < 0.00001);
                }
            }
            for j in LEGS.into_iter().flatten() {
                assert_eq!(a[j], b[j]);
            }
        }
        for (i, side) in [(0, 0), (5, 1)] {
            for j in ARMS[side] {
                assert_eq!(original[i][j], cast[i][j]);
            }
        }
    }

    #[test]
    fn shoulder_contact_and_explicit_facing_use_world_coordinates() {
        let mut pair = [
            Figure::new(Pose::Stand, Gesture3::Relax),
            Figure::new(Pose::Walk, Gesture3::Relax),
        ];
        pair[0].scale = 1.08;
        pair[1].scale = 0.94;
        let receiver = pair[1].clone();
        arrange(Shoulder, &mut pair).unwrap();
        let offset = world(&pair[0], HandL) - world(&pair[1], ShoulderR);
        assert!(offset.y > 0.023 && offset.length() < 0.070);
        for j in Joint::ALL {
            assert_eq!(pair[1][j], receiver[j]);
        }
        pair[0].yaw = 90.;
        pair[1].yaw = -90.;
        arrange(Hands, &mut pair).unwrap();
        assert!(world(&pair[0], HandR).distance(world(&pair[1], HandL)) < 0.0001);
        assert_eq!([pair[0].yaw, pair[1].yaw], [90., -90.]);
    }

    #[test]
    fn impossible_contacts_are_transactional_and_conversation_keeps_props() {
        let mut cast = vec![Figure::new(Pose::Stand, Gesture3::Relax); 3];
        cast[2].set_gesture(Gesture3::Read);
        let original = cast.clone();
        assert_eq!(arrange(Hands, &mut cast), Err(CompositionIssue::Gesture));
        assert_eq!(cast, original);
        assert_eq!(arrange(Hands, &mut cast[..1]), Err(CompositionIssue::Count));
        arrange(Talk, &mut cast).unwrap();
        assert!(cast[0].yaw > 0. && cast[2].yaw < 0.);
        assert_eq!(cast[2].gesture, Gesture3::Read);
        assert!(Prop::handheld(&cast[2]).is_some());
        let mut pair = original[..2].to_vec();
        arrange(Back, &mut pair).unwrap();
        assert_eq!([pair[0].yaw, pair[1].yaw], [-90., 90.]);
    }
}
