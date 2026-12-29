use super::*;

/// Manual export only. No reference to any scene, document or clipboard.
pub fn text_handoff(text: &str, l: Lang) -> String {
    let instruction = l.text(
        "請將下列文字謹慎改寫成一段可供人偶構圖使用的繁體中文。保留人數、左右站位、各人的姿勢與手勢、物件、天氣、鏡頭、光線和所有否定條件。請勿補猜未指定的條件。遇到矛盾請先提出問題。只回覆文字，不附圖稿、檔名、路徑或個資。",
        "以下を人形の構図に使える短い日本語に慎重に言い換えてください。人数、左右の配置、各人の姿勢と手の動き、物体、天気、カメラ、光、すべての否定条件を保ってください。未指定の条件を補わず、矛盾は先に質問してください。文章のみで、画像、ファイル名、パス、個人情報は含めないでください。",
        "Carefully restate the description in concise English for a mannequin composition. Preserve counts, left and right positions, each person's pose and gestures, props, weather, camera, light and all negative constraints. Leave unspecified details open. Ask about conflicts first. Reply with text only. Omit artwork, filenames, paths and personal information."
    );
    format!("{instruction}\n\n{}", text.trim())
}

pub(super) const MOODS: &[(Mood, &str)] = &[
    (
        Mood::Quiet,
        "孤單|孤獨|寂寞|淒涼|寂し|孤独|寂寥|lonely|loneliness|solitude|isolated|lonesome",
    ),
    (
        Mood::Tense,
        "緊張|不安|壓迫|緊迫|緊張感|怖い|張り詰め|tense|tension|anxious|suspenseful|dramatic",
    ),
    (
        Mood::Calm,
        "平靜|安靜|安寧|寧靜|静か|穏やか|calm|peaceful|quiet|serene",
    ),
    (
        Mood::Warm,
        "溫暖|溫馨|暖意|溫柔|温かみ|あたたかい|心温まる|暖かさ|ぬくもり|warmth|cozy|cosy|comforting|yet warm|but warm|warm atmosphere",
    ),
];

/// Hand-written prototypes. Character bigram coverage recognizes small
/// variations without treating generic words as geometric constraints.
const PROTOTYPES: &[(Mood, &str)] = &[
    (
        Mood::Quiet,
        "彷彿被世界遺忘|被世界遺忘的角落|只剩自己的影子|空蕩蕩的街道|沒有人陪伴|世界に取り残された|誰もいない街|自分の影だけ|left behind by the world|forgotten by the world|only my shadow|empty silent streets",
    ),
    (
        Mood::Tense,
        "讓人喘不過氣|令人窒息|暴風雨前的沉默|一觸即發|心跳加速|息が詰まる|息をのむ|嵐の前の静けさ|息苦しい|holding my breath|on the edge of my seat|something is about to happen|heart racing",
    ),
    (
        Mood::Calm,
        "時間彷彿靜止|時間像是停住了|歲月靜好|放慢腳步|時が止まったよう|時間が止まった|ほっと一息|time stands still|time has stopped|a moment of stillness|a moment of peace",
    ),
    (
        Mood::Warm,
        "像回到家一樣|讓人安心的感覺|心裡暖洋洋|像被擁抱|帰ってきたような|包まれるような安心感|feels like home|like a warm embrace|a sense of belonging",
    ),
];

pub(super) fn classify(t: &Words) -> (Vec<Mood>, bool, String) {
    // Strip exact metaphors before geometric interpretation. 心跳加速
    // describes tension, not a jump. Keep byte offsets for other terms.
    let mut literal = t.plain.clone();
    let compact: String = t.chars().filter(|c| !c.is_whitespace()).collect();
    let mut moods = terms(t, MOODS);
    let mut estimated = false;
    for &(mood, phrases) in PROTOTYPES {
        for phrase_text in phrases.split('|') {
            if phrase(t, phrase_text).is_some() {
                literal = literal.replace(phrase_text, &" ".repeat(phrase_text.len()));
                if !moods.contains(&mood) {
                    moods.push(mood)
                }
                estimated = true;
                continue;
            }
            if moods.contains(&mood) {
                continue;
            }
            let chars: Vec<_> = phrase_text.chars().filter(|c| !c.is_whitespace()).collect();
            if chars.len() < 6 {
                continue;
            }
            let overlap = chars
                .windows(2)
                .filter(|pair| compact.contains(&pair.iter().collect::<String>()))
                .count();
            if overlap * 4 >= (chars.len() - 1) * 3 {
                moods.push(mood);
                estimated = true;
            }
        }
    }
    (moods, estimated, literal)
}
