//! Bind intent to people before solving a sign in the active camera frame.
//! The same hand cue works with any posture and either hand.
use super::*;

const SIGN: &str = "比出ya|比出耶|比出✌|比個ya|比个ya|比個耶|比个耶|比ya|比耶|比yeah|比y a|耶的手勢|耶的手势|比出v字|比v字|勝利v|胜利v|比v|比２|比2|剪刀手|剪子手|勝利手勢|胜利手势|勝利的手勢|胜利的手势|v字手勢|v字手势|v字型手勢|v字型手势|✌|ピースサイン|ピースポーズ|ピースを|ピースして|ダブルピース|ピースする|ブイサイン|브이 포즈|브이손|브이 제스처|브이 사인|브이하고|브이하는|브이를|브이자|peace sign|peace signs|victory sign|victory gesture|v-sign|v sign|two fingers up|v for victory|victory v|victory hand|flashes a v|flash a v|make a v with|finger v|fingers in a v|fingers into a v|fingers form a v|split into a v|ピースの手|ピースだ|ピースで|ピースし|ブイを|브이해|브이하|브이한|브이할|손가락 브이|브이 표시|브이 동작|브이 안|브이하지|브이 하지|比二|比個二|比个二|比勝利|比胜利|勝利的v|胜利的v|勝利的符號|胜利的符号|勝利符號|胜利符号|勝利姿勢|胜利姿势|手勢v|手势v|手比v|打出v|擺出v|摆出v";
const TOWARDS: &str = "對著鏡頭|对着镜头|對鏡頭|对镜头|向鏡頭|向镜头|朝鏡頭|朝镜头|往鏡頭|往镜头|伸向觀眾|伸向观众|對著觀眾|朝著鏡頭|朝着镜头|靠近鏡頭|靠近镜头|貼近鏡頭|贴近镜头|手在前景|向前伸|鏡頭前|镜头前|鏡頭跟前|镜头跟前|鏡頭這邊|镜头这边|往鏡頭|往镜头|伸到鏡頭|伸到镜头|朝觀眾|朝观众|朝向觀眾|伸到眼前|撲向鏡頭|扑向镜头|right up to the lens|toward camera|reach for the lens|toward us|into the lens|in the foreground|カメラの前|レンズのすぐ|카메라 코앞|렌즈 앞|카메라 앞|鏡頭比|镜头比|toward the camera|towards camera|at camera|at the camera|towards the lens|toward the lens|to camera|to the camera|into the camera|towards the camera|close to the lens|カメラに向かって|カメラに向けて|カメラに|手前に|카메라를 향해|카메라에";
const STRONG: &str = "誇張|夸张|擋住臉|挡住脸|比臉還大|比脸还大|larger than|bigger than|顔より|얼굴보다 크게|大透視|大透视|極端透視|強透視|超廣角|超广角|動感十足|躍動|动态感|迫力|ダイナミック|大げさ|誇張した|dramatic|exaggerated|foreshorten|dynamic|extreme|과장|역동";
const LEFT: &str = "左手|左臂|左腕|left hand|left arm|left-handed|왼손|왼팔";
const RIGHT: &str = "右手|右臂|右腕|right hand|right arm|right-handed|오른손|오른팔";
const BOTH: &str = "雙手|双手|兩手|两手|兩隻手|两只手|両手|ダブルピース|both hands|with both|each hand|both of their hands|double peace|양손|두 손";
// A side of the picture selects the *actor* unless it qualifies the hand.
// Resolve those hand qualifiers in the actual camera, including a rear view.
const SCREEN_LEFT: &str = "畫面左邊的手|画面左边的手|畫面左側的手|画面左侧的手|畫面左手|画面左手|觀眾左側的手|观众左侧的手|向かって左の手|画面左側の手|画面の左の手|screen-left hand|screen left hand|hand on screen left|hand on the left of the screen|hand on the viewer's left|화면 왼쪽 손|화면 왼쪽의 손";
const SCREEN_RIGHT: &str = "畫面右邊的手|画面右边的手|畫面右側的手|画面右侧的手|畫面右手|画面右手|觀眾右側的手|观众右侧的手|向かって右の手|画面右側の手|画面の右の手|screen-right hand|screen right hand|hand on screen right|hand on the right of the screen|hand on the viewer's right|화면 오른쪽 손|화면 오른쪽의 손";
fn without_screen_hand(text: &str) -> String {
    let mut plain = text.to_lowercase().replace('’', "'");
    for term in [SCREEN_LEFT, SCREEN_RIGHT]
        .iter()
        .flat_map(|s| s.split('|'))
    {
        if plain.contains(term) {
            plain = plain.replace(term, " ");
        }
    }
    plain
}
fn resolve_side(s: &Scene, actor: usize, text: &str, cue: &mut HandSign) -> Result<(), EditIssue> {
    let t = text.to_lowercase().replace('’', "'");
    let left = has(&t, SCREEN_LEFT);
    let right = has(&t, SCREEN_RIGHT);
    if !left && !right || cue.hands == [false; 2] {
        return Ok(());
    }
    if left && right || has_hand(&without_screen_hand(&t)) {
        return Err(EditIssue::Ambiguous);
    }
    let f = s.figures.get(actor).ok_or(EditIssue::Figure)?;
    // The wrists can cross during the gesture, shoulders establish the side.
    let x = |j| {
        s.camera
            .project(f.world(f.joint(j)), 800, 800)
            .map(|p| p[0])
    };
    let a = x(Joint::ShoulderR).ok_or(EditIssue::Figure)?;
    let b = x(Joint::ShoulderL).ok_or(EditIssue::Figure)?;
    if (a - b).abs() < 1. {
        return Err(EditIssue::Ambiguous);
    }
    let anatomical_right = (a < b) == left;
    cue.hands = [anatomical_right, !anatomical_right];
    Ok(())
}
const NEG: &str = "不要|不用|取消|不再|不要再|別再|别再|別|别|拿掉|去掉|收起|不想|不比|不做|沒有在|没有在|沒有做|没有做|沒有|没有|不擺|不摆|不能|沒有比|没有比|不需要|without|don't|don’t|do not|no peace|no victory|no v-sign|no v sign|not making|avoid|やめ|しない|しなく|なし|禁止|하지 않|하지 말|안 하|없이|말고";
fn has(text: &str, terms: &str) -> bool {
    terms.split('|').any(|s| text.contains(s))
}
// Canonicalize only the gesture span. Removing every space would merge English
// subjects with camera cues, or turn a V-neck or an arm silhouette into fingers.
fn normalize(text: &str) -> String {
    let mut s = text
        .to_lowercase()
        .replace('ｙ', "y")
        .replace('ａ', "a")
        .replace('ｖ', "v")
        .replace('’', "'")
        .replace('　', " ")
        .replace("ワンピース", "ワンピ")
        .replace("브이 하", "브이하")
        .replace("브이 해", "브이해")
        .replace("브이 한", "브이한")
        .replace("브이 할", "브이할");
    for (from, to) in [
        ("比了", "比"),
        ("比出", "比"),
        ("比著", "比"),
        ("比着", "比"),
        ("比一個", "比"),
        ("比一个", "比"),
        ("比個", "比"),
        ("比个", "比"),
        ("比一下", "比"),
        ("做個", "做"),
        ("做个", "做"),
        ("比 y", "比y"),
        ("比 2", "比2"),
        ("比 v", "比v"),
        ("勝利的 v", "勝利的v"),
        ("胜利的 v", "胜利的v"),
        ("勝利 v", "勝利v"),
        ("胜利 v", "胜利v"),
        ("v 字", "v字"),
        ("v 型", "v型"),
        ("v 形", "v形"),
        ("v 領", "v領"),
        ("v 领", "v领"),
        ("比v領", "比領口"),
        ("比v领", "比领口"),
        ("比v字領", "比領口"),
        ("比v字领", "比领口"),
    ] {
        s = s.replace(from, to);
    }
    if s.trim_end_matches(|c: char| c.is_whitespace() || BREAKS.contains(&c))
        .ends_with("ピース")
        && !s.contains("パズル")
        && !s.contains("ピースサイン")
    {
        s.push_str(" ✌");
    }
    if has(
        &s,
        "食指|兩根手指|两根手指|兩指|两指|二本の指|人差し指|두 손가락|검지",
    ) && has(&s, "中指|手指|兩指|两指|二本の指|두 손가락|중지")
        && has(
            &s,
            "v字|v型|v形|成v|成 v|ブイ|브이|✌|分開|分开|張開|张开|開く|벌려",
        )
    {
        s.push_str(" ✌");
    }
    s
}
const BREAKS: [char; 12] = [
    '，', ',', '。', '；', ';', '、', '.', '!', '！', '?', '？', '\n',
];
fn find_sign(t: &str) -> Option<usize> {
    SIGN.split('|')
        .filter_map(|key| {
            t.match_indices(key)
                .find(|(i, _)| boundary(t, *i, key))
                .map(|(i, _)| i)
        })
        .min()
}
pub(super) fn matches(text: &str) -> bool {
    text.split(BREAKS)
        .any(|p| find_sign(&normalize(p)).is_some())
}
fn negated(t: &str) -> bool {
    let Some(at) = find_sign(t) else { return false };
    let prefix = &t[..at];
    let suffix = &t[at..];
    // Contrast markers start a fresh scope. "No props, left hand peace sign"
    // and "don't move the camera, change the sign" keep their requested hand.
    let start = [
        "而是",
        "改用",
        "改成",
        "只要",
        "但是",
        "但",
        "不過",
        "只讓",
        "只让",
        "but ",
        "instead ",
        "ただし",
        "けど",
        "대신",
    ]
    .iter()
    .filter_map(|k| prefix.rfind(k).map(|i| i + k.len()))
    .max()
    .unwrap_or(0);
    let scope = &prefix[start..];
    let negative = NEG.split('|').any(|key|scope.rfind(key).is_some_and(|j|{
        let tail=&scope[j+key.len()..];
        tail.chars().count()<=19 && !has(tail,"移動|移动|變更|变更|改鏡頭|改镜头|背景|場景|物件|道具|改變|修改|change|move|objects|props|camera")
    }));
    negative
        || has(
            suffix,
            "やめ|しない|しなく|なし|禁止|하지 않|하지 말|안 하|없이|말고",
        )
        || has(t, "不比|no peace|no victory|no v-sign|no v sign")
}
fn read(text: &str) -> HandSign {
    let t = normalize(text);
    // In “switch from the left hand to the right hand” the first hand is
    // the source of the edit, not a request for simultaneous gestures.
    let mut side = t.as_str();
    if has(&t, LEFT) && has(&t, RIGHT) && !has(&t, BOTH) {
        let replacement = [
            "換成",
            "换成",
            "改用",
            "改成",
            "換到",
            "换到",
            "から",
            "を",
            "에서",
            "대신",
            " to ",
            " for ",
            " instead of ",
        ];
        if let Some((_, target)) = replacement
            .iter()
            .filter_map(|&token| {
                let (source, destination) = t.rsplit_once(token)?;
                if !has(source, LEFT) && !has(source, RIGHT) {
                    return None;
                }
                if has(destination, LEFT) == has(destination, RIGHT) {
                    return None;
                }
                Some((
                    source.len(),
                    if token == " instead of " {
                        source
                    } else {
                        destination
                    },
                ))
            })
            .max_by_key(|(at, _)| *at)
        {
            side = target;
        }
    }
    let both = has(side, BOTH);
    let hands = if negated(&t) {
        [false; 2]
    } else {
        [
            both || has(side, RIGHT) || !has(side, LEFT),
            both || has(side, LEFT),
        ]
    };
    HandSign {
        hands,
        forward: has(&t, TOWARDS),
        energetic: has(&t, STRONG),
    }
}
pub(super) fn simplify(text: &str) -> String {
    let mut t = text
        .split_inclusive(BREAKS)
        .map(|p| {
            if matches(p) {
                normalize(p)
            } else {
                p.to_lowercase()
            }
        })
        .collect::<String>();
    if !matches(text) {
        return text.into();
    }
    let cue = read(text);
    // Leave body, outfit, scene, number, lighting and explicit lens constraints
    // to the normal interpreter. Actor assignment uses the unsimplified text.
    t = without_screen_hand(&t);
    for words in [SIGN, TOWARDS, BOTH, LEFT, RIGHT] {
        for term in words.split('|') {
            t = t.replace(term, " ");
        }
    }
    for word in [
        "人物用",
        "我想畫",
        "我想画",
        "我想要畫",
        "我想要画",
        "鏡頭和姿勢",
        "镜头和姿势",
        "姿勢和鏡頭",
        "姿势和镜头",
        "很誇張的",
        "很夸张的",
        "誇張的",
        "夸张的",
        "很誇張",
        "很夸张",
        "誇張",
        "夸张",
        "鏡頭感",
        "镜头感",
        "擺出",
        "摆出",
        "做出",
        "比出",
        "手勢",
        "手势",
        "擺個",
        "摆个",
        "showing",
        "flashing",
        "making",
        "holding up",
        "ダブル",
        "向かって",
        "하는",
        "해주세요",
    ] {
        t = t.replace(word, " ");
    }
    if cue.energetic && !has(&t, "長焦|长焦|望遠|telephoto|long lens|망원") {
        t.push_str(" 廣角 動態視角");
    }
    t
}
fn targets(s: &Scene, t: &str) -> Vec<usize> {
    let t = &normalize(&without_screen_hand(t))
        .replace("左边", "左邊")
        .replace("右边", "右邊")
        .replace("左侧", "左側")
        .replace("右侧", "右側")
        .replace("左の子", "左の人")
        .replace("右の子", "右の人")
        .replace("左の方", "左の人")
        .replace("右の方", "右の人")
        .replace("最左", "左")
        .replace("最右", "右")
        .replace("왼쪽", "左邊")
        .replace("오른쪽", "右邊");
    if has(
        t,
        "左邊|右邊|左側|右側|左方|右方|左の人|右の人|中間|中央|the one|on the|leftmost|rightmost|in the middle|person |figure |第|另一人|另一位",
    ) && let Ok(i) = actors::edit_target(s, &Words::new(t.clone()))
    {
        return vec![i];
    }
    let ids = actor_revisions(s, t)
        .into_iter()
        .filter(|(_, p)| matches(p))
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    if !ids.is_empty() && ids.len() < s.figures.len() {
        return ids;
    }
    let screen = |i: usize| {
        let f = &s.figures[i];
        s.camera
            .project(f.world(f.joint(Joint::Chest)), 800, 800)
            .map_or(0., |p| p[0])
    };
    let mut order = (0..s.figures.len()).collect::<Vec<_>>();
    order.sort_by(|&i, &j| screen(i).total_cmp(&screen(j)));
    if order.is_empty() {
        return order;
    }
    if has(t, "左邊|左边|左側|左侧|左の人|on the left|왼쪽") {
        order.truncate(1)
    } else if has(t, "右邊|右边|右側|右侧|右の人|on the right|오른쪽") {
        order.reverse();
        order.truncate(1)
    }
    order
}
pub(super) fn edits(s: &Scene, text: &str) -> Option<Result<Vec<SceneEdit>, EditIssue>> {
    if !matches(text) {
        return None;
    }
    if s.locks.pose {
        return Some(Err(EditIssue::Locked));
    }
    let mut result = Vec::new();
    let fragments = text
        .split(BREAKS)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>();
    let single = fragments.iter().filter(|p| matches(p)).count() == 1;
    let mut previous = None;
    for (k, &part) in fragments.iter().enumerate() {
        if !matches(part) {
            if has(
                part,
                "左邊|右邊|左边|右边|左側|右側|左侧|右侧|左の人|右の人|on the left|on the right|왼쪽|오른쪽",
            ) {
                previous = Some(part);
            }
            continue;
        }
        let mut cue = read(part);
        if cue.hands != [false; 2] {
            cue.energetic |= read(text).energetic;
            if single {
                cue.forward |= has(&text.to_lowercase(), TOWARDS);
                if !has_hand(part) {
                    // An isolated hand correction can follow a complete sentence.
                    // Never borrow the hands of a different actor or task.
                    let side = fragments
                        .get(k + 1)
                        .copied()
                        .filter(|p| side_only(p))
                        .or_else(|| {
                            k.checked_sub(1)
                                .map(|i| fragments[i])
                                .filter(|p| side_only(p))
                        });
                    if let Some(p) = side {
                        cue.hands = read(p).hands;
                    }
                }
            }
        }
        let selector = without_screen_hand(part);
        let explicit = actors::edit_target(s, &Words::new(selector.clone())).is_ok()
            || has(
                &selector,
                "左边|右边|左侧|右侧|왼쪽|오른쪽|全員|大家|每人|一起|全员|全都|everyone|all of|みんな|모두|둘 다",
            );
        let target = if explicit {
            part
        } else {
            previous.take().unwrap_or(part)
        };
        let ids = targets(s, target);
        if ids.is_empty() {
            return Some(Err(EditIssue::Figure));
        }
        let all = ids.len() > 1 && !has_hand(part) && cue.hands != [false; 2];
        for i in ids {
            let mut cue = cue;
            if let Err(e) = resolve_side(s, i, part, &mut cue) {
                return Some(Err(e));
            }
            if all {
                let f = &s.figures[i];
                let on_right = s
                    .camera
                    .project(f.world(f.joint(Joint::Chest)), 800, 800)
                    .is_some_and(|p| p[0] >= 400.);
                cue.hands = [!on_right, on_right];
            }
            result.push(SceneEdit::Sign(i, cue));
        }
        previous = None;
    }
    Some(Ok(result))
}
pub(super) fn has_correction(t: &str) -> bool {
    has_hand(t)
        || matches(t)
        || has(
            t,
            "換手|换手|反対の手|逆の手|other hand|switch hands|반대 손",
        )
}
fn has_hand(t: &str) -> bool {
    let t = t.to_lowercase().replace('’', "'");
    [LEFT, RIGHT, BOTH, SCREEN_LEFT, SCREEN_RIGHT]
        .iter()
        .any(|p| has(&t, p))
}
fn side_only(t: &str) -> bool {
    let mut t = t.trim().to_lowercase();
    if !has_hand(&t) {
        return false;
    }
    for term in [
        SCREEN_LEFT,
        SCREEN_RIGHT,
        LEFT,
        RIGHT,
        BOTH,
        "改用|用|換成|换成|換|换|改成|改|請|请|using|use|her|his|their|with|the|で|は|に|으로|로",
    ]
    .iter()
    .flat_map(|p| p.split('|'))
    {
        t = t.replace(term, " ");
    }
    t.trim().is_empty()
}
pub(super) fn fit(study: &mut Interpretation, original: &str) {
    let Some(part) = original
        .split(BREAKS)
        .find(|p| matches(p) && read(p).hands != [false; 2])
    else {
        return;
    };
    let mut cue = read(part);
    cue.energetic |= has(&original.to_lowercase(), STRONG);
    cue.forward |= has(&original.to_lowercase(), TOWARDS);
    if let Some(s) = study.scenes.first()
        && let Some(Ok(list)) = edits(s, original)
        && let Some(SceneEdit::Sign(_, c)) = list
            .iter()
            .find(|v| matches!(v,SceneEdit::Sign(_,sign) if sign.hands!=[false;2]))
    {
        cue = *c;
    }
    // A gesture can suggest perspective, but cannot override an explicitly
    // framed shot (including translations already resolved by Framing).
    let preserve_distance = !study.free_distance;
    let split_gaze = phrase(&Words::new(original.to_lowercase()), blocking::DIVERGE).is_some();
    for (i, scene) in study.scenes.iter_mut().enumerate() {
        if scene.figures.len() == 1 && cue.forward && !preserve_distance && !scene.locks.camera {
            let f = &scene.figures[0];
            let side = if cue.hands == [true, true] {
                0.
            } else if cue.hands[0] {
                -1.
            } else {
                1.
            };
            let c = &mut scene.camera;
            if study.free_direction {
                c.yaw = f.yaw + side * [16., 6., 27.][i % 3];
            }
            if study.free_elevation {
                c.pitch = if cue.energetic {
                    [10., -9., 20.][i % 3]
                } else {
                    [3., -4., 12.][i % 3]
                };
            }
            if study.free_roll && cue.energetic {
                c.roll = side * [11., -9., 6.][i % 3];
            }
            c.fov = if cue.energetic {
                [77., 68., 82.][i % 3]
            } else if c.fov >= 55. {
                c.fov
            } else {
                [51., 55., 49.][i % 3]
            };
            c.distance = f.scale
                * if cue.energetic {
                    [0.885, 1.05, 0.93][i % 3]
                } else {
                    [1.37, 1.48, 1.33][i % 3]
                };
            c.focus = f.world(
                f.joint(Joint::Chest).lerp(f.joint(Joint::Head), 0.27)
                    + vec3(side * 0.085, 0., if cue.energetic { 0.162 } else { 0.08 }),
            );
        }
        if let Some(Ok(list)) = edits(scene, original) {
            for e in list {
                scene.apply(e);
            }
        }
        if cue.forward
            && !split_gaze
            && !has(
                original,
                "轉頭|转头|側臉|侧脸|背影|望向|looking away|横顔|옆모습",
            )
        {
            for f in &mut scene.figures {
                if f.peace.iter().all(Option::is_none) {
                    continue;
                }
                let sight =
                    f.axes().inverse() * (f.local(scene.camera.eye()) - f.joint(Joint::Head));
                f.gaze = sight.x.atan2(sight.z).to_degrees().clamp(-63., 63.);
            }
        }
    }
    // Describing fingers says nothing about the lower body. Let the model
    // infer an unmentioned action rather than forcing the default Stand.
}

// Follow-up gestures operate on the current rig. A short request such as
// "use the other hand" must never re-sample the body or the other actor.
pub(super) fn revision(s: &Scene, text: &str) -> Option<Result<Vec<SceneEdit>, EditIssue>> {
    let t = text.to_lowercase();
    let mut who = targets(s, &t);
    let indicated = who.len() == 1;
    let all = has(
        &t,
        "所有人|全部|每個人|每个人|都要|一起|大家|全員|all of|both people|everyone|모두",
    );
    let active = |&i: &usize| s.figures[i].peace.iter().any(Option::is_some);
    if matches(&t) {
        if who.len() > 1 && !all && negated(&normalize(&t)) {
            who.retain(active);
            if who.len() > 1 {
                return Some(Err(EditIssue::Figure));
            }
        }
        if who.len() == 1 {
            let i = who[0];
            let mut cue = read(&t);
            if let Err(e) = resolve_side(s, i, &t, &mut cue) {
                return Some(Err(e));
            }
            if cue.hands != [false; 2]
                && !has_hand(&t)
                && s.figures[i].peace.iter().any(Option::is_some)
            {
                cue.hands = s.figures[i].peace.map(|v| v.is_some());
            }
            return Some(
                if s.locks.pose
                    || s.figures[i].limb_locks[..2]
                        .iter()
                        .enumerate()
                        .any(|(k, &locked)| {
                            locked && (cue.hands[k] || s.figures[i].peace[k].is_some())
                        })
                {
                    Err(EditIssue::Locked)
                } else {
                    Ok(vec![SceneEdit::Sign(i, cue)])
                },
            );
        }
        if who.is_empty() || !all && who.len() > 1 {
            return Some(Err(EditIssue::Figure));
        }
        return edits(s, &t);
    }
    let swap = has(
        &t,
        "換隻手|换只手|換另一隻手|换另一只手|換手|换手|換邊手|other hand|switch hands|反対の手|逆の手|반대 손",
    );
    let change = side_only(&t)
        || has_hand(&t)
            && has(
                &t,
                "改用|改成|换成|換成|換到|换到|換做|换做|換左手|換右手|换左手|换右手|用另一|switch to|switch it to|switch from|change from|change to|use the|instead of|に変え|に替え|に切り替え|に変更|으로 바꿔|으로 변경",
            );
    let hand = has(&t, "手|腕|拳|hand|wrist|손");
    let closer = hand
        && has(
            &t,
            "再靠近|往鏡頭|往镜头|近一點|近一点|更近|向前伸|前伸|伸出去|伸長|伸长|closer|towards the lens|further out|もっと手前|もっと近|더 가까이",
        );
    let pull = hand
        && has(
            &t,
            "收回|縮回|缩回|收一點|收一点|拉回|往回|pull back|bring back|farther away|引いて|引っ込|뒤로",
        );
    let stop = has(
        &t,
        "放下手勢|取消手勢|取消手势|收起手勢|收起手势|取消比手勢|cancel the sign|drop the sign|ピースをやめ|브이 취소",
    );
    if !(swap || change || closer || pull || stop) {
        return None;
    }
    if s.locks.pose {
        return Some(Err(EditIssue::Locked));
    }
    if !indicated && !all {
        who.retain(active);
    }
    if who.is_empty() || who.len() > 1 && !all {
        return Some(Err(EditIssue::Figure));
    }
    let mut changes = vec![];
    for i in who {
        let f = &s.figures[i];
        let current = f.peace.map(|v| v.is_some());
        if (swap || change || stop) && current == [false; 2] {
            return None;
        }
        let hands = if stop {
            [false; 2]
        } else if swap {
            [current[1], current[0]]
        } else if has_hand(&t) {
            let mut cue = read(&t);
            if let Err(e) = resolve_side(s, i, &t, &mut cue) {
                return Some(Err(e));
            }
            cue.hands
        } else {
            current
        };
        if f.limb_locks[..2]
            .iter()
            .enumerate()
            .any(|(k, &locked)| locked && (hands[k] || current[k] && (swap || change || stop)))
        {
            return Some(Err(EditIssue::Locked));
        }
        if closer || pull {
            if hands == [false; 2] || closer && pull {
                return Some(Err(EditIssue::Ambiguous));
            }
            for (k, &enabled) in hands.iter().enumerate() {
                if !enabled {
                    continue;
                }
                let wrist = [Joint::WristR, Joint::WristL][k];
                let d = (f.local(s.camera.eye()) - f.joint(wrist)).normalize_or_zero();
                let amount = if has(&t, "一點|一点|少し|slightly|a bit|조금") {
                    0.04
                } else {
                    0.09
                };
                changes.push(SceneEdit::AdjustLimb(
                    i,
                    k,
                    d * if pull { -amount } else { amount },
                    Vec3::ZERO,
                ));
            }
        } else {
            let reach = ARMS
                .into_iter()
                .enumerate()
                .filter(|(k, _)| current[*k])
                .map(|(_, [a, b, c, _])| {
                    f[a].distance(f[c]) / (f[a].distance(f[b]) + f[b].distance(f[c])).max(0.01)
                })
                .fold(0f32, f32::max);
            changes.push(SceneEdit::Sign(
                i,
                HandSign {
                    hands,
                    forward: reach > 0.7,
                    energetic: reach > 0.92,
                },
            ));
        }
    }
    Some(Ok(changes))
}
