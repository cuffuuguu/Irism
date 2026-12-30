//! A shared direction of travel is independent of facial gaze or conversation.
use super::*;
const ROW: &str = "肩並肩|肩并肩|並肩|并肩|並排|并排|並行|并行|一起|一同|結伴|结伴|同行|相伴|並んで|並んだ|肩を並べ|一緒に|横並び|나란히|함께|같이|side by side|side-by-side|shoulder to shoulder|shoulder-to-shoulder|abreast|together|alongside";
const STEP: &str = "走|步行|散步|漫步|同行|並行|并行|歩く|歩い|歩き|歩む|下校|걷|걸어|산책|walk|walks|walking|stroll|strolls|strolling";
pub(super) const SCHOOL: &str =
    "放學時|放學後|放學|放学时|放学后|放学|下校|放課後|하교|방과 후|after school|from school";
pub(super) const FACING: &str = "迎面|相向|面對面|面对面|背對背|背对背|擦肩|背向|向かい合|向き合|すれ違|마주 보|마주보|face to face|face-to-face|facing each other|towards each other|toward each other|past each other|opposite directions|back to back";
const NEG: &str = "不要一起|不要並|不要并|不並|不并|不要肩|一前一後|一前一后|排成一列|一列で|한 줄로|single file|one behind|not together|not side by side";

pub fn side_by_side_walk(text: &str) -> bool {
    let w = Words::new(text.to_lowercase());
    phrase(&w, ROW).is_some()
        && phrase(&w, STEP).is_some()
        && phrase(&w, FACING).is_none()
        && phrase(&w, NEG).is_none()
}

pub(super) fn mark(t: &Words) {
    phrase(t, ROW);
    phrase(t, STEP);
    phrase(t, "學生|学生|同學|同学|生徒|학생|students|classmates");
}

/// Stagger the leg cycle on untouched walking rigs. A second application must
/// neither shorten another step nor replace a manually posed limb.
fn walking_phase(f: &mut Figure, slot: usize) {
    use super::super::pose::{ARMS, LEGS};
    use Joint::*;
    if slot == 0 {
        return;
    }
    let mut source = f.clone();
    source.set_pose(Pose::Walk, f.gesture);
    let untouched = |joint: Joint| f[joint].distance_squared(source[joint]) < 1e-9;
    if !LEGS.into_iter().flatten().all(untouched) {
        return;
    }
    let free_swing = f.gesture == Gesture3::Relax
        && f.reach.is_none()
        && ARMS
            .into_iter()
            .flatten()
            .chain([Chest, Neck, Head])
            .all(untouched);
    let reverse = !slot.is_multiple_of(2);
    if reverse {
        let mirror = |v: Vec3| v.with_x(-v.x);
        for side in 0..2 {
            // Reflect the entire chain, including the small pelvic cant and
            // toe roll, so the loaded foot still contacts the ground.
            for (to, from) in LEGS[side].into_iter().zip(LEGS[1 - side]) {
                f[to] = mirror(source[from]);
            }
            if free_swing {
                for (to, from) in ARMS[side].into_iter().zip(ARMS[1 - side]) {
                    f[to] = mirror(source[from]);
                }
            }
        }
        if free_swing {
            for j in [Chest, Neck, Head] {
                f[j] = mirror(source[j]);
            }
        }
    }
    // The support ankle is planted. Bring only the trailing ankle forward
    // with two-link IK; scaling a whole leg would change its bone lengths.
    let fraction = [0.79, 0.88, 0.95, 0.73, 0.84][(slot - 1) % 5];
    let trailing = if reverse { AnkleR } else { AnkleL };
    let ankle = f[trailing];
    f.move_joint(trailing, ankle.with_z(ankle.z * fraction));
    if free_swing {
        // Ease both arms toward the shoulder line on the shorter strides.
        for [shoulder, _, wrist, _] in ARMS {
            let z = f[shoulder].z + (f[wrist].z - f[shoulder].z) * (0.5 + 0.5 * fraction);
            f.move_joint(wrist, f[wrist].with_z(z));
        }
    }
}

/// Keep the group's centre, actor order, gestures, proportions and wardrobe.
/// Space for swinging arms comes from actual joint extents, not a fixed offset.
pub fn arrange_walking_group(scene: &mut Scene) -> bool {
    if scene.figures.len() < 2 || scene.locks.pose {
        return false;
    }
    let mut group = scene.figures.clone();
    let x = (group[0].position.x + group.last().unwrap().position.x) * 0.5;
    let z = (group[0].position.z + group.last().unwrap().position.z) * 0.5;
    let matched_steps=phrase(&Words::new(scene.description.to_lowercase()),
        "齊步|齐步|同步走|步伐一致|同腳|同脚|足並みを揃|足をそろえ|발을 맞|in lockstep|in sync|in unison|march in step").is_some();
    for (slot, f) in group.iter_mut().enumerate() {
        if f.pose != Pose::Walk {
            f.set_pose(Pose::Walk, f.gesture);
        }
        if !matched_steps {
            walking_phase(f, slot);
        }
        f.yaw = 0.;
        f.position.z = z;
    }
    blocking::place(&mut group);
    for (slot, f) in group.iter_mut().enumerate() {
        f.position.x += x;
        if scene.locks.objects
            && let Some(held) = Prop::handheld(&scene.figures[slot])
            && scene
                .props
                .iter()
                .any(|p| p.kind == held.kind && p.position.distance_squared(held.position) < 1e-8)
            && Prop::handheld(f).as_ref() != Some(&held)
        {
            return false;
        }
        if !f.valid() {
            return false;
        }
    }
    if group == scene.figures {
        return false;
    }
    scene.figures = group;
    true
}

/// A body-space instruction can contain the same verbs as a camera dolly.
/// Require an actor, a collective cue or an unambiguous mutual relation.
pub fn group_adjustments(scene: &Scene, text: &str) -> Option<Result<Vec<SceneEdit>, EditIssue>> {
    let normalized = text
        .to_lowercase()
        .replace('边', "邊")
        .replace('侧', "側")
        .replace('后', "後")
        .replace('个', "個")
        .replace('两', "兩")
        .replace("往左邊", "往左")
        .replace("往右邊", "往右")
        .replace("左邊那一個", "左邊")
        .replace("右邊那一個", "右邊")
        .replace("왼쪽 사람", "左邊的人")
        .replace("오른쪽 사람", "右邊的人")
        .replace("左の子", "左の人")
        .replace("右の子", "右の人");
    let w = Words::new(normalized);
    let has = |keys: &str| phrase(&w, keys).is_some();
    let face = has(
        "面對面|面对面|面向彼此|相向而立|向かい合|向き合|마주 보|마주보|face each other|facing each other|face to face|face-to-face",
    );
    let back = has("背對背|背对背|背靠背|背中合わせ|등을 맞대|back to back|back-to-back");
    let near = has(
        "靠近|靠攏|靠拢|靠在一起|挨近|站近|近一點|近一点|縮短距離|凑近|湊近|近づ|近付|寄せて|가까이|가깝게|closer|nearer",
    );
    let apart = has(
        "站開|站开|分開|分开|離遠|离远|站遠|站远|拉開|拉开|隔遠|離して|離れ|벌려|떨어져|apart|spread out",
    );
    let forward = has("往前|向前|前移|上前|靠前|前に|前へ|앞으로|forward|forwards|step ahead");
    let backward =
        has("往後|向後|後移|後退|退後|靠後|後ろに|後ろへ|뒤로|backward|backwards|step back");
    let left = has("往左|向左移|左移|左へ|왼쪽으로|move left|to the left");
    let right = has("往右|向右移|右移|右へ|오른쪽으로|move right|to the right");
    let turn = has(
        "轉身|转身|轉過身|转过身|轉過去|转过去|背向鏡頭|後ろ向き|後ろを向|뒤돌|turn around|turns around|turning around",
    ) || has("turn|turns") && has("around");
    let flags = [
        face, back, near, apart, forward, backward, left, right, turn,
    ]
    .into_iter()
    .filter(|x| *x)
    .count();
    if flags == 0 {
        return None;
    }
    let collective = has(
        "兩人|兩個人|兩位|兩名|兩個學生|兩個同學|兩個角色|兩個人偶|這兩個|他們|她們|他们|她们|大家|所有人|全員|兩個都|彼此|互相|二人|2人|ふたり|二人とも|두 사람|둘이|두 명|the pair|the two|two people|both|them|together|each other",
    );
    let actor = has(
        "左邊|右邊|左側|右側|左方|右方|中間|前面的人|後面的人|第一|第二|第三|第四|第五|第六|左の人|右の人|人目|left person|left figure|on the left|right person|right figure|on the right|first person|second person|first figure|second figure",
    ) || !collective && has("人偶|角色|人物");
    let group = collective || face || back || has("站開|站开|站近|站遠|站远|靠攏|靠拢|spread out");
    if !group && !actor {
        return None;
    }
    if has("光源|燈光|灯光|主光|ライト|light|lighting|조명|相機|相机|カメラ|camera|카메라")
        || !turn && has("鏡頭|镜头")
    {
        return None;
    }
    if has("不要|別|别|勿|不想|不能|禁止|しない|ないで|without|don't|not|never|말고|하지 마")
    {
        return Some(Err(EditIssue::Protected));
    }
    if flags > 1 {
        return Some(Err(EditIssue::Ambiguous));
    }
    if scene.locks.pose {
        return Some(Err(EditIssue::Locked));
    }
    let count = scene.figures.len();
    if count == 0
        || group && count < 2
        || (face || back || has("兩人|兩個|兩位|兩名|二人|2人|두 사람|the two|both")) && count != 2
    {
        return Some(Err(EditIssue::Figure));
    }
    if actor && collective {
        return Some(Err(EditIssue::Ambiguous));
    }
    let (s, c) = scene.camera.yaw.to_radians().sin_cos();
    let across = vec3(c, 0., -s);
    let toward = vec3(s, 0., c);
    let target = if actor {
        match actors::edit_target(scene, &w) {
            Ok(i) => Some(i),
            Err(e) => return Some(Err(e)),
        }
    } else {
        None
    };
    let step = if has("大幅|多一點|多一点|很多|一大步|much|a lot|大きく|많이") {
        0.36
    } else {
        0.16
    };
    let midpoint = scene.figures.iter().map(|f| f.position).sum::<Vec3>() / count as f32;
    let mut edits = Vec::new();
    for (i, f) in scene.figures.iter().enumerate() {
        if target.is_some_and(|j| j != i) {
            continue;
        }
        let mut p = f.position;
        let mut yaw = f.yaw;
        if face || back || near || apart {
            let mut delta = midpoint - p;
            delta.y = 0.;
            if delta.length() < 0.001 {
                if count == 2 {
                    return Some(Err(EditIssue::Figure));
                }
                continue;
            }
            if face || back {
                yaw = delta.x.atan2(delta.z).to_degrees();
                if back {
                    yaw = (yaw + 360.).rem_euclid(360.) - 180.;
                }
            } else {
                let distance = step / if target.is_some() { 1. } else { 2. };
                let limit = scene
                    .figures
                    .iter()
                    .enumerate()
                    .filter(|(j, _)| *j != i)
                    .map(|(_, other)| {
                        let separation = (p - other.position) * vec3(1., 0., 1.);
                        let radius = |f: &Figure| {
                            f.scale * (0.186 * f.shape().shoulders + 0.102 * f.build.sqrt())
                        };
                        (separation.length() - radius(f) - radius(other))
                            / if target.is_some() { 1. } else { 2. }
                    })
                    .fold(distance, f32::min)
                    .max(0.);
                p += delta.normalize() * if near { limit } else { -distance };
            }
        } else if turn {
            yaw = (yaw + 360.).rem_euclid(360.) - 180.;
        } else if forward || backward {
            p += toward * if forward { step } else { -step };
        } else {
            p += across * if right { step } else { -step };
        }
        if (f.yaw - yaw).abs() < 0.001 && (p - f.position).length() < 0.0001 {
            continue;
        }
        if scene.locks.objects
            && let Some(hand) = Prop::handheld(f)
            && scene
                .props
                .iter()
                .any(|o| o.kind == hand.kind && o.position.distance_squared(hand.position) < 1e-8)
        {
            return Some(Err(EditIssue::Locked));
        }
        edits.push(SceneEdit::Figure(i, p, yaw, f.scale));
    }
    Some(if edits.is_empty() {
        Err(EditIssue::NoChange)
    } else {
        Ok(edits)
    })
}
