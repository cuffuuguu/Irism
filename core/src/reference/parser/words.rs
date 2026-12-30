//! Token boundaries, source spans, unmatched text and head counts.
use super::CompositionIssue;

/// Small offline vocabulary. Word boundaries apply to Latin terms so that
/// "plane" does not match "planet" or "man" a substring of "woman".
pub(super) struct Words {
    pub(super) plain: String,
    pub(super) marked: std::cell::RefCell<Vec<bool>>,
}
impl std::ops::Deref for Words {
    type Target = str;
    fn deref(&self) -> &str {
        &self.plain
    }
}
impl Words {
    pub(super) fn new(plain: String) -> Self {
        Self {
            marked: std::cell::RefCell::new(vec![false; plain.len()]),
            plain,
        }
    }
    pub(super) fn note(&self, i: usize, n: usize) {
        self.marked.borrow_mut()[i..i + n].fill(true)
    }
    pub(super) fn remaining(&self) -> Vec<String> {
        // Skip connective words only in the unclaimed spans, never in the
        // middle of a matched phrase or a Latin word.
        let ignored = "的|在|上|了|著|著|一杯|但|卻|的那位|ながら|けれど|けど|しかし|だが|を待ち|うつむいて|yet|but|she|he|her|his|with her|cradling|feeling|feels|a cup of|of|裡|下|等|和|與|請|幫我|畫出|想畫|畫|一幅|一張|一名|一個|另一|正|正好|還有|使用|的時候|以|有|於|個|兩位|一起|人|が|の|を|は|で|に|と|も|て|いる|ます|両手で|持つ|持って|待って|まで|して|した|な|です|する|もう|それぞれ|the|a|an|on|at|by|one|another|other|the other|in|from|for|to|are|is|and|with|while|their|her|his|both|of|please|show|me|draw|i|want|it|or|as|s|someone|person|figure|mannequin|holding|holds|waiting|waits";
        phrase(self, ignored);
        let marked = self.marked.borrow();
        let mut txt = String::new();
        for (i, ch) in self.char_indices() {
            if marked[i] || !ch.is_alphanumeric() {
                txt.push(' ')
            } else {
                txt.push(ch)
            }
        }
        txt.split_whitespace().map(str::to_owned).collect()
    }
}
pub(super) fn boundary(text: &str, i: usize, term: &str) -> bool {
    let end = i + term.len();
    (!term.as_bytes()[0].is_ascii_alphanumeric()
        || i == 0
        || !text.as_bytes()[i - 1].is_ascii_alphanumeric())
        && (!term.as_bytes()[term.len() - 1].is_ascii_alphanumeric()
            || end == text.len()
            || !text.as_bytes()[end].is_ascii_alphanumeric())
}
pub(super) fn phrase(text: &Words, terms: &str) -> Option<usize> {
    let mut hit = None;
    for term in terms.split('|') {
        for (i, _) in text.match_indices(term) {
            if boundary(text, i, term) {
                text.note(i, term.len());
                hit = Some(hit.map_or(i, |n: usize| n.min(i)));
            }
        }
    }
    hit
}
pub(super) fn terms<T: Copy>(text: &Words, pairs: &[(T, &str)]) -> Vec<T> {
    let mut hits: Vec<_> = pairs
        .iter()
        .filter_map(|&(value, keys)| Some((phrase(text, keys)?, value)))
        .collect();
    hits.sort_by_key(|(i, _)| *i);
    hits.into_iter().map(|(_, value)| value).collect()
}
pub(super) fn one<T: Copy>(
    text: &Words,
    pairs: &[(T, &str)],
    issue: CompositionIssue,
) -> Result<Option<T>, CompositionIssue> {
    let v = terms(text, pairs);
    if v.len() > 1 {
        return Err(issue);
    }
    Ok(v.first().copied())
}
pub(super) fn people(t: &Words) -> Result<Option<usize>, CompositionIssue> {
    let mut found = Vec::new();
    if phrase(t,"空無一人|無人|沒有人|不要人|人はいない|人なし|人物なし|no people|no person|nobody|empty scene").is_some(){found.push(0)}
    let nums = [
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
        "eleven", "twelve",
    ];
    let digits = [
        "零", "一", "二", "三", "四", "五", "六", "七", "八", "九", "十", "十一", "十二",
    ];
    let many = [
        "people",
        "persons",
        "figures",
        "mannequins",
        "men",
        "women",
        "adults",
        "friends",
        "characters",
        "others",
        "dancers",
        "skaters",
        "teammates",
        "performers",
        "runners",
        "travelers",
        "passengers",
        "girls",
        "boys",
        "students",
    ];
    let single = [
        "person",
        "figure",
        "mannequin",
        "man",
        "woman",
        "adult",
        "character",
        "dancer",
        "girl",
        "boy",
        "student",
    ];
    for (i, word) in nums.into_iter().enumerate() {
        let en = if i == 1 { &single[..] } else { &many[..] };
        for unit in en {
            if phrase(t, &format!("{word} {unit}|{i} {unit}")).is_some() {
                found.push(i);
                break;
            }
        }
        for unit in [
            "人",
            "個人",
            "位",
            "名",
            "個角色",
            "个角色",
            "個朋友",
            "个朋友",
            "個夥伴",
            "个伙伴",
            "個隊友",
            "个队友",
            "個小孩",
            "个小孩",
            "個主角",
            "个主角",
            "個舞者",
            "个舞者",
            "個旅客",
            "个旅客",
            "個學生",
            "個同學",
            "个学生",
            "个同学",
            "名角色",
            "個男",
            "個女",
            "体の人形",
            "個人偶",
        ] {
            if [digits[i].to_owned(), i.to_string()].iter().any(|s| {
                t.match_indices(&format!("{s}{unit}")).any(|(k, _)| {
                    let before = t[..k].chars().next_back();
                    let ok = before.is_none_or(|v| {
                        !v.is_ascii_digit() && !"零一二三四五六七八九十".contains(v)
                    });
                    if ok {
                        t.note(k, s.len() + unit.len())
                    }
                    ok
                })
            }) {
                found.push(i);
                break;
            }
        }
    }
    for word in t.split_whitespace().collect::<Vec<_>>().windows(2) {
        if word[0].parse::<u32>().is_ok_and(|x| x > 6)
            && many.contains(&word[1].trim_end_matches(|c: char| !c.is_ascii_alphabetic()))
        {
            found.push(7)
        }
    }
    if t.split(|c: char| !c.is_ascii_digit()).any(|n| {
        n.parse::<u32>().is_ok_and(|i| i > 6)
            && ["人", "個人", "名", "位"]
                .iter()
                .any(|s| t.contains(&format!("{n}{s}")))
    }) {
        found.push(7)
    }
    if phrase(
        t,
        "兩人|兩個人|兩位|兩名|兩個角色|两个角色|兩個朋友|两个朋友|兩個夥伴|两个伙伴|兩個隊友|两个队友|兩個主角|两个主角|兩個舞者|两个舞者|兩個學生|兩個同學|两个学生|两个同学|雙人|ふたり|二人組|couple|pair of people|duo",
    )
    .is_some()
    {
        found.push(2)
    }
    if phrase(
        t,
        "獨自|一人きり|ひとり|alone|single person|a single figure|by herself|by himself",
    )
    .is_some()
    {
        found.push(1)
    }
    if found.iter().any(|&i| i > 6) {
        return Err(CompositionIssue::Capacity);
    }
    if phrase(t,"另一人|另一個人|另一位|もう一人|the other|another person|another figure|one sits and one|one sitting and one|one standing and one").is_some(){
        found.retain(|&n|n!=1);
        found.push(2);
    }
    found.sort();
    found.dedup();
    if found.len() > 1 {
        return Err(CompositionIssue::Count);
    }
    Ok(found.first().copied())
}
