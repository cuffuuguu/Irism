use super::*;

macro_rules! choices {
    ($name:ident { $($item:ident => ($zh:literal,$ja:literal,$en:literal)),+ $(,)? }) => {
        #[derive(Clone,Copy,Debug,PartialEq,Eq)]
        pub enum $name { $($item),+ }
        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$item),+];
            pub fn title(self,l:Lang) -> &'static str {
                match self { $(Self::$item => l.text($zh,$ja,$en)),+ }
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
impl Request {
    /// Small multilingual vocabulary. Unknown phrases do not masquerade as
    /// visual recognition. Stage, material and edge always remain editable.
    fn parse(&self) -> (Effect, Material, Stage) {
        let text = crate::knowledge::expand("brush", &self.phrase).to_lowercase();
        // Match English stems only at the start of words. In particular,
        // "surface" should not imply skin via the substring "face".
        let has = |words: &[&str]| {
            words.iter().any(|s| {
                text.match_indices(s).any(|(i, _)| {
                    !s.is_ascii() || i == 0 || !text.as_bytes()[i - 1].is_ascii_alphabetic()
                })
            })
        };
        let stage = if self.stage != Stage::Auto {
            self.stage
        } else if has(&[
            "細化",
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
        ]) {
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
        let effect = if has(&[
            "蓬鬆",
            "蓬松",
            "鬆軟",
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
        } else if has(&[
            "頭髮",
            "髮",
            "毛",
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
            "脸", "颊", "피부", "얼굴", "뺨",
        ]) || text.contains('肌') && !text.contains("肌理")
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
            Flat if material == Material::Hair => l.text(
                "用寬面順髮流分出亮暗，先留住整束頭髮的蓬鬆感。",
                "平筆で髪の流れに沿って明暗を分け、毛束の膨らみを残します。",
                "Use the broad edge to separate light and dark locks, keeping the volume.",
            ),
            Ink | Pencil if material == Material::Hair => l.text(
                "從髮束內往外輕抬筆，只挑幾處收出細尖的飛髮。",
                "毛束の内側から外へ軽く抜き、数本だけ後れ毛を添えます。",
                "Flick out from a lock and lift lightly for a few tapered flyaways.",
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

impl Study {
    pub fn recommend(&self, req: &Request) -> Advice {
        use Tool::*;
        let area = self.local;
        let (effect, material, requested) = req.parse();
        let stage = if requested != Stage::Auto {
            requested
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
            Edge::Soft => vote([Airbrush, Water, Blur], 22),
            Edge::Crisp if stage == Stage::Detail => vote([Ink, Flat, Marker], 22),
            Edge::Crisp => vote([Flat, Marker, Ink], 22),
            _ => (),
        }
        scores.sort_by_key(|(_, score)| std::cmp::Reverse(*score));
        let extent = (self.size[0] as f32 * self.size[1] as f32).sqrt();
        let offers = std::array::from_fn(|i| {
            Offer::tune(scores[i].0, stage, extent, req.edge == Edge::Soft)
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
