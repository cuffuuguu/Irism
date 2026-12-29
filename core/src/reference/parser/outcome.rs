//! Public interpretation results, errors and localized scene summaries.
use super::{ActionSense, Environment, Gesture3, Lang, Scene, explore};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompositionIssue {
    Empty,
    Length,
    Unknown,
    Count,
    Capacity,
    Pose,
    Gesture,
    Garment,
    Physique,
    Appearance,
    Weather,
    Time,
    Camera,
    Lighting,
}
impl CompositionIssue {
    pub fn message(self, l: Lang) -> &'static str {
        use CompositionIssue::*;
        match self{
            Appearance=>l.text("同一人偶的模型風格或五官設定互相衝突。","同じ人形のスタイルまたは顔の指定が矛盾しています。","Conflicting model or face settings for one figure."),
            Physique=>l.text("體態條件互相衝突。請分別指定每位人偶的身高與體型。","体格の指定が矛盾しています。人形ごとに身長と体型を指定してください。","Conflicting body proportions. Specify height and build for each figure."),
            Garment=>l.text("同一人偶只能使用一套衣型。請確認袖長、裙長和布料條件。","人形ごとに衣装は一つです。袖丈、スカート丈、布の指定を確認してください。","Choose one outfit per figure and check sleeve, skirt and fabric settings."),
            Empty=>l.text("請輸入人物、物件或取景條件。","人物、物体、構図の条件を入力してください。","Enter a figure, object or framing condition."),
            Length=>l.text("描述過長，請縮短後再試。","説明が長すぎます。短くしてください。","Shorten the description and try again."),
            Unknown=>l.text("無法辨認條件。先試「坐著等車」或「跑步回頭」，再拖曳關節微調。","条件を認識できません。「座って待つ」「走って振り返る」から始め、関節を調整してください。","No conditions recognized. Start with “sitting and waiting” or “running and looking back”, then adjust the joints."),
            Count=>l.text("人物數量互相衝突，請指定一個總人數。","人数が矛盾しています。合計人数を一つ指定してください。","The figure counts conflict. Specify one total."),
            Capacity=>l.text("一個場景最多能放六個人偶，請調整人數。","1 シーンにつき人形は 6 体までです。人数を変更してください。","A scene supports up to six mannequins. Revise the count."),
            Pose=>l.text("同一人不能同時採用多個姿勢。請保留一個姿勢，或明確指定多人。","同じ人が複数の姿勢を取れません。姿勢を一つ選ぶか人数を指定してください。","These poses cannot share one figure. Choose one pose or specify more figures."),
            Gesture=>l.text("手勢互相衝突。請保留一個動作，或明確指定多人。","手の動作が重なります。動作を一つ選ぶか人数を指定してください。","The gestures use the same hands. Keep one or specify more figures."),
            Weather=>l.text("同時指定了下雨和無雨，請選擇一種天氣。","雨と雨なしが両方指定されています。天気を選んでください。","Rain and dry weather conflict. Choose one."),
            Time=>l.text("光照時段互相衝突。請選擇白天、夕陽或夜晚。","時間帯が矛盾しています。昼、夕方、夜から選んでください。","The times of day conflict. Choose daylight, dusk or night."),
            Camera=>l.text("構圖鏡頭有衝突，請只指定一個方向、高度和遠近。","カメラ条件が矛盾しています。方向、高さ、距離を一つずつ指定してください。","The framing conflicts. Choose one direction, height and shot size."),
            Lighting=>l.text("主光源方向互相衝突。請保留一個方向。","主光源の方向が矛盾しています。一方向だけ指定してください。","Conflicting key lights. Choose one direction."),
        }
    }
}
impl Environment {
    pub const ALL: [Self; 6] = [
        Self::Studio,
        Self::Sun,
        Self::Sunset,
        Self::Night,
        Self::Overcast,
        Self::Forest,
    ];
    pub fn name(self, l: Lang) -> &'static str {
        use Environment::*;
        match self {
            Studio => l.text("攝影棚", "スタジオ", "Studio"),
            Sun => l.text("日光", "日光", "Daylight"),
            Sunset => l.text("夕照", "夕焼け", "Sunset"),
            Night => l.text("夜晚", "夜", "Night"),
            Overcast => l.text("陰天", "曇り", "Overcast"),
            Forest => l.text("林蔭", "木陰", "Forest"),
        }
    }
}

/// Natural-language scene studies. Explicit dimensions override the three
/// layout recipes independently. Fully specified recipes collapse to one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    Quiet,
    Tense,
    Calm,
    Warm,
}
#[derive(Clone, Debug)]
pub struct Interpretation {
    pub scenes: Vec<Scene>,
    pub unsupported: Vec<String>,
    pub exclusions: Vec<String>,
    pub moods: Vec<Mood>,
    pub free_direction: bool,
    pub free_elevation: bool,
    pub free_distance: bool,
    pub free_roll: bool,
    /// High-confidence vocabulary matches are disclosed apart from exact terms.
    pub inferred: Vec<(String, String)>,
    pub meanings: Vec<ActionSense>,
    pub(super) plan: explore::Plan,
    pub free_light: bool,
    pub free_warmth: bool,
    pub default_pose: bool,
    pub default_count: bool,
    pub waiting: bool,
    pub uncertain: bool,
    pub estimated_mood: bool,
    pub generic_actor: bool,
    pub leaning_wall: bool,
    pub looking_back: bool,
    pub knocking: bool,
}
impl Interpretation {
    pub fn freedom(&self, l: Lang) -> String {
        let mut fields = vec![];
        if self.free_direction {
            fields.push(l.text("鏡頭方向", "方向", "direction"))
        }
        if self.free_elevation {
            fields.push(l.text("視線高度", "高さ", "height"))
        }
        if self.free_distance {
            fields.push(l.text("遠近", "距離", "distance"))
        }
        if self.free_light {
            fields.push(l.text("主光方向", "主光の方向", "key light"))
        }
        if self.free_warmth {
            fields.push(l.text("色溫", "色温度", "warmth"))
        }
        if fields.is_empty() {
            l.text(
                "取景與主光均已指定",
                "構図と光は指定済み",
                "Framing and light specified",
            )
            .into()
        } else {
            fields.join(" · ")
        }
    }
    pub fn notes(&self, l: Lang) -> String {
        let mut notes = Vec::<String>::new();
        if self.default_count {
            notes.push(
                l.text(
                    "未指定人數，暫放一人。",
                    "人数未指定のため 1 体で仮置きします。",
                    "No count specified. Showing one figure.",
                )
                .into(),
            )
        }
        if self.default_pose {
            notes.push(format!(
                "{} · {}",
                l.text("暫用姿勢", "仮の姿勢", "Suggested pose"),
                self.scenes[0].figures[0].pose.name(l)
            ))
        }
        if self.knocking {
            notes.push(l.text("用曲肘伸手示意敲門前的停頓。未建門或握拳，請微調手腕。","ノック前のためらいを曲げた腕で示します。ドアや握り拳はありません。手首を調整してください。","A bent arm suggests pausing before a knock. No door or closed fist is modeled. Adjust the wrist.").into())
        }
        if self.leaning_wall {
            notes.push(
                l.text(
                    "以單腿承重靠近牆面，請微調背部接觸位置。",
                    "片足に重心を置いた壁際の仮姿勢です。背中の位置を調整してください。",
                    "Weight on one leg suggests leaning against a wall. Adjust back contact.",
                )
                .into(),
            )
        }
        if self.looking_back {
            notes.push(
                l.text(
                    "回頭先用側轉視線示意，左右方向可以微調。",
                    "横を向いた視線で振り返りを示します。向きを調整できます。",
                    "A sideways gaze suggests looking back. Adjust the turn as needed.",
                )
                .into(),
            )
        }
        if self.uncertain {
            notes.push(
                l.text(
                    "人物分配或條件不明確，請核對預覽。",
                    "人物の割り当てや条件が曖昧です。プレビューを確認してください。",
                    "Some assignments or conditions are uncertain. Check the preview.",
                )
                .into(),
            )
        }
        if self.estimated_mood {
            notes.push(
                l.text(
                    "情緒由相似短句推測，請核對。",
                    "類似表現から雰囲気を推定しました。",
                    "Mood inferred from similar phrases. Please verify.",
                )
                .into(),
            )
        }
        for sense in &self.meanings {
            notes.push(format!("{}  →  {}", sense.phrase, sense.motion.name(l)));
        }
        for (from, to) in &self.inferred {
            notes.push(format!("{}  →  {}", from, to));
        }
        if self.generic_actor {
            notes.push(
                l.text(
                    "人偶採用可調整的比例，臉部細節可在「捏臉」裡手動修改。",
                    "体型と顔の比率は手動で調整できます。",
                    "Body and face proportions can be adjusted manually.",
                )
                .into(),
            )
        }
        if self.waiting {
            notes.push(
                l.text(
                    "等車用人偶視線示意，未加入車輛。",
                    "待つ様子を視線で表します。車両は含みません。",
                    "A turned gaze suggests waiting. No vehicle is modeled.",
                )
                .into(),
            )
        }
        for mood in &self.moods {
            notes.push(
                match mood {
                    Mood::Warm => l.text(
                        "溫暖感可試暖色主光。",
                        "温もりには暖色の主光を試せます。",
                        "Try a warm key light for warmth.",
                    ),
                    Mood::Quiet => l.text(
                        "孤單感可試拉遠鏡頭，留出空景。",
                        "孤独感には引きの構図と余白を試せます。",
                        "For solitude, try a wide shot with open space.",
                    ),
                    Mood::Tense => l.text(
                        "緊張感可試低角度與逆光。",
                        "緊張感には低い視点や逆光を試せます。",
                        "For tension, try a low angle and backlight.",
                    ),
                    Mood::Calm => l.text(
                        "平靜感可試平視與柔和的環境光。",
                        "穏やかさには目線の高さと柔らかな環境光を試せます。",
                        "For stillness, try eye level and soft fill.",
                    ),
                }
                .into(),
            )
        }
        notes.join(" ")
    }
}

impl Scene {
    pub fn framing(&self, l: Lang) -> String {
        let c = self.camera;
        let yaw = c.yaw.rem_euclid(360.).min((-c.yaw).rem_euclid(360.));
        let side = if yaw < 18. {
            l.text("正面", "正面", "Front")
        } else if yaw < 69. {
            l.text("斜前方", "斜め前", "Three-quarter")
        } else if yaw < 112. {
            l.text("側面", "横", "Side")
        } else {
            l.text("背面", "後ろ", "Rear")
        };
        let height = if c.pitch > 9. {
            l.text("俯視", "俯瞰", "High")
        } else if c.pitch < -7. {
            l.text("仰視", "あおり", "Low")
        } else {
            l.text("平視", "目線", "Level")
        };
        format!("{height} · {side} · {:.1} m", c.distance)
    }
    pub fn brief(&self, l: Lang) -> String {
        let mut s = vec![
            format!("{} {}", self.figures.len(), l.text("人", "人", "fig.")),
            self.environment.name(l).to_string(),
        ];
        if self.rain {
            s.push(l.text("雨", "雨", "Rain").into())
        }
        for f in &self.figures {
            for v in [f.pose.name(l), f.gesture.name(l)] {
                if v != Gesture3::Relax.name(l) && !s.iter().any(|c| c == v) {
                    s.push(v.into())
                }
            }
        }
        for p in &self.props {
            let v = p.kind.name(l);
            if !s.iter().any(|c| c == v) {
                s.push(v.into())
            }
        }
        s.join(" · ")
    }
}
