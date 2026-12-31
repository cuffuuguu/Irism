//! The same screen coordinates drive drawing, cursor choice and pen hit tests.
use super::geometry::{edge, length, rotate_knob};
use super::*;
use paint::{boxy, label, line, ring};

impl TransformMode {
    fn title(self, l: Lang) -> &'static str {
        match self {
            Self::ScaleRotate => l.text("縮放・旋轉", "拡縮・回転", "Scale / rotate"),
            Self::Scale => l.text("縮放", "拡大・縮小", "Scale"),
            Self::Rotate => l.text("旋轉", "回転", "Rotate"),
            Self::Free => l.text("自由變形", "自由変形", "Free transform"),
            Self::Skew => l.text("歪斜", "ゆがみ", "Skew"),
            Self::Parallel => l.text("平行歪斜", "平行ゆがみ", "Parallel skew"),
            Self::Perspective => l.text("遠近歪斜", "遠近ゆがみ", "Perspective"),
        }
    }
}
impl TransformUi {
    fn hint(&self, l: Lang) -> String {
        if self.mesh.is_some() {
            return if self.invalid {
                l.text(
                    "網格不可交叉，請縮小幅度",
                    "格子が折れないように移動量を減らしてください",
                    "Grid would fold. Reduce the movement.",
                )
            } else if self.mesh.as_ref().is_some_and(|m| m.box_mode) {
                migration::tr(
                    l,
                    [
                        "拖曳框選　Ctrl 加選　Alt 減選",
                        "拖动框选　Ctrl 加选　Alt 减选",
                        "ドラッグで範囲選択　Ctrl 追加　Alt 解除",
                        "Drag a box · Ctrl add · Alt remove",
                        "드래그로 선택　Ctrl 추가　Alt 해제",
                    ],
                )
            } else {
                migration::tr(
                    l,
                    [
                        "Ctrl 多選　Shift 45°　Alt 旋轉縮放",
                        "Ctrl 多选　Shift 45°　Alt 旋转缩放",
                        "Ctrl 複数選択　Shift 45°　Alt 回転・拡縮",
                        "Ctrl multi · Shift 45° · Alt rotate/scale",
                        "Ctrl 다중 선택　Shift 45°　Alt 회전·확대",
                    ],
                )
            }
            .into();
        }
        if self.invalid {
            return l
                .text(
                    "角點不可交叉或重疊",
                    "辺の交差や角の重なりは無効です",
                    "Keep corners separate and uncrossed",
                )
                .into();
        }
        if self.grip.is_some_and(|g| g.handle == Handle::Pivot)
            && let Some([x, y]) = self.pivot
        {
            return format!("X {x:.2}   Y {y:.2} px");
        }
        if let Some(g) = self.grip
            && g.handle == Handle::Move
        {
            let [x, y] = sub(self.quad[0], g.start[0]);
            return format!(
                "X {x:+.0}   Y {y:+.0} px    ·    Shift {}",
                l.text("固定方向", "方向固定", "lock axis")
            );
        }
        if self.grip.is_some() || self.changed() {
            let [w, h, angle] = geometry::measures(self.quad);
            return format!("{w:.2} × {h:.2} px    ·    {angle:.2}°");
        }
        match self.mode {
            TransformMode::ScaleRotate | TransformMode::Scale => l.text(
                "Shift 等比　Alt 中心縮放　Ctrl 自由變形",
                "Shift 比率固定 Alt 中心 Ctrl 自由変形",
                "Shift ratio   ·   Alt centre   ·   Ctrl free",
            ),
            TransformMode::Rotate => migration::tr(
                l,
                [
                    "拖曳中心點　Shift 15°",
                    "拖动中心点　Shift 15°",
                    "中心点をドラッグ　Shift 15°",
                    "Drag pivot · Shift 15°",
                    "중심점 드래그　Shift 15°",
                ],
            ),
            TransformMode::Free => l.text(
                "拖曳角點或邊　Shift 固定方向",
                "角や辺をドラッグ　Shift で方向固定",
                "Drag corners or edges   ·   Shift locks axis",
            ),
            TransformMode::Skew => l.text(
                "沿框邊拖曳單一角點",
                "辺に沿って角をドラッグ",
                "Drag one corner along an edge",
            ),
            TransformMode::Parallel => l.text(
                "沿框邊同時移動兩個角點",
                "辺に沿って両端を移動",
                "Slide both corners along an edge",
            ),
            TransformMode::Perspective => l.text(
                "拖曳角點對稱收放",
                "角をドラッグして対称に変形",
                "Drag a corner to taper the edge",
            ),
        }
        .into()
    }
}

pub(super) struct Strip {
    pub(super) card: RECT,
    buttons: [(RECT, &'static str); 4],
    values: Option<RECT>,
    filter: Option<RECT>,
}
impl App {
    pub(super) fn transform_screen(&self) -> Quad {
        self.transform_ui.as_ref().unwrap().quad.map(|p| {
            let (x, y) = self.project([p[0] as f32, p[1] as f32]);
            [x as f64, y as f64]
        })
    }

    pub(super) fn strip(&self, q: Quad) -> Strip {
        let width = (self.right() - self.left() - 12).clamp(120, 384);
        let h = 56;
        let x = (self.center().0 - width / 2).max(self.left());
        let top = self.top() + 7;
        let bottom = (self.bottom() - h - 7).max(top);
        let high = q.iter().map(|p| p[1] as i32).min().unwrap();
        let low = q.iter().map(|p| p[1] as i32).max().unwrap();
        let y = if low + 16 <= bottom {
            (low + 16).max(top)
        } else if high - 36 - h >= top {
            (high - 36 - h).min(bottom)
        } else {
            // A full-page selection often has both edge handles close
            // to the viewport boundary. Keep them clickable when zoomed.
            let cost = |y| {
                let panel = rect(x - 9, y - 9, width + 18, h + 18);
                (0..4)
                    .flat_map(|i| [q[i], edge(q, i)])
                    .chain([rotate_knob(q), center(q)])
                    .filter(|p| hit(panel, p[0] as i32, p[1] as i32))
                    .count()
            };
            [bottom, top, (bottom - 78).max(top), (top + 78).min(bottom)]
                .into_iter()
                .min_by_key(|&y| cost(y))
                .unwrap()
        };
        let side = ((width - 12) * 21 / 100).min(78);
        let mode = width - side * 3 - 12;
        let button = |i| rect(x + mode + 6 + i * side, y + 4, side - 2, 27);
        Strip {
            card: rect(x, y, width, h),
            filter: self
                .transform_ui
                .as_ref()
                .filter(|s| !s.moving && s.grip.is_none() && width >= 235)
                .map(|_| rect(x + 6, y + 33, 104, 20)),
            values: self.transform_ui.as_ref().and_then(|s| {
                let w = (width / 3).min(73);
                (s.mesh.is_none() && s.grip.is_none() && !s.moving)
                    .then(|| rect(x + width - w - 8, y + 33, w, 20))
            }),
            buttons: [
                (rect(x + 4, y + 4, mode, 27), "menu.transform"),
                (button(0), "transform.reset"),
                (button(1), "transform.cancel"),
                (button(2), "transform.apply"),
            ],
        }
    }

    pub(super) fn transform_button(&self, x: i32, y: i32) -> Option<(RECT, &'static str)> {
        if let Some((r, id, _)) = self
            .mesh_buttons()
            .into_iter()
            .find(|(r, _, _)| hit(*r, x, y))
        {
            return Some((r, id));
        }
        let strip = self.strip(self.transform_screen());
        if !hit(strip.card, x, y) {
            return None;
        }
        if let Some(r) = strip.filter
            && hit(r, x, y)
        {
            return Some((r, "transform.filters"));
        }
        if let Some(r) = strip.values
            && hit(r, x, y)
        {
            return Some((r, "transform.values"));
        }
        Some(
            strip
                .buttons
                .into_iter()
                .find(|(r, _)| hit(*r, x, y))
                .unwrap_or((strip.card, "")),
        )
    }
    pub(crate) fn transform_cursor(&self, x: f32, y: f32) -> Option<*const u16> {
        let s = self.transform_ui.as_ref()?;
        let (u, v) = (x as i32, y as i32);
        if !self.in_view(u, v) {
            return Some(IDC_ARROW);
        }
        if pressed(VK_SPACE) {
            return Some(IDC_HAND);
        }
        if s.moving {
            return Some(IDC_SIZEALL);
        }
        if self.transform_button(u, v).is_some() {
            return Some(IDC_HAND);
        }
        if s.mesh.is_some() {
            return Some(IDC_CROSS);
        }
        let q = self.transform_screen();
        let part = self.transform_hit(s, q, [x as f64, y as f64]);
        let axis = match part {
            Some(Handle::Pivot) => return Some(IDC_CROSS),
            Some(Handle::Move) => return Some(IDC_SIZEALL),
            Some(Handle::Rotate) => return Some(IDC_HAND),
            Some(Handle::Corner(i)) => sub(q[i], q[(i + 2) % 4]),
            Some(Handle::Edge(i)) => sub(edge(q, i), edge(q, (i + 2) % 4)),
            None => return Some(IDC_ARROW),
        };
        if pressed(VK_CONTROL)
            || !matches!(s.mode, TransformMode::ScaleRotate | TransformMode::Scale)
        {
            return Some(IDC_CROSS);
        }
        let direction = (axis[1].atan2(axis[0]).to_degrees() / 45.).round() as i32;
        Some(match direction.rem_euclid(4) {
            0 => IDC_SIZEWE,
            1 => IDC_SIZENWSE,
            2 => IDC_SIZENS,
            _ => IDC_SIZENESW,
        })
    }

    pub(crate) unsafe fn transform_overlay(&self, dc: HDC) {
        let Some(s) = self.transform_ui.as_deref() else {
            return;
        };
        let q = self.transform_screen();
        let dark = self.painter();
        let (panel, field, ink, accent) = if dark {
            (0x323335, 0x494a4d, 0xe3e4e6, 0x72cfde)
        } else {
            (0xf2f3f8, 0xe1e4ee, 0x22283a, 0x554fd0)
        };
        let frame = if s.invalid {
            0xff9674
        } else if dark {
            accent
        } else {
            0xe5ebff
        };
        let l = self.work.lang();
        let stroke = |a: P, b: P| {
            let (x, y, u, v) = (a[0] as i32, a[1] as i32, b[0] as i32, b[1] as i32);
            line(dc, x, y, u, v, 0x22283a, 3);
            line(dc, x, y, u, v, frame, 1);
        };
        if let Some(m) = &s.mesh {
            self.draw_mesh(dc, s, m, frame);
        } else {
            for i in 0..4 {
                stroke(q[i], q[(i + 1) % 4]);
            }
            if s.moving {
                let area = rect(self.center().0 - 122, self.bottom() - 35, 244, 27);
                boxy(dc, area, panel, 6);
                label(dc, area, &s.hint(l), ink, 12, false, true);
                return;
            }
            let point = |p: P, rad: i32| {
                rect(
                    p[0] as i32 - rad,
                    p[1] as i32 - rad,
                    rad * 2 + 1,
                    rad * 2 + 1,
                )
            };
            if s.mode.rotates() {
                let knob = rotate_knob(q);
                stroke(edge(q, 0), knob);
                boxy(dc, point(knob, 6), 0x23262c, 13);
                ring(dc, point(knob, 4), frame, 2);
            }
            for i in 0..4 {
                let handle = |p: P| {
                    boxy(dc, point(p, 5), 0x22283a, 2);
                    boxy(dc, point(p, 4), frame, 2);
                    boxy(dc, point(p, 2), 0xffffff, 2);
                };
                handle(q[i]);
                if length(sub(q[i], q[(i + 1) % 4])) >= 34. {
                    handle(edge(q, i));
                }
            }
            let c = self.pivot_screen(s);
            if s.mode.rotates() {
                ring(dc, point(c, 7), 0x202532, 3);
                ring(dc, point(c, 7), 0xffce71, 1);
            }
            stroke(sub(c, [5., 0.]), add(c, [6., 0.]));
            stroke(sub(c, [0., 5.]), add(c, [0., 6.]));
        }
        let Strip {
            card,
            buttons,
            values,
            filter,
        } = self.strip(q);
        boxy(
            dc,
            rect(
                card.left - 1,
                card.top - 1,
                card.right - card.left + 2,
                card.bottom - card.top + 2,
            ),
            0x242832,
            7,
        );
        boxy(dc, card, panel, 6);
        for (r, id) in buttons {
            let text = match id {
                "menu.transform" if s.mesh.is_some() => mesh::title(l),
                "menu.transform" => s.mode.title(l),
                "transform.reset" => l.text("重設", "リセット", "Reset"),
                "transform.cancel" => l.text("取消", "キャンセル", "Cancel"),
                _ => l.text("確定", "確定", "Apply"),
            };
            let apply = id == "transform.apply";
            let mode = id == "menu.transform";
            let color = if apply && dark {
                0x202b32
            } else if apply {
                0xffffff
            } else {
                ink
            };
            boxy(dc, r, if apply { accent } else { field }, 4);
            let mut area = r;
            if mode {
                area.right -= 13;
                let (x, y) = (r.right - 10, (r.top + r.bottom) / 2);
                line(dc, x - 3, y - 1, x, y + 2, ink, 1);
                line(dc, x, y + 2, x + 4, y - 2, ink, 1);
            }
            label(dc, area, text, color, 12, apply, true);
        }
        let mut hint = rect(card.left + 4, card.top + 31, card.right - card.left - 8, 23);
        if let Some(r) = filter {
            hint.left = r.right + 3;
            boxy(dc, r, field, 4);
            let mut text = r;
            text.right -= 12;
            label(
                dc,
                text,
                controls::filter_title(l, s.filter),
                ink,
                12,
                false,
                true,
            );
            let (x, y) = (r.right - 10, (r.top + r.bottom) / 2);
            line(dc, x - 3, y - 1, x, y + 2, ink, 1);
            line(dc, x, y + 2, x + 3, y - 1, ink, 1);
        }
        if let Some(r) = values {
            hint.right = r.left - 3;
            boxy(dc, r, field, 4);
            label(dc, r, precision::button(l), ink, 12, false, true);
        }
        label(
            dc,
            hint,
            &s.hint(l),
            if s.invalid {
                if dark { 0xff9870 } else { 0xb33124 }
            } else {
                ink
            },
            12,
            false,
            true,
        );
    }
}
