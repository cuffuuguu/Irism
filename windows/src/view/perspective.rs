//! Ruler controls stay in page space through zoom, rotation and reflection.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RulerHandle {
    Axis(usize),
    Center,
    Radius,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct PointDrag {
    before: PerspectiveRuler,
    grip: RulerHandle,
    start: [f32; 2],
}
impl App {
    pub(crate) fn perspective_hint(&mut self) {
        let r = self.work.effective_ruler();
        let l = self.work.lang();
        let active = r.enabled && self.work.view.snap_enabled;
        let note = if r.visible && !active {
            l.text(
                "顯示透視線，自由繪製。Ctrl 拖曳可調整",
                "透視線を表示。自由に描けます。Ctrl で調整",
                "Guides only. Draw freely or Ctrl-drag to adjust",
            )
        } else if !active {
            l.text(
                "已關閉透視吸附",
                "透視スナップをオフにしました",
                "Perspective snapping off",
            )
        } else if !r.visible {
            l.text(
                "透視線已隱藏，吸附仍開啟",
                "透視線は非表示、スナップは有効です",
                "Guides hidden. Snapping is still on.",
            )
        } else if r.linked() {
            l.text(
                "連動構圖鏡頭，Ctrl 拖曳改為手動",
                "構図カメラに連動。Ctrl＋ドラッグで手動に切替",
                "Following composition camera. Ctrl-drag for manual control",
            )
        } else if r.mode == PerspectiveMode::One {
            migration::tr(
                l,
                [
                    "Ctrl 拖曳 A 移動消失點，按住 Shift 保持高度",
                    "Ctrl 拖动 A 移动消失点，按住 Shift 保持高度",
                    "Ctrl＋ドラッグで消失点 A を移動。Shift で高さを固定",
                    "Ctrl-drag A to move the vanishing point. Hold Shift to keep its height",
                    "Ctrl을 누르고 A를 끌어 소실점을 이동하세요. Shift로 높이를 고정합니다",
                ],
            )
        } else if r.mode == PerspectiveMode::Fisheye {
            l.text(
                "圓內沿曲線吸附。Ctrl 拖曳中心或外圈調整",
                "円内で曲線にスナップ。Ctrl＋ドラッグで中心・半径を調整",
                "Snap inside circle. Ctrl-drag the centre or radius",
            )
        } else {
            l.text(
                "Ctrl 點選或拖曳消失點，Shift 對齊地平線",
                "Ctrl＋ドラッグで消失点を移動、Shift で水平",
                "Ctrl-click or drag a vanishing point. Shift levels the horizon",
            )
        };
        let mode = if r.mode == PerspectiveMode::One && r.auto {
            migration::tr(
                l,
                [
                    "消失點／水平／垂直",
                    "消失点／水平／垂直",
                    "消失点・水平・垂直",
                    "Depth / horizontal / vertical",
                    "소실점 / 수평 / 수직",
                ],
            )
        } else if r.mode == PerspectiveMode::One {
            match r.axis() {
                1 => migration::tr(l, ["水平", "水平", "水平", "Horizontal", "수평"]),
                2 => migration::tr(l, ["垂直", "垂直", "垂直", "Vertical", "수직"]),
                _ => migration::tr(
                    l,
                    [
                        "消失點 A",
                        "消失点 A",
                        "消失点 A",
                        "Vanishing point A",
                        "소실점 A",
                    ],
                ),
            }
        } else if r.auto {
            l.text("自動", "自動", "Auto")
        } else {
            ["A", "B", "C"][r.axis()]
        };
        self.status = if active {
            format!("{mode}  ·  {note}")
        } else {
            note.to_string()
        };
    }
    pub(crate) fn ruler_handles(&self) -> Vec<(RulerHandle, [f32; 2])> {
        let r = self.work.effective_ruler();
        let size = self.projection().size;
        let mut out = vec![];
        if !r.visible {
            return out;
        }
        for k in 0..r.count() {
            let mut p = r.handle(size, k);
            if r.mode != PerspectiveMode::Fisheye {
                // Finite proxy at the page edge for distant vanishing points.
                let offset = (16. / self.scale()).min(size[0].min(size[1]) * 0.12);
                let mut t = 1.0_f32;
                for j in 0..2 {
                    t = t.min((size[j] * 0.5 - offset) / (p[j] - size[j] * 0.5).abs().max(1e-8));
                }
                if t < 1. {
                    for j in 0..2 {
                        p[j] = size[j] * 0.5 + (p[j] - size[j] * 0.5) * t;
                    }
                }
            }
            out.push((RulerHandle::Axis(k), p));
        }
        if r.mode == PerspectiveMode::Fisheye {
            let lens = r.lens(size);
            let [x, y] = lens.center;
            // Dedicated handles do not overlap the central depth axis.
            let step = (26. / self.scale()).min(lens.radius * 0.42);
            out.push((RulerHandle::Center, [x + step, y + step]));
            let d = lens.radius * std::f32::consts::FRAC_1_SQRT_2;
            out.push((RulerHandle::Radius, [x + d, y + d]));
        }
        out
    }
    pub(super) fn perspective_hit(&self, x: i32, y: i32) -> Option<RulerHandle> {
        let p = self.projection();
        if !hit(p.area, x, y) || self.transform_ui.is_some() {
            return None;
        }
        self.ruler_handles()
            .into_iter()
            .filter_map(|(grip, q)| {
                let (u, v) = p.project(q);
                let distance = (x as f32 - u as f32).hypot(y as f32 - v as f32);
                (distance <= 11.).then_some((grip, distance))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|v| v.0)
    }
    pub(super) fn start_point_drag(&mut self, grip: RulerHandle, x: i32, y: i32) {
        self.drag = Drag::Vanishing(PointDrag {
            before: self.work.effective_ruler(),
            grip,
            start: self.projection().unproject(x as f32, y as f32),
        });
        if let RulerHandle::Axis(k) = grip
            && self.work.view.perspective.mode != PerspectiveMode::One
        {
            self.work.view.perspective.select_axis(k);
        }
    }
    pub(crate) fn move_point(&mut self, drag: PointDrag, x: f32, y: f32, level: bool) {
        let proj = self.projection();
        let p = proj.unproject(x, y);
        let mut r = drag.before;
        let mut lens = r.lens(proj.size);
        let [dx, dy] = [p[0] - drag.start[0], p[1] - drag.start[1]];
        if dx.hypot(dy) * proj.scale < 1.0 {
            return;
        }
        match drag.grip {
            RulerHandle::Axis(k) => {
                let [a, b] = r.handle(proj.size, k);
                let mut target = [a + dx, b + dy];
                if r.mode == PerspectiveMode::Fisheye {
                    let [cx, cy] = lens.center;
                    let v = [target[0] - cx, target[1] - cy];
                    let d = v[0].hypot(v[1]);
                    if d >= lens.radius {
                        let t = lens.radius * 0.99999 / d;
                        target = [cx + v[0] * t, cy + v[1] * t];
                    }
                } else if level && r.mode == PerspectiveMode::One {
                    target[1] = b;
                } else if level {
                    if k == 2 {
                        let [a, b] = r.points(proj.size);
                        target[0] = (a[0] + b[0]) * 0.5;
                    } else {
                        target[1] = r.handle(proj.size, 1 - k)[1];
                    }
                }
                if !r.place_axis(proj.size, k, target) {
                    return;
                }
            }
            RulerHandle::Center => {
                lens.center[0] += dx;
                lens.center[1] += dy;
                if !r.set_lens(lens) {
                    return;
                }
            }
            RulerHandle::Radius => {
                let dist = |q: [f32; 2]| (q[0] - lens.center[0]).hypot(q[1] - lens.center[1]);
                lens.radius =
                    (lens.radius + dist(p) - dist(drag.start)).max((24. / proj.scale).max(1.));
                if !r.set_lens(lens) {
                    return;
                }
            }
        }
        self.work.view.perspective = r;
    }
    pub(crate) fn finish_point(&mut self, drag: PointDrag, cancel: bool) {
        if cancel {
            self.work.view.perspective = drag.before;
        }
        self.perspective_hint();
    }
}
