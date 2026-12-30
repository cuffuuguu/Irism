use super::*;

fn five(l: Lang, s: [&'static str; 5]) -> &'static str {
    s[match l {
        Lang::Zh => 0,
        Lang::ZhHans => 1,
        Lang::Ja => 2,
        Lang::En => 3,
        Lang::Ko => 4,
    }]
}

macro_rules! choices {
    (@title $l:expr,$zh:literal,$ja:literal,$en:literal) => { $l.text($zh,$ja,$en) };
    (@title $l:expr,$zh:literal,$ja:literal,$en:literal,$cn:literal,$ko:literal) => {
        five($l,[$zh,$cn,$ja,$en,$ko])
    };
    ($name:ident { $($item:ident => ($($title:literal),+)),+ $(,)? }) => {
        #[derive(Clone,Copy,Debug,PartialEq,Eq)]
        pub enum $name { $($item),+ }
        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$item),+];
            pub fn title(self,l:Lang) -> &'static str {
                match self { $(Self::$item => choices!(@title l,$($title),+)),+ }
            }
        }
    }
}
choices!(Stage {
    Auto=>("自動","自動","Auto"),
    Sketch=>("草稿","ラフ","Sketch"),
    Block=>("鋪色","下塗り","Block in"),
    Model=>("塑造","立体感","Model"),
    Detail=>("細化","仕上げ","Detail"),
});
choices!(Material {
    Auto=>("自動","自動","Auto"),
    General=>("一般","一般","General"),
    Hair=>("毛髮","髪・毛","Hair"),
    Mist=>("霧氣","霧","Mist"),
    Metal=>("金屬","金属","Metal"),
    Fabric=>("布料","布","Cloth"),
    Skin=>("肌膚","肌","Skin"),
    Foliage=>("枝葉","木の葉","Leaves"),
    LineArt=>("線稿","線画","Line art","线稿","선화"),
});
choices!(Edge {
    Auto=>("自動","自動","Auto"),
    Soft=>("柔化邊緣","縁を柔らかく","Soften"),
    Crisp=>("保留硬邊","縁を残す","Keep sharp"),
});
choices!(Effect {
    Unspecified=>("未指定","指定なし","Open"),
    Volume=>("蓬鬆","ふんわり","Volume"),
    Soft=>("柔和","柔らかい","Soft"),
    Sharp=>("銳利","くっきり","Sharp"),
    Texture=>("肌理","質感","Texture"),
    Glint=>("光澤","光沢","Glints"),
    Tint=>("藏色","色味","Glaze"),
    Gesture=>("飄動","流れ","Flow"),
});

pub struct Request {
    pub phrase: String,
    pub stage: Stage,
    pub material: Material,
    pub edge: Edge,
}
impl Default for Request {
    fn default() -> Self {
        Self {
            phrase: String::new(),
            stage: Stage::Auto,
            material: Material::Auto,
            edge: Edge::Auto,
        }
    }
}
// A bounded window keeps the scope local to the current clause. Negation
// can precede a request in Chinese/English or follow it in Japanese/Korean.
fn rejected(before: &str, after: &str) -> bool {
    let stop = |c: char| {
        matches!(
            c,
            ',' | '，' | '。' | '、' | '.' | '!' | '?' | '！' | '？' | ';' | '；' | '\n'
        )
    };
    let mut left = before[before.ceil_char_boundary(before.len().saturating_sub(45))..]
        .rsplit(stop)
        .next()
        .unwrap_or_default()
        .trim_end();
    for join in [
        "但",
        "而是",
        "改成",
        "只要",
        " but ",
        " instead ",
        "だけど",
        "けど",
        "말고",
        "대신",
    ] {
        if let Some((_, tail)) = left.rsplit_once(join) {
            left = tail;
        }
    }
    let right = after[..after.floor_char_boundary(36.min(after.len()))]
        .split(stop)
        .next()
        .unwrap_or_default()
        .trim_start();
    // "not fluffy enough" expresses a need for MORE volume.
    if left.ends_with("not") && (right.starts_with("enough") || right.starts_with("y enough")) {
        return false;
    }
    [
        "不要",
        "不用",
        "別用",
        "别用",
        "不想",
        "避免",
        "不要用",
        "不需要",
        "不希望",
        "不能",
        "不是",
        "不做",
        "不加",
        "不必",
        "不畫",
        "不画",
        "不使用",
        "不打算",
        "不要再",
        "不該",
        "不该",
    ]
    .iter()
    .any(|word| left.contains(word))
        || left.split_whitespace().rev().take(3).any(|v| {
            matches!(
                v,
                "not" | "no" | "don't" | "don’t" | "avoid" | "without" | "skip" | "never"
            )
        })
        || [
            "さない",
            "さず",
            "しない",
            "しなく",
            "したくない",
            "は不要",
            "はいらない",
            "は使わ",
            "を使わ",
            "ではなく",
            "じゃなく",
            "にせず",
            "にしない",
            "くない",
            "なし",
            "게 하지",
            "지 말",
            "지 않",
            "지마",
            "하지 말",
            "하지 않",
            "하지마",
            "말고",
            "는 빼",
            "은 빼",
            "은 싫",
            "를 쓰지",
            "를 사용하지",
            "없이",
        ]
        .iter()
        .any(|word| right.starts_with(word))
}

struct Terms(String);
impl Terms {
    fn new(phrase: &str) -> Self {
        let expanded = crate::knowledge::expand("brush", phrase);
        // Keep the original intent when a dictionary maps a material phrase
        // to a technique (e.g. fluffy fur -> fur + texture).
        Self(if expanded == phrase {
            expanded.to_lowercase()
        } else {
            format!("{phrase}。{expanded}").to_lowercase()
        })
    }
    fn mentions(&self, words: &[&str], negative: bool) -> bool {
        words.iter().any(|s| {
            self.0.match_indices(s).any(|(i, _)| {
                let before = &self.0[..i];
                let after = &self.0[i + s.len()..];
                (!s.is_ascii()
                    || !before
                        .as_bytes()
                        .last()
                        .is_some_and(u8::is_ascii_alphabetic))
                    && rejected(before, after) == negative
            })
        })
    }
}

impl Request {
    /// Small multilingual vocabulary. Unknown phrases do not masquerade as
    /// visual recognition. Stage, material and edge always remain editable.
    fn parse(&self, words: &Terms) -> (Effect, Material, Stage) {
        // Match English stems only at the start of words. In particular,
        // "surface" should not imply skin via the substring "face".
        let has = |v: &[&str]| words.mentions(v, false);
        let lines = has(&[
            "線稿",
            "线稿",
            "鉛筆線",
            "铅笔线",
            "清線",
            "清线",
            "勾線",
            "勾线",
            "描線",
            "描线",
            "描邊",
            "描边",
            "清稿",
            "修線",
            "修线",
            "線画",
            "ペン入れ",
            "線を整",
            "線をきれい",
            "線を綺麗",
            "선화",
            "선 정리",
            "선을 정리",
            "펜선",
            "line art",
            "lineart",
            "line work",
            "linework",
            "pencil lines",
            "clean lines",
            "inking",
            "retrace",
        ]);
        let scan = has(&[
            "掃描",
            "扫描",
            "スキャン",
            "스캔",
            "scanned",
            "my scan",
            "a scan",
        ]);
        let clean = has(&[
            "乾淨",
            "干净",
            "雜線",
            "杂线",
            "描一遍",
            "整理",
            "清理",
            "重描",
            "清書",
            "なぞ",
            "깔끔",
            "정리",
            "clean up",
            "cleaner",
            "cleanup",
            "inking",
            "ink over",
            "tidy",
        ]);
        let cleanup = self.material == Material::LineArt
            || (self.material == Material::Auto
                && (lines || (scan && clean))
                && !has(&[
                    "線稿下",
                    "线稿下",
                    "線画の下",
                    "선화 아래",
                    "under the line",
                    "under my line",
                ]));
        let stage = if self.stage != Stage::Auto {
            self.stage
        } else if cleanup
            || has(&[
                "細化",
                "細節",
                "细化",
                "细节",
                "세부",
                "디테일",
                "마무리",
                "정교",
                "精修",
                "收尾",
                "仕上げ",
                "描き込み",
                "detail",
                "finishing",
                "final pass",
            ])
        {
            Stage::Detail
        } else if has(&[
            "草稿",
            "草圖",
            "草图",
            "스케치",
            "밑그림",
            "러프",
            "초안",
            "起稿",
            "ラフ",
            "下描",
            "sketch",
            "rough draft",
        ]) {
            Stage::Sketch
        } else if has(&[
            "鋪色",
            "铺色",
            "铺底",
            "平涂",
            "밑색",
            "기본색",
            "색 채우기",
            "鋪底",
            "平塗",
            "下塗",
            "ベタ塗",
            "block in",
            "block-in",
            "base coat",
            "flat colour",
            "flat color",
        ]) {
            Stage::Block
        } else if has(&[
            "塑造",
            "塑形",
            "明暗分組",
            "明暗分组",
            "명암",
            "음영",
            "입체감",
            "형태 잡기",
            "立体感",
            "陰影付け",
            "model",
            "shading",
            "form study",
        ]) {
            Stage::Model
        } else {
            Stage::Auto
        };
        let effect = if cleanup
            && (clean
                || scan
                || has(&[
                    "清稿",
                    "清線",
                    "清线",
                    "修線",
                    "修线",
                    "線を整",
                    "선 정리",
                    "inking",
                    "retrace",
                ])) {
            Effect::Sharp
        } else if has(&[
            "蓬鬆",
            "蓬松",
            "鬆軟",
            "扁塌",
            "塌塌",
            "鬆一點",
            "松一点",
            "空氣感",
            "空气感",
            "不夠蓬",
            "不够蓬",
            "ぺたんこ",
            "ふっくら",
            "立ち上げ",
            "가라앉",
            "납작",
            "looks flat",
            "too flat",
            "more body",
            "fuller",
            "bouncy",
            "松软",
            "体积",
            "풍성",
            "폭신",
            "보송",
            "복슬",
            "볼륨",
            "부풀",
            "體積",
            "ふわ",
            "ふんわり",
            "ボリューム",
            "fluff",
            "volum",
            "puffy",
            "airy",
        ]) {
            Effect::Volume
        } else if has(&[
            "藏色",
            "색온도",
            "색조",
            "글레이즈",
            "글레이징",
            "명도 유지",
            "冷暖",
            "色相",
            "明度固定",
            "不改明度",
            "維持明度",
            "保持明度",
            "明度不變",
            "明度不变",
            "守住明暗",
            "明度を保",
            "明度を変えず",
            "명도를 유지",
            "preserve value",
            "same value",
            "keep the value",
            "色味",
            "グレーズ",
            "glaze",
            "tint",
            "hold value",
            "temperature",
        ]) {
            Effect::Tint
        } else if has(&[
            "光澤",
            "光泽",
            "亮点",
            "闪",
            "반짝",
            "광택",
            "윤기",
            "빛나는",
            "하이라이트",
            "반사광",
            "亮點",
            "高光",
            "閃",
            "反射",
            "光沢",
            "輝",
            "ハイライト",
            "gloss",
            "shiny",
            "shine",
            "glint",
            "specular",
            "highlight",
        ]) {
            Effect::Glint
        } else if has(&[
            "柔",
            "暈",
            "模糊",
            "朦朧",
            "朦胧",
            "雾",
            "晕",
            "부드",
            "흐리",
            "흐릿",
            "블러",
            "번짐",
            "안개",
            "은은",
            "霧",
            "ぼか",
            "にじみ",
            "霞",
            "soft",
            "mist",
            "haze",
            "fog",
            "blend",
            "blur",
            "smooth",
        ]) {
            Effect::Soft
        } else if has(&[
            "硬邊",
            "硬边",
            "锐",
            "선명",
            "날카",
            "또렷",
            "단단한 경계",
            "깔끔한 선",
            "선화",
            "銳",
            "清楚",
            "乾淨的線",
            "干净的线",
            "俐落",
            "清晰",
            "清稿",
            "くっきり",
            "硬い",
            "シャープ",
            "線画",
            "sharp",
            "crisp",
            "hard edge",
            "clean line",
        ]) {
            Effect::Sharp
        } else if has(&[
            "肌理",
            "纹理",
            "颗粒",
            "干刷",
            "质感",
            "질감",
            "입자",
            "거친",
            "거칠",
            "텍스처",
            "드라이 브러시",
            "紋理",
            "顆粒",
            "粗糙",
            "乾刷",
            "ざら",
            "ザラ",
            "粒",
            "質感",
            "grain",
            "rough",
            "texture",
            "dry brush",
        ]) {
            Effect::Texture
        } else if has(&[
            "飄",
            "飘",
            "飞扬",
            "流动",
            "发丝",
            "흩날",
            "휘날",
            "흐름",
            "가닥",
            "머리카락 결",
            "飛揚",
            "流動",
            "髮絲",
            "なび",
            "流れ",
            "後れ毛",
            "flow",
            "flyaway",
            "strand",
            "wispy",
            "motion",
        ]) {
            Effect::Gesture
        } else {
            Effect::Unspecified
        };
        let material = if self.material != Material::Auto {
            self.material
        } else if cleanup && (scan || clean || !has(&["髮", "发丝", "头发", "髪", "hair", "머리"]))
        {
            Material::LineArt
        } else if has(&[
            "頭髮",
            "髮",
            "毛髮",
            "毛发",
            "毛束",
            "絨毛",
            "绒毛",
            "瀏海",
            "刘海",
            "髮根",
            "发根",
            "发梢",
            "发束",
            "前髪",
            "毛先",
            "毛並",
            "bangs",
            "fringe",
            "locks",
            "curls",
            "앞머리",
            "머리털",
            "髪",
            "ヘア",
            "hair",
            "fur",
            "头发",
            "发丝",
            "发型",
            "머리카락",
            "머리",
            "머릿결",
            "모발",
            "털",
            "헤어",
        ]) {
            Material::Hair
        } else if has(&[
            "霧", "煙", "雲", "霞", "もや", "mist", "fog", "cloud", "smoke", "雾", "烟", "云",
            "안개", "구름", "연기",
        ]) {
            Material::Mist
        } else if has(&[
            "金屬",
            "钢",
            "금속",
            "강철",
            "크롬",
            "鋼",
            "金属",
            "鉄",
            "メタル",
            "metal",
            "chrome",
            "steel",
        ]) {
            Material::Metal
        } else if has(&[
            "衣", "布", "褶", "服", "ひだ", "cloth", "fabric", "fold", "silk", "绸", "옷", "주름",
            "직물", "원단", "천의", "실크", "비단",
        ]) {
            Material::Fabric
        } else if has(&[
            "肌膚", "皮膚", "膚", "頰", "臉", "頬", "顔", "skin", "cheek", "face", "皮肤", "肤",
            "腮紅", "腮红", "blush", "脸", "颊", "피부", "얼굴", "뺨",
        ]) || has(&["肌"]) && !has(&["肌理"])
        {
            Material::Skin
        } else if has(&[
            "葉",
            "樹",
            "森林",
            "木々",
            "foliage",
            "leaves",
            "leaf",
            "叶",
            "树",
            "나뭇잎",
            "잎",
            "나무",
            "숲",
        ]) {
            Material::Foliage
        } else {
            Material::General
        };
        (effect, material, stage)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Offer {
    pub tool: Tool,
    pub size: f32,
    pub opacity: u8,
    pub dynamics: Dynamics,
}

impl Offer {
    fn tune(tool: Tool, stage: Stage, extent: f32, soft: bool) -> Self {
        use Tool::*;
        let (nib, ratio, alpha) = match tool {
            Airbrush => (Nib::Airbrush, 0.34, 136),
            Flat => (Nib::Flat, 0.24, 230),
            Marker => (Nib::Marker, 0.18, 170),
            Water => (Nib::Water, 0.22, 156),
            Smudge => (Nib::Smudge, 0.12, 115),
            Blur => (Nib::Blur, 0.10, 96),
            Glaze => (Nib::Glaze, 0.25, 152),
            Chalk => (Nib::Chalk, 0.12, 188),
            Spray => (Nib::Spray, 0.17, 138),
            Pencil => (Nib::Round, 0.03, 165),
            _ => (Nib::Round, 0.035, 255),
        };
        let scale = match stage {
            Stage::Sketch => 0.65,
            Stage::Block => 1.35,
            Stage::Detail => 0.34,
            _ => 1.,
        };
        let mut dynamics = Dynamics::preset(nib);
        if matches!(tool, Ink | Pencil) {
            dynamics.stabilizer = if stage == Stage::Detail { 0.22 } else { 0.10 };
            dynamics.min_size = 0.035;
            dynamics.opacity_pressure = if tool == Pencil { 0.7 } else { 0.2 };
        }
        if soft && !matches!(tool, Ink | Pencil) {
            dynamics.hardness *= 0.62;
        }
        Self {
            tool,
            size: (extent.clamp(32., 800.) * ratio * scale)
                .round()
                .clamp(1., 220.),
            opacity: alpha,
            dynamics,
        }
    }

    /// Try an offer on an isolated pad. The editor is touched only by the
    /// separate accept_brush action.
    pub fn try_on(self, pad: &mut Studio) {
        if pad.busy() {
            return;
        }
        pad.choose(self.tool);
        pad.dynamics = self.dynamics;
        pad.brush.diameter = self.size;
        pad.brush.opacity = self.opacity;
    }

    pub fn practice(self, l: Lang, material: Material) -> &'static str {
        use Tool::*;
        match self.tool {
            Ink if material == Material::LineArt => five(
                l,
                [
                    "另開一層。選兩個轉折點，一筆連過中間的碎線。拐彎處稍加壓，末端提筆。隱藏底稿看輪廓。",
                    "另开一层。选两个转折点，一笔连过中间的碎线。拐弯处稍加压，末端提笔。隐藏底稿看轮廓。",
                    "別レイヤーで曲がり角を二つ決め、細切れの線を一筆でつなぎます。角で少し押し、終点で抜き、下絵を隠して確認。",
                    "On a new layer, join two turns in one stroke. Press into the bend and lift at the end. Hide the sketch to check.",
                    "새 레이어에서 두 굴곡 사이의 끊긴 선을 한 번에 이어요. 굽은 곳을 살짝 누르고 끝에서 힘을 뺀 뒤 밑그림을 숨겨 확인하세요.",
                ],
            ),
            Pencil if material == Material::LineArt => five(
                l,
                [
                    "沿重疊線的中間輕描一遍，交叉處留白。縮小看哪一條最順，再補深那一條。",
                    "沿重叠线的中间轻描一遍，交叉处留白。缩小看哪一条最顺，再补深那一条。",
                    "重なった線の中心を薄く引き、交点は空けます。縮小して流れを確かめ、一本だけ濃くします。",
                    "Trace lightly between doubled lines. Leave crossings open. Zoom out and darken the smoothest path.",
                    "겹친 선의 가운데를 가볍게 긋고 교차점은 비워 두세요. 축소해서 가장 자연스러운 선 하나만 진하게 그려 보세요.",
                ],
            ),
            Marker if material == Material::LineArt => five(
                l,
                [
                    "試兩條等寬輪廓。靠近交點就停筆，放大檢查轉角有沒有積成黑點。",
                    "试两条等宽轮廓。靠近交点就停笔，放大检查转角有没有积成黑点。",
                    "同じ太さで輪郭を二本引き、交点の手前で止めます。拡大して角が黒く潰れていないか確認。",
                    "Trace two even contours, stopping just short of the junction. Zoom in and check for dark blobs.",
                    "일정한 굵기로 윤곽선 두 개를 긋고 교차점 직전에 멈춰요. 모서리에 검은 점이 생기지 않았는지 확대해 보세요.",
                ],
            ),
            Flat if material == Material::Hair => five(
                l,
                [
                    "分成三大束。髮根先往外拱，再順重力往下收，髮束交疊處壓暗。縮小看頭頂還有沒有空氣感。",
                    "分成三大束。发根先往外拱，再顺重力往下收，发束交叠处压暗。缩小看头顶还有没有空气感。",
                    "髪を三束に分け、根元から外へ膨らませて下へ流します。重なりに影を置き、縮小して頭頂の丸みを確認。",
                    "Block three locks. Arc out from the roots, then down. Darken overlaps. Zoom out and check the lift at the crown.",
                    "세 덩어리로 나누고 뿌리를 바깥으로 띄웠다가 아래로 내리세요. 겹치는 곳에 그림자를 넣고 축소해 정수리의 볼륨을 확인하세요.",
                ],
            ),
            Ink | Pencil if material == Material::Hair => five(
                l,
                [
                    "從髮束內向外輕挑，一長一短，末端提筆。留一段完整輪廓，對照飛髮和大髮束的疏密。",
                    "从发束内向外轻挑，一长一短，末端提笔。留一段完整轮廓，对照飞发和大发束的疏密。",
                    "毛束の内側から外へ、長短二本を軽く抜きます。輪郭を一部残し、後れ毛の密度を比べます。",
                    "Flick one long and one short strand out of a lock. Lift at each tip. Keep one edge unbroken for contrast.",
                    "머리 다발 안에서 밖으로 길고 짧은 두 가닥을 그리며 끝에서 힘을 빼세요. 윤곽 한쪽은 남겨서 밀도를 비교하세요.",
                ],
            ),
            Chalk if material == Material::Hair => five(
                l,
                [
                    "沿髮流輕擦外緣兩三處，保留髮束中心的整塊明暗。縮小看髮束有沒有碎掉。",
                    "沿发流轻擦外缘两三处，保留发束中心的整块明暗。缩小看发束有没有碎掉。",
                    "毛流れに沿って縁を二、三か所だけ軽くこすります。束の中心の明暗を残して縮小し、まとまりを確認。",
                    "Scuff two or three edges along the hair flow. Leave the centre solid. Zoom out to check the locks still read.",
                    "머릿결을 따라 가장자리 두세 곳만 살짝 문지르세요. 가운데 명암은 남기고 축소해 다발이 보이는지 확인하세요.",
                ],
            ),
            Glaze if material == Material::Skin => five(
                l,
                [
                    "取環境光的色相，沿臉頰從亮面輕掃到暗面。切灰階確認鼻影還在，再比較兩邊的冷暖。",
                    "取环境光的色相，沿脸颊从亮面轻扫到暗面。切灰阶确认鼻影还在，再比较两边的冷暖。",
                    "環境光の色相を取り、頬の明部から暗部まで薄く塗ります。グレーで鼻の影を確かめ、頬の色温度を比べます。",
                    "Pick the ambient hue. Glaze from the lit cheek into shadow. Check the nose shadow in grey, then compare warmth.",
                    "주변광의 색상을 골라 볼의 밝은 쪽에서 그늘까지 가볍게 칠하세요. 회색조에서 코 그림자를 확인하고 양쪽의 색온도를 비교해요.",
                ],
            ),
            Glaze if material == Material::Fabric => five(
                l,
                [
                    "選一個偏冷的色相，橫跨衣褶薄塗一筆。切回灰階，比較兩側的亮脊和暗谷是否仍然連續。",
                    "选一个偏冷的色相，横跨衣褶薄涂一笔。切回灰阶，比较两侧的亮脊和暗谷是否仍然连续。",
                    "寒色を一色選び、布のひだを横切るようにひと塗り。グレーで明るい山と暗い谷のつながりを確認。",
                    "Glaze one cool stroke across a fold. Check in grey that the bright ridge and dark valley stay continuous.",
                    "차가운 색으로 옷 주름을 가로질러 한 번 얇게 칠하세요. 회색조에서 밝은 능선과 어두운 골이 이어지는지 확인해요.",
                ],
            ),
            Flat if material == Material::Metal => l.text(
                "用窄邊貼著暗面畫亮帶，試出金屬反射的銳利轉折。",
                "暗部の隣に細い光の帯を置き、金属の鋭い反射を試します。",
                "Cut a narrow light band beside the shade for a sharp reflection.",
            ),
            Flat => l.text(
                "寬面鋪亮暗兩塊，窄邊收轉折，再縮小看形體。",
                "幅広く明暗を置き、細い縁で境を整え、縮小して形を見ます。",
                "Block in two planes with the broad side. Refine the turn with the edge.",
            ),
            Airbrush => l.text(
                "低流量輕掃兩次，留一段硬邊比較遠近感。",
                "低流量で二度なで、一部だけ縁を残して奥行きを比べます。",
                "Sweep twice at low flow. Leave one edge sharp to compare depth.",
            ),
            Blur => l.text(
                "只掃過一小段已有的色界，對照其餘輪廓。",
                "塗った色の境を一部だけなで、残りの輪郭と比べます。",
                "Soften a short stretch of painted edge and compare the rest.",
            ),
            Water => l.text(
                "讓底色透出，沿轉折再疊一筆比較冷暖。",
                "下色を透かし、面の変わり目に重ねて色の温度を比べます。",
                "Let the base show through. Layer a wash at the turn and compare warmth.",
            ),
            Marker => l.text(
                "用穩定筆寬並排鋪色，稍微重疊看看接縫。",
                "幅をそろえて並べ塗りし、少し重ねて境目を比べます。",
                "Fill with even strokes, then overlap two and compare the seams.",
            ),
            Chalk => l.text(
                "順著表面輕擦，再反向重壓一角看顆粒疏密。",
                "面に沿って軽くこすり、一部だけ逆向きに重ねて粒の密度を見ます。",
                "Scuff along the surface. Press across one corner to vary the grain.",
            ),
            Spray => l.text(
                "在大形邊緣少量點按，留下疏密相間的空隙。",
                "大きな形の縁に少しだけ点を置き、間隔に変化をつけます。",
                "Tap sparingly around a solid shape to break up a regular edge.",
            ),
            Glaze => l.text(
                "在已有明暗的地方來回試一筆，再用灰階核對層次。",
                "明暗の境を往復して塗り、白黒で階調の残り方を見ます。",
                "Glaze across existing light and shade both ways, then check in grey.",
            ),
            Pencil => l.text(
                "先用輕線找走向，再用筆壓加重一處轉折。",
                "軽く流れを探り、曲がり角だけ筆圧を強めます。",
                "Find the flow with a light line. Press at one turn to deepen it.",
            ),
            _ => l.text(
                "畫三條弧線，只改變抬筆速度，比較收尖形狀。",
                "抜く速さだけ変えて弧を三本描き、先端の形を比べます。",
                "Draw three arcs. Vary how fast you lift and compare the tapers.",
            ),
        }
    }
}

pub struct Advice {
    pub stage: Stage,
    pub material: Material,
    pub effect: Effect,
    pub ambiguous: bool,
    pub offers: [Offer; 3],
}

impl Advice {
    /// Explain the selected technique without implying the program identified
    /// a subject or changed the artist's layers.
    pub fn reason(&self, l: Lang) -> Option<&'static str> {
        match (self.material, self.offers[0].tool) {
            (Material::LineArt, Tool::Ink) => Some(five(
                l,
                [
                    "穩定細線能跨過掃描雜點，保留原來的粗細變化。",
                    "稳定细线能跨过扫描杂点，保留原来的粗细变化。",
                    "細いペンでノイズを拾わず、元の線の強弱を残せます。",
                    "A stabilised thin nib skips scan noise and preserves taper.",
                    "가느다란 보정 펜은 스캔 잡티를 건너뛰며 선의 강약을 살려요.",
                ],
            )),
            (Material::Hair, Tool::Flat) if self.effect == Effect::Volume => Some(five(
                l,
                [
                    "髮根往外撐出輪廓，髮束交疊的暗部才能襯出蓬鬆感。",
                    "发根往外撑出轮廓，发束交叠的暗部才能衬出蓬松感。",
                    "根元の膨らみと重なりの影で、髪にボリュームが出ます。",
                    "Lift the roots and shade overlaps to give the locks volume.",
                    "뿌리를 살리고 다발이 겹치는 곳에 그림자를 넣으면 볼륨이 생겨요.",
                ],
            )),
            (Material::Hair, Tool::Ink)
                if matches!(self.effect, Effect::Gesture | Effect::Volume) =>
            {
                Some(five(
                    l,
                    [
                        "粗細和間距有變化，髮尾才會輕盈。",
                        "粗细和间距有变化，发尾才会轻盈。",
                        "線の太さと間隔を変えると、毛先が軽く見えます。",
                        "Vary width and spacing to give the tips a lighter feel.",
                        "선의 굵기와 간격을 다르게 하면 머리끝이 가벼워 보여요.",
                    ],
                ))
            }
            _ => None,
        }
    }
}

impl Study {
    pub fn recommend(&self, req: &Request) -> Advice {
        use Tool::*;
        let area = self.local;
        let words = Terms::new(&req.phrase);
        let (mut effect, material, requested) = req.parse(&words);
        let avoid_soft = words.mentions(
            &["模糊", "暈開", "晕开", "ぼか", "흐리", "blur", "soften"],
            true,
        );
        if material == Material::LineArt && (avoid_soft || effect == Effect::Unspecified) {
            effect = Effect::Sharp;
        }
        let stage = if requested != Stage::Auto {
            requested
        } else if material == Material::Hair && effect == Effect::Volume {
            Stage::Model
        } else if material == Material::Hair && effect == Effect::Gesture {
            Stage::Detail
        } else if area.coverage < 12 {
            Stage::Sketch
        } else if area.edges > 8 {
            Stage::Detail
        } else {
            Stage::Model
        };
        let mut scores = Tool::BRUSHES.map(|t| (t, 0i32));
        let mut vote = |tools: [Tool; 3], weight: i32| {
            for (t, score) in &mut scores {
                if let Some(i) = tools.iter().position(|x| x == t) {
                    *score += weight * (3 - i as i32);
                }
            }
        };
        vote(
            match stage {
                Stage::Sketch => [Pencil, Ink, Chalk],
                Stage::Block => [Marker, Flat, Water],
                Stage::Detail => [Ink, Pencil, Chalk],
                _ => [Flat, Water, Airbrush],
            },
            6,
        );
        vote(
            match material {
                Material::LineArt => [Ink, Pencil, Marker],
                Material::Hair if stage == Stage::Detail => [Ink, Pencil, Chalk],
                Material::Hair => [Flat, Chalk, Water],
                Material::Mist => [Airbrush, Water, Blur],
                Material::Metal => [Flat, Ink, Marker],
                Material::Skin => [Water, Airbrush, Glaze],
                Material::Fabric => [Flat, Chalk, Water],
                Material::Foliage => [Chalk, Spray, Flat],
                _ if area.edges > 6 => [Pencil, Ink, Chalk],
                _ => [Flat, Water, Marker],
            },
            4,
        );
        match effect {
            Effect::Sharp if material == Material::LineArt => vote([Ink, Pencil, Marker], 13),
            Effect::Volume if stage == Stage::Detail => vote([Ink, Pencil, Chalk], 6),
            Effect::Volume => vote([Flat, Chalk, Airbrush], 6),
            Effect::Soft => vote([Airbrush, Water, Blur], 9),
            Effect::Sharp => vote([Ink, Flat, Marker], 8),
            Effect::Texture => vote([Chalk, Spray, Pencil], 9),
            Effect::Glint => vote([Ink, Flat, Marker], 7),
            Effect::Tint => vote([Glaze, Water, Airbrush], 14),
            Effect::Gesture => vote([Ink, Pencil, Flat], 7),
            Effect::Unspecified => (),
        }
        match req.edge {
            Edge::Soft => vote([Airbrush, Water, Blur], 28),
            Edge::Crisp if stage == Stage::Detail => vote([Ink, Flat, Marker], 22),
            Edge::Crisp => vote([Flat, Marker, Ink], 22),
            _ => (),
        }
        // With a specific request, even the alternatives should respect
        // excluded tools. Explicit edge controls still take precedence.
        if req.edge == Edge::Auto {
            for (tool, score) in &mut scores {
                let reject = match tool {
                    Airbrush => {
                        avoid_soft
                            || words.mentions(
                                &["噴槍", "喷枪", "エアブラシ", "에어브러시", "airbrush"],
                                true,
                            )
                    }
                    Blur | Smudge => {
                        avoid_soft
                            || words.mentions(
                                &[
                                    "混色",
                                    "暈染",
                                    "晕染",
                                    "にじみ",
                                    "블렌딩",
                                    "smudge",
                                    "blend",
                                ],
                                true,
                            )
                    }
                    Water => words.mentions(&["水彩", "수채화", "watercolor", "watercolour"], true),
                    Chalk | Spray => words.mentions(
                        &[
                            "顆粒",
                            "颗粒",
                            "粉彩",
                            "粒",
                            "입자",
                            "파스텔",
                            "chalk",
                            "grain",
                        ],
                        true,
                    ),
                    Ink => words.mentions(
                        &["沾水筆", "沾水笔", "ペン入れ", "펜선", "ink pen", "inking"],
                        true,
                    ),
                    Pencil => words.mentions(&["鉛筆", "铅笔", "연필", "pencil"], true),
                    _ => false,
                };
                if reject {
                    *score -= 200;
                }
            }
        }
        scores.sort_by_key(|(_, score)| std::cmp::Reverse(*score));
        let extent = (self.size[0] as f32 * self.size[1] as f32).sqrt();
        let offers = std::array::from_fn(|i| {
            let mut offer = Offer::tune(scores[i].0, stage, extent, req.edge == Edge::Soft);
            // Separate locks need room for a second plane of light and shadow.
            if material == Material::Hair && effect == Effect::Volume && stage == Stage::Model {
                let ratio = match offer.tool {
                    Chalk => 0.052,
                    Water => 0.08,
                    _ => 0.105,
                };
                offer.size = offer.size.min((extent * ratio).round().max(1.));
                offer.opacity = offer.opacity.min(154);
            }
            if material == Material::LineArt && stage == Stage::Detail {
                match offer.tool {
                    Ink | Pencil | Marker => {
                        offer.size = (extent * if offer.tool == Marker { 0.006 } else { 0.004 })
                            .round()
                            .clamp(1., 12.);
                        offer.dynamics.stabilizer = if offer.tool == Pencil { 0.18 } else { 0.32 };
                    }
                    _ => (),
                }
            }
            offer
        });
        let ambiguous = area.saturation < 12
            && material == Material::General
            && req.edge == Edge::Auto
            && area.coverage > 0;
        Advice {
            stage,
            material,
            effect,
            ambiguous,
            offers,
        }
    }
}
