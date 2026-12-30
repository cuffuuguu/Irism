//! Local extensions to the clause retriever. Only compare spans with a
//! matching anchor. Every intervening word must belong to an ordered slot
//! or be an explicitly allowed particle; unrecognized text is never deleted.
use super::{Vector, features, transposed};
use std::{collections::BTreeMap, sync::LazyLock};

const DATA: &str = include_str!("../../../../resources/span-embedding.tsv");
type Text = &'static str;
type Edits = Vec<(String, String)>;

struct Pattern {
    kind: Text,
    rule: Text,
    slots: Vec<Text>,
    example: Text,
    vector: Vector,
}

#[derive(Default)]
struct Lexicon {
    slots: BTreeMap<Text, Vec<Text>>,
    patterns: Vec<Pattern>,
    // First surface character -> templates containing a matching initial slot.
    inverted: BTreeMap<char, Vec<usize>>,
}

fn unit(mut vector: Vector) -> Vector {
    let norm = vector
        .values()
        .map(|w| w * w)
        .sum::<f64>()
        .sqrt()
        .max(f64::EPSILON);
    for w in vector.values_mut() {
        *w /= norm;
    }
    vector
}

impl Lexicon {
    fn add(&mut self, kind: Text, rule: Text, example: Text) {
        if example == rule || example.is_empty() {
            return;
        }
        let slots = if example.contains('@') {
            example.split_ascii_whitespace().collect::<Vec<_>>()
        } else {
            vec![example]
        };
        let id = self.patterns.len();
        let mut initials = Vec::new();
        let mut prototype = String::new();
        for &slot in &slots {
            let variants = self.slots.get(slot);
            assert!(
                !slot.starts_with('@') || variants.is_some(),
                "unknown slot {slot}"
            );
            if prototype.is_empty() {
                for &s in variants.map_or(std::slice::from_ref(&slot), Vec::as_slice) {
                    let ch = s.chars().next().unwrap();
                    if !initials.contains(&ch) {
                        self.inverted.entry(ch).or_default().push(id);
                        initials.push(ch);
                    }
                }
            }
            prototype.push_str(variants.map_or(slot, |a| a[0]));
        }
        let vector = if slots.len() > 1 {
            unit(features(&prototype, &slots))
        } else {
            Vector::new()
        };
        self.patterns.push(Pattern {
            kind,
            rule,
            slots,
            example,
            vector,
        });
    }

    fn build() -> Self {
        let mut index = Self::default();
        for line in DATA
            .lines()
            .filter(|s| !s.starts_with('#') && !s.is_empty())
        {
            let (kind, rest) = line.split_once('\t').expect("span row");
            if kind.starts_with('@') {
                let mut values = rest.split('|').collect::<Vec<_>>();
                values.sort_by_key(|v| std::cmp::Reverse(v.len()));
                index.slots.insert(kind, values);
            } else {
                let (rule, examples) = rest.split_once('\t').expect("span examples");
                for example in examples.split('|') {
                    index.add(kind, rule, example);
                }
            }
        }
        // Reuse only prior prototypes that are also unambiguous inside a
        // larger clause. In particular exclude generic nouns and short verbs.
        for line in super::SHEET.lines() {
            let Some((rule, phrases)) = line.split_once('\t') else {
                continue;
            };
            let kind = match rule {
                "低機位" | "高角度" | "平視" | "仰拍" | "荷蘭角" | "過肩鏡頭" | "全身"
                | "腰部以上" | "大頭照" | "動態視角" | "左側留白" | "右側留白" => {
                    "camera"
                }
                "頂光" | "輪廓光" | "逆光" | "順光" | "左側光" | "右側光" | "暖光" | "冷光" => {
                    "light"
                }
                "單腳站" | "跪" | "靠牆" | "回頭" | "漫步" | "走路" | "伸展" | "抬頭" | "低頭" => {
                    "pose"
                }
                "捧杯" | "讀書" | "撐傘" | "抱臂" | "張開雙臂" | "雙手高舉" | "叉腰" => {
                    "hand"
                }
                _ => continue,
            };
            for p in phrases.split('|') {
                if p.chars().count() >= 4
                    && !p.contains(['一', '二', '三'])
                    && !p.chars().any(char::is_numeric)
                {
                    index.add(kind, rule, p);
                }
            }
        }
        index
    }
}

static INDEX: LazyLock<Lexicon> = LazyLock::new(Lexicon::build);

fn boundary(s: &str, start: usize, end: usize) -> bool {
    fn word(b: u8) -> bool {
        b.is_ascii_alphanumeric() || b == b'_'
    }
    let b = s.as_bytes();
    (start == 0 || !word(b[start]) || !word(b[start - 1]))
        && (end == b.len() || !word(b[end - 1]) || !word(b[end]))
}

fn cosine(a: &Vector, b: &Vector) -> f64 {
    a.iter().filter_map(|(k, w)| b.get(k).map(|v| w * v)).sum()
}

impl Pattern {
    fn hit(&self, text: &str, start: usize) -> Option<(usize, f64)> {
        let rest = &text[start..];
        if self.slots.len() == 1 && !self.example.starts_with('@') {
            let n = self.example.len();
            let candidate = rest.get(..n)?;
            if !boundary(text, start, start + n) {
                return None;
            }
            if candidate == self.example {
                return Some((start + n, 1.));
            }
            // One internal letter swap only. Even close lexical neighbours
            // cannot insert, delete or substitute a direction or negation.
            if !transposed(candidate, self.example) {
                return None;
            }
            let sim = cosine(
                &unit(features(candidate, &[])),
                &unit(features(self.example, &[])),
            );
            return (sim >= 0.73).then_some((start + n, sim));
        }

        let mut tail = rest;
        let mut keep_object = None;
        for (i, slot) in self.slots.iter().enumerate() {
            if i != 0 {
                tail = tail.trim_start_matches([' ', '\t', '　']);
                // Keep modifiers and all actor/count tokens out of slot gaps.
                if let Some(next) = tail
                    .strip_prefix('要')
                    .or_else(|| tail.strip_prefix("可以"))
                {
                    tail = next.trim_start_matches(' ');
                }
                // Use a counted object as evidence for the verb but leave
                // the object and its quantity verbatim in the parser input.
                let units: &[&str] = match *slot {
                    "@page" => &["一本", "一冊", "一册", "一份", "一張", "一张"],
                    "@drink" => &["一杯", "一個", "一个", "一只", "一隻"],
                    _ => &[],
                };
                if let Some(next) = units.iter().find_map(|u| tail.strip_prefix(u)) {
                    keep_object = Some(text.len() - tail.len());
                    tail = next;
                }
            }
            let surface = if let Some(values) = INDEX.slots.get(slot) {
                values.iter().copied().find(|s| tail.starts_with(s))?
            } else {
                *slot
            };
            let pos = text.len() - tail.len();
            if !tail.starts_with(surface) || !boundary(text, pos, pos + surface.len()) {
                return None;
            }
            tail = &tail[surface.len()..];
        }
        let end = text.len() - tail.len();
        if self.slots.len() == 1 {
            return Some((end, 1.));
        }
        let vector = unit(features(&text[start..end], &self.slots));
        let sim = cosine(&self.vector, &vector);
        (sim >= 0.90).then_some((keep_object.unwrap_or(end), sim))
    }
}

#[derive(Clone, Copy)]
struct Hit {
    start: usize,
    end: usize,
    rule: Text,
    confidence: f64,
}

fn contextual(text: &str, start: usize, end: usize, pattern: &Pattern) -> bool {
    let left = &text[..start];
    let right = &text[end..];
    let piece = &text[start..end];
    if piece == pattern.rule || piece.chars().any(char::is_numeric) {
        return false;
    }
    // Never treat part of a colour name, garment, body measurement or noun
    // as a direction. Handle camera clauses separately from a person's gaze.
    if pattern.kind == "light" {
        if piece.starts_with('光')
            && left.ends_with([
                '月', '陽', '阳', '日', '逆', '背', '反', '冷', '暖', '藍', '蓝', '紅', '红',
            ])
        {
            return false;
        }
        if piece.ends_with('光')
            && right.starts_with([
                '源', '澤', '泽', '滑', '頭', '头', '腳', '脚', '感', '亮', '線', '线',
            ])
        {
            return false;
        }
        if right.starts_with(['衣', '裙', '褲', '裤', '布']) {
            return false;
        }
    }
    if pattern.kind == "camera"
        && (right.starts_with(['光', '燈', '灯']) || left.ends_with(['燈', '灯', '光']))
    {
        return false;
    }
    if pattern.kind == "pose" {
        if left.ends_with("鏡頭")
            || left.ends_with("镜头")
            || left.ends_with("相機")
            || left.ends_with("相机")
            || left.ends_with("攝影機")
        {
            return false;
        }
        if pattern.rule == "跑步"
            && ["拔刀", "刀斬", "刀斩", "居合", "抜刀", "draw cut"]
                .iter()
                .any(|k| text.contains(k))
        {
            return false;
        }
    }
    if pattern.kind == "hand" {
        if piece.starts_with('手') && left.ends_with(['左', '右']) {
            return false;
        }
        if right.starts_with(['家', '店', '館', '馆', '展', '盒', '蓋', '盖', '廳', '厅'])
            || right.starts_with("套")
            || right.starts_with("袋")
            || right.starts_with("架")
            || right.starts_with("墊")
            || right.starts_with("垫")
        {
            return false;
        }
    }
    true
}

fn negative(text: &str) -> bool {
    "沒有|没有|禁止|排除|避免|省略|無|无|勿|拒絕|去掉|拿掉|鎖|锁|固定|維持原|维持原|なし|ない|ぬよう|除く|ません|ロック|하지 마|말고|빼고|없|않|잠금|제외|금지"
        .split('|').any(|q| text.contains(q))
        || text.match_indices(['別','别']).any(|(i,_)| !text[..i].ends_with(['揮','挥','分','告','道','特']))
        || text.match_indices('不').any(|(i,_)| !text[i..].starts_with("不同"))
        || text.split(|c: char| !c.is_alphabetic()).any(|word| matches!(word,
            "no" | "never" | "not" | "avoid" | "don" | "dont" | "without" | "exclude" | "excluding" | "remove" | "lock" | "locked" | "keep" | "안" | "못"))
}

// Return a maximum-weight set of non-overlapping substitutions using byte
// offsets into the untouched input. Equal-confidence competing labels abstain.
fn select(text: &str) -> Vec<Hit> {
    let mut best = vec![0.; text.len() + 1];
    let mut pick = vec![None; text.len()];
    for (start, ch) in text.char_indices().rev() {
        best[start] = best[start + ch.len_utf8()];
        let Some(ids) = INDEX.inverted.get(&ch) else {
            continue;
        };
        let mut candidates = Vec::new();
        for &id in ids {
            let p = &INDEX.patterns[id];
            if let Some((end, confidence)) = p.hit(text, start) {
                if contextual(text, start, end, p) {
                    candidates.push(Hit {
                        start,
                        end,
                        rule: p.rule,
                        confidence,
                    });
                }
            }
        }
        for h in &candidates {
            if candidates
                .iter()
                .any(|b| b.end == h.end && h.rule != b.rule && b.confidence + 0.12 >= h.confidence)
            {
                continue;
            }
            let count = text[start..h.end].chars().count() as f64;
            let score = best[h.end] + count * h.confidence - 0.6;
            if score > best[start] {
                best[start] = score;
                pick[start] = Some(*h);
            }
        }
    }
    let mut result = Vec::new();
    let mut pos = 0;
    for (start, _) in text.char_indices() {
        if start < pos {
            continue;
        }
        if let Some(hit) = pick[start] {
            result.push(hit);
            pos = hit.end;
        }
    }
    result
}

pub(in super::super) fn expand_spans(input: &str) -> (String, Edits) {
    if input.len() > 4096 || input.contains('\0') {
        return (input.into(), vec![]);
    }
    let (base, mut changes) = super::expand(input);
    let mut result = String::with_capacity(base.len());
    let lower = base.to_ascii_lowercase();
    let mut offset = 0;
    for clause in lower.split_inclusive([
        '，', ',', '。', '.', '!', '！', '?', '？', ';', '；', '\n', '\r', '、',
    ]) {
        let raw = &base[offset..offset + clause.len()];
        offset += clause.len();
        let mut cursor = 0;
        if !negative(clause) {
            for h in select(clause) {
                result.push_str(&raw[cursor..h.start]);
                result.push_str(h.rule);
                changes.push((raw[h.start..h.end].into(), h.rule.into()));
                cursor = h.end;
            }
        }
        result.push_str(&raw[cursor..]);
    }
    (result, changes)
}

#[cfg(test)]
mod tests {
    use super::super::expand;
    use super::expand_spans;

    #[test]
    fn composition_and_motion_without_crossing_actors() {
        assert_eq!(
            expand_spans("他翻看一本漫畫，她端著一杯熱茶").0,
            "他讀書一本漫畫，她捧杯一杯熱茶"
        );
        let (text, changes) = expand_spans(
            "A君端著茶杯，B君雙臂向兩側展開，主燈從右側照過來。鏡頭要從地板向上拍！#藍鯨",
        );
        assert_eq!(text, "A君捧杯，B君張開雙臂，右側光。貼地仰拍！#藍鯨");
        assert_eq!(changes.len(), 4);
        assert_eq!(changes[2], ("主燈從右側照過來".into(), "右側光".into()));
        assert_eq!(expand_spans(&text), (text, vec![]));
        assert_eq!(expand_spans("主角往前衝雙手往頭上舉").0, "主角跑步雙手高舉");
        assert_eq!(expand_spans("女孩用左手揮別朋友").0, "女孩用左手揮手朋友");
        assert_eq!(
            expand_spans("他把左手放下，右手揮舞").0,
            "他把左手放下，右手揮手"
        );
        assert_eq!(
            expand_spans("甲翻看雜誌，乙環抱一隻不認識的玩偶").0,
            "甲讀書，乙環抱一隻不認識的玩偶"
        );
    }

    #[test]
    fn preserve_unrelated_sources_and_qualifiers() {
        for s in [
            "她從高處往下看自己的腳",
            "月光從左邊照進來",
            "右手捧著茶杯墊",
            "褲子寬鬆，腰身纖細，袖口偏暖黃",
            "淺藍色寬上衣，不畫長袖",
            "3個人站在入口，鏡頭鎖定",
            "天空有點黑，別讓光從後面照過來",
            "鎖定相機角度，不能往前衝",
            "不要雙臂向兩側展開",
            "桌邊只有3盞燈",
            "鏡頭看向第二個人物往下望",
            "頭肩照與半身像",
            "低機位，貼近地面",
            "xxholding onto a muggy",
            "Not moving in, no raised arms",
            "편안한 밤",
            "她抬起右手，鏡頭往前衝",
            "從前座看向後座",
            "刀鞘上的紋樣",
            "他沒有回過頭來",
        ] {
            assert_eq!(expand_spans(s), (s.into(), vec![]), "{s}");
        }
        let s = "別讓他往前衝，燈光從左邊射過來，手上還有幾個? 🤔";
        assert_eq!(expand_spans(s).0, "別讓他往前衝，左側光，手上還有幾個? 🤔");
    }

    #[test]
    fn independent_languages_and_lexical_similarity() {
        assert_eq!(
            expand_spans("배우가 양팔을 양옆으로 펼쳐 봐").0,
            "배우가 張開雙臂 봐"
        );
        assert_eq!(
            expand_spans("子供が両腕を横に広げている").0,
            "子供が張開雙臂いる"
        );
        assert_eq!(
            expand_spans("X holding onto a teacup in the rain").0,
            "X 捧杯 in the rain"
        );
        assert_eq!(
            expand_spans("Use kinetic compositoin in the frame").0,
            "Use 動態視角 in the frame"
        );
        assert_eq!(
            expand_spans("保留活字，主光从左侧照过来").0,
            "保留活字，左側光"
        );
    }

    #[test]
    fn old_changes_are_not_reapplied() {
        for s in [
            "頭肩照",
            "鏡頭壓得很低",
            "各摆不同动作",
            "恬靜的氣氛",
            "機位壓很低，前排座位",
            "兩人相互廝打",
            "a sense of movement",
        ] {
            assert_eq!(expand_spans(s), expand(s), "{s}");
        }
    }

    #[test]
    #[ignore = "optimized standalone timing"]
    fn span_latency() {
        let examples = [
            "把手裡握著水杯的人畫得有點疲倦，光源要從左側灑下來。鏡頭可以從上方朝下拍。",
            "2個練習人物都在畫室，寬鬆的衣服和風吹過的髮梢，A雙手交叉在胸口，B端著熱茶。",
            "I want warm toned light on a girl flipping through a magazine, both feet visible.",
            "別把頭髮塗黑，讓畫面要有速度感；相機從地板朝上拍，運動員往前衝。",
        ];
        let start = std::time::Instant::now();
        std::hint::black_box(expand_spans(examples[0]));
        let init = start.elapsed();
        let start = std::time::Instant::now();
        for _ in 0..1000 {
            for s in examples {
                std::hint::black_box(expand_spans(std::hint::black_box(s)));
            }
        }
        println!(
            "first={init:?}, mean={:?}, patterns={}",
            start.elapsed() / 4000,
            super::INDEX.patterns.len()
        );
    }
}
