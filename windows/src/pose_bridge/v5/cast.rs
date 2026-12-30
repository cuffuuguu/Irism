//! Recover distinct grammatical subjects before the per-actor model pass.
//! This is intentionally separate from the motion vocabulary: an unfamiliar
//! verb can still be encoded. Do not infer a new actor from a limb or a lens.
use super::*;
fn has(s: &str, words: &str) -> bool {
    words.split('|').any(|w| s.contains(w))
}
fn role(s: &str) -> bool {
    let start = s.trim_start();
    if start.is_empty()
        || has(
            start,
            "鏡頭|镜头|取景|仰拍|俯拍|光線|光线|光源|透視|カメラ|視点|照明|camera|zoom|lens|조명|카메라",
        )
    {
        return false;
    }
    let head = start.chars().take(12).collect::<String>();
    if has(
        &head,
        "左手|右手|一隻手|另一隻手|另一只手|一條腿|另一條腿|另一条腿|兩手|两手|左腳|右腳|左脚|右脚|兩條|两条|両手|片手|右腕|左腕|頭髮|衣服|裙子|한 손|다른 손|양손",
    ) {
        return false;
    }
    let subject = has(
        &head,
        "有人|那位|那個|那个|這位|这位|那人|的那|的人|的人偶|一人|另個|另一|一位|一名|兩人|两人|他們|她們|前者|後者|后者|哥哥|姐姐|姊姊|妹妹|弟弟|媽媽|爸爸|母親|父親|父亲|母亲|爷爷|奶奶|爺爺|同學|同学|學生|学生|女孩|男孩|女生|男生|少年|少女|隊友|队友|球員|球员|主角|主角|男主|女主|選手|选手|前景|後景|后景|左邊|右邊|左边|右边|左側|右側|左侧|右侧|左の|右の|その子|の子|人は|人が|番目|ひとり|もう一人|もうひとり|동생|형은|언니|누나|오빠|사람|친구|남자|여자|학생|왼쪽|오른쪽|앞쪽|뒤쪽|첫째|둘째|셋째|한 명|다른 한",
    );
    if subject
        || [
            "阿", "他", "她", "對方", "对方", "一個", "一个", "穿", "戴", "姉", "妹", "兄", "弟",
            "彼", "母", "父",
        ]
        .iter()
        .any(|x| head.starts_with(x))
    {
        return true;
    }
    if let Some((prefix, _)) = head.split_once('的')
        && !prefix.is_empty()
        && prefix.chars().count() <= 6
        && !has(prefix, "自己|他的|她的|身體|身体|左腿|肩膀")
    {
        return true;
    }
    if let Some((prefix, _)) = head.split_once(['は', 'が', '은', '는'])
        && !prefix.is_empty()
        && prefix.chars().count() <= 7
        && !has(prefix, "手|影|肩|腕|膝|足|脚|頭|背景|目|光|사진|배경|팔|손")
    {
        return true;
    }
    let s = start.strip_prefix("and ").unwrap_or(start);
    if [
        "a ", "an ", "the ", "one ", "another ", "their ", "his ", "her ", "my ", "our ", "he ",
        "she ", "dad ", "mom ", "mum ", "first ", "second ", "third ",
    ]
    .iter()
    .any(|w| s.starts_with(w))
    {
        let first = s.split_whitespace().take(3).collect::<Vec<_>>();
        return !first.iter().any(|w| {
            matches!(
                *w,
                "arm"
                    | "arms"
                    | "leg"
                    | "legs"
                    | "hand"
                    | "hands"
                    | "foot"
                    | "head"
                    | "knee"
                    | "knees"
                    | "shirt"
                    | "sky"
                    | "street"
                    | "light"
                    | "background"
                    | "face"
                    | "hair"
                    | "fist"
                    | "elbow"
                    | "shoulder"
                    | "eyes"
            )
        });
    }
    false
}
fn clause_has_action(s: &str) -> bool {
    if s.split_whitespace().count() >= 3 && s.is_ascii() {
        return true;
    }
    s.chars().count() >= 4
        && !has(
            s,
            "入畫|入画|畫面中|画面中|全身入|都要|鏡頭|镜头|特寫|特写|視角|视角|兩人一起|两人一起|光源|构图|構圖",
        )
}
pub(super) fn split(text: &str) -> Vec<String> {
    let mut base = text.to_lowercase();
    for join in [
        " and then ",
        " while ",
        " whereas ",
        " meanwhile ",
        " as ",
        " and the ",
        " and a ",
        " and an ",
        " and her ",
        " and his ",
        " and another ",
        " and their ",
        "そして",
        "そして、",
        "그리고 ",
        "반면 ",
        "旁邊的",
        "旁边的",
    ] {
        let prefix = join
            .strip_prefix(" and ")
            .unwrap_or_else(|| if join.starts_with('旁') { join } else { "" });
        base = base.replace(join, &format!(",{prefix}"));
    }
    for marker in [
        "另一個人",
        "另一个人",
        "另一人",
        "另一位",
        "もう一人",
        "もうひとり",
        "の隣で",
        "그 옆에서",
        "다른 한 명",
        "the other ",
    ] {
        base = base.replace(marker, &format!(",{marker}"));
    }
    let mut actors = Vec::new();
    for part in base
        .split(['，', ',', '、', '。', '.', ';', '；', '!', '！', '\n'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if role(part) && clause_has_action(part) {
            actors.push(part.to_owned());
        } else if let Some(last) = actors.last_mut()
            && !has(
                part,
                "鏡頭|镜头|取景|光源|画面|畫面|視角|视角|camera|カメラ|카메라",
            )
            && clause_has_action(part)
        {
            last.push(' ');
            last.push_str(part);
        }
    }
    if !(2..=6).contains(&actors.len()) {
        return vec![];
    }
    actors
}
pub(super) fn parse(text: &str) -> Result<Interpretation, CompositionIssue> {
    let parsed = interpret_scene(text);
    if text.len() > 4096
        || text.contains('\0')
        || matches!(
            parsed,
            Err(CompositionIssue::Length
                | CompositionIssue::Empty
                | CompositionIssue::Count
                | CompositionIssue::Capacity
                | CompositionIssue::Camera
                | CompositionIssue::Lighting
                | CompositionIssue::Time
                | CompositionIssue::Weather)
        )
    {
        return parsed;
    }
    let parts = split(text);
    if parts.is_empty() {
        return match parsed {
            Err(CompositionIssue::Unknown) if text.chars().any(char::is_alphabetic) => {
                let mut s = interpret_scene("一個人站立")?;
                s.default_pose = true;
                s.default_count = true;
                s.unsupported = vec![text.to_owned()];
                for scene in &mut s.scenes {
                    scene.description = text.to_owned();
                }
                Ok(s)
            }
            other => other,
        };
    }
    if let Ok(study) = &parsed {
        let n = study.scenes[0].figures.len();
        if n == parts.len() || n == 0 || n > parts.len() || !study.default_count {
            return parsed;
        }
    } else if !matches!(
        parsed,
        Err(CompositionIssue::Pose
            | CompositionIssue::Gesture
            | CompositionIssue::Unknown
            | CompositionIssue::Garment
            | CompositionIssue::Physique)
    ) {
        return parsed;
    }
    let count = parts.len();
    let mut scene_text = format!("{count} people");
    // Keep framing/lighting clauses, never reinterpret an actor as a camera.
    for clause in text.split(['，', ',', '。', ';', '；', '\n']) {
        if has(
            &clause.to_lowercase(),
            "鏡頭|镜头|俯拍|仰拍|取景|視角|视角|夕陽|夕阳|逆光|照明|雨夜|夜晚|光源|camera|shot|backlit|sunset|カメラ|夕方|카메라|조명",
        ) && !role(clause)
        {
            scene_text.push_str(", ");
            scene_text.push_str(clause);
        }
    }
    let mut study = interpret_scene(&scene_text)?;
    if study.scenes[0].figures.len() != count {
        return parsed;
    }
    for s in &mut study.scenes {
        s.description = text.to_owned();
        for (f, phrase) in s.figures.iter_mut().zip(&parts) {
            let p = f.position;
            if let Ok(one) = interpret_scene(phrase)
                && one.scenes[0].figures.len() == 1
            {
                *f = one.scenes[0].figures[0].clone();
            }
            f.position = p;
            f.yaw = 0.;
        }
    }
    study.default_pose = true;
    study.default_count = false;
    Ok(study)
}
