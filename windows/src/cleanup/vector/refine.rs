//! Vector line corrections. Settings are tool state, independent of the
//! artwork and of the active pen's pressure curve and diameter.
use super::*;

pub(super) const PINCH: u16 = 38155;
pub(super) const SIMPLIFY: u16 = 38156;
const SHAPE: u16 = 38157;
const PRESSURE: u16 = 38158;
const BOTH: u16 = 38159;
const THICKEN: u16 = 38160;
const THIN: u16 = 38161;
const SMOOTH: u16 = 38162;
const SHARPEN: u16 = 38163;
pub(super) const CONTACT: u16 = 38164;
const LOCK_ENDS: u16 = 38165;
const PINCH_RADIUS: u16 = 38166;
const TOLERANCE: u16 = 38167;
const BRUSH_RADIUS: u16 = 38168;
const TIP_SELECTED: u16 = 38170;
const TIP_LAYER: u16 = 38174;
const TIPS: [VectorTip; 4] = [
    VectorTip::Round,
    VectorTip::Chisel,
    VectorTip::Pencil,
    VectorTip::Airbrush,
];

#[derive(Clone, Copy)]
pub(super) struct Settings {
    pub lock_ends: bool,
    pub pinch_radius: f32,
    pub tolerance: f32,
    pub radius: f32,
    pub eraser: u16,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            lock_ends: true,
            pinch_radius: 36.,
            tolerance: 1.,
            radius: 12.,
            eraser: TRIM,
        }
    }
}

pub(super) fn is_mode(cmd: u16) -> bool {
    (PINCH..=CONTACT).contains(&cmd)
}

pub(super) fn label(l: Lang, cmd: u16) -> &'static str {
    localized(
        l,
        match cmd {
            PINCH => [
                "捏住向量線",
                "捏住矢量线",
                "ベクター線つまみ",
                "Pinch line",
                "벡터선 집기",
            ],
            SIMPLIFY => [
                "簡化控制點",
                "简化控制点",
                "ベクター線簡略化",
                "Simplify stroke",
                "벡터선 단순화",
            ],
            SHAPE => [
                "重描線形",
                "重描线形",
                "ベクター線描き直し",
                "Redraw path",
                "벡터선 다시 그리기",
            ],
            PRESSURE => [
                "重描筆壓線寬",
                "重描压感线宽",
                "線幅描き直し",
                "Redraw pressure widths",
                "필압으로 선 폭 다시 그리기",
            ],
            BOTH => [
                "重描線形與筆壓",
                "重描线形与压感",
                "線と筆圧を描き直す",
                "Redraw path and pressure",
                "선과 필압 다시 그리기",
            ],
            THICKEN => [
                "局部加粗",
                "局部加粗",
                "線幅修正（太く）",
                "Thicken locally",
                "부분 굵게",
            ],
            THIN => [
                "局部變細",
                "局部变细",
                "線幅修正（細く）",
                "Thin locally",
                "부분 가늘게",
            ],
            SMOOTH => [
                "圓滑轉角",
                "平滑转角",
                "角を丸める",
                "Round bends",
                "모서리 둥글게",
            ],
            SHARPEN => [
                "銳化轉角",
                "锐化转角",
                "角を鋭くする",
                "Sharpen bends",
                "모서리 날카롭게",
            ],
            CONTACT => [
                "只擦除接觸範圍",
                "仅擦除接触范围",
                "触れた部分を消去",
                "Erase touched portions",
                "닿은 부분만 지우기",
            ],
            LOCK_ENDS => [
                "捏線時固定端點",
                "捏线时固定端点",
                "つまむときに両端を固定",
                "Pin stroke ends",
                "집을 때 양 끝 고정",
            ],
            PINCH_RADIUS => [
                "捏線影響半徑 (px)",
                "捏线影响半径 (px)",
                "つまみ範囲の半径 (px)",
                "Pinch radius (px)",
                "집기 반경 (px)",
            ],
            TOLERANCE => [
                "簡化容許誤差 (px)",
                "简化容许误差 (px)",
                "簡略化の許容誤差 (px)",
                "Simplification tolerance (px)",
                "단순화 허용 오차 (px)",
            ],
            BRUSH_RADIUS => [
                "修線與橡皮擦半徑 (px)",
                "修线与橡皮擦半径 (px)",
                "線修正・消しゴムの半径 (px)",
                "Correction and eraser radius (px)",
                "선 수정 및 지우개 반경 (px)",
            ],
            _ => [
                "向量線修正",
                "矢量线修正",
                "ベクター線の修正",
                "Correct vector lines",
                "벡터선 수정",
            ],
        },
    )
}

pub(super) fn instructions(l: Lang, cmd: u16) -> &'static str {
    localized(
        l,
        match cmd {
            PINCH => [
                "拖曳線條任一處。可調整影響半徑及固定端點。",
                "拖动线条任意位置。可调整影响半径及固定端点。",
                "線をつまんでドラッグ。範囲と端点の固定は［ベクター線の修正］で変更できます。",
                "Drag a stroke to bend it. Adjust the radius or pin its ends under Correct vector lines.",
                "선을 집어 드래그하세요. 벡터선 수정에서 반경과 끝점 고정을 설정할 수 있습니다.",
            ],
            SIMPLIFY => [
                "點選要簡化的線，保留筆壓轉折。",
                "点击要简化的线，保留压感变化。",
                "簡略化する線をクリック。筆圧の変化は残ります。",
                "Click a stroke to reduce points while retaining pressure changes.",
                "선을 클릭해 필압 변화를 유지하면서 제어점을 줄입니다.",
            ],
            SHAPE | PRESSURE | BOTH => [
                "從線上起筆，重描後在同一條線上收筆。",
                "从线上起笔，重描后在同一条线上收笔。",
                "線の上から描き始め、同じ線の上でペンを離してください。",
                "Start on a stroke, retrace a section, then finish on the same stroke.",
                "선 위에서 시작해 다시 그린 뒤 같은 선 위에서 펜을 떼세요.",
            ],
            CONTACT => [
                "擦過的線段會切開。兩側仍可編輯。",
                "擦过的线段会切开。两侧仍可编辑。",
                "なぞった部分を消去します。残った線は個別に編集できます。",
                "Sweep to cut out part of a stroke. The remaining pieces stay editable.",
                "닿은 부분을 잘라 지웁니다. 남은 선은 각각 편집할 수 있습니다.",
            ],
            _ => [
                "沿要修正的局部輕掃。一次拖曳可一次復原。",
                "沿要修正的局部轻扫。一次拖动可一次撤销。",
                "修正したい部分をなぞります。ひと筆ずつ取り消せます。",
                "Brush over the area to adjust it. Each drag is one undo step.",
                "수정할 부분을 쓸어 주세요. 한 번의 드래그를 한 번에 실행 취소할 수 있습니다.",
            ],
        },
    )
}

fn tip_name(l: Lang, tip: VectorTip) -> &'static str {
    localized(
        l,
        match tip {
            VectorTip::Round => ["圓筆", "圆笔", "丸ペン", "Round pen", "둥근 펜"],
            VectorTip::Chisel => ["斜切筆", "斜切笔", "カリグラフィ", "Chisel pen", "사선 펜"],
            VectorTip::Pencil => ["鉛筆", "铅笔", "鉛筆", "Pencil", "연필"],
            VectorTip::Airbrush => [
                "柔邊噴筆",
                "柔边喷枪",
                "エアブラシ",
                "Soft airbrush",
                "부드러운 에어브러시",
            ],
        },
    )
}

fn selected(editor: &VectorEditor, d: &Snapshot) -> BTreeSet<usize> {
    if editor.stamp != stamp(d) {
        return BTreeSet::new();
    }
    editor.selected.iter().map(|&(i, _)| i).collect()
}

impl App {
    pub(super) fn correction_menus(&self, menus: &mut Vec<Menu>, parent: &mut Menu) {
        let l = self.work.lang();
        let d = self.work.doc();
        let drawing = d.vector(d.active());
        let editor = &self.vector_editor;
        let settings = editor.settings;
        let mut menu = Menu::new("vector.correct", label(l, 0));
        for cmd in [
            PINCH,
            LOCK_ENDS,
            PINCH_RADIUS,
            SIMPLIFY,
            TOLERANCE,
            SHAPE,
            PRESSURE,
            BOTH,
            THICKEN,
            THIN,
            SMOOTH,
            SHARPEN,
            BRUSH_RADIUS,
        ] {
            let id = format!("vector.{cmd}");
            let name = label(l, cmd);
            let item = match cmd {
                LOCK_ENDS => menu.mark(&id, name, settings.lock_ends),
                PINCH_RADIUS => menu.field(&id, name, settings.pinch_radius),
                TOLERANCE => menu.field(&id, name, settings.tolerance),
                BRUSH_RADIUS => menu.field(&id, name, settings.radius),
                _ => menu.mark(&id, name, editor.mode == cmd),
            };
            item.divider = matches!(cmd, SIMPLIFY | SHAPE | THICKEN);
        }
        parent.add("menu.vector.correct", &menu.title).enabled = drawing.is_some();
        menus.push(menu);

        let selected = selected(editor, d);
        let name = localized(
            l,
            [
                "更換向量筆尖",
                "更换矢量笔尖",
                "ブラシ形状の変更",
                "Change stroke tips",
                "벡터 브러시 모양 변경",
            ],
        );
        let mut types = Menu::new("vector.tips", name);
        for (base, key, scope) in [
            (
                TIP_SELECTED,
                "vector.tips.selected",
                localized(
                    l,
                    [
                        "選取控制點所在的線",
                        "选中控制点所在的线",
                        "選択した制御点を含む線",
                        "Strokes with selected points",
                        "선택한 제어점이 있는 선",
                    ],
                ),
            ),
            (
                TIP_LAYER,
                "vector.tips.layer",
                localized(
                    l,
                    [
                        "目前圖層全部線條",
                        "当前图层所有线条",
                        "編集中のレイヤー全体",
                        "All strokes on this layer",
                        "현재 레이어의 모든 선",
                    ],
                ),
            ),
        ] {
            let all = base == TIP_LAYER;
            let targets = if all {
                drawing.map_or(0, |v| v.paths.len())
            } else {
                selected.len()
            };
            let mut choices = Menu::new(key, scope);
            for (index, tip) in TIPS.into_iter().enumerate() {
                let checked = targets > 0
                    && drawing.is_some_and(|v| {
                        if all {
                            (0..targets).all(|i| v.tip(i) == tip)
                        } else {
                            selected.iter().all(|&i| v.tip(i) == tip)
                        }
                    });
                let id = format!("vector.{}", base + index as u16);
                choices.mark(&id, tip_name(l, tip), checked).enabled = targets > 0;
            }
            types
                .add(&format!("menu.{key}"), &format!("{scope} ({targets})"))
                .enabled = targets > 0;
            menus.push(choices);
        }
        parent.add("menu.vector.tips", name).enabled = drawing.is_some();
        menus.push(types);
    }

    pub(super) fn correction_command(&mut self, cmd: u16) -> Result<(), String> {
        let l = self.work.lang();
        if cmd == LOCK_ENDS {
            let setting = &mut self.vector_editor.settings.lock_ends;
            *setting = !*setting;
            self.status = format!("{}  {}", if *setting { "✓" } else { "–" }, label(l, cmd));
            return Ok(());
        }
        if matches!(cmd, PINCH_RADIUS | TOLERANCE | BRUSH_RADIUS) {
            let s = &self.vector_editor.settings;
            let value = match cmd {
                PINCH_RADIUS => s.pinch_radius,
                TOLERANCE => s.tolerance,
                _ => s.radius,
            };
            if self.hwnd.is_null() {
                return Ok(());
            }
            let answer =
                unsafe { crate::dialogs::prompt(self.hwnd, l, label(l, cmd), &value.to_string()) };
            if let Some(answer) = answer {
                let (min, max) = if cmd == TOLERANCE {
                    (0.01, 512.)
                } else {
                    (0.1, 4096.)
                };
                let number = answer
                    .trim()
                    .replace(',', ".")
                    .parse::<f32>()
                    .ok()
                    .filter(|v| (min..=max).contains(v))
                    .ok_or_else(|| format!("{}  ·  {min}–{max}", label(l, cmd)))?;
                let settings = &mut self.vector_editor.settings;
                match cmd {
                    PINCH_RADIUS => settings.pinch_radius = number,
                    TOLERANCE => settings.tolerance = number,
                    _ => settings.radius = number,
                }
                self.status = format!("{}  ·  {number}", label(l, cmd));
            }
            return Ok(());
        }
        let all = cmd >= TIP_LAYER;
        let base = if all { TIP_LAYER } else { TIP_SELECTED };
        let Some(index) = cmd.checked_sub(base) else {
            return Ok(());
        };
        let Some(&tip) = TIPS.get(index as usize) else {
            return Ok(());
        };
        let d = self.work.doc();
        let Some(drawing) = d.vector(d.active()) else {
            return Ok(());
        };
        let paths = if all {
            (0..drawing.paths.len()).collect()
        } else {
            selected(&self.vector_editor, d)
        };
        if paths.is_empty() || paths.iter().all(|&i| drawing.tip(i) == tip) {
            return Ok(());
        }
        if paths.iter().any(|&i| !drawing.supports_line_correction(i)) {
            return Err(imported_curve(l).into());
        }
        let count = paths.len();
        if !self
            .work
            .e
            .edit_vector(d.current().id, VectorEdit::SetTips(paths, tip))
        {
            return Err(localized(
                l,
                [
                    "未更換筆尖。請確認圖層可編輯。",
                    "未更换笔尖。请确认图层可编辑。",
                    "ブラシ形状を変更できません。レイヤーを編集できる状態か確認してください。",
                    "Brush tips were not changed. Check whether the layer is editable.",
                    "브러시 모양을 변경할 수 없습니다. 레이어를 편집할 수 있는지 확인하세요.",
                ],
            )
            .into());
        }
        if all {
            self.vector_editor.selected.clear();
        }
        self.vector_editor.stamp = stamp(self.work.doc());
        self.status = format!("{}  ·  {count}", tip_name(l, tip));
        Ok(())
    }
}

pub(super) fn begin(
    mode: u16,
    settings: Settings,
    hit: Option<VectorHit>,
    start: VectorNode,
    zoom: f32,
) -> Option<VectorEdit> {
    match mode {
        PINCH => Some(VectorEdit::Correct(VectorCorrection::Pinch {
            at: hit?,
            delta: [0.; 2],
            radius: settings.pinch_radius,
            lock_ends: settings.lock_ends,
        })),
        SIMPLIFY => Some(VectorEdit::Correct(VectorCorrection::Simplify {
            path: hit?.path,
            tolerance: settings.tolerance,
        })),
        SHAPE | PRESSURE | BOTH => Some(VectorEdit::Correct(VectorCorrection::Retrace {
            start: hit?,
            samples: vec![start],
            mode: match mode {
                SHAPE => VectorRetrace::Shape,
                PRESSURE => VectorRetrace::Width,
                _ => VectorRetrace::ShapeAndWidth,
            },
            snap: (10. / zoom).min(4096.),
        })),
        _ => {
            let brush = match mode {
                THICKEN => VectorBrush::Thicken,
                THIN => VectorBrush::Thin,
                SMOOTH => VectorBrush::Smooth,
                SHARPEN => VectorBrush::Sharpen,
                CONTACT => VectorBrush::Erase,
                _ => return None,
            };
            Some(VectorEdit::Brush(brush, vec![start.point], settings.radius))
        }
    }
}

pub(super) fn has_radius(mode: u16) -> bool {
    matches!(mode, THICKEN | THIN | SMOOTH | SHARPEN | CONTACT)
}

pub(super) fn imported_curve(l: Lang) -> &'static str {
    localized(
        l,
        [
            "匯入的曲線含有未支援的控制柄，未變更線條。",
            "导入的曲线含有不支持的控制柄，未更改线条。",
            "読み込んだ曲線のハンドルに対応していないため、線は変更していません。",
            "This imported curve uses unsupported handles. No strokes were changed.",
            "가져온 곡선에 지원하지 않는 핸들이 있어 선을 변경하지 않았습니다.",
        ],
    )
}
