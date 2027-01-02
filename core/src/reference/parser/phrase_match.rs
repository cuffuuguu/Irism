//! Match against the built-in phrase sheet using sparse word and character counts.
//! Rank by cosine first, then require evidence covering the *whole* clause.
use std::collections::BTreeMap;
use std::sync::OnceLock;

#[path = "phrase_match/spans.rs"]
mod spans;
pub(super) use spans::expand_spans;

const SHEET: &str = include_str!("../../../resources/scene-phrases.tsv");
type Vector = BTreeMap<String, f64>;
type Lexicon = Vec<(&'static str, &'static str)>;

struct Sample {
    rule: &'static str,
    text: &'static str,
    atoms: Vec<&'static str>,
    lexical_scale: f64,
}

struct Index {
    lexicon: Lexicon,
    exact: BTreeMap<&'static str, &'static str>,
    samples: Vec<Sample>,
    postings: BTreeMap<String, Posting>,
    unseen: f64,
}

#[derive(Default)]
struct Posting {
    idf: f64,
    weights: Vec<(usize, f64)>,
}

// Longest first. Never discard an unknown prefix, particle or trailing word.
fn atoms(mut text: &str, lexicon: &Lexicon) -> Vec<&'static str> {
    let mut result = Vec::new();
    while !text.is_empty() {
        let Some(&(word, id)) = lexicon.iter().find(|(word, _)| {
            text.strip_prefix(word)
                .is_some_and(|tail| !word.is_ascii() || tail.is_empty() || tail.starts_with(' '))
        }) else {
            return Vec::new();
        };
        result.push(id);
        text = text[word.len()..].trim_start();
    }
    // Only these independent pairs may commute. In particular, never swap
    // subject/object, source/destination or a camera's front/back seats.
    result.sort_unstable();
    match result.as_slice() {
        ["@camera", "@low"]
        | ["@ground", "@near"]
        | ["@lookup", "@moon"]
        | ["@pose", "@varied"]
        | [
            "@camera",
            "@high" | "@level" | "@tilt" | "@closer" | "@farther",
        ]
        | ["@frame", "@motion" | "@tilt"]
        | ["@blank", "@left" | "@right"]
        | ["@back", "@lamp"]
        | ["@front", "@lamp"]
        | ["@lamp", "@left" | "@right" | "@top" | "@warm" | "@cool"]
        | ["@cup", "@grasp"]
        | ["@book", "@read"]
        | ["@foot", "@slow"]
        | ["@mood", "@peace" | "@tense" | "@warm" | "@quiet"] => result,
        _ => Vec::new(),
    }
}

fn features(text: &str, atoms: &[&str]) -> Vector {
    let mut v = Vector::new();
    let chars: Vec<_> = text.chars().collect();
    for size in [2, 3] {
        for gram in chars.windows(size) {
            *v.entry(gram.iter().collect()).or_default() += 1.0;
        }
    }
    // Shared concept dimensions dominate spelling only on full coverage.
    for atom in atoms {
        v.insert((*atom).to_owned(), 20.0);
    }
    v
}

fn normalize(v: &mut Vector, terms: &BTreeMap<String, Posting>, unseen: f64) {
    let mut sum = 0.0;
    for (term, value) in v.iter_mut() {
        *value *= terms.get(term).map_or(unseen, |p| p.idf);
        sum += *value * *value;
    }
    let norm = sum.sqrt().max(f64::EPSILON);
    for value in v.values_mut() {
        *value /= norm;
    }
}

impl Index {
    fn build() -> Self {
        let mut lexicon = Lexicon::new();
        let mut rows = Vec::new();
        for line in SHEET.lines().filter(|l| !l.starts_with('#')) {
            let Some((key, phrases)) = line.split_once('\t') else {
                continue;
            };
            if key.starts_with('@') {
                lexicon.extend(phrases.split('|').map(|p| (p, key)));
            } else {
                rows.push((key, phrases));
            }
        }
        lexicon.sort_by_key(|(word, _)| std::cmp::Reverse(word.len()));
        let mut samples = Vec::new();
        let mut postings = BTreeMap::<String, Posting>::new();
        let mut exact = BTreeMap::new();
        for (rule, phrases) in rows {
            for text in phrases.split('|') {
                debug_assert!(!text.is_empty() && !rule.is_empty());
                exact.insert(text, rule);
                let atoms = atoms(text, &lexicon);
                let vector = features(text, &atoms);
                for (term, tf) in vector {
                    postings
                        .entry(term)
                        .or_default()
                        .weights
                        .push((samples.len(), tf));
                }
                samples.push(Sample {
                    rule,
                    text,
                    atoms,
                    lexical_scale: 1.0,
                });
            }
        }
        let n = samples.len() as f64;
        let weight = |df: f64| 1.0 + ((n + 1.0) / (df + 1.0)).ln();
        let mut norms = vec![0.0; samples.len()];
        let mut lexical = vec![0.; samples.len()];
        for (term, list) in &mut postings {
            list.idf = weight(list.weights.len() as f64);
            for (id, value) in &mut list.weights {
                *value *= list.idf;
                norms[*id] += *value * *value;
                if !term.starts_with('@') {
                    lexical[*id] += *value * *value;
                }
            }
        }
        let unseen = weight(0.0);
        // With a misspelled fragment the query may have no aligned features.
        // Compare both vectors in the lexical subspace in that case.
        for (id, sample) in samples.iter_mut().enumerate() {
            sample.lexical_scale = (norms[id] / lexical[id].max(f64::EPSILON)).sqrt();
        }
        for list in postings.values_mut() {
            for (id, value) in &mut list.weights {
                *value /= norms[*id].sqrt().max(f64::EPSILON);
            }
        }
        Self {
            lexicon,
            exact,
            samples,
            postings,
            unseen,
        }
    }

    fn lookup(&self, text: &str) -> Option<&'static str> {
        // The base camera rules already own these combinations of fragments.
        // They do not need an inferred change in the interpretation report.
        if matches!(
            text,
            "貼近地面" | "地面すれすれ" | "傾斜構圖" | "傾斜鏡頭" | "斜構圖"
        ) {
            return None;
        }
        if let Some(rule) = self.exact.get(text) {
            return Some(rule);
        }
        let parts = atoms(text, &self.lexicon);
        if parts.is_empty() && (!text.is_ascii() || text.len() < 14) {
            return None;
        }
        let mut query = features(text, &parts);
        normalize(&mut query, &self.postings, self.unseen);
        // Sparse inverted lists: only candidates sharing a feature are visited.
        let mut scores = vec![0.; self.samples.len()];
        let mut hits = Vec::new();
        for (term, q) in query {
            if let Some(list) = self.postings.get(&term) {
                for &(id, w) in &list.weights {
                    if scores[id] == 0. {
                        hits.push(id);
                    }
                    scores[id] += w * q;
                }
            }
        }
        let (mut first, mut second) = (0.0, 0.0);
        let mut winner: Option<&Sample> = None;
        // Compete across different meanings, not aliases of one meaning.
        for id in hits {
            let sample = &self.samples[id];
            let best = if parts.is_empty() {
                scores[id] * sample.lexical_scale
            } else {
                scores[id]
            };
            let same = winner.is_some_and(|w| w.rule == sample.rule);
            if best > first {
                if !same {
                    second = first;
                }
                first = best;
                winner = Some(sample);
            } else if !same && best > second {
                second = best;
            }
        }
        let sample = winner?;
        if first < 0.72 || first - second < 0.18 {
            return None;
        }
        (text == sample.text
            || (!parts.is_empty() && parts == sample.atoms)
            || transposed(text, sample.text))
        .then_some(sample.rule)
    }
}

// A single internal letter swap in a long English word. No insertion,
// deletion, substitution, crossing spaces, or fuzzy matching short CJK text.
fn transposed(a: &str, b: &str) -> bool {
    if !a.is_ascii() || a.len() != b.len() || a.len() < 14 {
        return false;
    }
    let Some(i) = a.bytes().zip(b.bytes()).position(|(x, y)| x != y) else {
        return false;
    };
    let (x, y) = (a.as_bytes(), b.as_bytes());
    i > 0
        && i + 2 < x.len()
        && x[i - 1..=i + 2].iter().all(u8::is_ascii_alphabetic)
        && x[i] == y[i + 1]
        && x[i + 1] == y[i]
        && x[i + 2..] == y[i + 2..]
}

fn protected(s: &str) -> bool {
    // Do not let a scope marker on the other side of punctuation get lost.
    "禁止|排除|無|无|沒有|没有|避免|取消|鎖|锁|固定|維持|维持|保持|勿|なし|ない|ロック|除く|避け|ません|잠금|고정|말고|제외|않|금지|없이"
        .split('|').any(|w| s.contains(w))
        || "左邊的人|右邊的人|左边的人|右边的人|左側人物|右側人物|第一位|第二位|另一位|另一人|第一个人|第二个人|左の人|右の人|一人目|二人目|왼쪽 사람|오른쪽 사람|첫 번째 사람|두 번째 사람|left figure|right figure|first person|second person|the other person|figure 1|figure 2"
            .split('|').any(|p| s.contains(p))
        || s.match_indices(['別','别']).any(|(i,_)| !s[..i].ends_with('分'))
        || s.match_indices('不').any(|(i,_)| !s[i..].starts_with("不同") && !s[i..].starts_with("不相同"))
        || s.split(|c: char| !c.is_alphabetic()).any(|w| matches!(w,
            "no" | "not" | "never" | "without" | "avoid" | "exclude" | "locked"
            | "lock" | "keep" | "dont" | "don" | "못"))
        || s.match_indices('안').any(|(i,_)| {
            let before = &s[..i];
            let after = &s[i + '안'.len_utf8()..];
            let standalone = |ch: char| !ch.is_alphabetic();
            (before.is_empty() || before.ends_with(standalone))
                && (after.is_empty() || after.starts_with(standalone))
                && !before.ends_with("차 ")
        })
}

// A whole clause can still contradict a sibling. Abstain on explicit
// opposing cues; the rule parser owns validation and actor assignment.
fn conflict(input: &str, rule: &str) -> bool {
    let opposite = match rule {
        "面對面" => "背對背|背对背|背靠背|back to back",
        "背對背" => "面對面|面对面|face to face",
        "低機位" | "貼地角度" | "仰拍" => {
            "高機位|高机位|高角度|俯拍|俯視|俯视|平視|平视|鳥瞰|鸟瞰|俯瞰|ハイアングル|하이앵글|하이 앵글|high angle|high camera|overhead shot|top down"
        }
        "高角度" | "鳥瞰" => {
            "低機位|低机位|貼地|低角度|仰拍|仰視|平視|平视|ローアングル|로우 앵글|low angle|low camera|eye level"
        }
        "平視" => "仰拍|俯拍|仰視|俯視|低角度|高角度|低機位|貼地|high angle|low angle",
        "近景" | "大頭照" => {
            "全身|中景|遠景|远景|전신|원경|full body|full-body|long shot|medium shot"
        }
        "遠景" => "近景|特寫|特写|近拍|大頭照|中景|全身|close up|close-up|medium shot|headshot",
        "長焦" => "廣角|广角|wide angle|wide-angle",
        "廣角" => "長焦|长焦|telephoto",
        "腰部以上" => "全身|遠景|大頭照|full body|headshot|long shot",
        "全身" | "中景" => {
            "近景|特寫|特写|近拍|大頭照|遠景|远景|close up|close-up|headshot|long shot"
        }
        "左側留白" => "右側留白|右方留白|右邊留白|space on the right",
        "右側留白" => "左側留白|左方留白|左邊留白|space on the left",
        "荷蘭角" => "水平構圖|鏡頭水平|level horizon",
        "水平構圖" => "荷蘭角|荷兰角|傾斜構圖|dutch angle",
        "暖光" => "冷光|冷色光|cold light|cool light",
        "冷光" => "暖光|暖色光|warm light",
        "左側光" => "右側光|右邊打光|light from the right",
        "右側光" => "左側光|左邊打光|light from the left",
        "逆光" => "順光|正面光|front light",
        "順光" => "逆光|背光|backlight",
        "夜晚" => "白天|晴天|正午|黃昏|daytime|noon|sunset",
        "白天" => "夜晚|夜間|深夜|月光|黃昏|midnight|sunset",
        "黃昏" => "夜晚|夜間|深夜|白天|正午|daytime|noon|midnight",
        "低頭" => "抬頭|仰頭|看著月光|looking up",
        "抬頭" => "低頭|俯首|looking down",
        "從後方拍，車子前座" => {
            "正面拍|從前方拍|从前方拍|正面から|정면에서|from the front"
        }
        "看著月光" => "低頭|低头|俯首|往下看|見下ろす|내려다보|look down|looking down",
        "不同姿勢" => "相同姿勢|相同姿势|同一姿勢|同一姿势|同じポーズ|같은 포즈|same pose",
        "跑步" | "走路" | "漫步" => {
            "坐下|坐著|坐着|躺下|躺著|躺着|站定|靜止|静止|座って|앉아|눕기|sitting|seated|lying down|standing still"
        }
        "坐" | "躺" | "跪" | "蹲" => {
            "走路|行走|散步|漫步|跑步|衝刺|冲刺|奔跑|站立|站著|running|walking|standing"
        }
        "動態視角" => {
            "靜態視角|静态视角|静的な構図|정적인 구도|static composition|static perspective"
        }
        _ => return false,
    };
    opposite.split('|').any(|p| input.contains(p))
}

pub(super) fn expand(s: &str) -> (String, Vec<(String, String)>) {
    static INDEX: OnceLock<Index> = OnceLock::new();
    if s.len() > 8192 {
        return (s.to_owned(), Vec::new());
    }
    let lower = s.to_ascii_lowercase();
    if protected(&lower) {
        return (s.to_owned(), Vec::new());
    }
    let index = INDEX.get_or_init(Index::build);
    let mut output = String::with_capacity(s.len());
    let mut changes = Vec::new();
    let separator = |c: char| "，,。.;；、!！\n\r".contains(c);
    for span in s.split_inclusive(separator) {
        let raw = span.trim_end_matches(separator).trim();
        if !(2..=128).contains(&raw.len()) {
            output.push_str(span);
            continue;
        }
        // Only an explicit pair count is allowed as a prefix to a group
        // action. Copy the original bytes; never infer or translate a count.
        let body = [
            "兩人",
            "两人",
            "兩個人",
            "两个人",
            "二人で",
            "두 사람이 ",
            "두 명이 ",
            "two people ",
        ]
        .iter()
        .find_map(|p| raw.strip_prefix(p))
        .unwrap_or(raw)
        .trim_start();
        let key = body
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_ascii_lowercase();
        let Some(rule) = index.lookup(&key) else {
            output.push_str(span);
            continue;
        };
        if body == rule
            || (body != raw
                && !matches!(rule, "互相攻擊" | "不同姿勢" | "面對面" | "背對背" | "並排"))
        {
            output.push_str(span);
            continue;
        }
        if conflict(&lower, rule) {
            return (s.to_owned(), Vec::new());
        }
        let start = span.len() - span.trim_start().len() + raw.len() - body.len();
        output.push_str(&span[..start]);
        output.push_str(rule);
        output.push_str(&span[start + body.len()..]);
        changes.push((body.to_owned(), rule.to_owned()));
    }
    // Two inferred aliases may conflict even when the original spelling of
    // neither occurs in the opposite-cue table.
    if changes.len() > 1 && changes.iter().any(|(_, rule)| conflict(&output, rule)) {
        return (s.to_owned(), Vec::new());
    }
    (output, changes)
}
