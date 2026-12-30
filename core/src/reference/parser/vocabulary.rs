//! Shared literal terms. Keep ordered tables stable for ambiguous matches.
use super::{Environment, Gesture3, Pose, PropKind};

pub(super) const POSES: &[(Pose, &str)] = &[
    (
        Pose::Stand,
        "站立|站成|站在|站著|站着|站著不動|站好|站於|站著的|立ち|立っている|站著|站姿|直立|立って|立つ|立ち姿|直立|stand|stands|standing|upright",
    ),
    (
        Pose::Balance,
        "單腿承重|單腳站|片足に重心|contrapposto|weight on one leg",
    ),
    (
        Pose::Sit,
        "坐|座る|座り|座った|座って|座席に|腰掛|腰かけ|sit|sits|sitting|seated|sat",
    ),
    (
        Pose::Kneel,
        "跪|膝立ち|ひざまず|膝をつ|kneel|kneeling|kneels|on one knee",
    ),
    (
        Pose::Squat,
        "蹲|しゃが|屈む|squat|squatting|crouching|crouch",
    ),
    (
        Pose::Walk,
        "走路|邊走|边走|慢慢走|緩步|缓步|快步走|走過|走过|走在|走向|走來|走来|走姿|行走|步行|散步|漫步|歩く|歩い|歩き|walk|walks|walking|strolling",
    ),
    (
        Pose::Run,
        "衝刺|冲刺|飛奔|疾馳|跑步|跑|奔|走る|走って|走り|疾走|run|runs|running|jogging|sprinting",
    ),
    (
        Pose::Leap,
        "跳|躍|ジャンプ|飛び上が|leap|leaps|leaping|jump|jumping|jumps",
    ),
    (
        Pose::Lean,
        "前傾|彎腰|弯腰|前屈み|前かがみ|lean forward|leans forward|leaning|bending",
    ),
    (
        Pose::Recline,
        "躺|仰臥|仰向け|寝転|lie down|lying down|lying on|reclining|on their back",
    ),
    (Pose::Lunge, "弓步|踏み込|lunge|lunging"),
    (
        Pose::Stretch,
        "伸展|伸懶腰|横に伸ば|ストレッチ|stretch|stretching",
    ),
];
pub(super) const GESTURES: &[(Gesture3, &str)] = &[
    (Gesture3::DrawCut, super::direction::DRAW),
    (
        Gesture3::Strike,
        "出拳|揮拳|直拳|揮出拳頭|出すパンチ|パンチ|throw a punch|punching|throwing a punch",
    ),
    (Gesture3::Counter, "反擊|反击|カウンター|counterpunch"),
    (
        Gesture3::Cup,
        "喝茶|喝咖啡|端起茶杯|喝一口茶|drinking tea|drinking coffee|捧杯|捧著一杯|捧着一杯|捧著熱飲|捧著杯|手捧杯|holding a hot drink|holds a hot drink|両手で温かい飲み物|捧著杯|捧着杯|拿著杯|手持杯|拿杯|手拿杯|握杯|抱杯|コップを持|カップを持|両手でカップ|両手でコップ|両手でマグ|両手にカップ|cup in both hands|holding a cup|holds a cup|holding a mug|holds a mug|cradling a cup|clasping a cup",
    ),
    (
        Gesture3::Read,
        "翻書|翻著書|翻閱|翻书|讀書|看書|看着书|看书|本を読む|reads|read a book|捧書|閱讀|本を読|読書|reading|reads a book|holding a book",
    ),
    (
        Gesture3::Wave,
        "右手揮|揮右手|右手を振|wave right|waving right|wave with right hand",
    ),
    (
        Gesture3::WaveLeft,
        "左手揮|揮左手|左手を振|wave left|waving left|wave with left hand",
    ),
    (
        Gesture3::Raise,
        "舉起雙手|雙手高舉|雙手舉|両手を上|両手を挙|hands up|arms up|both hands raised|raising both arms|raise both hands|raising both hands",
    ),
    (Gesture3::Hips, "叉腰|腰に手|hands on hips|akimbo"),
    (
        Gesture3::Fold,
        "抱胸|抱臂|雙臂交叉|腕を組|arms folded|arms crossed|crossed arms|folded arms|crossing arms",
    ),
    (
        Gesture3::Umbrella,
        "撐傘|撐著傘|打傘|傘を差|傘をさ|holding an umbrella|holds an umbrella|under an umbrella|with an umbrella",
    ),
    (
        Gesture3::Point,
        "伸手|手向前|手を伸ば|指差|reach forward|reaching|pointing",
    ),
    (
        Gesture3::Open,
        "手臂張開|展開雙臂|張開雙臂|雙臂張開|両腕を広げ|arms out|arms spread|outstretched arms",
    ),
];
pub(super) const PROPS: &[(PropKind, &str)] = &[
    (PropKind::Bench, "長椅|長凳|长椅|ベンチ|bench|benches"),
    (
        PropKind::Chair,
        "椅子|單椅|坐在椅上|坐椅上|いす|イス|chair|chairs",
    ),
    (
        PropKind::Shelter,
        "候車亭|候车亭|公車站|巴士站|バス停|停留所|bus stop|bus shelter|bus station",
    ),
    (PropKind::Window, "窗|窓|window"),
    (PropKind::Wall, "牆|墙|壁|wall"),
    (PropKind::Box, "方塊|方體|盒子|箱|立方体|cube|box|cuboid"),
    (PropKind::Sphere, "球|sphere|ball"),
    (PropKind::Cylinder, "圓柱|円柱|cylinder"),
    (PropKind::Plane, "平面|路面|道路|road|plane|pavement"),
    (PropKind::Table, "桌|テーブル|机|table|desk"),
    (
        PropKind::Steps,
        "階梯|樓梯|台階|階段|staircase|steps|stairs",
    ),
    (PropKind::Platform, "平台|舞台|ステージ|platform|stage"),
    (
        PropKind::Cup,
        "杯|熱飲|温かい飲み物|熱い飲み物|カップ|コップ|マグ|cup|mug|hot drink|warm drink",
    ),
    (PropKind::Umbrella, "傘|umbrella"),
    (PropKind::Book, "書本|一本書|本を|本の|一冊|book"),
];

pub(super) const ENV: &[(Environment, &str)] = &[
    (
        Environment::Night,
        "夜|晚上|深夜|月色|月光|月明かり|夜間|night|nighttime|midnight|moonlight|at night|nightfall",
    ),
    (
        Environment::Sunset,
        "黃昏|夕陽|夕照|日落|夕方|夕焼け|夕暮|sunset|dusk|twilight|golden hour",
    ),
    (
        Environment::Sun,
        "日光|白天|晴天|早晨|正午|昼|晴れ|朝日|太陽|daylight|sunlight|sunny|noon|morning|daytime|day",
    ),
    (Environment::Studio, "攝影棚|工作室|スタジオ|studio"),
];
pub(super) const YAW: &[(f32, &str)] = &[
    (
        90.,
        "側面|側視|横から|真横|側方|横顔|side view|profile|from the side|side-on",
    ),
    (0., "正面|前から|front view|from the front|head on|head-on"),
    (
        180.,
        "後方拍|後方看|後面拍|從後座|背後拍|從後面|背面|背影|從背後|後ろから|後ろ姿|back view|from behind|rear view",
    ),
    (42., "四分之三|斜めから|three-quarter|three quarter"),
];
pub(super) const PITCH: &[(f32, &str)] = &[
    (
        25.,
        "高角度|往下拍|向下拍|從上往下看|从上往下看|looking down from|俯視|俯角|俯拍|俯瞰|上から|ハイアングル|high angle|high-angle|from above|bird's eye",
    ),
    (
        0.,
        "平視|視線高度|目線|水平視点|アイレベル|eye level|eye-level|level view",
    ),
    (
        -14.,
        "低角度|往上拍|向上拍|從下往上看|从下往上看|往上取景|shot looking up|upward shot|仰視|仰角|從地面往上|由下往上|仰拍|見上げ|あおり|ローアングル|下から|low angle|low-angle|from below",
    ),
];
pub(super) const FRAMING: &[(usize, &str)] = &[
    (
        0,
        "遠景|全景|ロングショット|遠景|引きの構図|long shot|wide view|wide shot|distant",
    ),
    (
        1,
        "中景|全身|全身像|ミドルショット|medium shot|full length|full body|full-body",
    ),
    (
        2,
        "近景|特寫|近拍|アップ|寄りの構図|close-up|close up|close shot|closeup",
    ),
];
pub(super) const WARMTH: &[(f32, &str)] = &[
    (0.86, "暖光|暖色光|暖色|暖かい光|warm light|warm lighting"),
    (
        -0.76,
        "冷光|冷色光|冷色|寒色|cold rim light|cool rim light|冷たい光|cool light|cold light|cool lighting",
    ),
];
pub(super) const KEY_ALIASES: &[(usize, &str)] = &[
    (
        0,
        "頂燈|頂光|頭頂光|天井灯|真上の光|トップライト|overhead|top light|from above lighting",
    ),
    (
        1,
        "側後方|輪廓光|側逆光|車燈|斜め後ろの光|リムライト|rim light|headlights|rear side light",
    ),
    (
        2,
        "背光|逆光|背後打光|後ろからの光|backlit|backlight|backlighting|light from behind",
    ),
    (
        3,
        "正面光|順光|正面打光|フロントライト|front light|front lighting",
    ),
    (
        4,
        "左側光|左邊打光|左から光|左からの光|light from the left|left light|left lighting",
    ),
    (
        5,
        "右側光|右邊打光|右から光|右からの光|light from the right|right light|right lighting",
    ),
];

pub(super) const KNOCK: &str =
    "敲門|敲门|ノック|knock on the door|knock at the door|knocking|knock";
pub(super) const TURN: &str = "回頭|回头|轉頭往後看|回眸|振り返る|振り返って|振り向く|振り向いて|looking back|looks back|look back|looking over her shoulder|looking over his shoulder|looking over their shoulder";
pub(super) const LEAN_WALL: &str = "靠在牆邊|靠著牆|靠牆|倚牆|倚在牆|背靠牆|靠在牆上|靠在墙边|壁にもたれる|壁にもたれて|壁に寄りかかる|leaning against a wall|leaning against the wall|leans against a wall|lean against a wall";
