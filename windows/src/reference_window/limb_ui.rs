//! A single page for the active actor's hand/foot. Axis drags are always
//! relative to the initial immutable scene. Their previews are never stacked.
use super::*;
#[cfg(test)]
mod tests;

const PARTS: [&str; 4] = ["limb_rh", "limb_lh", "limb_rf", "limb_lf"];
const MOVE: [&str; 3] = ["limb_x", "limb_y", "limb_z"];
const ROTATE: [&str; 3] = ["limb_pitch", "limb_yaw", "limb_roll"];
const V: [&str; 4] = ["ya_r", "ya_l", "ya_both", "ya_off"];
const CHAINS: [[Joint; 4]; 4] = {
    use Joint::*;
    [
        [ShoulderR, ElbowR, WristR, HandR],
        [ShoulderL, ElbowL, WristL, HandL],
        [HipR, KneeR, AnkleR, ToeR],
        [HipL, KneeL, AnkleL, ToeL],
    ]
};

fn tr(l: Lang, words: [&'static str; 5]) -> &'static str {
    words[match l {
        Lang::Zh => 0,
        Lang::ZhHans => 1,
        Lang::Ja => 2,
        Lang::En => 3,
        Lang::Ko => 4,
    }]
}
pub(super) fn title(l: Lang, short: bool) -> &'static str {
    if short {
        tr(l, ["手腳微調", "手脚微调", "手足調整", "Limbs", "팔다리"])
    } else {
        tr(
            l,
            [
                "手腳微調 ›",
                "手脚微调 ›",
                "手足を調整 ›",
                "Edit limbs ›",
                "팔다리 조정 ›",
            ],
        )
    }
}
pub(super) fn selection(o: &Observer) -> Option<(usize, usize)> {
    o.limb
        .filter(|&n| o.tab == Tab::Pose && n < PARTS.len())
        .map(|n| (o.figure, n))
}
pub(super) fn slider(key: &str) -> bool {
    MOVE.contains(&key) || ROTATE.contains(&key)
}
pub(super) fn command(key: &str) -> bool {
    matches!(
        key,
        "limbs" | "limb_back" | "limb_lock" | "limb_others" | "limb_free"
    ) || V.contains(&key)
        || PARTS.contains(&key)
}
fn sign(key: &str) -> Option<[bool; 2]> {
    Some(match key {
        "ya_r" => [true, false],
        "ya_l" => [false, true],
        "ya_both" => [true, true],
        "ya_off" => [false, false],
        _ => return None,
    })
}
fn can_sign(f: &Figure, hands: [bool; 2]) -> bool {
    let pinned = locks(f);
    let current = f.peace.map(|p| p.is_some());
    current != hands && (0..2).all(|j| !pinned[j] || (!current[j] && !hands[j]))
}
pub(super) fn execute(o: &mut Observer, s: &Scene, key: &str, editable: bool) -> Option<SceneEdit> {
    if key == "limb_back" {
        o.limb = None;
        return None;
    }
    let i = o.figure;
    let f = s.figures.get(i)?;
    if key == "limbs" {
        o.tab = Tab::Pose;
        o.limb = Some(locks(f).iter().position(|v| !*v).unwrap_or(0));
        return None;
    }
    let (_, part) = selection(o)?;
    if let Some(n) = PARTS.iter().position(|&k| k == key) {
        o.limb = Some(n);
        return None;
    }
    if !editable || s.locks.pose {
        return None;
    }
    if let Some(hands) = sign(key) {
        return can_sign(f, hands).then_some(SceneEdit::Sign(
            i,
            HandSign {
                hands,
                forward: true,
                energetic: false,
            },
        ));
    }
    let mut next = locks(f);
    match key {
        "limb_lock" => next[part] = !next[part],
        "limb_others" => {
            next = [true; 4];
            next[part] = false;
        }
        "limb_free" => next = [false; 4],
        _ => return None,
    }
    (next != locks(f)).then(|| lock_edit(i, next))
}

pub(super) fn draw_controls(p: &mut Panel, a: &App, s: &Scene, editable: bool) {
    let l = a.work.lang();
    let o = &a.observer;
    let i = o.figure;
    let f = s.figures.get(i);
    let part = o.limb.unwrap_or_default().min(3);
    let locked = f.map_or([false; 4], locks);
    let manage = editable && !s.locks.pose && f.is_some();
    let change = manage && !locked[part];
    let h = p.h;
    p.view.bottom = h - 208;
    p.row(
        h - 184,
        &[
            (
                "limb_back",
                tr(l, ["‹ 姿勢", "‹ 姿势", "‹ ポーズ", "‹ Pose", "‹ 포즈"]),
                false,
                true,
            ),
            (
                "actor",
                &format!(
                    "{} {}/{} ▾",
                    tr(l, ["人偶", "人偶", "人形", "Actor", "인물"]),
                    if f.is_some() { i + 1 } else { 0 },
                    s.figures.len()
                ),
                false,
                s.figures.len() > 1,
            ),
            (
                "joint",
                tr(
                    l,
                    [
                        "關節數值…",
                        "关节数值…",
                        "関節数値…",
                        "Joints…",
                        "관절 수치…",
                    ],
                ),
                false,
                manage,
            ),
            (
                "lockpose",
                if s.locks.pose {
                    tr(
                        l,
                        [
                            "解鎖姿勢",
                            "解锁姿势",
                            "固定解除",
                            "Unlock pose",
                            "포즈 풀기",
                        ],
                    )
                } else {
                    tr(
                        l,
                        ["鎖姿勢", "锁姿势", "姿勢固定", "Lock pose", "포즈 잠금"],
                    )
                },
                s.locks.pose,
                editable,
            ),
        ],
    );
    let names = [
        tr(l, ["右手", "右手", "右手", "R hand", "오른손"]),
        tr(l, ["左手", "左手", "左手", "L hand", "왼손"]),
        tr(l, ["右腳", "右脚", "右足", "R foot", "오른발"]),
        tr(l, ["左腳", "左脚", "左足", "L foot", "왼발"]),
    ];
    let tag = tr(l, ["鎖", "锁", "固定", "pin", "잠금"]);
    let captions: [String; 4] = std::array::from_fn(|i| {
        if locked[i] {
            format!("{} · {tag}", names[i])
        } else {
            names[i].into()
        }
    });
    p.row(
        h - 154,
        &[0, 1, 2, 3].map(|n| (PARTS[n], captions[n].as_str(), part == n, f.is_some())),
    );
    p.row(
        h - 124,
        &[
            (
                "limb_lock",
                if locked[part] {
                    tr(
                        l,
                        [
                            "解鎖選取",
                            "解锁所选",
                            "選択を解除",
                            "Unpin selected",
                            "선택 잠금 해제",
                        ],
                    )
                } else {
                    tr(
                        l,
                        [
                            "鎖定選取",
                            "锁定所选",
                            "選択を固定",
                            "Pin selected",
                            "선택 잠금",
                        ],
                    )
                },
                locked[part],
                manage,
            ),
            (
                "limb_others",
                tr(
                    l,
                    [
                        "只動這一肢",
                        "只动这一肢",
                        "ほかを固定",
                        "Pin the rest",
                        "나머지 잠금",
                    ],
                ),
                (0..4).all(|i| locked[i] == (part != i)),
                manage,
            ),
            (
                "limb_free",
                tr(
                    l,
                    [
                        "解除四肢鎖定",
                        "解除四肢锁定",
                        "手足の固定解除",
                        "Unpin limbs",
                        "팔다리 잠금 해제",
                    ],
                ),
                false,
                manage && locked.iter().any(|v| *v),
            ),
        ],
    );
    let now = o.gesture.as_ref().and_then(|g| {
        if let Handle::Slider(k) = g.kind {
            Some((k, g.amount))
        } else {
            None
        }
    });
    let move_names = [
        tr(l, ["左右", "左右", "左右", "Side", "좌우"]),
        tr(l, ["上下", "上下", "上下", "Height", "상하"]),
        tr(l, ["前後", "前后", "前後", "Depth", "앞뒤"]),
    ];
    let turn_names = [
        tr(l, ["俯仰", "俯仰", "上下角", "Pitch", "기울기"]),
        tr(l, ["轉向", "转向", "向き", "Yaw", "방향"]),
        tr(l, ["側傾", "侧倾", "傾き", "Roll", "회전"]),
    ];
    for (y, keys, words) in [(h - 94, MOVE, move_names), (h - 64, ROTATE, turn_names)] {
        let labels: [String; 3] = std::array::from_fn(|n| {
            if let Some((_, amount)) = now.filter(|(key, _)| *key == keys[n]) {
                format!("{} {}", words[n], readout(keys[n], amount))
            } else {
                format!("−   {}   ＋", words[n])
            }
        });
        p.row(
            y,
            &[0, 1, 2].map(|n| (keys[n], labels[n].as_str(), false, change)),
        );
    }
    let labels = [
        tr(
            l,
            ["右手 YA", "右手 YA", "右ピース", "R V-sign", "오른손 V"],
        ),
        tr(l, ["左手 YA", "左手 YA", "左ピース", "L V-sign", "왼손 V"]),
        tr(l, ["雙手 YA", "双手 YA", "両手ピース", "Both V", "양손 V"]),
        tr(l, ["取消 YA", "取消 YA", "ピース解除", "Clear V", "V 해제"]),
    ];
    p.row(
        h - 33,
        &[0, 1, 2, 3].map(|n| {
            let hands = sign(V[n]).unwrap();
            (
                V[n],
                labels[n],
                n != 3 && f.is_some_and(|f| f.peace.map(|v| v.is_some()) == hands),
                manage && f.is_some_and(|f| can_sign(f, hands)),
            )
        }),
    );
}
pub(super) fn hint(l: Lang, o: &Observer, s: &Scene) -> Option<&'static str> {
    if o.hot == Some("limbs") {
        return Some(tr(
            l,
            [
                "調整手腳、鎖定四肢或比 YA。",
                "调整手脚、锁定四肢或比 YA。",
                "手足の位置、固定、ピースを調整。",
                "Move, rotate or pin limbs. Add a V-sign.",
                "팔다리 이동, 회전, 잠금 및 V 포즈.",
            ],
        ));
    }
    let (i, part) = selection(o)?;
    let f = s.figures.get(i)?;
    Some(if s.locks.pose {
        tr(
            l,
            [
                "姿勢已鎖，先解除姿勢鎖定。",
                "姿势已锁，先解除姿势锁定。",
                "ポーズの固定を解除してください。",
                "Unlock the pose before adjusting limbs.",
                "먼저 포즈 잠금을 해제하세요.",
            ],
        )
    } else if o.hot == Some("limb_others") {
        tr(
            l,
            [
                "只解鎖選中的手或腳，鎖住另外三肢。",
                "只解锁选中的手或脚，锁住另外三肢。",
                "選んだ手足だけを動かせるようにします。",
                "Free this limb and pin the other three.",
                "선택한 팔다리만 풀고 나머지 셋을 잠가요.",
            ],
        )
    } else if locked_part(f, part) {
        tr(
            l,
            [
                "此肢已鎖，按「解鎖選取」後再調整。",
                "此肢已锁，按“解锁所选”后再调整。",
                "選択した手足の固定を解除してください。",
                "Unpin the selected limb to adjust it.",
                "선택한 팔다리의 잠금을 풀어 주세요.",
            ],
        )
    } else if o.hot.is_some_and(|k| V.contains(&k)) {
        tr(
            l,
            [
                "左右依人偶本人。YA 朝向構圖鏡頭。",
                "左右依人偶本人。YA 朝向构图镜头。",
                "左右は人形基準。ピースは構図のカメラ向き。",
                "Actor’s left/right. Signs face the canvas camera.",
                "인물 기준 좌우이며 V는 캔버스 카메라를 향해요.",
            ],
        )
    } else {
        tr(
            l,
            [
                "拖曳圓環或下方數值，Shift 微調，Esc 取消。",
                "拖动圆环或下方数值，Shift 微调，Esc 取消。",
                "丸や数値をドラッグ。Shiftで微調整、Escで取消。",
                "Drag rings or values. Shift for fine sliders. Esc cancels.",
                "원이나 값을 드래그하세요. Shift로 미세 조정, Esc로 취소.",
            ],
        )
    })
}

fn locks(f: &Figure) -> [bool; 4] {
    f.limb_locks
}
fn locked_part(f: &Figure, part: usize) -> bool {
    f.limb_locks[part]
}
fn lock_edit(i: usize, next: [bool; 4]) -> SceneEdit {
    SceneEdit::LimbLocks(i, next)
}
pub(super) fn blocked(f: &Figure, j: Joint) -> bool {
    f.joint_locked(j)
}
pub(super) fn observer_handles(s: &Scene, o: &Observer) -> Vec<(Vec3, Handle)> {
    let mut list = handles(s, o.tab);
    if let Some((actor, n)) = selection(o) {
        list.retain(
            |&(_, k)| matches!(k,Handle::Joint(i,j) if i==actor && CHAINS[n][1..].contains(&j)),
        );
    }
    list
}

pub(super) unsafe fn draw_focus(dc: HDC, r: RECT, s: &Scene, o: &Observer) {
    let Some((actor, n)) = selection(o) else {
        return;
    };
    let Some(f) = s.figures.get(actor) else {
        return;
    };
    let disabled = s.locks.pose || locked_part(f, n);
    let color = if disabled { 0xaaaaaa } else { 0xffcd70 };
    let points = CHAINS[n].map(|j| project(o.camera, f.world(f.joint(j)), r));
    for pair in points.windows(2) {
        if let (Some((x, y)), Some((u, v))) = (pair[0], pair[1]) {
            paint::line(dc, x, y, u, v, 0x273440, 3);
            paint::line(dc, x, y, u, v, color, 1);
        }
    }
    if let Some((x, y)) = points[2] {
        paint::ring(dc, rect(x - 9, y - 9, 18, 18), 0x273440, 3);
        paint::ring(dc, rect(x - 9, y - 9, 18, 18), color, 2);
    }
}

fn readout(key: &str, amount: f32) -> String {
    if MOVE.contains(&key) {
        format!("{:+.1} cm", amount * 50.)
    } else {
        format!("{:+.1}°", amount * 150.)
    }
}

pub(super) fn adjust(s: &Scene, i: usize, n: usize, key: &str, amount: f32) -> Option<SceneEdit> {
    let f = s.figures.get(i)?;
    if n >= 4 || s.locks.pose || f.limb_locks[n] || !amount.is_finite() || amount == 0. {
        return None;
    }
    let axes = [Vec3::X, Vec3::Y, Vec3::Z];
    let (delta, angles) = if let Some(axis) = MOVE.iter().position(|&k| k == key) {
        (axes[axis] * (amount * 0.5), Vec3::ZERO)
    } else {
        let axis = ROTATE.iter().position(|&k| k == key)?;
        (Vec3::ZERO, axes[axis] * (amount * 150.))
    };
    Some(SceneEdit::AdjustLimb(i, n, delta, angles))
}

pub(super) fn nudge(a: &App, g: &Motion, key: &str, panel: &Panel) -> Option<SceneEdit> {
    let (actor, part) = g.fine_limb?;
    let d = a.work.doc();
    let s = d.scene(a.observer.linked(d)?)?;
    let b = panel.buttons.iter().find(|b| b.id == key && b.enabled)?;
    if !hit(b.r, g.start.0, g.start.1) {
        return None;
    }
    let sign = if g.start.0 < (b.r.left + b.r.right) / 2 {
        -1.
    } else {
        1.
    };
    adjust(
        s,
        actor,
        part,
        key,
        sign * if g.depth_only { 0.004 } else { 0.02 },
    )
}
