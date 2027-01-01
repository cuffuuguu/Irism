//! Shared Windows and mobile brush controls. BrushKnob remains the authority
//! for desktop units, ranges and step sizes. The compact hosts exchange
//! unsigned integral positions and reserve -1 to clear a per-stroke override.
use crate::{BrushDetail as D, BrushKnob as K, Lang};
use serde::Serialize;

type Labels = [&'static str; 5];

const PAGES: [Labels; 8] = [
    ["基本", "基本", "基本", "Basic", "기본"],
    ["筆壓", "笔压", "筆圧", "Pressure", "필압"],
    ["筆尖", "笔尖", "ブラシ先端", "Tip", "브러시 끝"],
    ["混色", "混色", "混色", "Mixing", "혼색"],
    ["水彩", "水彩", "水彩", "Watercolour", "수채"],
    ["散布", "喷散", "散布", "Scatter", "분사"],
    [
        "雙筆尖",
        "双笔尖",
        "デュアルブラシ",
        "Dual tip",
        "이중 브러시",
    ],
    ["紋理", "纹理", "テクスチャ", "Texture", "질감"],
];
const SWITCH: [Labels; 2] = [
    ["關", "关", "オフ", "Off", "끄기"],
    ["開", "开", "オン", "On", "켜기"],
];
const AA: [Labels; 4] = [
    ["無", "无", "なし", "None", "없음"],
    ["弱", "弱", "弱", "Weak", "약"],
    ["中", "中", "中", "Medium", "중"],
    ["強", "强", "強", "Strong", "강"],
];
fn localized(labels: Labels, l: Lang) -> &'static str {
    labels[match l {
        Lang::Zh => 0,
        Lang::ZhHans => 1,
        Lang::Ja => 2,
        Lang::En => 3,
        Lang::Ko => 4,
    }]
}

#[derive(Clone, Copy)]
enum Source {
    Slider(K),
    Toggle(Labels),
    Antialias,
    Material(Labels, i32, i32, &'static str),
}
#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Requires {
    Any,
    Paint,
    #[serde(rename = "material")]
    HasTip,
    Dual,
    Grain,
    Ribbon,
}

struct Field {
    op: u32,
    page: usize,
    key: &'static str,
    source: Source,
    requires: Requires,
}
const fn field(
    op: u32,
    page: usize,
    key: &'static str,
    source: Source,
    requires: Requires,
) -> Field {
    Field {
        op,
        page,
        key,
        source,
        requires,
    }
}

use K::Detail;
use Requires::*;
use Source::*;
#[rustfmt::skip]
static FIELDS:[Field;45]=[
    field(44, 0, "flow", Slider(K::Flow), Any),
    field(43, 0, "stabilizer", Slider(K::Stabilizer), Any),
    field(401, 0, "hardness", Slider(K::Hardness), Any),
    field(400, 0, "spacing", Slider(K::Spacing), Any),
    field(407, 0, "antialias", Antialias, Any),
    field(408, 0, "buildUp", Toggle(["疊色","叠色","重ね塗り","Build up","덧칠"]), Any),

    field(402, 1, "minimum", Slider(K::Minimum), Any),
    field(403, 1, "pressureOpacity", Slider(K::Pressure), Any),
    field(404, 1, "curve", Slider(K::Curve), Any),
    field(411, 1, "tilt", Toggle(["感應傾斜","感应倾斜","傾き","Tilt","기울기"]), Any),
    field(900, 1, "entry", Slider(Detail(D::Entry)), Any),
    field(901, 1, "exit", Slider(Detail(D::Exit)), Any),

    field(405, 2, "aspect", Slider(K::Aspect), Any),
    field(406, 2, "angle", Slider(K::Angle), Any),
    field(902, 2, "speedSize", Slider(Detail(D::SpeedSize)), Any),
    field(903, 2, "speedOpacity", Slider(Detail(D::SpeedOpacity)), Any),
    field(904, 2, "speedCurve", Slider(Detail(D::SpeedCurve)), Any),
    field(924, 2, "ribbon", Toggle(["緞帶模式","丝带模式","リボン","Ribbon","리본"]), Ribbon),
    field(929, 2, "reverseX", Toggle(["水平翻轉","水平翻转","左右反転","Flip horizontally","좌우 반전"]), HasTip),
    field(930, 2, "reverseY", Toggle(["垂直翻轉","垂直翻转","上下反転","Flip vertically","상하 반전"]), HasTip),

    field(916, 3, "mix", Toggle(["混色","混色","下地混色","Mix colours","바탕색 혼합"]), Paint),
    field(917, 3, "amount", Slider(K::CspAmount), Paint),
    field(918, 3, "density", Slider(K::CspDensity), Paint),
    field(919, 3, "stretch", Slider(K::CspStretch), Paint),
    field(920, 3, "bleed", Slider(K::CspBleed), Paint),
    field(921, 3, "perceptual", Toggle(["感知混色","感知混色","知覚的混色","Perceptual mixing","지각 혼색"]), Paint),
    field(922, 3, "fineBlend", Toggle(["細緻暈染","精细晕染","高品質なにじみ","Fine blending","고품질 번짐"]), Paint),
    field(923, 3, "vivid", Toggle(["鮮明邊界","鲜明边缘","水彩境界を鮮やかに","Vivid edge","선명한 수채 경계"]), Paint),

    field(410, 4, "edge", Slider(Detail(D::Edge)), Paint),
    field(908, 4, "edgePower", Slider(Detail(D::EdgePower)), Paint),
    field(409, 4, "grain", Slider(Detail(D::Grain)), Any),
    field(905, 4, "period", Slider(Detail(D::Period)), Any),
    field(906, 4, "paperAngle", Slider(Detail(D::PaperAngle)), Any),
    field(907, 4, "relief", Slider(Detail(D::Relief)), Any),

    field(909, 5, "particles", Slider(Detail(D::Particles)), Any),
    field(910, 5, "particleSize", Slider(Detail(D::ParticleSize)), Any),
    field(911, 5, "scatterBias", Slider(Detail(D::ScatterBias)), Any),
    field(912, 5, "scatterTurn", Slider(Detail(D::ScatterTurn)), Any),

    field(913, 6, "dualDepth", Slider(Detail(D::DualDepth)), Dual),
    field(914, 6, "dualScale", Slider(Detail(D::DualScale)), Dual),
    field(915, 6, "dualAngle", Slider(Detail(D::DualAngle)), Dual),

    field(925, 7, "grainDepth", Material(["素材紋理深度","素材纹理深度","テクスチャ濃度","Texture depth","질감 농도"],0,100,"%"), Grain),
    field(926, 7, "grainScale", Material(["素材紋理縮放","素材纹理缩放","テクスチャ倍率","Texture scale","질감 배율"],1,1000,"%"), Grain),
    field(927, 7, "grainAngle", Material(["素材紋理角度","素材纹理角度","テクスチャ角度","Texture angle","질감 각도"],0,360,"°"), Grain),
    field(928, 7, "invertGrain", Toggle(["反轉紋理","反转纹理","テクスチャ反転","Invert texture","질감 반전"]), Grain),
];

impl Field {
    // Hosts show (raw + offset) / scale. Do not change saved integer IDs
    // or remap existing workspaces that use unsigned angular positions.
    fn scale(&self) -> i32 {
        match self.op {
            404 | 904 => 100,
            909 | 910 => 10,
            _ => 1,
        }
    }
    fn offset(&self) -> i32 {
        match self.op {
            902 | 903 | 911 => -100,
            906 | 915 | 927 => -180,
            _ => 0,
        }
    }
    fn range(&self) -> [i32; 2] {
        match self.source {
            Slider(K::Angle) => [0, 359],
            Slider(knob) => knob
                .limits()
                .map(|n| (n * self.scale() as f32).round() as i32 - self.offset()),
            Toggle(_) => [0, 1],
            Antialias => [0, 3],
            Material(_, min, max, _) => [min, max],
        }
    }
    fn spec(&self, lang: Lang) -> Spec {
        let [min, max] = self.range();
        let scale = self.scale();
        let (title, kind, unit, step, labels): (_, _, _, i32, &[Labels]) = match self.source {
            Slider(k) => (
                k.title(lang),
                "range",
                k.unit().trim(),
                (k.step() * scale as f32).round().max(1.) as i32,
                &[],
            ),
            Toggle(names) => (localized(names, lang), "toggle", "", 1, &SWITCH),
            Antialias => (
                localized(
                    [
                        "抗鋸齒",
                        "抗锯齿",
                        "アンチエイリアス",
                        "Anti-aliasing",
                        "안티에일리어싱",
                    ],
                    lang,
                ),
                "choice",
                "",
                1,
                &AA,
            ),
            Material(names, _, _, unit) => (localized(names, lang), "range", unit, 1, &[]),
        };
        Spec {
            op: self.op,
            key: self.key,
            group: localized(PAGES[self.page], lang),
            page: self.page,
            title,
            kind,
            min,
            max,
            unit,
            step,
            scale,
            offset: self.offset(),
            reset: RESET,
            default_info: default_info(self.op),
            requires: self.requires,
            options: labels.iter().map(|label| localized(*label, lang)).collect(),
        }
    }
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Spec {
    op: u32,
    key: &'static str,
    group: &'static str,
    page: usize,
    title: &'static str,
    kind: &'static str,
    min: i32,
    max: i32,
    step: i32,
    unit: &'static str,
    scale: i32,
    offset: i32,
    reset: i32,
    default_info: u32,
    requires: Requires,
    options: Vec<&'static str>,
}

pub const RESET: i32 = -1;
pub const fn default_info(op: u32) -> u32 {
    match op {
        43 | 44 => 101,
        400..=411 => 1000,
        900..=930 => 65535,
        _ => 0,
    }
}
pub fn in_range(op: u32, v: i32) -> bool {
    FIELDS.iter().find(|f| f.op == op).is_some_and(|f| {
        let [min, max] = f.range();
        (min..=max).contains(&v)
    })
}

/// Windows keeps its exact floating-point controls and only enables colour
/// sliders in the active mixing pane. Host editor actions live outside this list.
pub fn desktop_enabled(knob: K, mixing: bool, dual: bool) -> bool {
    let field = FIELDS
        .iter()
        .find(|f| matches!(f.source, Slider(k) if k == knob));
    match field.map(|f| f.requires) {
        Some(Dual) => dual,
        Some(Paint) if K::CSP.contains(&knob) => mixing,
        _ => true,
    }
}

pub fn catalog(lang: Lang) -> String {
    let rows: Vec<_> = FIELDS.iter().map(|f| f.spec(lang)).collect();
    serde_json::to_string(&rows).expect("static brush metadata is serializable")
}
