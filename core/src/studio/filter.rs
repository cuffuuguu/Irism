//! Offline layer filters. A job owns an immutable copy-on-write snapshot. Worker
//! threads never touch the document. Preview and commit share the output tiles.
use super::*;
use std::sync::atomic::AtomicBool;

mod kernel;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Effect {
    Posterize,
    Duotone,
    WhiteAlpha,
    Silver,
    Faded,
    SplitTone,
    Dots,
    Contour,
    Grain,
    Canvas,
    Mosaic,
    Chroma,
    Surface,
    Motion,
    Wave,
    Swirl,
    Sharpen,
    Unsharp,
}
use Effect::*;

#[derive(Clone, Copy, Debug)]
pub struct FilterControl {
    pub label: &'static str,
    pub min: i32,
    pub max: i32,
    pub initial: i32,
}

#[derive(Clone, Debug)]
pub struct FilterPanel {
    pub id: &'static str,
    pub title: &'static str,
    pub controls: Vec<FilterControl>,
    effect: Effect,
}

impl FilterPanel {
    pub fn lookup(id: &str, l: Lang) -> Option<Self> {
        let field = |label, min, max, initial| FilterControl {
            label,
            min,
            max,
            initial,
        };
        let angle = field(l.text("角度 °", "角度 °", "Angle °"), -180, 180, 0);
        let radius = l.text("半徑 px", "半径 px", "Radius px");
        let amount = l.text("強度 %", "強さ %", "Amount %");
        let pitch = l.text("間距 px", "間隔 px", "Pitch px");
        let contrast = l.text("對比 %", "コントラスト %", "Contrast %");
        let grain = l.text("顆粒 %", "粒状感 %", "Grain %");
        let (id, effect, title, mut controls) = match id {
            "fx.posterize" => (
                "fx.posterize",
                Posterize,
                l.text("色調分離", "階調化", "Posterize"),
                vec![field(
                    l.text("每色階數", "チャンネルごとの階調", "Levels per channel"),
                    2,
                    64,
                    6,
                )],
            ),
            "fx.white_alpha" => (
                "fx.white_alpha",
                WhiteAlpha,
                l.text(
                    "紙白轉透明",
                    "白地を透明に変換",
                    "White paper to transparency",
                ),
                vec![field(
                    l.text("紙張白點", "紙の白点", "Paper white point"),
                    128,
                    255,
                    255,
                )],
            ),
            "fx.duotone" => (
                "fx.duotone",
                Duotone,
                l.text(
                    "雙色調・前景色與背景色",
                    "二色調・描画色と背景色",
                    "Duotone · foreground and background",
                ),
                vec![field(
                    l.text("中間調 %", "中間調 %", "Midpoint %"),
                    1,
                    99,
                    50,
                )],
            ),
            "fx.silver" => (
                "fx.silver",
                Silver,
                l.text("銀鹽黑白", "銀塩モノクロ", "Silver monochrome"),
                vec![field(contrast, -50, 100, 20), field(grain, 0, 100, 12)],
            ),
            "fx.faded" => (
                "fx.faded",
                Faded,
                l.text("褪色底片", "退色フィルム", "Faded film"),
                vec![
                    field(l.text("褪色 %", "退色 %", "Fade %"), 0, 100, 45),
                    field(grain, 0, 100, 10),
                ],
            ),
            "fx.split" => (
                "fx.split",
                SplitTone,
                l.text(
                    "冷調陰影、暖調亮部",
                    "寒色の影と暖色の光",
                    "Cool shadows, warm highlights",
                ),
                vec![
                    field(l.text("陰影 %", "シャドウ %", "Shadows %"), 0, 100, 45),
                    field(l.text("亮部 %", "ハイライト %", "Highlights %"), 0, 100, 35),
                ],
            ),
            "fx.dots" => (
                "fx.dots",
                Dots,
                l.text("圓形網點", "円形網点", "Round halftone"),
                vec![
                    field(pitch, 2, 96, 9),
                    FilterControl {
                        initial: 45,
                        ..angle
                    },
                ],
            ),
            "fx.contour" => (
                "fx.contour",
                Contour,
                l.text("擷取輪廓", "輪郭抽出", "Extract contours"),
                vec![field(
                    l.text("靈敏度 %", "感度 %", "Sensitivity %"),
                    1,
                    500,
                    160,
                )],
            ),
            "fx.grain" => (
                "fx.grain",
                Grain,
                l.text("單色顆粒", "モノクロノイズ", "Monochrome grain"),
                vec![
                    field(grain, 0, 100, 25),
                    field(
                        l.text("顆粒尺寸 px", "粒のサイズ px", "Grain size px"),
                        1,
                        12,
                        1,
                    ),
                ],
            ),
            "fx.canvas" => (
                "fx.canvas",
                Canvas,
                l.text("畫布紋理", "キャンバス地", "Canvas weave"),
                vec![field(pitch, 3, 64, 5), field(amount, 0, 100, 30)],
            ),
            "fx.mosaic" => (
                "fx.mosaic",
                Mosaic,
                l.text("馬賽克", "モザイク", "Mosaic"),
                vec![field(
                    l.text("方塊尺寸 px", "ブロックサイズ px", "Block size px"),
                    2,
                    128,
                    12,
                )],
            ),
            "fx.chroma" => (
                "fx.chroma",
                Chroma,
                l.text("色差", "色収差", "Chromatic aberration"),
                vec![
                    field(l.text("偏移 px", "ずれ px", "Offset px"), 1, 96, 4),
                    angle,
                ],
            ),
            "fx.surface" => (
                "fx.surface",
                Surface,
                l.text("保留邊緣模糊", "ぼかし（境界を保持）", "Surface blur"),
                vec![
                    field(radius, 1, 6, 3),
                    field(
                        l.text("色差容許值", "色の許容差", "Colour tolerance"),
                        1,
                        255,
                        30,
                    ),
                ],
            ),
            "fx.motion" => (
                "fx.motion",
                Motion,
                l.text("動態模糊", "移動ぼかし", "Motion blur"),
                vec![
                    field(l.text("距離 px", "距離 px", "Distance px"), 1, 64, 12),
                    angle,
                ],
            ),
            "fx.wave" => (
                "fx.wave",
                Wave,
                l.text("波浪", "波形", "Wave"),
                vec![
                    field(l.text("振幅 px", "振幅 px", "Amplitude px"), 1, 128, 8),
                    field(l.text("波長 px", "波長 px", "Wavelength px"), 4, 1024, 96),
                    angle,
                ],
            ),
            "fx.swirl" => (
                "fx.swirl",
                Swirl,
                l.text("漩渦", "渦巻き", "Twirl"),
                vec![
                    FilterControl {
                        min: -720,
                        max: 720,
                        initial: 90,
                        ..angle
                    },
                    field(l.text("半徑 %", "半径 %", "Radius %"), 1, 200, 100),
                ],
            ),
            "fx.sharpen" => (
                "fx.sharpen",
                Sharpen,
                l.text("銳化", "シャープ", "Sharpen"),
                vec![field(amount, 0, 300, 75)],
            ),
            "fx.unsharp" => (
                "fx.unsharp",
                Unsharp,
                l.text("遮色片銳利化", "アンシャープマスク", "Unsharp mask"),
                vec![
                    field(radius, 1, 16, 3),
                    field(amount, 0, 500, 120),
                    field(l.text("閾值", "しきい値", "Threshold"), 0, 255, 4),
                ],
            ),
            _ => return None,
        };
        controls.push(field(
            l.text("混合比例 %", "適用量 %", "Mix %"),
            0,
            100,
            100,
        ));
        Some(Self {
            id,
            effect,
            title,
            controls,
        })
    }

    pub fn defaults(&self) -> String {
        self.controls
            .iter()
            .map(|v| v.initial.to_string())
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn parse(&self, input: &str) -> Option<[i32; 4]> {
        let mut out = [0; 4];
        let mut tokens = input
            .split(|c: char| c.is_whitespace() || matches!(c, ',' | '，' | '、' | '%'))
            .filter(|s| !s.is_empty());
        for (i, c) in self.controls.iter().enumerate() {
            let value = match tokens.next() {
                Some(t) => t.parse::<i32>().ok()?,
                None if input.is_empty() || i + 1 == self.controls.len() => c.initial,
                None => return None,
            };
            if !(c.min..=c.max).contains(&value) {
                return None;
            }
            out[if i + 1 == self.controls.len() { 3 } else { i }] = value;
        }
        tokens.next().is_none().then_some(out)
    }
}

pub(super) fn filter_menus(l: Lang, menus: &mut Vec<Menu>) {
    let groups: &[(&str, &str, &[&str])] = &[
        (
            "fx.colors",
            l.text("色彩濾鏡", "色調補正", "Colour filters"),
            &["fx.posterize", "fx.duotone", "fx.white_alpha"],
        ),
        (
            "fx.gallery",
            l.text("濾鏡庫", "フィルターギャラリー", "Filter gallery"),
            &["fx.silver", "fx.faded", "fx.split"],
        ),
        (
            "cleanup",
            l.text("修正線稿", "線画修正", "Correct line art"),
            &[],
        ),
        (
            "fx.render",
            l.text("描繪", "描画", "Render"),
            &["fx.dots", "fx.contour"],
        ),
        (
            "fx.effects",
            l.text("效果", "効果", "Effects"),
            &["fx.chroma", "fx.grain", "fx.canvas", "fx.mosaic"],
        ),
        (
            "fx.blur",
            l.text("模糊", "ぼかし", "Blur"),
            &["fx.surface", "fx.motion"],
        ),
        (
            "fx.warp",
            l.text("變形", "変形", "Distort"),
            &["fx.wave", "fx.swirl"],
        ),
        (
            "fx.sharp",
            l.text("銳化", "シャープ", "Sharpen"),
            &["fx.sharpen", "fx.unsharp"],
        ),
    ];
    let mut root = Menu::new("filter", l.text("濾鏡", "フィルター", "Filter"));
    for &(key, title, _) in groups {
        root.add(&format!("menu.{key}"), title).divider = key == "cleanup";
    }
    menus.push(root);
    for &(key, title, ids) in groups {
        if key == "cleanup" {
            continue;
        } // Supplied by the line correction module.
        let mut m = Menu::new(key, title);
        match key {
            "fx.colors" => {
                m.field(
                    "hsv",
                    l.text(
                        "色相、飽和度 %、亮度 % 的增減",
                        "色相、彩度 %、明度 % の増減",
                        "Hue°, saturation %, brightness % offsets",
                    ),
                    "0 0 0",
                );
                m.field(
                    "levels",
                    l.text(
                        "色階　黑點、白點、中間調",
                        "レベル　黒、白、ガンマ",
                        "Levels · black, white, gamma",
                    ),
                    "0 255 1",
                );
                m.field(
                    "balance",
                    l.text(
                        "色彩平衡　R、G、B 增減",
                        "カラーバランス　RGB 増減",
                        "Colour balance · R G B shifts",
                    ),
                    "0 0 0",
                );
                m.add("invert", l.text("色彩反轉", "階調の反転", "Invert colours"));
                m.add("grey", l.text("灰階", "グレースケール", "Greyscale"));
                m.field(
                    "threshold",
                    l.text("二值化　閾值", "二値化　しきい値", "Threshold"),
                    "128",
                );
            }
            "fx.render" => {
                m.field(
                    "tone",
                    l.text(
                        "網點　間距 px、角度",
                        "トーン　間隔 px、角度",
                        "Halftone · pitch, angle",
                    ),
                    "8 45",
                );
            }
            "fx.blur" => {
                m.field(
                    "blur",
                    l.text(
                        "高斯模糊　半徑 px",
                        "ガウスぼかし　半径 px",
                        "Gaussian blur · radius",
                    ),
                    "3",
                );
            }
            _ => {}
        }
        for &id in ids {
            let spec = FilterPanel::lookup(id, l).unwrap();
            m.field(id, &format!("{}…", spec.title), spec.defaults());
        }
        menus.push(m);
    }
}

pub struct FilterJob {
    source: Snapshot,
    selection: Option<Selection>,
    effect: Effect,
    values: [i32; 4],
    fg: Rgb,
    bg: Rgb,
}

pub struct FilterResult {
    source: Snapshot,
    selection: Option<Selection>,
    output: Ink,
}

impl Studio {
    pub fn filter_job(&self, id: &str, input: &str) -> Result<Option<FilterJob>, String> {
        let lang = self.lang();
        let (effect, values) = FilterPanel::lookup(id, lang)
            .and_then(|p| p.parse(input.trim()).map(|args| (p.effect, args)))
            .ok_or_else(|| {
                lang.text(
                    "請檢查濾鏡數值與範圍。",
                    "フィルターの値と範囲を確認してください。",
                    "Check filter values and ranges.",
                )
                .to_owned()
            })?;
        let d = self.doc();
        if self.busy()
            || self.e.target() != Target::Pixels
            || !d.editable(d.active)
            || d.current().kind != Kind::Paint
            || d.layers[d.active].tiles.is_empty()
        {
            return Ok(None);
        }
        if effect == WhiteAlpha && d.current().alpha_lock {
            return Err(lang
                .text(
                    "請先解除透明像素鎖定。",
                    "透明ピクセルのロックを解除してください。",
                    "Unlock transparent pixels first.",
                )
                .to_owned());
        }
        Ok(Some(FilterJob {
            source: d.clone(),
            selection: self.e.selection.clone(),
            effect,
            values,
            fg: self.brush.rgb,
            bg: self.bg,
        }))
    }
}

impl FilterJob {
    pub fn preview_transparency(&self) -> bool {
        self.effect == WhiteAlpha
    }

    pub fn run(self) -> Option<FilterResult> {
        self.run_cancellable(&AtomicBool::new(false))
    }

    pub fn run_cancellable(self, cancelled: &AtomicBool) -> Option<FilterResult> {
        let output = kernel::render(&self, cancelled)?;
        Some(FilterResult {
            source: self.source,
            selection: self.selection,
            output,
        })
    }
}

impl FilterResult {
    /// Preview uses its own history and dirty set. No undo, version or autosave
    /// changes are made to the live engine until the user accepts the result.
    pub fn preview(&self) -> Engine {
        let mut state = self.source.clone();
        let index = state.active;
        state.layers[index].tiles = self.output.clone();
        let mut preview = Engine::from_snapshot(state);
        preview.selection = self.selection.clone();
        preview
    }

    pub fn commit(self, e: &mut Engine) -> bool {
        let d = e.doc();
        let src = &self.source;
        if e.target() != Target::Pixels
            || d.id() != src.id()
            || d.version() != src.version()
            || d.page_index() != src.page_index()
            || d.current().id != src.current().id
            || d.w != src.w
            || d.h != src.h
            || !d.editable(d.active)
            || e.selection != self.selection
        {
            return false;
        }
        // Independently opened copies may share IDs and version numbers.
        let orig = &src.layers[src.active].tiles;
        let live = &d.layers[d.active].tiles;
        if orig.len() != live.len()
            || !orig
                .iter()
                .all(|(k, t)| live.get(k).is_some_and(|v| Arc::ptr_eq(v, t)))
        {
            return false;
        }
        e.edit(|s| {
            let i = s.active;
            s.layers[i].tiles = self.output;
            true
        })
    }
}
