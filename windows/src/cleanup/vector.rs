//! Vector gestures are transient until pointer-up. All pick distances are
//! screen-space distances converted through the same canvas projection.
use super::*;

const NEW: u16 = 38140;
const DRAW: u16 = 38141;
const MOVE: u16 = 38142;
const INSERT: u16 = 38143;
const REMOVE: u16 = 38144;
const WIDTH: u16 = 38145;
const TRIM: u16 = 38146;
const DELETE: u16 = 38147;
const RASTERIZE: u16 = 38148;

fn title(l: Lang, cmd: u16) -> &'static str {
    let names = match cmd {
        NEW => [
            "新增向量圖層",
            "新建矢量图层",
            "ベクターレイヤーを作成",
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
        MOVE => [
            "拖移控制點",
            "拖动控制点",
            "制御点を移動",
            "Drag control point",
            "제어점 이동",
        ],
        INSERT => [
            "在線上新增控制點",
            "在线上添加控制点",
            "線上に制御点を追加",
            "Insert point on stroke",
            "제어점 추가",
        ],
        REMOVE => [
            "刪除控制點",
            "删除控制点",
            "制御点を削除",
            "Remove control point",
            "제어점 삭제",
        ],
        WIDTH => [
            "上下拖曳調整點寬",
            "上下拖动调整点宽",
            "上下にドラッグして線幅調整",
            "Drag vertically to adjust width",
            "위아래로 드래그해 선 폭 조정",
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
            "線を丸ごと削除",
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
    names[match l {
        Lang::Zh => 0,
        Lang::ZhHans => 1,
        Lang::Ja => 2,
        Lang::En => 3,
        Lang::Ko => 4,
    }]
}

pub(crate) struct VectorEditor {
    mode: u16,
    stamp: (u128, u64, usize, u32),
    pending: Option<VectorEdit>,
    anchor: (f32, f32),
    spacing: f32,
    last: VectorNode,
}
impl Default for VectorEditor {
    fn default() -> Self {
        Self {
            mode: DRAW,
            stamp: (0, 0, 0, 0),
            pending: None,
            anchor: (0., 0.),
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
    pub(crate) fn vector_menus(&self, menus: &mut Vec<Menu>) {
        let l = self.work.lang();
        let mut menu = Menu::new("vector", title(l, 0));
        let active = self.work.doc().current().kind == Kind::Vector;
        for cmd in NEW..=RASTERIZE {
            let item = menu.mark(
                &format!("vector.{cmd}"),
                title(l, cmd),
                active && self.vector_editor.mode == cmd,
            );
            item.enabled = cmd == NEW || active;
            item.divider = matches!(cmd, DRAW | TRIM | RASTERIZE);
        }
        for group in menus
            .iter_mut()
            .filter(|m| matches!(m.key.as_str(), "layer" | "cleanup"))
        {
            group.add("menu.vector", title(l, 0)).divider = true;
        }
        menus.push(menu);
    }
    pub(crate) fn vector_command(&mut self, id: &str) -> Result<(), String> {
        let l = self.work.lang();
        let Some(cmd) = id
            .strip_prefix("vector.")
            .and_then(|n| n.parse::<u16>().ok())
            .filter(|v| (NEW..=RASTERIZE).contains(v))
        else {
            return Ok(());
        };
        let failed = || {
            l.text(
                "請選取可見且未鎖定的向量圖層。",
                "表示中のロックされていないベクターレイヤーを選んでください。",
                "Select a visible, unlocked vector layer.",
            )
            .to_owned()
        };
        if cmd == NEW {
            if !self
                .work
                .e
                .add_vector_layer(l.text("向量線", "ベクター線", "Vector strokes"))
            {
                return Err(failed());
            }
        } else if self.work.doc().current().kind != Kind::Vector {
            return Err(failed());
        }
        if cmd == RASTERIZE {
            let id = self.work.doc().current().id;
            if !self.work.e.edit_vector(id, VectorEdit::Rasterize) {
                return Err(failed());
            }
            self.vector_editor = VectorEditor::default();
        } else {
            self.vector_editor.mode = if cmd == NEW { DRAW } else { cmd };
            self.work.e.set_target(Target::Pixels);
            if !self.work.tool.paints() || self.work.tool == Tool::Erase {
                self.work.choose(Tool::Ink);
            }
            self.transparent = false;
        }
        self.status = title(l, cmd).into();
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
            self.status = l
                .text(
                    "請選取一個可編輯的向量圖層",
                    "編集できるベクターレイヤーを一枚選択",
                    "Select one editable vector layer",
                )
                .into();
            return true;
        }
        let mode = if eraser || self.transparent || self.work.tool == Tool::Erase {
            TRIM
        } else {
            self.vector_editor.mode
        };
        let point = [s.x, s.y];
        let zoom = self.scale().max(0.001);
        let node = || drawing.nearest_node(point, 9. / zoom);
        let hit = || drawing.nearest_segment(point, 6. / zoom);
        let start = pen_node(&self.work, s);
        let pending = match mode {
            DRAW => {
                let [r, g, b] = self.work.brush.rgb;
                Some(VectorEdit::Add(VectorPath {
                    color: [r, g, b, self.work.brush.opacity],
                    nodes: vec![start],
                }))
            }
            MOVE => node().map(|(i, j)| VectorEdit::Move(i, j, drawing.paths[i].nodes[j].point)),
            INSERT => hit().map(VectorEdit::Insert),
            REMOVE => node().map(|(i, j)| VectorEdit::Remove(i, j)),
            WIDTH => node().map(|(i, j)| VectorEdit::Width(i, j, drawing.paths[i].nodes[j].width)),
            TRIM => hit().map(VectorEdit::Trim),
            DELETE => hit().map(|h| VectorEdit::Delete(h.path)),
            _ => None,
        };
        let Some(edit) = pending else {
            self.status = title(l, mode).into();
            return true;
        };
        let v = &mut self.vector_editor;
        if let VectorEdit::Width(_, _, width) = &edit {
            v.anchor = (y, *width);
        }
        v.stamp = stamp(d);
        v.pending = Some(edit);
        v.last = start;
        v.spacing = (5. / zoom).clamp(0.5, 32.);
        self.drag = Drag::Vector;
        self.meter.begin(source, s.pressure);
        self.mouse_start = (source == Source::Mouse).then(|| (Instant::now(), x, y));
        true
    }
    pub(crate) fn vector_motion(&mut self, x: f32, y: f32, p: f32) {
        let s = self.point(x, y, p);
        let v = &mut self.vector_editor;
        self.meter.sample(p);
        match v.pending.as_mut() {
            Some(VectorEdit::Add(path)) => {
                if p <= 0. {
                    return;
                }
                v.last = pen_node(&self.work, s);
                let a = path.nodes.last().unwrap().point;
                if self.work.tool != Tool::Line
                    && path.nodes.len() < MAX_POINTS - 1
                    && (a[0] - s.x).hypot(a[1] - s.y) >= v.spacing
                {
                    path.nodes.push(v.last);
                }
            }
            Some(VectorEdit::Move(_, _, pt)) => *pt = [s.x, s.y],
            Some(VectorEdit::Width(_, _, width)) => {
                *width = (v.anchor.1 * 2f32.powf((v.anchor.0 - y) / 48.)).clamp(0.25, 2048.);
                self.status = format!("{:.2} px", *width);
            }
            _ => (),
        }
    }
    pub(crate) fn vector_release(&mut self, cancel: bool) {
        let v = &mut self.vector_editor;
        let Some(mut edit) = v.pending.take() else {
            return;
        };
        if cancel || stamp(self.work.doc()) != v.stamp {
            return;
        }
        if let VectorEdit::Add(path) = &mut edit {
            if path.nodes.last().unwrap().point != v.last.point {
                path.nodes.push(v.last);
            }
            if path.nodes.len() < 2 {
                return;
            }
        }
        if !self.work.e.edit_vector(v.stamp.3, edit) {
            self.status = self
                .work
                .lang()
                .text(
                    "向量線未變更，請選擇其他位置。",
                    "線は変更されていません。別の位置を選択してください。",
                    "No change. Try a different point on the stroke.",
                )
                .into();
        }
    }
    pub(crate) unsafe fn vector_overlay(&self, dc: HDC) {
        let d = self.work.doc();
        let Some(drawing) = d.vector(d.active()) else {
            return;
        };
        if !d.visible(d.active())
            || self.transform_ui.is_some()
            || self.work.e.target() != Target::Pixels
        {
            return;
        }
        let state = &self.vector_editor;
        let zoom = self.scale();
        if let Some(VectorEdit::Add(path)) = &state.pending {
            let [r, g, b, _] = path.color;
            let mut start = path.nodes[0];
            for end in path
                .nodes
                .iter()
                .skip(1)
                .chain(std::iter::once(&state.last))
            {
                let (x, y) = self.project(start.point);
                let (u, v) = self.project(end.point);
                paint::line(
                    dc,
                    x,
                    y,
                    u,
                    v,
                    paint::hex([r, g, b]),
                    (zoom * (start.width + end.width) * 0.5).clamp(1., 2048.) as i32,
                );
                start = *end;
            }
            return;
        }
        if !matches!(state.mode, MOVE | INSERT | REMOVE | WIDTH) || !self.work.tool.paints() {
            return;
        }
        let area = self.view_area();
        for (i, path) in drawing.paths.iter().enumerate() {
            let mut prev = None;
            for (j, node) in path.nodes.iter().enumerate() {
                let mut point = node.point;
                let mut radius = 3;
                match &state.pending {
                    Some(VectorEdit::Move(a, b, p)) if (*a, *b) == (i, j) => point = *p,
                    Some(VectorEdit::Width(a, b, w)) if (*a, *b) == (i, j) => {
                        radius = (*w * zoom * 0.5).round().clamp(4., 2000.) as i32
                    }
                    _ => (),
                }
                let (x, y) = self.project(point);
                if let Some((u, v)) = prev {
                    paint::line(dc, x, y, u, v, 0x368dcc, 1);
                }
                prev = Some((x, y));
                if hit(area, x, y) {
                    paint::ring(
                        dc,
                        rect(x - radius, y - radius, 2 * radius + 1, 2 * radius + 1),
                        0xffffff,
                        3,
                    );
                    paint::ring(
                        dc,
                        rect(x - radius, y - radius, 2 * radius + 1, 2 * radius + 1),
                        0x156ca9,
                        1,
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn draw_drag_cancel_and_reopen_vector_tools() {
        let mut a =
            App::init(std::env::temp_dir().join(format!("irism-vector-{}", blank().doc().id())));
        a.w = 1300;
        a.h = 900;
        a.zoom = 2.;
        a.work = Studio::new(Engine::new(128, 128, 1).unwrap());
        a.vector_command("vector.38140").unwrap();
        assert_eq!(a.work.doc().current().kind, Kind::Vector);
        let down = |a: &mut App, x: f32, y: f32| {
            let (u, v) = a.project([x, y]);
            assert!(a.vector_down(
                Sample::new(x, y, 1.),
                false,
                Source::Mouse,
                u as f32,
                v as f32
            ));
            assert!(a.drag == Drag::Vector)
        };
        let motion = |a: &mut App, x: f32, y: f32| {
            let (u, v) = a.project([x, y]);
            a.motion(u as f32, v as f32, 1.);
        };
        down(&mut a, 16., 40.);
        motion(&mut a, 96., 40.);
        a.finish(false);
        let original = a.work.doc().version();
        a.vector_command("vector.38142").unwrap();
        down(&mut a, 16., 40.);
        motion(&mut a, 20., 24.);
        a.finish(true);
        assert_eq!(a.work.doc().version(), original);
        down(&mut a, 16., 40.);
        motion(&mut a, 20., 24.);
        a.finish(false);
        let d = a.work.doc();
        let node = d.vector(d.active()).unwrap().paths[0].nodes[0];
        assert!((node.point[1] - 24.).abs() < 1.);
        assert!(a.work.e.undo());
        for lang in [Lang::Zh, Lang::ZhHans, Lang::Ja, Lang::En, Lang::Ko] {
            a.work.prefs.lang = lang;
            let menus = a.all_menus();
            let menu = menus.iter().find(|m| m.key == "vector").unwrap();
            assert_eq!(menu.items.len(), 9);
            assert!(menu.items.iter().all(|i| i.enabled && !i.title.is_empty()));
            assert!(
                menus
                    .iter()
                    .any(|m| m.key == "layer" && m.items.iter().any(|i| i.key == "menu.vector"))
            );
        }
    }
}
