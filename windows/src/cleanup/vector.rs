//! Vector gestures are transient until pointer-up. All pick distances are
//! screen-space distances converted through the same canvas projection.
use super::*;
use std::collections::BTreeSet;
mod refine;

const NEW: u16 = 38140;
const DRAW: u16 = 38141;
const MOVE: u16 = 38142;
const INSERT: u16 = 38143;
const REMOVE: u16 = 38144;
const WIDTH: u16 = 38145;
const TRIM: u16 = 38146;
const DELETE: u16 = 38147;
const RASTERIZE: u16 = 38148;
const MOVE_STROKE: u16 = 38149;
const WIDTH_STROKE: u16 = 38150;
const JOIN: u16 = 38151;
const RECOLOR: u16 = 38152;
const RULERS: u16 = 38153;
const STEADY: u16 = 38154;
const COMMANDS: [u16; 16] = [
    NEW, DRAW, RULERS, STEADY, MOVE, WIDTH, INSERT, REMOVE, MOVE_STROKE, WIDTH_STROKE, RECOLOR, JOIN,
    refine::CONTACT, TRIM, DELETE, RASTERIZE,
];

fn title(l: Lang, cmd: u16) -> &'static str {
    if refine::is_mode(cmd) { return refine::label(l, cmd); }
    let names = match cmd {
        NEW => [
            "新增向量圖層",
            "新建矢量图层",
            "新規ベクターレイヤー",
            "New vector layer",
            "벡터 레이어 추가",
        ],
        DRAW => [
            "繪製向量線",
            "绘制矢量线",
            "ベクター線を描く",
            "Draw vector stroke",
            "벡터 선 그리기",
        ],
        RULERS => [
            "向量套用透視與對稱尺",
            "矢量使用透视与对称尺",
            "パース定規・対称定規を使う",
            "Use perspective and symmetry rulers",
            "벡터에 투시 및 대칭자 적용",
        ],
        STEADY => [
            "向量沿用筆刷防手震",
            "矢量沿用画笔防抖",
            "ブラシの手ブレ補正を使う",
            "Use brush stabilizer for vectors",
            "벡터에 브러시 손떨림 보정 적용",
        ],
        MOVE => [
            "框選及移動控制點",
            "框选并移动控制点",
            "制御点の選択・移動",
            "Box-select and move points",
            "제어점 영역 선택 및 이동",
        ],
        INSERT => [
            "在線上新增控制點",
            "在线上添加控制点",
            "制御点の追加",
            "Insert point on stroke",
            "제어점 추가",
        ],
        REMOVE => [
            "刪除控制點",
            "删除控制点",
            "制御点の削除",
            "Remove control point",
            "제어점 삭제",
        ],
        WIDTH => [
            "框選及調整點寬",
            "框选并调整点宽",
            "線幅修正（制御点）",
            "Box-select and adjust widths",
            "제어점 영역 선택 및 선 폭 조정",
        ],
        MOVE_STROKE => [
            "移動整條線",
            "移动整条线",
            "線全体を移動",
            "Move entire stroke",
            "선 전체 이동",
        ],
        WIDTH_STROKE => [
            "上下拖曳調整整條線寬",
            "上下拖动调整整条线宽",
            "線幅修正（線全体・上下ドラッグ）",
            "Drag vertically for stroke width",
            "위아래로 드래그해 선 전체 폭 조정",
        ],
        JOIN => [
            "連接端點或閉合",
            "连接端点或闭合",
            "ベクター線つなぎ・線を閉じる",
            "Join endpoints or close",
            "끝점 연결 또는 닫기",
        ],
        RECOLOR => [
            "整筆套用繪圖色",
            "整笔应用绘图色",
            "線全体を描画色に変更",
            "Apply drawing color to stroke",
            "선 전체에 그리기 색 적용",
        ],
        TRIM => [
            "擦除至交點",
            "擦除至交点",
            "交点まで消去",
            "Erase to intersection",
            "교점까지 지우기",
        ],
        DELETE => [
            "刪除整條線",
            "删除整条线",
            "線全体を消去",
            "Delete entire stroke",
            "선 전체 삭제",
        ],
        RASTERIZE => [
            "轉為點陣圖層",
            "转换为栅格图层",
            "ラスタライズ",
            "Rasterize vector layer",
            "벡터 레이어 래스터화",
        ],
        _ => [
            "向量線與控制點",
            "矢量线与控制点",
            "ベクター線と制御点",
            "Vector strokes and control points",
            "벡터 선과 제어점",
        ],
    };
    localized(l, names)
}

fn localized(l: Lang, names: [&'static str; 5]) -> &'static str {
    names[match l {
        Lang::Zh => 0,
        Lang::ZhHans => 1,
        Lang::Ja => 2,
        Lang::En => 3,
        Lang::Ko => 4,
    }]
}

fn hint(l: Lang, mode: u16) -> &'static str {
    if refine::is_mode(mode) { return refine::instructions(l, mode); }
    match mode {
        TRIM => localized(l, [
            "點選或掃過多餘線頭，放開後修剪至交點。",
            "点选或扫过多余线头，松开后修剪至交点。",
            "不要な線をクリック、またはなぞって離すと交点まで消去。",
            "Click or sweep over unwanted ends. Release to trim at crossings.",
            "불필요한 선 끝을 클릭하거나 쓸고 놓으면 교점까지 지웁니다.",
        ]),
        MOVE => localized(l, [
            "拖曳空白處框選，再拖移選取的點。Shift 加選或切換單點。",
            "拖动空白处框选，再拖动选中的点。Shift 加选或切换单点。",
            "余白をドラッグして選択。制御点をドラッグして移動。Shift で追加・解除。",
            "Drag empty space to select, then drag a point to move. Shift adds or toggles points.",
            "빈 곳을 드래그해 선택한 뒤 점을 드래그해 이동합니다. Shift로 추가하거나 전환합니다.",
        ]),
        WIDTH => localized(l, [
            "拖曳空白處框選，再上下拖曳選取的點，按比例調整線寬。",
            "拖动空白处框选，再上下拖动选中的点，按比例调整线宽。",
            "制御点を囲んで選択し、上下にドラッグして線幅を調整。",
            "Drag empty space to select, then drag a point up or down to scale widths.",
            "빈 곳을 드래그해 선택한 뒤 점을 위아래로 드래그해 선 폭을 조정합니다.",
        ]),
        JOIN => localized(l, [
            "從端點拖到同色、同透明度的另一端。連接同一筆的兩端即可閉合。",
            "从端点拖到同色、同透明度的另一端。连接同一笔的两端即可闭合。",
            "同じ色・不透明度の端点をドラッグで接続。同じ線の両端なら閉じます。",
            "Drag between ends of matching color and opacity. Join a stroke’s own ends to close it.",
            "색과 불투명도가 같은 끝점끼리 드래그해 연결합니다. 같은 선의 양 끝을 이으면 닫힙니다.",
        ]),
        _ => title(l, mode),
    }
}

type Points = BTreeSet<(usize, usize)>;

struct Marquee {
    start: (i32, i32),
    tip: (i32, i32),
    extend: bool,
    toggle: Option<(usize, usize)>,
}
impl Marquee {
    fn contains(&self, (x, y): (i32, i32)) -> bool {
        let ((u, v), (a, b)) = (self.start, self.tip);
        (u.min(a)..=u.max(a)).contains(&x) && (v.min(b)..=v.max(b)).contains(&y)
    }
    fn selected(&self, key: (usize, usize), xy: (i32, i32), prior: &Points) -> bool {
        if let Some(toggle) = self.toggle {
            return prior.contains(&key) ^ (key == toggle);
        }
        self.contains(xy) || self.extend && prior.contains(&key)
    }
}

/// The last control point of a closed path is an alias for the first.
fn key(d: &VectorDrawing, i: usize, j: usize) -> (usize, usize) {
    if j == d.paths[i].nodes.len() - 1 && d.is_closed(i) {
        (i, 0)
    } else {
        (i, j)
    }
}

fn point_edit(mode: u16, nodes: Points) -> VectorEdit {
    if matches!(mode, WIDTH | WIDTH_STROKE) {
        VectorEdit::ScaleWidths(nodes, 1.)
    } else {
        VectorEdit::MoveNodes(nodes, [0.; 2])
    }
}

pub(crate) struct VectorEditor {
    mode: u16,
    settings: refine::Settings,
    rulers: bool,
    stabilize: bool,
    guide: Option<VectorGuide>,
    stamp: (u128, u64, usize, u32),
    pending: Option<VectorEdit>,
    selected: Points,
    marquee: Option<Marquee>,
    origin: [f32; 2],
    start_y: f32,
    width_range: (f32, f32),
    spacing: f32,
    last: VectorNode,
}
impl Default for VectorEditor {
    fn default() -> Self {
        Self {
            mode: DRAW,
            settings: refine::Settings::default(),
            rulers: false,
            stabilize: false,
            guide: None,
            stamp: (0, 0, 0, 0),
            pending: None,
            selected: Points::new(),
            marquee: None,
            origin: [0.; 2],
            start_y: 0.,
            width_range: (1., 1.),
            spacing: 1.,
            last: VectorNode::new(0., 0., 1.),
        }
    }
}

fn stamp(d: &Snapshot) -> (u128, u64, usize, u32) {
    (d.id(), d.version(), d.page_index(), d.current().id)
}
fn pen_node(work: &Studio, s: Sample) -> VectorNode {
    let q = s
        .pressure
        .clamp(0., 1.)
        .powf(work.prefs.gamma * work.dynamics.gamma);
    let min = work.dynamics.min_size;
    VectorNode::new(
        s.x,
        s.y,
        (work.brush.diameter * (min + (1. - min) * q)).clamp(0.25, 2048.),
    )
}

impl App {
    /// The workspace around the paper is usable for retrieving existing
    /// points. It must never start an ink or eraser gesture.
    pub(crate) fn vector_can_pick_outside(&self) -> bool {
        self.work.doc().current().kind == Kind::Vector
            && self.work.tool.paints() && self.work.tool != Tool::Erase && !self.transparent
            && self.work.e.target() == Target::Pixels && !self.work.e.quick_mask()
            && matches!(self.vector_editor.mode, MOVE | WIDTH | MOVE_STROKE | WIDTH_STROKE | JOIN | refine::PINCH)
    }

    pub(crate) fn clear_vector_selection(&mut self) -> bool {
        let v = &mut self.vector_editor;
        if v.selected.is_empty() || v.stamp != stamp(self.work.doc())
            || !matches!(v.mode, MOVE | WIDTH) || !self.work.tool.paints()
            || self.work.tool == Tool::Erase || self.transparent
            || self.work.e.target() != Target::Pixels || self.work.e.quick_mask()
        {
            return false;
        }
        v.selected.clear();
        self.status = hint(self.work.lang(), v.mode).into();
        true
    }

    pub(crate) fn vector_menus(&self, menus: &mut Vec<Menu>) {
        let l = self.work.lang();
        let mut menu = Menu::new("vector", title(l, 0));
        let active = self.work.doc().current().kind == Kind::Vector;
        for cmd in COMMANDS {
            if cmd == refine::CONTACT {
                self.correction_menus(menus, &mut menu);
            }
            let checked = match cmd {
                RULERS => self.vector_editor.rulers,
                STEADY => self.vector_editor.stabilize,
                _ => self.vector_editor.mode == cmd,
            };
            let item = menu.mark(
                &format!("vector.{cmd}"),
                title(l, cmd),
                active && checked,
            );
            item.enabled = cmd == NEW || active;
            item.divider = matches!(cmd, DRAW | MOVE | MOVE_STROKE | refine::CONTACT | RASTERIZE);
            if cmd == STEADY {
                menu.field(
                    "brush.stabilize",
                    localized(l, ["筆刷防手震 %", "画笔防抖 %", "手ブレ補正 %", "Brush stabilizer %", "손떨림 보정 %"]),
                    (self.work.dynamics.stabilizer * 100.).round(),
                ).enabled = active;
            }
        }
        for group in menus
            .iter_mut()
            .filter(|m| matches!(m.key.as_str(), "layer" | "cleanup"))
        {
            if group.key == "layer" {
                let index = group.items.iter().position(|item| item.key == "layer.add")
                    .map_or(0, |i| i + 1);
                let mut create = menu.items[0].clone();
                create.enabled = group.items.iter().find(|item| item.key == "layer.add")
                    .is_none_or(|item| item.enabled);
                group.items.insert(index, create);
                group.add("menu.vector", title(l, 0));
                let tools = group.items.pop().unwrap();
                group.items.insert(index + 1, tools);
            } else {
                group.add("menu.vector", title(l, 0)).divider = true;
            }
        }
        menus.push(menu);
    }
    pub(crate) fn vector_command(&mut self, id: &str) -> Result<(), String> {
        let l = self.work.lang();
        let Some(cmd) = id
            .strip_prefix("vector.")
            .and_then(|n| n.parse::<u16>().ok())
            .filter(|v| COMMANDS.contains(v) || *v > STEADY)
        else {
            return Ok(());
        };
        let failed = || {
            localized(l, [
                "請選取可見且未鎖定的向量圖層。",
                "请选择可见且未锁定的矢量图层。",
                "ベクターレイヤーを表示し、ロックを解除してください。",
                "Select a visible, unlocked vector layer.",
                "보이는 잠금 해제된 벡터 레이어를 선택하세요.",
            ])
            .to_owned()
        };
        if cmd == NEW {
            if !self
                .work
                .e
                .add_vector_layer(localized(l, ["向量線", "矢量线", "ベクター線", "Vector strokes", "벡터 선"]))
            {
                return Err(failed());
            }
        } else if self.work.doc().current().kind != Kind::Vector {
            return Err(failed());
        }
        if cmd > STEADY && !refine::is_mode(cmd) {
            return self.correction_command(cmd);
        }
        if matches!(cmd, RULERS | STEADY) {
            let setting = if cmd == RULERS {
                &mut self.vector_editor.rulers
            } else {
                &mut self.vector_editor.stabilize
            };
            *setting = !*setting;
            let state = if *setting {
                localized(l, ["開", "开", "オン", "On", "켜짐"])
            } else {
                localized(l, ["關", "关", "オフ", "Off", "꺼짐"])
            };
            self.status = format!("{}  ·  {state}", title(l, cmd));
            return Ok(());
        }
        if cmd == RASTERIZE {
            let id = self.work.doc().current().id;
            if !self.work.e.edit_vector(id, VectorEdit::Rasterize) {
                let d = self.work.doc();
                if d.editable(d.active()) && !d.current().alpha_lock
                    && self.work.e.selected_layers().len() == 1
                    && self.work.e.target() == Target::Pixels && !self.work.e.quick_mask()
                    && d.vector(d.active()).is_some_and(|v| v.extends_beyond(d.width(), d.height()))
                {
                    return Err(localized(l, [
                        "無法完整保留畫布外筆畫，已取消點陣化。",
                        "无法完整保留画布外笔画，已取消栅格化。",
                        "キャンバス外の線を保持できないため、ラスタライズを中止しました。",
                        "Rasterization canceled because off-canvas strokes could not be preserved.",
                        "캔버스 밖의 선을 보존할 수 없어 래스터화를 취소했습니다.",
                    ]).into());
                }
                return Err(failed());
            }
            self.vector_editor = VectorEditor {
                settings: self.vector_editor.settings,
                rulers: self.vector_editor.rulers,
                stabilize: self.vector_editor.stabilize,
                ..Default::default()
            };
        } else {
            if !matches!(cmd, MOVE | WIDTH) {
                self.vector_editor.selected.clear();
            }
            self.vector_editor.mode = if cmd == NEW { DRAW } else { cmd };
            if matches!(cmd, TRIM | refine::CONTACT) {
                self.vector_editor.settings.eraser = cmd;
            }
            self.work.e.set_target(Target::Pixels);
            if !self.work.tool.paints() || self.work.tool == Tool::Erase {
                self.work.choose(Tool::Ink);
            }
            self.transparent = false;
        }
        self.status = hint(l, cmd).into();
        Ok(())
    }

    pub(crate) fn vector_down(
        &mut self,
        s: Sample,
        eraser: bool,
        source: Source,
        x: f32,
        y: f32,
    ) -> bool {
        let d = self.work.doc();
        if d.current().kind != Kind::Vector
            || self.work.e.target() != Target::Pixels
            || !(self.work.tool.paints() || self.work.tool == Tool::Line)
            || self.work.e.quick_mask()
        {
            return false;
        }
        let Some(drawing) = d.vector(d.active()) else {
            return true;
        };
        let l = self.work.lang();
        if !d.editable(d.active())
            || d.current().alpha_lock
            || self.work.e.selected_layers().len() != 1
        {
            self.status = localized(l, [
                "請選取一個可編輯的向量圖層",
                "请选择一个可编辑的矢量图层",
                "編集可能なベクターレイヤーを1枚選んでください。",
                "Select one editable vector layer",
                "편집할 수 있는 벡터 레이어 하나를 선택하세요.",
            ]).into();
            return true;
        }
        let mode = if eraser || self.transparent || self.work.tool == Tool::Erase {
            self.vector_editor.settings.eraser
        } else {
            self.vector_editor.mode
        };
        let projection = self.projection();
        let point = projection.unproject(x, y);
        let zoom = projection.scale.max(0.001);
        let node = || drawing.nearest_node(point, 9. / zoom).map(|(i, j)| key(drawing, i, j));
        let hit = || drawing.nearest_segment(point, 6. / zoom);
        let start = pen_node(&self.work, s);
        let v = &mut self.vector_editor;
        if v.stamp != stamp(d) {
            v.selected.clear();
        }
        v.marquee = None;
        v.guide = None;
        let pending = match mode {
            DRAW => {
                v.guide = Some(self.work.vector_guide(s, v.rulers, v.stabilize));
                let [r, g, b] = self.work.brush.rgb;
                Some(VectorEdit::Add(VectorPath {
                    color: [r, g, b, self.work.brush.opacity],
                    nodes: vec![start],
                }))
            }
            MOVE | WIDTH => {
                let picked = node();
                let extend = pressed(VK_SHIFT);
                if let Some(k) = picked && !extend {
                    let nodes = if v.selected.contains(&k) {
                        v.selected.clone()
                    } else {
                        Points::from([k])
                    };
                    Some(point_edit(mode, nodes))
                } else {
                    let start = (x.round() as i32, y.round() as i32);
                    v.marquee = Some(Marquee { start, tip: start, extend, toggle: picked });
                    None
                }
            }
            MOVE_STROKE | WIDTH_STROKE => hit().map(|h| {
                let i = h.path;
                let count = drawing.paths[i].nodes.len() - usize::from(drawing.is_closed(i));
                point_edit(mode, (0..count).map(|j| (i, j)).collect())
            }),
            JOIN => drawing.nearest_endpoint(point, 9. / zoom, None).map(|a| {
                let p = drawing.paths[a.0].nodes[a.1].point;
                let b = drawing.nearest_endpoint(p, 0., Some(a)).unwrap_or(a);
                VectorEdit::Join(a, b)
            }),
            RECOLOR => hit().map(|h| VectorEdit::Recolor(h.path, self.work.brush.rgb)),
            INSERT => hit().map(VectorEdit::Insert),
            REMOVE => node().map(|(i, j)| VectorEdit::Remove(i, j)),
            TRIM => Some(VectorEdit::TrimSweep(vec![point], (1.5 / zoom).min(32.))),
            DELETE => hit().map(|h| VectorEdit::Delete(h.path)),
            cmd if refine::is_mode(cmd) => {
                let raw = VectorNode { point, ..start };
                let pick = if refine::has_radius(cmd) { None } else { hit() };
                if pick.is_some_and(|h| !drawing.supports_line_correction(h.path)) {
                    self.status = refine::imported_curve(l).into();
                    return true;
                }
                refine::begin(cmd, v.settings, pick, raw, zoom)
            }
            _ => None,
        };
        if pending.is_none() && v.marquee.is_none() {
            self.status = hint(l, mode).into();
            return true;
        }
        if let Some(VectorEdit::ScaleWidths(nodes, _)) = &pending {
            v.width_range = nodes.iter().fold((f32::INFINITY, 0.), |(min, max), &(i, j)| {
                let width = drawing.paths[i].nodes[j].width;
                (min.min(width), max.max(width))
            });
        }
        v.origin = point;
        v.start_y = y;
        v.stamp = stamp(d);
        v.pending = pending;
        v.last = start;
        v.spacing = (5. / zoom).clamp(0.5, 32.);
        self.drag = Drag::Vector;
        self.meter.begin(source, s.pressure);
        self.mouse_start = (source == Source::Mouse).then(|| (Instant::now(), x, y));
        true
    }
    pub(crate) fn vector_motion(&mut self, x: f32, y: f32, p: f32) {
        let mut s = self.point(x, y, p);
        if self.vector_editor.rulers && matches!(self.vector_editor.pending, Some(VectorEdit::Add(_))) {
            s = self.snap_sample(s, false);
        }
        let zoom = self.scale().max(0.001);
        let v = &mut self.vector_editor;
        self.meter.sample(p);
        if let Some(m) = &mut v.marquee {
            m.tip = (x.round() as i32, y.round() as i32);
            return;
        }
        match v.pending.as_mut() {
            Some(VectorEdit::Add(path)) => {
                if p <= 0. {
                    return;
                }
                let line = self.work.tool == Tool::Line;
                if line {
                    path.nodes.truncate(1);
                }
                let Some(guide) = &mut v.guide else { return };
                let s = guide.advance(s, line, |q| {
                    if path.nodes.len() < MAX_POINTS - 1 {
                        path.nodes.push(pen_node(&self.work, q));
                    }
                });
                v.last = pen_node(&self.work, s);
                let a = *path.nodes.last().unwrap();
                let distance = (a.point[0] - s.x).hypot(a.point[1] - s.y);
                if !line
                    && path.nodes.len() < MAX_POINTS - 1
                    && (distance >= v.spacing
                        || guide.stabilizing() && distance > 0. && (a.width - v.last.width).abs() > 0.01)
                {
                    path.nodes.push(v.last);
                }
            }
            Some(VectorEdit::TrimSweep(trace, _) | VectorEdit::Brush(_, trace, _)) => {
                if p <= 0. || trace.is_empty() { return; }
                let [u, v] = *trace.last().unwrap();
                if (u - s.x).hypot(v - s.y) * zoom >= 0.5 {
                    if trace.len() < MAX_POINTS {
                        trace.push([s.x, s.y]);
                    } else {
                        // Do not commit a prefix of an overlong sweep.
                        trace.clear();
                    }
                }
            }
            Some(VectorEdit::Correct(VectorCorrection::Pinch { delta, .. })) => {
                if p > 0. {
                    *delta = [s.x - v.origin[0], s.y - v.origin[1]];
                }
            }
            Some(VectorEdit::Correct(VectorCorrection::Retrace { samples, .. })) => {
                if p <= 0. || samples.is_empty() { return; }
                let sample = pen_node(&self.work, s);
                let previous = *samples.last().unwrap();
                let distance = (previous.point[0] - s.x).hypot(previous.point[1] - s.y);
                if distance == 0. {
                    samples.last_mut().unwrap().width = sample.width;
                } else if distance * zoom >= 0.5 || (previous.width - sample.width).abs() > 0.01 {
                    if samples.len() < MAX_POINTS { samples.push(sample); }
                    else { samples.clear(); }
                }
            }
            Some(VectorEdit::MoveNodes(_, delta)) => {
                *delta = [s.x - v.origin[0], s.y - v.origin[1]];
                self.status = format!("Δx {:+.1}   Δy {:+.1} px", delta[0], delta[1]);
            }
            Some(VectorEdit::Join(a, b)) => {
                let d = self.work.doc();
                if let Some(drawing) = d.vector(d.active()) {
                    v.last.point = [s.x, s.y];
                    *b = drawing.nearest_endpoint(v.last.point, 9. / zoom, Some(*a)).unwrap_or(*a);
                }
            }
            Some(VectorEdit::ScaleWidths(_, factor)) => {
                // Clamp a single multiplier, never each point independently.
                // This keeps the pressure profile even at the size limits.
                let (lo, hi) = v.width_range;
                let min = (0.01 / lo).next_up().min(1.);
                let max = (4096. / hi).next_down().max(1.);
                *factor = 2f32.powf((v.start_y - y) / 48.).clamp(min, max);
                self.status = if lo == hi {
                    format!("{:.2} px", lo * *factor)
                } else {
                    format!("{:.0}%   {:.2}–{:.2} px", *factor * 100., lo * *factor, hi * *factor)
                };
            }
            _ => (),
        }
    }
    pub(crate) fn vector_release(&mut self, cancel: bool) {
        let projection = self.projection();
        let v = &mut self.vector_editor;
        let pending = v.pending.take();
        let guide = v.guide.take();
        let marquee = v.marquee.take();
        if cancel || stamp(self.work.doc()) != v.stamp {
            self.status = hint(self.work.lang(), v.mode).into();
            return;
        }
        if let Some(m) = marquee {
            let d = self.work.doc();
            let Some(drawing) = d.vector(d.active()) else { return };
            let mut selected = Points::new();
            for (i, path) in drawing.paths.iter().enumerate() {
                for (j, node) in path.nodes.iter().enumerate() {
                    let k = key(drawing, i, j);
                    if m.selected(k, projection.project(node.point), &v.selected) {
                        selected.insert(k);
                    }
                }
            }
            v.selected = selected;
            self.status = format!("{}  ·  {}", v.selected.len(), hint(self.work.lang(), v.mode));
            return;
        }
        let Some(mut edit) = pending else { return };
        if let VectorEdit::TrimSweep(trace, _) = &edit {
            let Some(&start) = trace.first() else { return };
            let scale = projection.scale.max(0.001);
            if trace.iter().all(|p| (p[0] - start[0]).hypot(p[1] - start[1]) * scale < 2.) {
                let d = self.work.doc();
                let Some(hit) = d.vector(d.active()).and_then(|p| p.nearest_segment(start, 6. / scale))
                else { return };
                edit = VectorEdit::Trim(hit);
            }
        }
        if let VectorEdit::Join(a, b) = &edit {
            let d = self.work.doc();
            if !d.vector(d.active()).is_some_and(|drawing| drawing.can_join(*a, *b)) {
                self.status = hint(self.work.lang(), JOIN).into();
                return;
            }
        }
        let mut next_selection = Points::new();
        if let VectorEdit::MoveNodes(nodes, _) | VectorEdit::ScaleWidths(nodes, _) = &edit {
            if matches!(v.mode, MOVE | WIDTH) {
                next_selection.clone_from(nodes);
            }
            let unchanged = match &edit {
                VectorEdit::MoveNodes(_, delta) => *delta == [0.; 2],
                VectorEdit::ScaleWidths(_, factor) => *factor == 1.,
                _ => false,
            };
            if unchanged {
                v.selected = next_selection;
                self.status = hint(self.work.lang(), v.mode).into();
                return;
            }
        }
        if let VectorEdit::Add(path) = &mut edit {
            let Some(guide) = guide else { return };
            let end = guide.finish(|q| {
                if path.nodes.len() < MAX_POINTS - 1 {
                    path.nodes.push(pen_node(&self.work, q));
                }
            });
            v.last = pen_node(&self.work, end);
            if path.nodes.last().unwrap().point != v.last.point {
                path.nodes.push(v.last);
            }
            if path.nodes.len() < 2 {
                return;
            }
            if !guide.copies().is_empty() {
                let mut paths = vec![path.clone()];
                for copy in guide.copies() {
                    let mut mirrored = path.clone();
                    for n in &mut mirrored.nodes {
                        n.point = copy.point(n.point);
                    }
                    if !paths.contains(&mirrored) {
                        paths.push(mirrored);
                    }
                }
                edit = VectorEdit::AddStrokes(paths);
            }
        }
        if self.work.e.edit_vector(v.stamp.3, edit) {
            v.selected = next_selection;
            v.stamp = stamp(self.work.doc());
        } else {
            self.status = localized(self.work.lang(), [
                "向量線未變更，請選擇其他位置。",
                "矢量线未更改，请选择其他位置。",
                "線を変更できません。別の位置を試してください。",
                "No change. Try a different point on the stroke.",
                "선이 변경되지 않았습니다. 다른 지점을 선택하세요.",
            ]).into();
        }
    }
}

mod overlay;
