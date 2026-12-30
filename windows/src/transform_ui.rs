//! Native, modal on-canvas transforms. Only Apply (or dropping the Move tool)
//! writes the document. The preview and local undo stack are disposable.
use super::*;
mod geometry;
mod mesh;
mod overlay;
#[cfg(test)]
mod tests;
use geometry::{Grip, Handle, Mode as TransformMode, P, Quad, add, center, rect_quad, sub};

pub(super) struct TransformUi {
    mesh: Option<mesh::Lattice>,
    bounds: [usize; 4],
    quad: Quad,
    mode: TransformMode,
    moving: bool,
    grip: Option<Grip>,
    undo: Vec<Quad>,
    redo: Vec<Quad>,
    preview: Option<TransformPreview>,
    rendered: Option<Quad>,
    invalid: bool,
    source: (u128, u64, usize, u32),
}

fn identity(s: &Studio) -> (u128, u64, usize, u32) {
    let d = s.doc();
    (d.id(), d.version(), d.page_index(), d.current().id)
}
impl TransformUi {
    fn new(s: &Studio, mode: TransformMode, moving: bool) -> Self {
        let bounds = s.active_bounds();
        Self {
            mesh: None,
            bounds,
            quad: rect_quad(bounds),
            mode,
            moving,
            grip: None,
            undo: Vec::new(),
            redo: Vec::new(),
            preview: None,
            rendered: None,
            invalid: false,
            source: identity(s),
        }
    }
    fn changed(&self) -> bool {
        if let Some(mesh) = &self.mesh {
            return mesh.map.grid().changed();
        }
        self.quad
            .into_iter()
            .zip(rect_quad(self.bounds))
            .any(|(p, q)| geometry::length(sub(p, q)) > 1e-7)
    }
    fn mapping(&self) -> Transform {
        if self.moving {
            let [dx, dy] = sub(self.quad[0], rect_quad(self.bounds)[0]);
            Transform::translate(dx, dy)
        } else {
            // Only rect_quad and validated proposals enter the local history.
            Transform::quad(self.bounds, self.quad).unwrap()
        }
    }
    fn remember(&mut self, before: Quad) {
        if before != self.quad {
            if self.undo.len() >= 64 {
                self.undo.remove(0);
            }
            self.undo.push(before);
            self.redo.clear();
        }
    }
    fn propose(&mut self, q: Quad) {
        self.invalid = Transform::quad(self.bounds, q).is_none();
        if !self.invalid {
            let previous = std::mem::replace(&mut self.quad, q);
            if self.grip.is_none() {
                self.remember(previous);
            }
        }
    }
    fn history(&mut self, redo: bool) {
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some(q) = from.pop() {
            to.push(std::mem::replace(&mut self.quad, q));
            self.invalid = false;
        }
    }
    fn numeric(&mut self, id: &str, value: &str) -> bool {
        let q = if id == "warp" {
            let Some(a) = numbers::<8>(value) else {
                return false;
            };
            std::array::from_fn(|i| [a[2 * i] as f64, a[2 * i + 1] as f64])
        } else {
            let Some(a) = numbers::<5>(value) else {
                return false;
            };
            let [x, y, w, h, deg] = a.map(f64::from);
            if !(0.1..=10000.).contains(&w.abs())
                || !(0.1..=10000.).contains(&h.abs())
                || x.abs() > 300000.
                || y.abs() > 300000.
            {
                return false;
            }
            let op = Transform::around(center(self.quad), [x, y], [w / 100., h / 100.], deg);
            self.quad.map(|[x, y]| op.point(x, y))
        };
        self.propose(q);
        !self.invalid
    }
}

impl App {
    fn transform_start(&mut self, mode: TransformMode, moving: bool) -> bool {
        if self.work.busy() || !self.work.e.can_transform() {
            let l = self.work.lang();
            self.status=if self.work.e.selection().is_some() {
                l.text("選區變形需要未鎖定的可見點陣圖層，請解除透明度鎖定",
                "選択範囲の変形には表示中のラスターレイヤーを選び、ロックと透明ピクセルのロックを解除してください",
                "Select a visible, unlocked paint layer and unlock alpha to transform a selection")
            } else {
                l.text("請選擇可見且未鎖定的圖層，資料夾內勿含鎖定或 3D 圖層",
                "表示中のレイヤーを選び、フォルダー内のロックと 3D レイヤーを確認してください",
                "Choose a visible unlocked layer or a folder without locked or 3D layers")
            }.into();
            return false;
        }
        self.transform_ui = Some(Box::new(TransformUi::new(&self.work, mode, moving)));
        self.status = self
            .work
            .lang()
            .text(
                "拖曳移動　Enter 確定　Esc 取消",
                "ドラッグで移動　Enter 確定　Esc キャンセル",
                "Drag to move · Enter applies · Esc cancels",
            )
            .into();
        true
    }

    pub(super) fn transform_menu(&self, m: &mut Menu) {
        let active = self.transform_ui.as_deref();
        for item in &mut m.items {
            let id = item.key.as_str();
            if id == "menu.transform" {
                item.enabled = self.work.e.can_transform();
            } else if m.key == "transform" {
                item.enabled = if matches!(id, "transform.apply" | "transform.cancel") {
                    item.shortcut = if id == "transform.apply" {
                        "Enter"
                    } else {
                        "Esc"
                    }
                    .into();
                    active.is_some()
                } else {
                    self.work.e.can_transform()
                };
                if id == "transform.mesh" {
                    item.enabled = self.work.e.can_mesh_transform()
                        && active.is_none_or(|s| s.mesh.is_some() || !s.changed());
                    item.checked = active.is_some_and(|s| s.mesh.is_some());
                } else {
                    item.checked = active.is_some_and(|s| {
                        s.mesh.is_none() && TransformMode::command(id) == Some(s.mode)
                    });
                    if let Some(s) = active
                        && s.mesh.is_some()
                        && (matches!(id, "transform.values" | "warp")
                            || s.changed() && TransformMode::command(id).is_some())
                    {
                        item.enabled = false;
                    }
                }
            } else if active.is_some() && m.key == "edit" {
                item.enabled = match id {
                    "undo" => active.is_some_and(|s| {
                        s.mesh
                            .as_ref()
                            .map_or(!s.undo.is_empty(), |m| !m.undo.is_empty())
                    }),
                    "redo" => active.is_some_and(|s| {
                        s.mesh
                            .as_ref()
                            .map_or(!s.redo.is_empty(), |m| !m.redo.is_empty())
                    }),
                    _ => false,
                };
            }
        }
    }
    pub(super) unsafe fn transform_command(&mut self, h: HWND, id: &str) -> bool {
        if id == "transform.mesh" {
            if self.transform_ui.as_ref().is_some_and(|s| s.mesh.is_some()) {
                return true;
            }
            if self.transform_ui.as_ref().is_some_and(|s| s.changed()) {
                self.transform_notice();
                return true;
            }
            if !self.work.e.can_mesh_transform() {
                self.status = self
                    .work
                    .lang()
                    .text(
                        "請選取未鎖定的點陣或向量圖層",
                        "ロックされていないラスターまたはベクターレイヤーを選択",
                        "Select an unlocked raster or vector layer",
                    )
                    .into();
                return true;
            }
            if self.transform_start(TransformMode::Free, false) {
                let s = self.transform_ui.as_mut().unwrap();
                s.mesh = mesh::Lattice::new(s.bounds);
                if s.mesh.is_none() {
                    self.end_transform(false);
                }
            }
            return true;
        }
        if let Some(mode) = TransformMode::command(id) {
            if let Some(s) = self.transform_ui.as_mut() {
                if s.mesh.is_some() && s.changed() {
                    self.transform_notice();
                    return true;
                }
                s.mesh = None;
                s.mode = mode;
                s.invalid = false;
            } else {
                self.transform_start(mode, false);
            }
            return true;
        }
        let Some(s) = self.transform_ui.as_deref_mut() else {
            return false;
        };
        if let Some(mesh) = s.mesh.as_mut() {
            if matches!(
                id,
                "undo" | "redo" | "transform.reset" | "flip.x" | "flip.y"
            ) || id.starts_with("transform.mesh.")
            {
                s.invalid = !mesh.action(id);
                return true;
            }
            if matches!(id, "warp" | "transform.values") {
                self.transform_notice();
                return true;
            }
        }
        match id {
            "menu.transform" | "view.fit" | "view.actual" | "view.in" | "view.out"
            | "view.focus" => return false,
            "transform.apply" => {
                self.end_transform(true);
            }
            "transform.cancel" => {
                self.end_transform(false);
            }
            "transform.reset" => s.propose(rect_quad(s.bounds)),
            "undo" | "redo" => s.history(id == "redo"),
            "flip.x" | "flip.y" => {
                let [a, b, c, d] = s.quad;
                s.propose(if id == "flip.x" {
                    [b, a, d, c]
                } else {
                    [d, c, b, a]
                });
            }
            "transform.values" | "warp" => {
                let l = self.work.lang();
                let (title, initial) = if id == "warp" {
                    (
                        l.text(
                            "四角座標 XY，左上起順時針",
                            "左上から時計回りの四隅 XY",
                            "Four XY pairs, clockwise from top left",
                        ),
                        s.quad
                            .iter()
                            .flatten()
                            .map(|v| format!("{v:.4}"))
                            .collect::<Vec<_>>()
                            .join(" "),
                    )
                } else {
                    (
                        l.text(
                            "調整預覽　位移 X、Y、寬 %、高 %、角度",
                            "プレビュー調整　移動 X、Y、幅 %、高さ %、角度",
                            "Adjust preview · X, Y, W%, H%, angle",
                        ),
                        "0 0 100 100 0".to_owned(),
                    )
                };
                if let Some(value) = dialogs::prompt(h, l, title, &initial)
                    && !s.numeric(id, &value)
                {
                    msg(
                        h,
                        l.text(
                            "請確認數值與四角順序",
                            "数値と四隅の順序を確認してください",
                            "Check the values and the order of the corners",
                        ),
                        MB_ICONWARNING,
                    );
                }
            }
            _ => self.transform_notice(),
        }
        true
    }

    fn transform_notice(&mut self) {
        self.status = self
            .work
            .lang()
            .text(
                "請先按 Enter 確定或 Esc 取消變形",
                "Enter で変形を確定、Esc でキャンセルしてください",
                "Press Enter to apply or Esc to cancel the transform first",
            )
            .into();
    }

    fn document_point(&self, x: f32, y: f32) -> P {
        let p = self.point(x, y, 1.);
        [p.x as f64, p.y as f64]
    }
    fn grab_transform(&mut self, x: f32, y: f32, handle: Handle, source: Source) {
        let from = self.document_point(x, y);
        let s = self.transform_ui.as_mut().unwrap();
        s.grip = Some(Grip {
            from,
            start: s.quad,
            handle,
        });
        self.drag = Drag::Transform;
        self.mouse_start = (source == Source::Mouse).then(|| (Instant::now(), x, y));
    }
    pub(super) fn begin_move(&mut self, x: f32, y: f32, source: Source) {
        if self.transform_start(TransformMode::ScaleRotate, true) {
            self.grab_transform(x, y, Handle::Move, source);
        }
    }
    pub(super) unsafe fn transform_down(&mut self, h: HWND, x: f32, y: f32, source: Source) {
        let (u, v) = (x as i32, y as i32);
        if !self.in_view(u, v) {
            if let Some((r, action)) = self.layout().into_iter().find(|(r, _)| hit(*r, u, v)) {
                match action {
                    Click::Menu("edit") => self.show_menu(h, "edit", Some((r.left, r.bottom))),
                    Click::Cmd(id) => self.invoke(h, id),
                    _ => self.transform_notice(),
                }
            }
            return;
        }
        if pressed(VK_SPACE) {
            self.drag = Drag::Pan(u, v);
            return;
        }
        let s = self.transform_ui.as_ref().unwrap();
        if let Some((button, id)) = self.transform_button(u, v) {
            if id == "menu.transform" {
                self.show_menu(h, "transform", Some((button.left, button.bottom)));
            } else if !id.is_empty() {
                self.invoke(h, id);
            }
        } else if s.mesh.is_some() {
            self.mesh_down(x, y, source, pressed(VK_CONTROL));
        } else if let Some(handle) =
            geometry::hit_handle(self.transform_screen(), [x as f64, y as f64], s.mode)
        {
            self.grab_transform(x, y, handle, source);
        }
    }
    pub(super) fn transform_motion(&mut self, x: f32, y: f32, shift: bool, ctrl: bool, alt: bool) {
        let to = self.document_point(x, y);
        if self.transform_ui.as_ref().is_some_and(|s| s.mesh.is_some()) {
            self.mesh_motion(to, shift, alt);
            return;
        }
        let to = if let Some(g) = self.transform_ui.as_ref().and_then(|s| s.grip)
            && g.handle != Handle::Rotate
        {
            let origin = match g.handle {
                Handle::Corner(i) => g.start[i],
                Handle::Edge(i) => geometry::edge(g.start, i),
                _ => g.start[0],
            };
            let target = add(origin, sub(to, g.from));
            let snapped = self.snap_position(target.map(|v| v as f32)).map(f64::from);
            add(to, sub(snapped, target))
        } else {
            to
        };
        if let Some(s) = self.transform_ui.as_mut()
            && let Some(grip) = s.grip
        {
            s.propose(grip.drag(to, s.mode, shift, ctrl, alt));
        }
    }
    pub(super) fn transform_release(&mut self, cancel: bool) {
        let Some(s) = self.transform_ui.as_mut() else {
            return;
        };
        if let Some(m) = s.mesh.as_mut() {
            m.release(cancel || s.invalid);
            s.invalid = false;
            return;
        }
        if let Some(grip) = s.grip.take() {
            if cancel {
                s.quad = grip.start;
            } else {
                s.remember(grip.start);
            }
            s.invalid = false;
        }
        if s.moving {
            self.end_transform(!cancel);
        }
    }
    fn end_transform(&mut self, apply: bool) -> bool {
        let Some(s) = self.transform_ui.take() else {
            return true;
        };
        let l = self.work.lang();
        if !apply || !s.changed() {
            self.status = if apply {
                l.text("沒有變更", "変更なし", "No changes")
            } else {
                l.text(
                    "已取消變形",
                    "変形をキャンセルしました",
                    "Transform cancelled",
                )
            }
            .into();
            return true;
        }
        if s.source != identity(&self.work)
            || !if let Some(m) = &s.mesh {
                self.work.e.mesh_transform(&m.map)
            } else {
                self.work.e.transform(s.mapping(), s.moving)
            }
        {
            self.status = l
                .text(
                    "無法套用變形，已保留原稿",
                    "変形を適用できません。元の画像を保持しました",
                    "Could not apply transform. Original preserved.",
                )
                .into();
            return false;
        }
        // Move is committed inside App::finish, which marks the edit itself.
        if !s.moving {
            self.modified();
        }
        true
    }
    pub(super) unsafe fn close_transform(&mut self, h: HWND) -> bool {
        if !self.transform_ui.as_ref().is_some_and(|s| s.changed()) {
            return self.end_transform(false);
        }
        match msg(
            h,
            self.work.lang().text(
                "關閉前套用變形？",
                "閉じる前に変形を確定しますか？",
                "Apply the transform before closing?",
            ),
            MB_YESNOCANCEL | MB_ICONQUESTION,
        ) {
            IDYES => self.end_transform(true),
            IDNO => self.end_transform(false),
            _ => false,
        }
    }
    pub(super) unsafe fn transform_key(&mut self, k: u16) -> bool {
        if matches!(k, VK_ESCAPE | VK_RETURN) {
            if self.drag != Drag::Idle {
                self.finish(k == VK_ESCAPE);
            }
            self.end_transform(k == VK_RETURN);
            self.tablet_down = false;
            ReleaseCapture();
            return true;
        }
        if self.drag != Drag::Idle {
            return true;
        }
        if let Some(mesh) = self.transform_ui.as_mut().and_then(|s| s.mesh.as_mut())
            && pressed(VK_CONTROL)
        {
            match k {
                0x41 => {
                    mesh.action("transform.mesh.all");
                    return true;
                }
                0x44 => {
                    mesh.action("transform.mesh.none");
                    return true;
                }
                0x5a | 0x59 => {
                    mesh.history(k == 0x59 || pressed(VK_SHIFT));
                    return true;
                }
                _ => {}
            }
        }
        let d = if pressed(VK_SHIFT) { 10. } else { 1. };
        let delta = match k {
            VK_LEFT => [-d, 0.],
            VK_RIGHT => [d, 0.],
            VK_UP => [0., -d],
            VK_DOWN => [0., d],
            _ => return false,
        };
        let s = self.transform_ui.as_mut().unwrap();
        if let Some(m) = s.mesh.as_mut() {
            s.invalid = !m.offset(delta);
        } else {
            s.propose(s.quad.map(|p| add(p, delta)));
        }
        true
    }

    pub(super) fn transform_pixels(&self) -> Option<&TransformPreview> {
        self.transform_ui.as_ref().and_then(|s| s.preview.as_ref())
    }
    pub(super) fn refresh_transform(&mut self) {
        let Some(s) = self.transform_ui.as_ref() else {
            return;
        };
        if s.source != identity(&self.work) {
            self.end_transform(false);
            return;
        }
        let (l, t, r, b) = (self.left(), self.top(), self.right(), self.bottom());
        let d = self.work.doc();
        let mut area = [d.width(), d.height(), 0, 0];
        for (x, y) in [(l, t), (r, t), (r, b), (l, b)] {
            let [x, y] = self.document_point(x as f32, y as f32);
            area[0] = area[0].min((x.floor() as usize).saturating_sub(1));
            area[1] = area[1].min((y.floor() as usize).saturating_sub(1));
            area[2] = area[2].max((x.ceil() as usize).saturating_add(1).min(d.width()));
            area[3] = area[3].max((y.ceil() as usize).saturating_add(1).min(d.height()));
        }
        let s = self.transform_ui.as_mut().unwrap();
        if !s.changed() || area[0] >= area[2] || area[1] >= area[3] {
            s.preview = None;
            s.rendered = None;
            return;
        }
        area[0] = area[0] / SIDE * SIDE;
        area[1] = area[1] / SIDE * SIDE;
        area[2] = area[2].next_multiple_of(SIDE).min(d.width());
        area[3] = area[3].next_multiple_of(SIDE).min(d.height());
        if !s.preview.as_ref().is_some_and(|p| p.area() == area) {
            s.preview = TransformPreview::new(&self.work, area);
            s.rendered = None;
        }
        if s.rendered == Some(s.quad) && !s.mesh.as_ref().is_some_and(|m| m.dirty) {
            return;
        }
        let tr = s.mapping();
        if let Some(p) = s.preview.as_mut()
            && if let Some(m) = &s.mesh {
                p.render_mesh(&m.map).is_ok()
            } else {
                p.render(tr, s.moving).is_ok()
            }
        {
            if let Some(m) = s.mesh.as_mut() {
                m.dirty = false;
            }
            s.rendered = Some(s.quad);
        } else {
            s.preview = None;
            self.status = self
                .work
                .lang()
                .text(
                    "無法顯示變形預覽",
                    "変形プレビューを表示できません",
                    "Transform preview unavailable",
                )
                .into();
        }
    }
}
