//! Shared adjustment controls. The desktop panel and both native clients
//! feed the same command parser. Numeric IDs are stable across languages.
use crate::{FilterControl, FilterPanel, Lang, ToneAdjustment as T, ToneControl};
use serde::Serialize;

const EFFECTS: [&str; 18] = [
    "fx.sharpen",
    "fx.mosaic",
    "fx.grain",
    "fx.contour",
    "fx.chroma",
    "fx.surface",
    "fx.dots",
    "fx.motion",
    "fx.wave",
    "fx.swirl",
    "fx.unsharp",
    "fx.canvas",
    "fx.faded",
    "fx.silver",
    "fx.duotone",
    "fx.split",
    "fx.white_alpha",
    "fx.posterize",
];

#[cfg(any(feature = "experimental-workspace", test))]
pub(crate) fn effect_id(op: u32) -> Option<&'static str> {
    EFFECTS.get(op.checked_sub(311)? as usize).copied()
}

/// A legacy single-argument shortcut overrides just the first control.
/// Full dialogs submit all fields in desktop order, including the final mix.
pub(crate) fn defaults(controls: &[FilterControl], first: Option<i32>) -> String {
    controls
        .iter()
        .enumerate()
        .map(|(i, c)| {
            if i == 0 {
                first.unwrap_or(c.initial)
            } else {
                c.initial
            }
        })
        .map(|v| v.to_string())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The kernel reserves slot 3 for mix, regardless of control count.
pub(crate) fn parse(controls: &[FilterControl], input: &str) -> Option<[i32; 4]> {
    if !(1..=4).contains(&controls.len()) {
        return None;
    }
    let mut out = [0; 4];
    let mut tokens = input
        .split(|c: char| c.is_whitespace() || matches!(c, ',' | '，' | '、' | '%'))
        .filter(|s| !s.is_empty());
    for (i, c) in controls.iter().enumerate() {
        let value = match tokens.next() {
            Some(t) => t.parse::<i32>().ok()?,
            None if input.is_empty() || i + 1 == controls.len() => c.initial,
            None => return None,
        };
        if !(c.min..=c.max).contains(&value) {
            return None;
        }
        out[if i + 1 == controls.len() { 3 } else { i }] = value;
    }
    tokens.next().is_none().then_some(out)
}

#[derive(Serialize)]
struct Field {
    title: &'static str,
    min: i32,
    max: i32,
    initial: i32,
}
impl From<FilterControl> for Field {
    fn from(v: FilterControl) -> Self {
        Self {
            title: v.label,
            min: v.min,
            max: v.max,
            initial: v.initial,
        }
    }
}
impl From<ToneControl> for Field {
    fn from(v: ToneControl) -> Self {
        Self {
            title: v.title,
            min: v.min,
            max: v.max,
            initial: v.value,
        }
    }
}
#[derive(Serialize)]
struct Item {
    op: u32,
    kind: &'static str,
    title: &'static str,
    fields: Vec<Field>,
    unit: &'static str,
    options: Vec<&'static str>,
    tool: u32,
}
impl Item {
    fn new(op: u32, title: &'static str) -> Self {
        Self {
            op,
            kind: "command",
            title,
            fields: Vec::new(),
            unit: "",
            options: Vec::new(),
            tool: 0,
        }
    }
    fn number(
        op: u32,
        title: &'static str,
        min: i32,
        max: i32,
        initial: i32,
        unit: &'static str,
    ) -> Self {
        Self {
            kind: "number",
            fields: vec![Field {
                title,
                min,
                max,
                initial,
            }],
            unit,
            ..Self::new(op, title)
        }
    }
    fn dialog(op: u32, title: &'static str, fields: Vec<Field>) -> Self {
        Self {
            kind: "dialog",
            fields,
            ..Self::new(op, title)
        }
    }
}

#[derive(Serialize)]
struct Group {
    section: &'static str,
    title: &'static str,
    items: Vec<Item>,
}

fn five(l: Lang, values: [&'static str; 5]) -> &'static str {
    values[match l {
        Lang::Zh => 0,
        Lang::ZhHans => 1,
        Lang::Ja => 2,
        Lang::En => 3,
        Lang::Ko => 4,
    }]
}

pub(crate) const GAUSSIAN: (i32, i32, i32) = (1, 96, 3);
pub(crate) const DIAMETER: (i32, i32, i32) = (6, 1024, 160);
pub(crate) const STRENGTH: (i32, i32, i32) = (1, 100, 65);

fn filter_items(l: Lang) -> Vec<Item> {
    let (min, max, initial) = GAUSSIAN;
    let mut items = vec![Item::number(
        310,
        five(
            l,
            [
                "高斯模糊半徑",
                "高斯模糊半径",
                "ガウスぼかしの半径",
                "Gaussian blur radius",
                "가우시안 흐림 반경",
            ],
        ),
        min,
        max,
        initial,
        " px",
    )];
    for (i, &id) in EFFECTS.iter().enumerate() {
        let panel = FilterPanel::lookup(id, l).expect("registered desktop filter");
        let fields = panel.controls.into_iter().map(Field::from).collect();
        items.push(Item::dialog(311 + i as u32, panel.title, fields));
    }
    items
}

fn liquid_items(l: Lang) -> Vec<Item> {
    let mut items = Vec::new();
    for (index, words) in [
        ["推移", "推移", "ゆがみ", "Push", "밀기"],
        ["膨脹", "膨胀", "膨張", "Expand", "팽창"],
        ["收縮", "收缩", "収縮", "Pinch", "수축"],
        ["旋轉扭曲", "旋转扭曲", "渦巻き", "Twirl", "회전 왜곡"],
    ]
    .into_iter()
    .enumerate()
    {
        items.push(Item {
            kind: "tool",
            ..Item::new(index as u32 + 16, five(l, words))
        });
    }
    for (op, label, (lo, hi, n), unit) in [
        (
            335,
            [
                "液化筆徑",
                "液化笔径",
                "ブラシサイズ",
                "Liquify size",
                "브러시 크기",
            ],
            DIAMETER,
            " px",
        ),
        (
            336,
            ["力度", "力度", "強さ", "Strength", "강도"],
            STRENGTH,
            "%",
        ),
    ] {
        items.push(Item {
            kind: "setting",
            ..Item::number(op, five(l, label), lo, hi, n, unit)
        });
    }
    items.push(Item {
        kind: "choice",
        tool: 19,
        options: vec![
            five(
                l,
                ["順時針", "顺时针", "時計回り", "Clockwise", "시계 방향"],
            ),
            five(
                l,
                [
                    "逆時針",
                    "逆时针",
                    "反時計回り",
                    "Counterclockwise",
                    "반시계 방향",
                ],
            ),
        ],
        ..Item::new(
            337,
            five(
                l,
                [
                    "旋轉方向",
                    "旋转方向",
                    "回転方向",
                    "Rotation direction",
                    "회전 방향",
                ],
            ),
        )
    });
    items
}

fn multi_tone(op: u32) -> Option<T> {
    T::preset(match op {
        295 => "tone.levels",
        296 => "tone.curves",
        303 => "tone.screen",
        307 => "tone.balance",
        _ => return None,
    })
}

/// Only controls described in the schema accept a complete numeric tuple.
/// Validate as signed numbers before narrowing to the document representation.
#[cfg(any(feature = "experimental-workspace", test))]
pub(crate) fn tone_values(op: u32, text: &str) -> Option<T> {
    if text.len() > 128 {
        return None;
    }
    let tone = multi_tone(op)?;
    let values = text
        .split_whitespace()
        .map(str::parse)
        .collect::<Result<Vec<i32>, _>>()
        .ok()?;
    tone.with_values(&values)
}

fn tone_items(l: Lang) -> Vec<Item> {
    let mut items = Vec::new();
    for op in 290..=307 {
        if let Some(template) = multi_tone(op) {
            let mut controls = template.controls(l);
            match op {
                295 => controls[2].value = 115,
                296 => controls[2].value = 144,
                _ => {}
            }
            items.push(Item::dialog(
                op,
                template.title(l),
                controls.into_iter().map(Field::from).collect(),
            ));
            continue;
        }
        let (template, index, unit) = match op {
            290 => (T::Brightness(10, 0), 0, "%"),
            291 => (T::Brightness(0, 12), 1, "%"),
            292 => (T::Hsv(15, 0, 0), 0, "°"),
            293 => (T::Hsv(0, 12, 0), 1, "%"),
            294 => (T::Hsv(0, 0, 10), 2, "%"),
            297 => {
                items.push(Item::number(
                    op,
                    five(l, ["冷暖", "冷暖", "色温度", "Warmth", "색온도"]),
                    -100,
                    100,
                    12,
                    "%",
                ));
                continue;
            }
            298 | 299 | 302 => {
                let tone = match op {
                    298 => T::Greyscale,
                    299 => T::Invert,
                    _ => T::GradientMap(crate::GradientMap::DEFAULT),
                };
                items.push(Item::new(op, tone.title(l)));
                continue;
            }
            300 => (T::Posterize(6), 0, ""),
            301 => (T::Threshold(128), 0, ""),
            304..=306 => {
                let title = five(
                    l,
                    [
                        [
                            "紅色曲線中點",
                            "红色曲线中点",
                            "赤の中間点",
                            "Red midpoint",
                            "빨강 곡선 중간점",
                        ],
                        [
                            "綠色曲線中點",
                            "绿色曲线中点",
                            "緑の中間点",
                            "Green midpoint",
                            "초록 곡선 중간점",
                        ],
                        [
                            "藍色曲線中點",
                            "蓝色曲线中点",
                            "青の中間点",
                            "Blue midpoint",
                            "파랑 곡선 중간점",
                        ],
                    ][(op - 304) as usize],
                );
                items.push(Item::number(op, title, 0, 255, 144, ""));
                continue;
            }
            _ => unreachable!(),
        };
        let field = template.controls(l)[index];
        let title = match op {
            300 | 301 => template.title(l),
            294 => five(l, ["明度", "明度", "明度", "Value", "명도"]),
            _ => field.title.trim_end_matches([' ', '°', '%']),
        };
        items.push(Item::number(
            op,
            title,
            field.min,
            field.max,
            field.value,
            unit,
        ));
    }
    items
}

fn groups(l: Lang) -> [Group; 4] {
    [
        Group {
            section: "tone",
            title: five(
                l,
                [
                    "新增調色圖層",
                    "新建调色图层",
                    "色調補正レイヤーを追加",
                    "New adjustment layer",
                    "색조 보정 레이어 추가",
                ],
            ),
            items: tone_items(l),
        },
        Group {
            section: "tone",
            title: five(
                l,
                [
                    "目前圖層",
                    "当前图层",
                    "編集中のレイヤー",
                    "Current layer",
                    "현재 레이어",
                ],
            ),
            items: vec![
                Item::new(
                    235,
                    five(
                        l,
                        [
                            "線條轉前景色",
                            "线条转前景色",
                            "線を描画色に変更",
                            "Convert lines to foreground",
                            "선을 전경색으로 변경",
                        ],
                    ),
                ),
                Item::new(
                    236,
                    five(
                        l,
                        [
                            "亮度轉透明度",
                            "亮度转透明度",
                            "輝度を透明度に変換",
                            "Brightness to opacity",
                            "휘도를 투명도로 변환",
                        ],
                    ),
                ),
            ],
        },
        Group {
            section: "liquify",
            title: l.text("液化", "ゆがみ", "Liquify"),
            items: liquid_items(l),
        },
        Group {
            section: "filters",
            title: five(
                l,
                [
                    "圖層濾鏡",
                    "图层滤镜",
                    "レイヤーフィルター",
                    "Layer filters",
                    "레이어 필터",
                ],
            ),
            items: filter_items(l),
        },
    ]
}
pub fn catalog(lang: Lang) -> String {
    serde_json::to_string(&groups(lang)).expect("only static names and numeric controls")
}
