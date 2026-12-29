//! Explicit model and face choices belong to one actor, independently of
//! measurements. An absent choice must not reset an existing model on edit.
use super::*;

// Run these through the same particle-aware tokenizer as the other Korean
// vocabulary. Longer phrases such as 실사 비율 precede their shorter forms.
pub(super) const KOREAN: &[(&str, &str)] = &[
    (
        "真人比例",
        "애니 말고|애니풍 말고|만화풍 말고|애니 스타일 제외",
    ),
    ("二次元風格", "실사 말고|실사풍 말고|실사 제외|2d 스타일"),
    (
        "真人比例",
        "실사 비율|실사 체형|실사 모델|실사풍|실사 스타일|실사|사실적인|현실적인 비율|현실적인|리얼 스타일|리얼한|자연스러운 비율",
    ),
    (
        "二次元風格",
        "애니메이션 스타일|애니메이션풍|애니메이션|애니 스타일|애니풍|애니|만화 스타일|만화풍|만화체|이차원 스타일|2D 스타일",
    ),
    (
        "簡化五官",
        "단순한 얼굴|단순 얼굴|간략한 얼굴|얼굴 단순화|단순한 이목구비|얼굴을 단순하게|간단한 얼굴",
    ),
    (
        "完整五官",
        "자세한 얼굴|세밀한 얼굴|일반 얼굴|기본 얼굴|뚜렷한 이목구비|얼굴 단순화 해제",
    ),
    ("模型風格", "모델 스타일|모델 유형|모델 종류"),
    ("五官", "이목구비|얼굴"),
];

const STYLES: &[(ModelStyle, &str)] = &[
    (
        ModelStyle::Natural,
        "真人比例|真人模型|真人風格|真人风格|真人|寫實比例|写实比例|寫實風格|写实风格|寫實|写实|現實比例|现实比例|真實比例|真实比例|実写風|実写|写実的|写実風|リアルな体型|リアル風|リアル|realistic proportions|realistic model|realistic style|realistic|natural proportions|natural model|natural style|lifelike|real-life proportions",
    ),
    (
        ModelStyle::Anime,
        "二次元風格|二次元风格|二次元模型|二次元比例|二次元|動漫風格|动漫风格|動漫風|动漫风|動漫|动漫|漫畫風|漫画风|動畫風|动画风|アニメ調|アニメ風|アニメ|マンガ風|漫画風|anime style|anime-style|anime proportions|anime model|anime|manga-style|manga style|manga",
    ),
];
const FACES: &[(bool, &str)] = &[
    (
        true,
        "簡化五官|简化五官|簡化臉部|简化脸部|簡化臉|简化脸|簡易臉|简易脸|簡易五官|简易五官|簡略化した顔|シンプルな顔|簡易顔|顔を簡略化|simple face|simplified face|simple facial features|simplified features",
    ),
    (
        false,
        "完整五官|詳細五官|详细五官|標準五官|标准五官|正常五官|完整臉部|完整脸部|通常の顔|標準の顔|細かい顔|detailed face|normal face|full face details|detailed features",
    ),
];

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Appearance {
    pub style: Option<ModelStyle>,
    pub simple_face: Option<bool>,
}
impl Appearance {
    pub fn parse(t: &Words) -> Result<Self, CompositionIssue> {
        let mut result = Self {
            style: choice(t, STYLES, [ModelStyle::Natural, ModelStyle::Anime])?,
            simple_face: choice(t, FACES, [true, false])?,
        };
        if result.style.is_none()
            && (t.trim() == "natural"
                || phrase(
                    t,
                    "to natural|natural figure|natural mannequin|natural body",
                )
                .is_some())
            && !t.contains("natural light")
        {
            phrase(t, "natural");
            result.style = Some(ModelStyle::Natural);
        }
        if result != Self::default() {
            phrase(
                t,
                "比例|模型|風格|风格|樣式|风|スタイル|モデル|style|model|proportions",
            );
        }
        Ok(result)
    }
    pub fn apply(self, f: &mut Figure) {
        if let Some(style) = self.style {
            f.style = style;
        }
        if let Some(simple) = self.simple_face {
            f.simple_face = simple;
        }
    }
}

fn choice<T: Copy + PartialEq>(
    t: &Words,
    aliases: &[(T, &str)],
    choices: [T; 2],
) -> Result<Option<T>, CompositionIssue> {
    if terms(t, aliases).is_empty() {
        return Ok(None);
    }
    let mut text = t.plain.clone();
    let mut excluded = Vec::new();
    let banned = bans(&mut text, aliases, &mut excluded);
    for phrase_text in excluded {
        phrase(t, &phrase_text);
    }
    allowed(
        one(&Words::new(text), aliases, CompositionIssue::Appearance)?,
        &banned,
        &choices,
        CompositionIssue::Appearance,
    )
}

pub(super) fn preserve_style(t: &Words) -> bool {
    phrase(
        t,
        "模型風格|模型风格|風格|风格|樣式|样式|モデル|スタイル|style",
    )
    .is_some()
        || !terms(t, STYLES).is_empty()
}
pub(super) fn preserve_face(t: &Words) -> bool {
    phrase(t, "五官|臉部|脸部|顔|face|facial features").is_some() || !terms(t, FACES).is_empty()
}
