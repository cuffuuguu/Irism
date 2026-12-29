//! Compose the camera and blocking from independent scene cues. All world
//! coordinates are in metres. No camera preset changes an authored pose.
use super::*;
const OTS: &str = "過肩鏡頭|越肩|過肩視角|透過肩膀|肩越し|over the shoulder shot|over-the-shoulder|ots shot|어깨 너머";
const BIRD: &str = "鳥瞰|鸟瞰|正上方拍|垂直俯拍|頂視|真俯瞰|真上から|bird's-eye|bird’s-eye|top-down|top down view|조감도";
const TELE: &str = "長焦|望遠鏡頭|壓縮透視|长焦|望遠レンズ|telephoto|long lens|망원";
const WAIST: &str = "腰部以上|腰上|半身像|半身構圖|半身照|上半身|ウェストショット|ウエストショット|waist up|waist-up|half body|half-body|허리 위";
const DYNAMIC: &str = "動態視角|動態鏡頭|動態構圖|動態感|動感構圖|有動勢|有動感|動勢強|充滿動感|動作感|动态镜头|动态视角|动态鏡頭|动态构图|ダイナミック|躍動感|역동적인|역동적|dynamic|dramatic perspective|action shot";
const ROLL: &str = "荷蘭角|荷兰角|傾斜鏡頭|斜構圖|歪斜鏡頭|傾斜構圖|ダッチアングル|dutch angle|canted angle|tilt the camera|더치 앵글";
const LOW: &str = "貼地|貼近地面|地面往上|低機位|極低角度|鏡頭很低|鏡頭非常低|鏡頭放很低|鏡頭低|鏡位很低|低視點|低到地面|鏡頭壓低|地面視角|由下往上|貼地仰拍|贴地|低机位|地面すれすれ|地面から|very low|ground level|worm's-eye|worm’s-eye|worm's eye|지면에서";
const CABIN: &str = "車子前座|車內前座|汽車前座|前排座位|車的前座|車前座|車裡前座|車子裡|車內|駕駛座|副駕駛|前座|车内|前排座椅|汽车前座|車の前席|車内|助手席|運転席|front seat|front seats|inside a car|car interior|앞좌석|운전석|조수석";
const STREET: &str = "街上|街道|街角|街口|路口|馬路|人行道|街頭|街景|街边|街头|街を|街角|通り|街路|street|sidewalk|alley|crosswalk|길거리|거리에서|街邊";
const CORNER: &str = "街角|街口|轉角|路口|轉彎處|转角|曲がり角|street corner|intersection|crossroads|길모퉁이|교차로";
const PORTRAIT: &str = "大頭照|大頭像|大頭特寫|頭像特寫|臉部特寫|頭肩照|證件照|證件相|頭部特寫|臉部近拍|大头照|证件照|顔のアップ|顔写真|証明写真|headshot|head shot|passport photo|portrait close-up|증명사진|얼굴 클로즈업";
const MOON: &str = "看著月光|看著月亮|看月亮|望著月|看向月|仰望月|對著月光|凝視月|賞月|望向月|看着月亮|仰望着月|月を見|月を眺め|looking at the moon|gazing at the moon|watching the moon|달을 바라";
const VARIED: &str = "不同的姿勢|不同姿勢|各自擺|不同動作|各擺|姿勢各異|各種姿勢|不同的動作|不同的姿势|不同姿势|それぞれ違う|別々のポーズ|different poses|unique poses|different stances|다른 자세|각기 다른";
pub(super) const FIGHT: &str = "互相攻擊|互相出拳|相互攻擊|互毆|交手|對打|搏鬥|打鬥|格鬥|對拳|扭打|互相攻击|打斗|殴り合|戦っている|攻撃し合|fighting each other|attacking each other|sparring|trading punches|서로 공격|격투";
pub(super) const DRAW: &str = "拔刀斬|拔刀術|拔刀姿勢|拔刀|居合斬|居合拔刀|居合抜き|居合斬り|抜刀斬り|抜刀|刀出鞘|拔劍斬|拔刀斩|拔剑斩|sword draw|draw cut|draw-cut|drawing a sword|draws a sword|draw a sword|sweeping slash|iaido|iai slash|발도술|발도 베기|발도";
const WIDE: &str = "廣角|广角|超廣角|大透視|誇張透視|誇張的透視|強透視|透視感強|夸张透视|広角|パースを効かせ|wide angle|wide-angle|strong perspective|exaggerated perspective|광각";
pub(super) const GRID: &str = "格線|網格|グリッド|grid";

#[derive(Clone, Copy, Default, Debug)]
pub(super) struct Direction {
    pub cabin: bool,
    pub street: bool,
    pub corner: bool,
    pub portrait: bool,
    pub varied: bool,
    pub moon: bool,
    pub fight: bool,
    pub dynamic: bool,
    pub rolled: bool,
    pub level: bool,
    pub low: bool,
    pub wide: bool,
    pub close: bool,
    pub full: bool,
    pub space: f32,
    pub bird: bool,
    pub tele: bool,
    pub shoulder: bool,
    pub waist: bool,
}
impl Direction {
    pub fn exclusions(t: &mut String, out: &mut Vec<String>) -> bool {
        for words in [
            GRID, VARIED, FIGHT, CABIN, CORNER, STREET, MOON, PORTRAIT, DYNAMIC, WIDE, LOW, OTS,
            TELE, WAIST, BIRD,
        ] {
            exclude(t, words, out);
        }
        exclude(t, ROLL, out)
    }
    pub fn read(t: &Words, no_roll: bool) -> Self {
        let has = |s| phrase(t, s).is_some();
        let corner = has(CORNER);
        let portrait = has(PORTRAIT);
        let moon = has(MOON);
        if moon {
            has("孤獨地|孤独地|靜靜地|静静地");
        }
        let dynamic = has(DYNAMIC);
        let rolled = has(ROLL);
        let low = has(LOW);
        let wide = has(WIDE);
        let close = has("特寫|特写|近拍|近景|アップ|close-up|close shot|close up");
        let full =
            has("全身|整個身體|整個人入鏡|full body|full length|full-body|head to toe|全身像");
        let space = if has(
            "左側留白|左邊留白|左方留白|畫面右側|畫面右邊|negative space on the left|space on the left",
        ) {
            1.
        } else if has(
            "右側留白|右邊留白|右方留白|畫面左側|畫面左邊|negative space on the right|space on the right",
        ) {
            -1.
        } else {
            0.
        };
        let level = no_roll || has("不要歪|鏡頭水平|水平構圖|不傾斜|水平に|no roll|level horizon");
        if dynamic || rolled || has(DRAW) || portrait {
            has("構圖|姿勢|姿势|視角|視點|完全|鏡頭|ポーズ|구도|자세|perspective|view|pose");
        }
        let varied = has(VARIED);
        if varied {
            has("擺出|擺|作出|摆出|strike|posing");
        }
        let street = has(STREET) || corner;
        Self {
            shoulder: has(OTS),
            tele: has(TELE),
            waist: has(WAIST),
            bird: has(BIRD),
            cabin: has(CABIN),
            street,
            corner,
            portrait,
            moon,
            fight: has(FIGHT),
            varied,
            dynamic,
            rolled,
            level,
            low,
            wide,
            close,
            full,
            space,
        }
    }
    pub fn known(self) -> bool {
        self.cabin
            || self.shoulder
            || self.tele
            || self.waist
            || self.bird
            || self.street
            || self.portrait
            || self.fight
            || self.moon
            || self.varied
            || self.dynamic
            || self.rolled
            || self.low
            || self.wide
            || self.space != 0.
    }
    pub fn arrange(self, figures: &mut [Figure]) {
        let n = figures.len();
        if self.fight && n == 2 {
            for (j, f) in figures.iter_mut().enumerate() {
                let s = if j == 0 { -1. } else { 1. };
                // Stagger the lines of action so the arms cross in projection
                // while each rig still has room to move in depth.
                f.position.x = s * 0.492;
                if f.position.z == 0. {
                    f.position.z = s * 0.137;
                }
                f.yaw = if j == 0 { 75. } else { -84. };
                f.gaze = if j == 0 { 6. } else { -6. };
                // Turn each attacker's head towards the other one's eye line.
                if matches!(f.gesture, Gesture3::Strike | Gesture3::Counter) {
                    let neck = f[Joint::Neck];
                    let head = f[Joint::Head] - neck;
                    f[Joint::Head] =
                        neck + Quat::from_rotation_x(if j == 0 { -0.47 } else { 0.15 }) * head;
                }
            }
        } else if self.varied && n > 1 {
            for (j, f) in figures.iter_mut().enumerate() {
                if f.position.z == 0. {
                    f.position.z = [-0.11, 0.17, -0.24, 0.08, -0.15, 0.14][j];
                }
                if f.yaw == 0. {
                    f.yaw = [27., -9., -33., 18., -26., 8.][j];
                }
            }
        }
    }
    pub fn aim_at_moon(self, f: &mut Figure) {
        let neck = f[Joint::Neck];
        let v = f[Joint::Head] - neck;
        f[Joint::Head] = neck + Quat::from_rotation_x(-0.52) * v;
        f.gaze = -47.;
        f.yaw = -34.;
    }
    pub fn set(self, s: &mut Scene) {
        if self.cabin {
            streets::cabin(s);
        } else if self.street {
            streets::street(s, self.corner);
        }
        if self.moon && !s.figures.is_empty() && s.props.len() < 48 {
            // An emissive study sphere is an ordinary movable object.
            let f = &s.figures[0];
            let mut p = Prop::new(
                PropKind::Sphere,
                f.world(f[Joint::Head]) + vec3(-1.35, 0.965, -4.37),
            );
            p.scale = Vec3::splat(0.64);
            p.tint = mesh::LAMP;
            s.props.push(p);
        }
    }
}
