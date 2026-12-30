//! Bind slices of the original description to a maximum of six actors. Keep
//! unfamiliar verbs for the multilingual encoder; revisions are stricter than
//! initial descriptions because they may replace an artist's joint positions.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scope {
    All,
    Left,
    Right,
    Middle,
    Index(usize),
    Next,
    Remaining,
}

const ROLES: &[(Scope, &str)] = &[
    (
        Scope::Left,
        "左邊|左边|左側|左侧|左方|左の人|左の子|左は|左が|左にいる人|왼쪽 사람|왼쪽 인물|왼쪽은|왼쪽|the person on the left|the one on the left|on the left|left person|left figure|leftmost|left:",
    ),
    (
        Scope::Right,
        "右邊|右边|右側|右侧|右方|右の人|右の子|右は|右が|右にいる人|오른쪽 사람|오른쪽 인물|오른쪽은|오른쪽|the person on the right|the one on the right|on the right|right person|right figure|rightmost|right:",
    ),
    (
        Scope::Middle,
        "中間|中间|正中間|中央的人|真ん中|中央の人|가운데 사람|가운데|the one in the middle|middle figure|middle person|in the middle|in the center",
    ),
    (
        Scope::Index(0),
        "第一位|第一名|第一人|第一個|第一个|第1位|第1人|第1個|第1个|一人目|1人目|첫 번째|첫번째|첫째|the first|first person|first figure|figure 1|person 1|first:",
    ),
    (
        Scope::Index(1),
        "第二位|第二名|第二人|第二個|第二个|第2位|第2人|第2個|第2个|二人目|2人目|두 번째|두번째|둘째|the second|second person|second figure|figure 2|person 2|second:",
    ),
    (
        Scope::Index(2),
        "第三位|第三名|第三人|第三個|第三个|第3位|第3人|第3個|第3个|三人目|3人目|세 번째|세번째|셋째|the third|third person|third figure|figure 3|person 3|third:",
    ),
    (
        Scope::Index(3),
        "第四位|第四名|第四人|第四個|第四个|第4人|四人目|4人目|네 번째|네번째|넷째|the fourth|fourth person|fourth figure|figure 4|person 4",
    ),
    (
        Scope::Index(4),
        "第五位|第五名|第五人|第五個|第五个|第5人|五人目|5人目|다섯 번째|다섯번째|the fifth|fifth person|fifth figure|figure 5|person 5",
    ),
    (
        Scope::Index(5),
        "第六位|第六名|第六人|第六個|第六个|第6人|六人目|6人目|여섯 번째|여섯번째|the sixth|sixth person|sixth figure|figure 6|person 6",
    ),
    (
        Scope::Next,
        "一個人|一个人|一個|一个|一位|一人|另外一個|另外一个|另一個人|另一个人|另一個|另一个|另一位|另一人|もう一人|もう1人|한 명은|다른 한 명|다른 사람|one person|one figure|the other person|the other|another person|another figure|another",
    ),
    (
        Scope::Remaining,
        "其他人|其他的人|其餘的人|其余的人|剩下的人|其他兩人|其他两人|残りの人|ほかの人|나머지|the others|the rest",
    ),
    (
        Scope::All,
        "所有人|全部的人|兩個人都|两个人都|兩人都|两人都|兩人一起|两人一起|三人都|他們都|他们都|大家都|全員|全员|二人とも|みんな|둘 다|두 사람 모두|모두|both of them|both people|both figures|everyone|all of them",
    ),
];

fn word(s: &str, at: usize, k: &str) -> bool {
    let end = at + k.len();
    !k.is_ascii()
        || (at == 0 || !s.as_bytes()[at - 1].is_ascii_alphanumeric())
            && (end == s.len() || !s.as_bytes()[end].is_ascii_alphanumeric())
}
fn has(s: &str, keys: &str) -> bool {
    keys.split('|')
        .any(|k| s.match_indices(k).any(|(i, _)| word(s, i, k)))
}
fn markers(s: &str, count: usize, paired: bool) -> Vec<(usize, usize, Scope)> {
    let mut found = Vec::new();
    for &(scope, keys) in ROLES {
        for key in keys.split('|') {
            for (i, _) in s.match_indices(key) {
                let j = i + key.len();
                if !word(s, i, key) {
                    continue;
                }
                let head = s[..i].trim_end();
                let tail = s[j..].trim_start();
                if matches!(scope, Scope::Left | Scope::Right | Scope::Middle)
                    && ([
                        "向",
                        "往",
                        "從",
                        "从",
                        "朝",
                        "到",
                        "偏",
                        "在畫面",
                        "light",
                        "lighting",
                        "camera",
                        "move",
                        "from",
                    ]
                    .iter()
                    .any(|k| head.ends_with(k))
                        || ["光", "打光", "照明", "逆光", "來光", "来光", "으로"]
                            .iter()
                            .any(|k| tail.starts_with(k)))
                {
                    continue;
                }
                if scope == Scope::Next
                    && (count == 1
                        || head.ends_with('每')
                        || head.ends_with('同')
                        || head.ends_with('唯')
                        || head.ends_with('只')
                        || [
                            "做", "拿", "舉", "举", "抱", "戴", "有", "抓", "畫", "画", "扔", "撿",
                            "捡", "著", "着", "放", "個", "个",
                        ]
                        .iter()
                        .any(|k| head.ends_with(k))
                        || tail.starts_with("動作")
                        || tail.starts_with("动作"))
                {
                    continue;
                }
                found.push((i, j, scope));
            }
        }
    }
    if count > 1 && paired {
        for (i, _) in s.match_indices("one") {
            let tail = s[i + 3..].trim_start();
            if word(s, i, "one")
                && !["knee", "leg", "foot", "arm", "hand", "side"]
                    .iter()
                    .any(|k| tail.starts_with(k))
            {
                found.push((i, i + 3, Scope::Next));
            }
        }
    }
    found.sort_by_key(|&(i, j, _)| (i, std::cmp::Reverse(j)));
    let mut end = 0;
    found.retain(|&(i, j, _)| {
        if i < end {
            false
        } else {
            end = j;
            true
        }
    });
    found
}

const MOTION: &str = concat!(
    "坐|跪|蹲|走|行走|漫步|步行|散步|跑|跳|跨步|躺|彎腰|弯腰|前傾|前倾|站著|站着|站立|站起|站姿|轉身|转身|回頭|回头|抬頭|抬头|低頭|低头|仰頭|仰头|伸手|伸出|抬手|抬起|揮|挥|高舉|高举|舉手|举手|舉起|举起|放下手|叉腰|抱胸|抱臂|交叉|牽手|牵手|搭肩|擁抱|拥抱|捧|拿著|拿着|持|握|撐傘|撑伞|看書|看书|閱讀|阅读|伸展|攻擊|攻击|防禦|防御|出拳|踢|拔刀|射擊|射击|起舞|跳舞|揹|背著|背着|鞠躬|拍手|敬禮|敬礼|",
    "座|腰掛|ひざまず|しゃが|立つ|立って|歩|走る|走り|ジャンプ|跳ぶ|手を|腕を|振り向|見上げ|うつむ|握る|読書|を読|抱き|伸ば|振る|踊|",
    "앉|무릎|서 있|서서|걷|걸어|달리|달려|뛰|점프|손을|팔을|손들|흔들|숙이|들고|눕|기대|안고|읽|춤|",
    "sit|sits|sitting|seated|kneel|kneeling|squat|squatting|crouch|crouches|crouching|stand|stands|standing|walk|walks|walking|stroll|strolling|run|runs|running|jump|jumps|jumping|leap|leaping|lie down|lying|lean|leans|leaning|bend|bending|wave|waves|waving|raise|raises|raising|arms up|hands up|arms crossed|hands on hips|reach|reaches|reaching|pointing|holds|holding|hug|hugging|read|reads|reading|look up|look back|looks back|looking back|bow|bowing|kick|punch|shoot|dance|dances|dancing|stretch|stretching"
);
const FRAME: &str = "鏡頭|镜头|機位|机位|視角|视角|仰拍|俯拍|構圖|构图|特寫|特写|取景|景深|透視|透视|廣角|广角|焦距|從後方拍|从后方拍|光源|逆光|側光|侧光|背光|打光|光線|光线|明暗|陰影|阴影|攝影機|摄影机|カメラ|アングル|照明|逆光|構図|俯瞰|画角|카메라|조명|시점|구도|역광|camera|shot|close-up|close up|framing|lens|low angle|high angle|light|lighting|backlit|perspective|exposure|zoom|from behind";
const NEG: &str = "不要|不改|別讓|别让|保持|維持|维持|保留|固定|不變|不变|不動|不动|しない|ないで|そのまま|말고|하지 마|그대로|don't|not|keep|unchanged|without";
fn movement(s: &str) -> bool {
    if has(s, NEG)
        || has(
            s,
            "鏡頭跟|镜头跟|運鏡|运镜|camera follows|camera tracks|walking camera|手持鏡頭|手持镜头|衣服|布料|袖口|袖長|袖长|褲長|裤长|skirt length|sleeve length|服の|소매 길이",
        )
    {
        return false;
    }
    let clean = s
        .replace("手持鏡頭", "")
        .replace("手持镜头", "")
        .replace("走位", "")
        .replace("立ち位置", "")
        .replace("肩上鏡頭", "")
        .replace("走光", "");
    has(&clean, MOTION)
        || has(
            &clean,
            "敬禮|敬礼|抱住|相擁|相拥|比心|比讚|比赞|拍照|比耶|伏地|俯臥|俯卧|臥倒|卧倒|開槍|开枪|瞄準|瞄准|射箭|拉弓|舉高|举高|舉過|举过|托著|托着|向前伸|伸直|彎曲|弯曲|抬腿|單腳|单脚|跺腳|轉頭|转头|頭轉|头转|看向|扭腰|伏せ|構える|構えた|차기|안아|살짝 뛰|aim|aims|aiming|shoots|shooting|jog|jogging|sprint|sprinting|salute|saluting|kneels|kneeling|cross arms|crosses arms|lift|lifts|lifting|turn around|turns around|turning around|look at|looks at|points|wave hello",
        )
}
fn action_slice(s: &str) -> &str {
    let split = FRAME
        .split('|')
        .flat_map(|k| s.match_indices(k).filter(move |(i, _)| word(s, *i, k)))
        .map(|(i, _)| i)
        .min();
    if let Some(i) = split
        && i > 0
        && !movement(&s[i..])
    {
        s[..i].trim_end()
    } else {
        s
    }
}

fn bind(text: &str, order: &[usize], edit: bool) -> Vec<String> {
    let n = order.len();
    let mut out = vec![String::new(); n];
    if n == 0 {
        return out;
    }
    if text.len() > 4096 {
        if !edit {
            out.fill(text.chars().take(1024).collect::<String>());
        }
        return out;
    }
    let lower = text.to_ascii_lowercase();
    let paired = has(&lower, "the other|another");
    let mut current = (0..n).collect::<Vec<_>>();
    let mut named = [false; 6];
    let mut explicit = false;
    let mut shared = String::new();
    let mut pending = false;
    for part in lower.split([
        '，', ',', '。', '.', '；', ';', '、', '\n', '!', '！', '?', '？',
    ]) {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let marks = markers(part, n, paired);
        let mut prev = 0;
        for (start, end, who) in marks
            .iter()
            .copied()
            .map(|(a, b, c)| (a, b, Some(c)))
            .chain(std::iter::once((part.len(), part.len(), None)))
        {
            let raw =
                part[prev..start].trim_matches(|c: char| c.is_whitespace() || "：:、".contains(c));
            // Check the complete fragment before trimming trailing camera words:
            // a handheld camera or a tracking shot must not be a hand gesture.
            let body = if edit { raw } else { action_slice(raw) };
            let body = [" and", " while", " but", "而", "然後", "然后"]
                .iter()
                .find_map(|tail| body.strip_suffix(tail))
                .unwrap_or(body)
                .trim();
            let active = movement(body);
            let header = !active && !marks.is_empty() && prev == 0;
            let glue = body.is_empty()
                || [
                    "and", "while", "but", "和", "跟", "與", "与", "及", "と", "は", "が", "的",
                    "的人", "은", "는", "과", "와",
                ]
                .contains(&body);
            if !glue && !header && (active || (!edit && !has(body, FRAME) && !has(body, NEG))) {
                for &i in &current {
                    let field = &mut out[i];
                    if !field.is_empty() {
                        field.push_str(", ");
                    }
                    field.push_str(body);
                }
                if current.len() == n {
                    shared = out[0].clone();
                }
                pending = false;
            }
            if let Some(scope) = who {
                let join = pending && glue && scope != Scope::All;
                if !join {
                    current.clear();
                }
                explicit = true;
                let mut select = |i: usize| {
                    if i < n && !current.contains(&i) {
                        current.push(i);
                    }
                };
                match scope {
                    Scope::All => current.extend(0..n),
                    Scope::Left => select(order[0]),
                    Scope::Right => select(order[n - 1]),
                    Scope::Middle if n % 2 == 1 => select(order[n / 2]),
                    Scope::Middle => {}
                    Scope::Index(i) => select(i),
                    Scope::Next => {
                        if let Some(i) = (0..n).find(|&i| !named[i]) {
                            select(i);
                        }
                    }
                    Scope::Remaining => current.extend((0..n).filter(|&i| !named[i])),
                }
                if scope != Scope::All {
                    for &i in &current {
                        named[i] = true;
                    }
                }
                pending = true;
            }
            prev = end;
        }
    }
    if !edit {
        if !explicit && !text.trim().is_empty() && !has(&lower, FRAME) {
            out.fill(text.trim().into());
            return out;
        }
        for prompt in &mut out {
            if prompt.is_empty() {
                *prompt = if !shared.is_empty() {
                    shared.clone()
                } else if !explicit && !text.trim().is_empty() {
                    text.trim().into()
                } else {
                    "standing".into()
                };
            }
        }
    }
    out
}

/// One prompt per actor, including previously unseen motions. Unmentioned
/// people keep a neutral pose rather than adopting a neighbour's action.
pub fn actor_prompts(text: &str, count: usize) -> Vec<String> {
    let order: Vec<_> = (0..count.min(6)).collect();
    bind(text, &order, false)
}
/// Select only the figures whose motion was requested. Screen-space names
/// follow the current camera, while ordinals refer to permanent scene order.
pub fn pose_targets(scene: &Scene, text: &str) -> Vec<usize> {
    actor_revisions(scene,text).into_iter().map(|(i,_)|i).collect()
}
pub fn actor_revisions(scene: &Scene, text:&str)->Vec<(usize,String)> {
    if scene.locks.pose {
        return Vec::new();
    }
    let mut order: Vec<_> = (0..scene.figures.len().min(6)).collect();
    let (x, _, z) = scene.camera.basis();
    let screen = |i: usize| {
        let f = &scene.figures[i];
        let p = f.world(f[Joint::Pelvis]) - scene.camera.eye();
        p.dot(x) / p.dot(z).max(0.01)
    };
    order.sort_by(|&a, &b| screen(a).total_cmp(&screen(b)));
    bind(text, &order, true)
        .into_iter()
        .enumerate()
        .filter_map(|(i, s)| (!s.is_empty()).then_some((i,s)))
        .collect()
}
