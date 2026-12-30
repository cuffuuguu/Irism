//! Resolve only complete actor lists. Keep the original predicate once, so
//! a row of three students gets one action without tripling its props or
//! duplicating a camera clause, a negation or a relative hand direction.
use super::*;

const ORDINAL: [&str; 6] = ["第一位", "第二位", "第三位", "第四位", "第五位", "第六位"];
const NUMBERS: [&str; 6] = [
    "一|1|one",
    "兩|两|二|2|two",
    "三|3|three",
    "四|4|four",
    "五|5|five",
    "六|6|six",
];
const FRONT: &str = "最前面|最前方|前排|前列|前景|近處|近处|近景|前面的|前面|近くの|手前|foreground|front row|in the foreground|closest to the camera";
const BACK: &str = "最後面|最后面|最後方|後排|后排|後列|后列|後景|后景|遠處|远处|遠景的|远景的|後面|后面|遠くの|奥の|background|back row|in the background|in the distance";
const FIRST: &str = "帶頭的|带头的|領頭的|领头的|領頭|领头|領隊|领队|為首的|为首的|打頭的|the leader|leader|先頭の人|先頭";
const LAST: &str = "最後一位|最后一位|最後那位|最后那位|最後一人|最后一人|最後那個|最后那个|最後一個|最后一个|殿後的|殿后的|最後の人|the last person|the last one|the last figure";
const ORDERED: [&str; 6] = [
    "the first person|the first figure|the first|first person|first figure|一人目|1人目",
    "the second person|the second figure|the second|second person|second figure|二人目|2人目",
    "the third person|the third figure|the third|third person|third figure|三人目|3人目",
    "the fourth person|the fourth figure|the fourth|fourth person|fourth figure|四人目|4人目",
    "the fifth person|the fifth figure|the fifth|fifth person|fifth figure|五人目|5人目",
    "the sixth person|the sixth figure|the sixth|sixth person|sixth figure|六人目|6人目",
];
const PAIRS: &str = "爺爺奶奶|爷爷奶奶|外公外婆|祖父母|爸爸媽媽|爸爸妈妈|爸媽|爸妈|父母|雙親|双亲|兄弟倆|姐妹倆|grandparents|parents";
const ROLES: &str = "主唱|吉他手|吉它手|貝斯手|贝斯手|鼓手|鍵盤手|键盘手|歌手|樂手|乐手|指揮|指挥|鋼琴家|鋼琴手|小提琴手|舞者|舞蹈家|教練|教练|裁判|守門員|守门员|隊長|队长|隊員|队员|選手|选手|老師|老师|學生|学生|同學|同学|醫生|医生|護士|护士|病人|司機|司机|乘客|店員|店员|客人|顧客|顾客|攝影師|摄影师|模特兒|模特|騎士|骑士|公主|侍衛|侍卫|爸爸|媽媽|妈妈|哥哥|弟弟|姐姐|妹妹|爺爺|爷爷|奶奶|父親|母親|小孩|孩子|singer|vocalist|guitarist|bassist|drummer|pianist|teacher|student|coach|doctor|nurse|patient|waiter|customer|dancer|ボーカル|ギタリスト|ドラマー|ギター|ベース|ドラム|先生|生徒";
const PERSON: &str = "人|位|名|個|个|男|女|那人|那位|那個|那个|角色|人物|演員|演员|小孩|孩子|少年|少女|一人|一位|那名|the person|person|a person|a woman|a man|a student|figure|someone|one";
const COUNTED: &str = "個人|个人|人物|個角色|个角色|名角色|位角色|個|个|人|位|名|people|figures|persons|students|children|person|figure|students|student";

// An ordinal immediately followed by a private-use suffix binds one span.
// The marker survives UTF-8 tokenization and contains no vocabulary words.
const TAG: u32 = 0xe180;
pub(super) fn scope(line: &str) -> Option<(usize, i8)> {
    let rest = ORDINAL.iter().find_map(|&label| line.strip_prefix(label))?;
    let code = (rest.chars().next()? as u32).checked_sub(TAG)?;
    if code >= 18 {
        return None;
    }
    Some(((code % 6 + 1) as usize, (code / 6) as i8 - 1))
}

fn prefix<'a>(text: &'a str, aliases: &str) -> Option<&'a str> {
    aliases
        .split('|')
        .filter(|&word| text.starts_with(word) && boundary(text, 0, word))
        .max_by_key(|word| word.len())
        .map(|word| &text[..word.len()])
}
fn strip<'a>(text: &'a str, aliases: &str) -> Option<&'a str> {
    Some(text[prefix(text, aliases)?.len()..].trim_start())
}
fn amount(text: &str) -> Option<(usize, &str)> {
    for (i, words) in NUMBERS.iter().enumerate() {
        if let Some(rest) = strip(text, words)
            && let Some(tail) = strip(rest, COUNTED)
        {
            return Some((i + 1, tail));
        }
    }
    None
}
fn row(text: &str) -> Option<(i8, &str)> {
    for (depth, keys) in [(1, FRONT), (-1, BACK)] {
        if let Some(rest) = strip(text, keys) {
            return Some((depth, rest));
        }
    }
    None
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Named,
    Row,
    Ordinal(usize),
    Last,
}
struct Subject<'a> {
    source: &'a str,
    body: &'a str,
    kind: Kind,
    size: usize,
    depth: i8,
}

fn subject(clause: &str) -> Option<Subject<'_>> {
    let mut s = clause.trim();
    s = strip(s, "而|接著|接着|then|and|while").unwrap_or(s);
    let start = s;
    if prefix(
        s,
        "不要|不要有|不需要|不要畫|別|不|沒有|無|没有|not|no|never|without|avoid|exclude|neither",
    )
    .is_some()
    {
        return None;
    }
    let mut size = 1;
    let mut depth = 0;
    let kind = if let Some(rest) = strip(s, FIRST) {
        s = rest;
        Kind::Ordinal(0)
    } else if let Some(rest) = strip(s, LAST) {
        s = rest;
        Kind::Last
    } else if let Some(rest) = s.strip_prefix('第') {
        let (n, tail) = amount(rest)?;
        s = tail;
        Kind::Ordinal(n - 1)
    } else if let Some((i, rest)) = ORDERED
        .iter()
        .enumerate()
        .find_map(|(i, terms)| strip(s, terms).map(|tail| (i, tail)))
    {
        s = rest;
        Kind::Ordinal(i)
    } else if let Some((d, rest)) = row(s) {
        depth = d;
        s = strip(rest, "的|有|是|には|に|の").unwrap_or(rest);
        if let Some((count, tail)) = amount(s) {
            size = count;
            s = tail;
        } else if let Some(rest) = strip(
            s,
            "那個人|那个人|那人|那位|那個|那个|那名|這個人|这个人|這位|这位|人偶|人物|the person|person|figure|someone|one",
        ) {
            s = rest;
        } else if prefix(s, PERSON).is_none() && prefix(s, ROLES).is_none() {
            return None;
        }
        // Leave gender, clothing and all descriptive words for the actor parser.
        Kind::Row
    } else {
        if let Some(rest) = strip(s, PAIRS) {
            size = 2;
            s = rest;
        } else if let Some((n, rest)) = amount(s) {
            size = n;
            s = rest;
            if let Some(role) = strip(s, ROLES) {
                s = role;
            }
        } else if let Some(rest) = strip(strip(s, "the").unwrap_or(s), ROLES) {
            s = rest;
        } else {
            // Named actors need an explicit label separator, a conventional
            // list identifier, or an unambiguous single English name.
            let word = s.split([':', '：', ' ']).next()?;
            let n = word.chars().count();
            let reserved = "they|both|camera|look|front|behind|first|second|third|last|left|right|man|woman|boy|girl|two|three|four|five|six|one|and|the|other|another|all|everyone|with|only|he|she|we|both|leftmost|rightmost|each|standing|walking|sitting|kneeling|running|jumping|tall|short|male|female|young|slim|anime|natural|foreground|background|左邊|左边|右邊|右边|中間|中间|左側|右側|中央|前排|後排|男|女|小男|小女|男の|女の|人偶|單人|兩人|三人|四人|五人|六人|別|不要|不|沒有";
            if prefix(word, reserved).is_some() {
                return None;
            }
            let labelled = s[word.len()..].starts_with([':', '：'])
                && (1..=15).contains(&n)
                && word.chars().all(char::is_alphanumeric)
                && !indicates_actor(word);
            let named = (2..=14).contains(&n) && word.chars().all(|c|c.is_ascii_alphabetic())
                && s[word.len()..].starts_with(' ')
                && prefix(s[word.len()..].trim_start(),"is|sits|stands|runs|walks|kneels|holds|wears|reads|jumps|waves|squats|crouches|leaps|leans|points").is_some();
            if labelled || named {
                s = s[word.len()..].trim_start_matches([':', '：', ' ']);
            } else if let Some(rest) = strip(s, "甲|乙|丙|丁|戊|己") {
                s = rest;
            } else if s.starts_with(['小', '阿'])
                && s.chars().nth(1).is_some_and(|c| ('一'..='龥').contains(&c))
            {
                s = &s[s.char_indices().nth(2)?.0..];
            } else {
                return None;
            }
        }
        Kind::Named
    };
    let source = &start[..start.len() - s.len()];
    if source.is_empty() || (s.is_empty() && kind != Kind::Row) {
        return None;
    }
    Some(Subject {
        source,
        body: s,
        kind,
        size,
        depth,
    })
}

fn indicates_actor(s: &str) -> bool {
    let w = Words::new(s.to_owned());
    const ACTIONS: &str =
        "穿|身著|身着|wearing|wears|打傘|撐傘|低頭|抬頭|回頭|手指|指著|指着|揮|挥|轉身|转身|走|站";
    phrase(&w, ACTIONS).is_some()
        || phrase(&w, LEAN_WALL).is_some()
        || POSES.iter().any(|(_, keys)| phrase(&w, keys).is_some())
        || !actors::gestures(&w).is_empty()
}

pub(super) fn bind(input: &str) -> (String, Vec<(String, String)>) {
    resolve(input).unwrap_or_else(|| (input.to_owned(), Vec::new()))
}

fn resolve(input: &str) -> Option<(String, Vec<(String, String)>)> {
    if !input.contains(['，', ',', '。', ';', '；', '、', '\n', '.']) {
        return None;
    }
    let mut subjects = Vec::new();
    let mut header = String::new();
    let mut total_hint = None;
    let mut ends = Vec::new();
    let separators = ['，', ',', '。', ';', '；', '、', '\n', '.'];
    let mut consumed = 0;
    for segment in input.split_inclusive(separators) {
        let clause = segment.trim_end_matches(separators).trim_end();
        let end = consumed + clause.len();
        consumed += segment.len();
        let mut part = clause.trim();
        if part.is_empty() {
            continue;
        }
        // A census can introduce a roster in the same clause.
        if subjects.is_empty() {
            if let Some((_, rest)) = amount(part)
                && row(rest).is_some()
            {
                header.push_str(&part[..part.len() - rest.len()]);
                header.push(' ');
                part = rest;
            }
            if let Some((h, rest)) = part.split_once([':', '：'])
                && row(h).is_none()
                && !h.starts_with('第')
                && people(&Words::new(h.to_owned())).ok().flatten().is_some()
            {
                header.push_str(h);
                header.push(' ');
                part = rest.trim_start();
            }
            if let Some((n, tail)) = amount(part)
                && prefix(
                    tail,
                    "孩子|小孩|學生|学生|角色|隊員|队员|舞者|演員|演员|選手|选手",
                )
                .is_some()
                && !indicates_actor(tail)
            {
                total_hint = Some(n);
            }
        }
        if let Some(mut item) = subject(part)
            && (indicates_actor(item.body) || (item.kind == Kind::Row && item.body.is_empty()))
        {
            if item.kind == Kind::Named {
                // A position can follow the action, e.g. "sat in the front row".
                for (d, keys) in [
                    (1, "最前面|最前方|前排|前列|前景|front row|foreground"),
                    (
                        -1,
                        "最後面|最后面|最後方|後排|后排|後列|后列|後景|后景|back row|background",
                    ),
                ] {
                    if keys.split('|').any(|k| {
                        item.body.match_indices(k).any(|(pos, _)| {
                            let before = item.body[..pos].trim_end();
                            before.is_empty()
                                || before
                                    .ends_with(['在', '於', '于', '排', '居', '站', '坐', '蹲'])
                                || before.ends_with("in the")
                                || before.ends_with("in")
                        })
                    }) {
                        if item.depth != 0 {
                            return None;
                        }
                        item.depth = d;
                    }
                }
            }
            subjects.push(item);
            ends.push(end);
        } else {
            header.push_str(clause);
            header.push(' ');
        }
    }
    if subjects.len() < 2 || subjects.len() > 6 {
        return None;
    }
    let sum: usize = subjects.iter().map(|q| q.size).sum();
    let total = people(&Words::new(header)).ok()?;
    if sum > 6 || total.is_some_and(|n| n != sum) || total_hint.is_some_and(|n| n != sum) {
        return None;
    }
    // Repeated names are references to an existing actor, not new people.
    for (i, item) in subjects.iter().enumerate() {
        if item.kind == Kind::Named
            && item.depth == 0
            && subjects[..i]
                .iter()
                .any(|other| other.source.trim() == item.source.trim())
        {
            return None;
        }
    }
    let ordinal = subjects
        .iter()
        .all(|q| matches!(q.kind, Kind::Ordinal(_) | Kind::Last));
    let rows = subjects.iter().all(|q| q.depth != 0);
    let names = subjects.iter().all(|q| q.kind == Kind::Named);
    if ordinal {
        if total != Some(sum)
            || !subjects
                .iter()
                .any(|q| q.kind == Kind::Last || prefix(q.source, FIRST).is_some())
        {
            return None;
        }
    } else if rows {
        if !subjects.iter().any(|q| q.depth == 1) || !subjects.iter().any(|q| q.depth == -1) {
            return None;
        }
    } else if !names || total.or(total_hint) != Some(sum) {
        return None;
    }
    let mut out = String::new();
    let mut trace = Vec::new();
    let mut last_end = 0;
    let mut used = [false; 6];
    let mut cursor = 0;
    if total.is_none() {
        out.push_str(&format!("{sum}人 "));
    }
    for (q, end) in subjects.into_iter().zip(ends) {
        let slot = match q.kind {
            Kind::Ordinal(i) => i,
            Kind::Last => sum - 1,
            _ => cursor,
        };
        if slot + q.size > sum || used[slot..slot + q.size].contains(&true) {
            return None;
        }
        used[slot..slot + q.size].fill(true);
        cursor += q.size;
        let start = end - q.body.len() - q.source.len();
        out.push_str(&input[last_end..start]);
        last_end = end;
        out.push_str(ORDINAL[slot]);
        out.push(char::from_u32(
            TAG + (q.depth + 1) as u32 * 6 + q.size as u32 - 1,
        )?);
        out.push(' ');
        let mut body = q.body.to_owned();
        if q.depth != 0 && q.kind == Kind::Named {
            for word in if q.depth > 0 {
                "前排|前列|前景|front row|foreground"
            } else {
                "後排|后排|後列|后列|後景|后景|back row|background"
            }
            .split('|')
            {
                body = body.replace(word, " ");
            }
        }
        out.push_str(&body);

        let depth = match q.depth {
            1 => "前排",
            -1 => "後排",
            _ => "",
        };
        trace.push((
            q.source.trim().to_owned(),
            format!("{depth}{}", ORDINAL[slot..slot + q.size].join("、")),
        ));
    }
    out.push_str(&input[last_end..]);
    Some((out, trace))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cast(input: &str) -> Vec<actors::Actor> {
        let (text, trace) = bind(input);
        assert!(!trace.is_empty(), "no binding: {input}");
        let cast = actors::cast(&Words::new(text.clone()))
            .unwrap_or_else(|e| panic!("{input} => {text} {e:?}"));
        assert!(cast.scoped);
        cast.actors
    }

    #[test]
    fn binds_near_and_far_actions_without_swapping_hands() {
        for input in [
            "近處一位坐著揮左手，遠處那人站著抱胸",
            "前景的學生坐著揮左手，後面那個同學站著抱胸，兩個人的輪廓別疊在一起",
            "foreground one person sits waving left, background one person stands arms crossed",
        ] {
            let a = cast(input);
            assert_eq!(a.len(), 2);
            assert_eq!(
                (a[0].pose, a[0].arms, a[0].depth),
                (Some(Pose::Sit), Some(Gesture3::WaveLeft), 1)
            );
            assert_eq!(
                (a[1].pose, a[1].arms, a[1].depth),
                (Some(Pose::Stand), Some(Gesture3::Fold), -1)
            );
        }
    }

    #[test]
    fn counted_rows_own_their_collective_verbs() {
        for input in [
            "五人，前排兩位都坐著，後排三位都站著揮手",
            "兩人在前排坐著，三人在後排站著揮手",
            "front row two people sitting, back row three people standing waving",
        ] {
            let actors = cast(input);
            assert_eq!(actors.len(), 5);
            assert!(
                actors[..2]
                    .iter()
                    .all(|a| a.depth == 1 && a.pose == Some(Pose::Sit) && a.arms.is_none())
            );
            assert!(actors[2..].iter().all(|a| a.depth == -1
                && a.pose == Some(Pose::Stand)
                && a.arms == Some(Gesture3::Wave)));
        }
        let a = cast("五個學生，最前面那個跳起來，後面四個都在跑");
        assert_eq!(a[0].pose, Some(Pose::Leap));
        assert!(
            a[1..]
                .iter()
                .all(|a| a.pose == Some(Pose::Run) && a.depth == -1)
        );
    }

    #[test]
    fn sequence_and_named_labels_keep_their_identity() {
        let a = cast("三人，領頭的伸手，第二個蹲下，最後一位站著叉腰");
        assert_eq!(a[0].arms, Some(Gesture3::Point));
        assert_eq!(a[1].pose, Some(Pose::Squat));
        assert_eq!(a[2].arms, Some(Gesture3::Hips));
        for text in [
            "三人，甲：坐著，乙：抱胸，丙：蹲著",
            "三人，主唱坐著，鍵盤手抱胸，鼓手蹲著",
            "three people, alex sits, blair stands arms folded, casey kneels",
        ] {
            let a = cast(text);
            assert_eq!(a.len(), 3);
            assert_eq!(a[0].pose, Some(Pose::Sit));
            assert_eq!(a[1].arms, Some(Gesture3::Fold));
            assert!(a[2].pose.is_some());
            let (_, trace) = bind(text);
            assert_eq!(trace.len(), 3);
            assert!(trace.iter().all(|(label, _)| text.contains(label)));
        }
        let a = cast("六人，祖父母坐在長椅，爸媽站在後排，兩個孩子在前排蹲著揮手");
        assert_eq!(a.len(), 6);
        assert!(a[..2].iter().all(|a| a.pose == Some(Pose::Sit)));
        assert!(
            a[2..4]
                .iter()
                .all(|a| a.depth == -1 && a.pose == Some(Pose::Stand))
        );
        assert!(
            a[4..]
                .iter()
                .all(|a| a.depth == 1 && a.arms == Some(Gesture3::Wave))
        );
    }

    #[test]
    fn ambiguous_or_already_scoped_prompts_are_not_rewritten() {
        for input in [
            "一人，前排兩人坐，後排一人站立",
            "三人，前排兩人坐，後排兩人站立",
            "三人，甲坐，乙站立",
            "兩人，左邊揮右手，右邊揮左手",
            "兩人，第一位站著，第二位坐著",
            "不要主唱坐著，吉他手站立",
            "兩人，主唱坐著，主唱揮手",
            "前景的桌子，後面那個人站著",
            "兩人，背對背，從後面看",
            "two people, left person sitting, right person standing",
        ] {
            assert_eq!(bind(input), (input.to_owned(), Vec::new()));
        }
    }
}
