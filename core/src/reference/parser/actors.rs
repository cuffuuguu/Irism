use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Left,
    Right,
    Middle,
    Front,
    Back,
    Index(usize),
}
use self::Role::*;
const ROLES: &[(Role, &str)] = &[
    (
        Left,
        "左邊|左側|左方|左の人|左側の人|左は|左に|向かって左|on the left|at left|left person|left figure|leftmost|left:",
    ),
    (
        Right,
        "右邊|右側|右方|右の人|右側の人|右は|右に|向かって右|on the right|at right|right person|right figure|rightmost|right:",
    ),
    (
        Middle,
        "中間|中央|真ん中|in the middle|in the center|in the centre|middle person|center figure|center:",
    ),
    (
        Front,
        "前排|前方的人|前面的人|前景|手前|前列|foreground|front row|in front",
    ),
    (
        Back,
        "後排|後方的人|後面的人|後景|奥の人|後列|background|back row|at the back",
    ),
    (
        Index(0),
        "第一人|第一位|第一個|一人目|1人目|第1人|第1位|first person|first figure|the first|figure 1|person 1",
    ),
    (
        Index(1),
        "第二人|第二位|第二個|二人目|2人目|第2人|第2位|second person|second figure|the second|figure 2|person 2|另一人|另一位|另一個人|もう一人|the other|another person|another figure",
    ),
    (
        Index(2),
        "第三人|第三位|第三個|三人目|3人目|第3人|第3位|third person|third figure|the third|figure 3|person 3",
    ),
    (
        Index(3),
        "第四人|第四位|第四個|四人目|4人目|第4人|第4位|fourth person|fourth figure|the fourth|figure 4|person 4",
    ),
    (
        Index(4),
        "第五人|第五位|第五個|五人目|5人目|第5人|第5位|fifth person|fifth figure|the fifth|figure 5|person 5",
    ),
    (
        Index(5),
        "第六人|第六位|第六個|六人目|6人目|第6人|第6位|sixth person|sixth figure|the sixth|figure 6|person 6",
    ),
];
pub(super) const DOWN: &str = "低頭|垂頭|俯首|うつむ|俯く|下を向|下を見|頭を下げ|looking down|looks down|head down|head bowed|bowed head|bowing her head|bowing his head";
pub(super) const UP: &str = "抬頭|仰頭|上を向|上を見る|looking up|looks up|head raised";
pub(super) const TOGETHER: &str = "都|一起|兩人都|二人とも|みんな|全員|both of them|each holding|both holding|everyone|all of them";
const FACING: &str =
    "面對面|相對而立|相視|向かい合|向き合|face to face|face-to-face|facing each other";
const AWAY: &str = "背對背|背中合わせ|back to back|back-to-back";
const SIDE: &str = "並排|並肩|一字排開|横並び|並んで|side by side|side-by-side";

fn markers(t: &Words) -> Vec<(usize, usize, Role)> {
    let mut hits = vec![];
    for &(role, aliases) in ROLES {
        for alias in aliases.split('|') {
            for (i, _) in t.match_indices(alias) {
                let end = i + alias.len();
                if !boundary(t, i, alias)
                    || t[end..].starts_with('光')
                    || t[end..].starts_with("打光")
                    || t[..i].ends_with("light ")
                    || t[..i].ends_with("lighting ")
                {
                    continue;
                }
                hits.push((i, end, role))
            }
        }
    }
    hits.sort_by_key(|&(i, end, _)| (i, std::cmp::Reverse(end)));
    let mut last = 0;
    hits.retain(|&(i, end, _)| {
        if i < last {
            return false;
        }
        last = end;
        t.note(i, end - i);
        true
    });
    hits
}
impl Role {
    fn index(self, n: usize) -> usize {
        match self {
            Left | Front => 0,
            Right | Back => n.saturating_sub(1),
            Middle => n / 2,
            Index(i) => i,
        }
    }
}

pub(super) fn edit_target(scene: &Scene, t: &Words) -> Result<usize, EditIssue> {
    let n = scene.figures.len();
    if n == 0 {
        return Err(EditIssue::Figure);
    }
    let hits = markers(t);
    if hits.is_empty() && n == 1 {
        return Ok(0);
    }
    // A model preset can identify an actor only if exactly one matches.
    // Do not guess from manually sculpted proportions or screen position.
    if hits.is_empty()
        && (appearance::Appearance::parse(t).map_err(EditIssue::Parse)?
            != appearance::Appearance::default()
            || physique::parse(t).map_err(EditIssue::Parse)?.bust.is_some()
            || dress::parse(t).map_err(EditIssue::Parse)?.is_some())
        && let Some(preset) = physique::named_preset(t).map_err(EditIssue::Parse)?
    {
        let mut matching = scene
            .figures
            .iter()
            .enumerate()
            .filter(|(_, f)| f.base == preset);
        let (i, _) = matching.next().ok_or(EditIssue::Figure)?;
        return matching
            .next()
            .is_none()
            .then_some(i)
            .ok_or(EditIssue::Figure);
    }
    let mut chosen = None;
    for (_, _, role) in hits {
        let mut order: Vec<_> = (0..n).collect();
        // Directional references follow the current image, not world X/Z.
        // Ordinals remain stable across camera edits.
        let (x,_,z)=scene.camera.basis();
        let key=|i:usize| {
            let f=&scene.figures[i];
            let relative=f.world(f[Joint::Pelvis])-scene.camera.eye();
            let depth=relative.dot(z);
            if matches!(role,Front|Back){depth}else{relative.dot(x)/depth.max(0.01)}
        };
        order.sort_by(|&a,&b|key(a).total_cmp(&key(b)));
        let i = role.index(n);
        if i >= n || role == Middle && n.is_multiple_of(2) {
            return Err(EditIssue::Figure);
        }
        let j = if matches!(role, Index(_)) {
            i
        } else {
            order[i]
        };
        if chosen.replace(j).is_some_and(|old| old != j) {
            return Err(EditIssue::Figure);
        }
    }
    chosen.ok_or(EditIssue::Figure)
}

#[derive(Default, Clone, Copy)]
pub(super) struct Actor {
    pub appearance: appearance::Appearance,
    pub physique: physique::Traits,
    pub garment: Option<Garment>,
    pub pose: Option<Pose>,
    pub arms: Option<Gesture3>,
    pub tilt: Option<i8>,
    pub depth: i8,
    pub yaw: i8,
}
impl Actor {
    pub fn apply(self, f: &mut Figure) {
        self.physique.apply(f);
        self.appearance.apply(f);
        if let Some(garment) = self.garment {
            f.garment = garment;
        }
        f.position.z = self.depth as f32 * 0.68;
        f.yaw = self.yaw as f32;
        if let Some(tilt) = self.tilt {
            let neck = f[Joint::Neck];
            f[Joint::Head] =
                neck + Quat::from_rotation_x(tilt as f32 * 0.46) * (f[Joint::Head] - neck)
        }
    }
}

fn set<T: Copy + PartialEq>(
    field: &mut Option<T>,
    value: Option<T>,
    err: CompositionIssue,
) -> Result<(), CompositionIssue> {
    if let Some(v) = value {
        if field.is_some_and(|old| old != v) {
            return Err(err);
        }
        *field = Some(v)
    }
    Ok(())
}

pub(super) fn gestures(t: &Words) -> Vec<Gesture3> {
    let mut g = terms(t, GESTURES);
    if phrase(t, "雙手|双手|兩手|両手|both hands|two hands|two-handed").is_some()
        && phrase(
            t,
            "杯|カップ|コップ|マグ|cup|mug|熱飲|温かい飲み物|hot drink|warm drink",
        )
        .is_some()
        && !g.contains(&Gesture3::Cup)
    {
        g.push(Gesture3::Cup)
    }
    if phrase(t, "揮手|手を振|wave|waves|waving").is_some()
        && !g
            .iter()
            .any(|v| matches!(v, Gesture3::Wave | Gesture3::WaveLeft))
    {
        g.push(Gesture3::Wave)
    }
    g
}

pub(super) struct Cast {
    pub count: Option<usize>,
    pub actors: Vec<Actor>,
    pub scoped: bool,
    pub uncertain: bool,
}
// In 兩個穿校服的學生 the classifier and the human noun are separated.
// Normalize only the census, retaining original offsets for clothing, pose
// and unsupported text. Never count e.g. two bags carried by one student.
fn counted_description(census: &mut String, t: &Words) {
    let mut units = Vec::new();
    for (i, unit) in census.match_indices(['個', '个']) {
        let Some(numeral) = census[..i].chars().next_back() else {
            continue;
        };
        if !"一二兩两三四五六七八九十123456789".contains(numeral) {
            continue;
        }
        let tail = &census[i + unit.len()..];
        let clause = tail
            .split(['，', ',', '、', '。', ';', '；', '\n'])
            .next()
            .unwrap_or("");
        if !["穿", "身穿", "身著", "身着", "戴"]
            .iter()
            .any(|&v| clause.trim_start().starts_with(v))
        {
            continue;
        }
        if let Some((offset, noun)) = [
            "的學生",
            "的学生",
            "的同學",
            "的同学",
            "的角色",
            "的人物",
            "的男生",
            "的女生",
            "的人",
        ]
        .iter()
        .find_map(|noun| clause.find(noun).map(|offset| (offset, *noun)))
        {
            t.note(i + unit.len() + offset, noun.len());
            units.push((i, numeral));
        }
    }
    for (i, numeral) in units {
        if numeral == '两' {
            census.replace_range(i - numeral.len_utf8()..i, "兩");
        }
        census.replace_range(i..i + '個'.len_utf8(), "人");
    }
}
pub(super) fn cast(t: &Words) -> Result<Cast, CompositionIssue> {
    let mut roles = markers(t);
    // In "a man sitting and a woman standing" the second noun anchors
    // the second pose. Explicit left/right or ordinal anchors take priority.
    let implicit_pair = if roles.is_empty() {
        physique::pair(t)
    } else {
        None
    };
    if let Some(i) = implicit_pair {
        roles.push((i, i, Index(1)));
    }
    // Remove ordinal numbers from the census, retaining the byte offsets
    // so unmatched fragments can still be highlighted in the original.
    let mut census = t.plain.clone();
    for &(i, end, role) in &roles {
        if matches!(role, Index(_))
            && !["另一", "もう一人", "the other", "another "]
                .iter()
                .any(|p| t[i..end].starts_with(p))
        {
            census.replace_range(i..end, &" ".repeat(end - i))
        }
    }
    counted_description(&mut census, t);
    let census = Words::new(census);
    let mut count = people(&census)?;
    for (dst, src) in t
        .marked
        .borrow_mut()
        .iter_mut()
        .zip(census.marked.borrow().iter())
    {
        *dst |= *src
    }
    let facing = phrase(t, FACING).is_some();
    let away = phrase(t, AWAY).is_some();
    let side = phrase(t, SIDE).is_some();
    if facing && away {
        return Err(CompositionIssue::Pose);
    }
    let mut distinct = vec![];
    let mut min = if facing || away || side || (count.is_none() && side_by_side_walk(t)) {
        2
    } else {
        0
    };
    for &(_, _, role) in &roles {
        if let Index(i) = role {
            min = min.max(i + 1)
        } else if !distinct.contains(&role) {
            distinct.push(role)
        }
    }
    min = min.max(distinct.len());
    if min > 1
        && count == Some(1)
        && (implicit_pair.is_some()
            || t.contains("另一")
            || t.contains("もう一人")
            || t.contains("the other")
            || t.contains("another "))
    {
        count = None
    }
    if count.is_some_and(|n| n < min) {
        return Err(CompositionIssue::Count);
    }
    if min > 0 && count.is_none() {
        count = Some(min)
    }
    let n = count.unwrap_or(1);
    let mut actors = vec![Actor::default(); n];
    let mut uncertain = (facing || away) && n != 2;
    if n == 2 && (facing || away) {
        actors[0].yaw = if facing { 90 } else { -90 };
        actors[1].yaw = -actors[0].yaw
    }
    let down = phrase(t, DOWN).is_some();
    let up = phrase(t, UP).is_some();
    let scoped = !roles.is_empty() && n > 1;
    if scoped {
        // The text before an ordinal can describe the first actor, or the
        // whole group. Subsequent clauses belong to their explicit anchors.
        let mut start = 0;
        let mut current = None;
        for (end, next) in roles
            .iter()
            .map(|&(i, _, r)| (i, Some(r)))
            .chain([(t.len(), None)])
        {
            let line = Words::new(t[start..end].to_owned());
            let garment = dress::parse(&line)?;
            let physique = physique::parse(&line)?;
            let look = appearance::Appearance::parse(&line)?;
            for (dst, src) in t.marked.borrow_mut()[start..end]
                .iter_mut()
                .zip(line.marked.borrow().iter())
            {
                *dst |= *src;
            }
            let pose = one(&line, POSES, CompositionIssue::Pose)?;
            let arms = gestures(&line);
            if arms.len() > 1 {
                return Err(CompositionIssue::Gesture);
            }
            let tilt = one(&line, &[(1, DOWN), (-1, UP)], CompositionIssue::Pose)?;
            // An explicitly counted row owns its own collective verbs.
            let scope = super::roles::scope(&line);
            let all = scope.is_none()
                && (phrase(&line, TOGETHER).is_some()
                    || (current.is_none() && next != Some(Index(1))));
            let first = current.unwrap_or(Index(0)).index(n);
            let (size, depth) = scope.unwrap_or((1, 0));
            for (index, a) in actors.iter_mut().enumerate() {
                if !all && !(first..first + size).contains(&index) {
                    continue;
                }
                if depth != 0 {
                    a.depth = depth;
                }
                set(&mut a.pose, pose, CompositionIssue::Pose)?;
                // A trailing "walk together" shares the verb, not the
                // preceding actor's individual wardrobe.
                if current.is_none()
                    || (first..first + size).contains(&index)
                    || phrase(&line, "都穿|全員穿|全员穿|both wear|both wearing|all wear").is_some()
                {
                    set(&mut a.garment, garment, CompositionIssue::Garment)?;
                }
                a.physique.merge(physique)?;
                set(
                    &mut a.appearance.style,
                    look.style,
                    CompositionIssue::Appearance,
                )?;
                set(
                    &mut a.appearance.simple_face,
                    look.simple_face,
                    CompositionIssue::Appearance,
                )?;
                set(
                    &mut a.arms,
                    arms.first().copied(),
                    CompositionIssue::Gesture,
                )?;
                set(&mut a.tilt, tilt, CompositionIssue::Pose)?;
            }
            if let Some(role) = next {
                if role == Middle && n % 2 == 0 {
                    uncertain = true
                }
                let a = &mut actors[role.index(n)];
                a.depth = match role {
                    Front => 1,
                    Back => -1,
                    _ => a.depth,
                };
            }
            current = next;
            start = end
        }
    } else {
        if down && up {
            return Err(CompositionIssue::Pose);
        }
        let garment = dress::parse(t)?;
        if n > 1 && garment.is_some() {
            phrase(
                t,
                "都穿著|都穿着|都穿|全員穿|全员穿|both wear|both wearing|all wear",
            );
        }
        let physique = physique::parse(t)?;
        let look = appearance::Appearance::parse(t)?;
        if n == 0
            && (garment.is_some()
                || physique != physique::Traits::default()
                || look != appearance::Appearance::default())
        {
            return Err(CompositionIssue::Count);
        }
        for a in &mut actors {
            a.garment = garment;
            a.physique = physique;
            a.appearance = look;
            a.tilt = if down {
                Some(1)
            } else if up {
                Some(-1)
            } else {
                None
            }
        }
    }
    Ok(Cast {
        count,
        actors,
        scoped,
        uncertain,
    })
}
