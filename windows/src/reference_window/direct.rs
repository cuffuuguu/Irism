//! Temporary canvas gestures. Unlike the independent inspection camera, these
//! commit to the referenced layer. A tap never writes ink.
use super::*;

fn hand_control(k: Handle) -> bool {
    matches!(
        k,
        Handle::Joint(
            _,
            Joint::HandL | Joint::HandR | Joint::WristL | Joint::WristR
        )
    )
}

fn nearest_control(points: &[(i32, i32, Handle)], x: f32, y: f32) -> Option<Handle> {
    points
        .iter()
        .rev()
        .filter_map(|&(a, b, k)| {
            let d = (x - a as f32).hypot(y - b as f32);
            // Within a small overlap favour the hand over the chest or hip.
            (d < 15.).then_some((d - if hand_control(k) { 2.5 } else { 0. }, k))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, k)| k)
}

#[derive(Default)]
pub(super) struct Direct {
    pub(super) inline: Option<Box<super::inline::Editor>>,
    binding: Option<Binding>,
    pub(super) tab: Tab,
    pub(super) gesture: Option<Motion>,
    serial: u64,
    pub(super) preview: Option<Vec<u8>>,
    task: Option<thread::JoinHandle<(u64, SceneEdit, Option<Vec<u8>>)>>,
    requested: Option<SceneEdit>,
}
impl App {
    pub(crate) fn direct_mode(&self) -> Option<&'static str> {
        let d = self.work.doc();
        let direct = &self.observer.direct;
        if self.inline_active() {
            return Some(match direct.tab {
                Tab::Pose => "desk.guide.people",
                Tab::Light => "desk.guide.light",
                _ => "desk.guide.camera",
            });
        }
        if self.focus || !self.work.helpers || !self.guide_enabled() {
            return None;
        }
        let b = direct.binding?;
        if !b.matches(d) || d.scene(b.id).is_none() {
            return None;
        }
        Some(match direct.tab {
            Tab::Pose => "desk.guide.people",
            Tab::Light => "desk.guide.light",
            _ => "desk.guide.camera",
        })
    }
    pub(crate) fn direct_select(&mut self, id: u32, key: &str) {
        if self.inline_active() && !self.inline_finish(true) {
            return;
        }
        let doc = self.work.doc();
        if doc.scene(id).is_none() {
            return;
        }
        let binding = Binding::new(doc, id);
        self.work.helpers = true;
        let direct = &mut self.observer.direct;
        direct.binding = Some(binding);
        direct.tab = match key {
            "desk.guide.people" => Tab::Pose,
            "desk.guide.light" => Tab::Light,
            _ => Tab::Camera,
        };
        direct.serial = direct.serial.wrapping_add(1);
        direct.preview = None;
        direct.requested = None;
        direct.gesture = None;
    }
    pub(crate) fn direct_exit(&mut self) {
        self.observer.direct = Direct::default();
    }
    pub(crate) unsafe fn direct_details(&mut self, h: HWND, id: u32) -> Result<(), String> {
        let d = self.work.doc();
        self.observer.choose(d, id);
        self.observer.tab = self.observer.direct.tab;
        self.observer.compact = false;
        self.scene_text(h, "scene.open", "")
    }
    fn controls_on_canvas(&self, s: &Scene) -> Vec<(i32, i32, Handle)> {
        handles(s, Tab::Pose)
            .into_iter()
            .filter_map(|(v, k)| {
                let (x, y) = self.project_rig(s, v)?;
                Some((x, y, k))
            })
            .collect()
    }
    pub(super) fn project_rig(&self, s: &Scene, v: Vec3) -> Option<(i32, i32)> {
        let d = self.work.doc();
        let ([gw, gh], [l, t, r, b]) = s.projection_gate([d.width(), d.height()]);
        let p = s.camera.project(v, gw, gh)?;
        Some(self.project([
            (l + p[0] as f64 * (r - l) / gw as f64) as f32,
            (t + p[1] as f64 * (b - t) / gh as f64) as f32,
        ]))
    }
    pub(crate) unsafe fn direct_overlay(&self, dc: HDC) {
        let Some(mode) = self.direct_mode() else {
            return;
        };
        if mode != "desk.guide.people" && self.drag != Drag::Scene {
            return;
        }
        let direct = &self.observer.direct;
        let Some(mut s) = self
            .inline_scene()
            .or_else(|| direct.binding.and_then(|b| self.work.doc().scene(b.id)))
            .cloned()
        else {
            return;
        };
        if let Some(edit) = direct.gesture.as_ref().and_then(|m| m.edit) {
            s.apply(edit);
        }
        // While a colour preview is pending, show the projected joints even
        // on large canvases where allocating a second full surface is costly.
        let d = self.work.doc();
        let project = |p| self.project_rig(&s, p);
        if self.drag == Drag::Scene && mode == "desk.guide.light" {
            if let (Some((x, y)), Some((u, v))) = (project(s.light.aim), project(s.light.position))
            {
                paint::line(dc, x, y, u, v, 0x704f2c, 3);
                paint::line(dc, x, y, u, v, 0xffd99a, 1);
                paint::ring(dc, rect(u - 8, v - 8, 16, 16), 0xffd99a, 2);
            }
            return;
        }
        if (self.drag == Drag::Scene
            && (direct.preview.is_none() || d.width() * d.height() > 8_388_608))
            || direct.inline.as_ref().is_some_and(|f| f.image.is_none())
        {
            use Joint::*;
            for f in &s.figures {
                for chain in [
                    [Head, Neck, Chest, Pelvis],
                    [Neck, ShoulderL, ElbowL, WristL],
                    [Neck, ShoulderR, ElbowR, WristR],
                    [Pelvis, HipL, KneeL, AnkleL],
                    [Pelvis, HipR, KneeR, AnkleR],
                ] {
                    for pair in chain.windows(2) {
                        let p = |j| project(f.world(f.joint(j)));
                        if let (Some((x, y)), Some((u, v))) = (p(pair[0]), p(pair[1])) {
                            paint::line(dc, x, y, u, v, 0x265668, 2);
                            paint::line(dc, x, y, u, v, 0x92e4ef, 1);
                        }
                    }
                }
            }
        }
        if mode != "desk.guide.people" {
            return;
        }
        let mut points = self.controls_on_canvas(&s);
        points.sort_by_key(|&(_, _, k)| hand_control(k));
        let hot = direct.gesture.as_ref().map(|m| m.kind).or_else(|| {
            self.hover
                .and_then(|(x, y)| nearest_control(&points, x as f32, y as f32))
        });
        let mut caption = None;
        for (x, y, k) in points {
            let body = matches!(k, Handle::Body(_));
            let r = if body {
                8
            } else if hand_control(k) {
                6
            } else {
                5
            };
            let b = rect(x - r, y - r, 2 * r, 2 * r);
            paint::boxy(dc, b, if body { 0xffc370 } else { 0x7bdeed }, 2 * r);
            paint::ring(dc, b, 0x193741, 1);
            if hand_control(k) {
                paint::ring(dc, rect(x - 3, y - 3, 6, 6), 0x193741, 1);
            }
            if direct.inline.as_ref().and_then(|f| f.selection) == Some(k) {
                paint::ring(dc, rect(x - 9, y - 9, 18, 18), 0xf3bc60, 2);
            }
            if hot == Some(k) {
                paint::ring(dc, rect(x - 10, y - 10, 20, 20), 0x123945, 3);
                paint::ring(dc, rect(x - 10, y - 10, 20, 20), 0xffffff, 1);
                if let Handle::Joint(i, j) = k {
                    caption = Some((x, y, format!("#{}  {}", i + 1, j.name(self.work.lang()))));
                }
            }
        }
        if let Some((x, y, text)) = caption {
            let area = self.projection().area;
            let bx = (x + 14).min(area.right - 114).max(area.left);
            let by = (y - 34).max(area.top).min(area.bottom - 24);
            let r = rect(bx, by, 112, 23);
            paint::boxy(dc, r, 0x193741, 5);
            paint::label(dc, r, &text, 0xffffff, 12, false, true);
        }
    }
    pub(crate) fn direct_down(&mut self, x: f32, y: f32) -> bool {
        if self.direct_mode().is_none() {
            return false;
        }
        let doc = self.work.doc();
        let inline = self.inline_active();
        let Some(s) = self
            .inline_scene()
            .or_else(|| self.observer.direct.binding.and_then(|b| b.scene(doc)))
        else {
            return false;
        };
        let tab = self.observer.direct.tab;
        let l = self.work.lang();
        if (!inline
            && !self
                .observer
                .direct
                .binding
                .and_then(|b| doc.find(b.id))
                .is_some_and(|i| doc.editable(i)))
            || match tab {
                Tab::Light => s.locks.light,
                Tab::Pose => s.locks.pose,
                _ => s.locks.camera,
            }
        {
            self.status = l
                .text(
                    "參考或項目已鎖定。",
                    "参照または項目がロックされています。",
                    "Reference or component locked.",
                )
                .into();
            return true;
        }
        let kind = match tab {
            Tab::Light => Handle::Light,
            Tab::Pose => {
                let Some(k) = nearest_control(&self.controls_on_canvas(s), x, y) else {
                    return true;
                };
                k
            }
            _ if pressed(VK_SPACE)
                || self.observer.direct.inline.as_ref().is_some_and(|f| f.pan) =>
            {
                Handle::Pan
            }
            _ => Handle::Orbit,
        };
        let camera = s.camera;
        if let Handle::Joint(i, _) | Handle::Body(i) = kind {
            if let Some(f) = self.observer.direct.inline.as_mut() {
                f.selection = Some(kind);
            }
            if self.observer.figure != i {
                self.observer.limb = None;
            }
            self.observer.figure = i;
        }
        let direct = &mut self.observer.direct;
        direct.gesture = Some(Motion {
            kind,
            start: (x.round() as _, y.round() as _),
            camera,
            edit: None,
            version: doc.version(),
            depth_only: pressed(VK_SHIFT),
            moved: false,
            fine_limb: None,
            amount: 0.,
        });
        direct.serial = direct.serial.wrapping_add(1);
        direct.requested = None;
        self.drag = Drag::Scene;
        if !self.hwnd.is_null() {
            unsafe {
                SetTimer(self.hwnd, 39, 24, None);
            }
        }
        true
    }
    pub(crate) fn direct_move(&mut self, x: f32, y: f32) {
        let direct = &self.observer.direct;
        let Some(g) = direct.gesture.as_ref() else {
            return;
        };
        let doc = self.work.doc();
        let Some(s) = self
            .inline_scene()
            .or_else(|| direct.binding.and_then(|b| b.scene(doc)))
        else {
            return;
        };
        let (u, v) = (g.start.0 as f32, g.start.1 as f32);
        if (x - u).hypot(y - v) < 3. {
            self.observer.direct.gesture.as_mut().unwrap().edit = None;
            self.observer.direct.preview = None;
            self.observer.direct.requested = None;
            self.inline_dirty();
            self.direct_tick();
            return;
        }
        let a = self.point(u, v, 1.);
        let b = self.point(x, y, 1.);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let ([w, h], [left, top, right, bottom]) = s.projection_gate([doc.width(), doc.height()]);
        let (dx, dy) = (
            dx * w as f32 / (right - left) as f32,
            dy * h as f32 / (bottom - top) as f32,
        );
        let mut c = g.camera;
        let delta = |p: Vec3| {
            let depth = c.project(p, w, h).map_or(c.distance, |q| q[2]).max(0.021);
            if g.depth_only {
                (c.eye() - c.focus).normalize_or_zero() * dy * depth * 0.0019 * self.scale()
            } else {
                c.drag_delta(dx, dy, depth, w, h)
            }
        };
        let edit = match g.kind {
            Handle::Orbit => {
                if g.depth_only {
                    c.zoom(((v - y) * 0.006).exp());
                } else {
                    c.orbit((u - x) * 0.36, (y - v) * 0.30);
                }
                SceneEdit::Camera(c)
            }
            Handle::Pan => {
                c.pan_pixels(dx, dy, w, h);
                SceneEdit::Camera(c)
            }
            Handle::Body(i) => {
                let Some(f) = s.figures.get(i) else {
                    return;
                };
                SceneEdit::Figure(
                    i,
                    f.position + delta(f.world(f.joint(Joint::Pelvis))),
                    f.yaw,
                    f.scale,
                )
            }
            Handle::Joint(i, j) => {
                let Some(f) = s.figures.get(i) else {
                    return;
                };
                let p = f.world(f.joint(j));
                let desired = f.local(p + delta(p));
                let target = if !g.depth_only && hand_control(g.kind) {
                    f.arm_drag_target(j, f.local(c.eye()), desired)
                } else {
                    desired
                };
                SceneEdit::Joint(i, j, target)
            }
            Handle::Light => {
                let mut light = s.light;
                light.position += delta(light.aim);
                SceneEdit::Light(light)
            }
            _ => return,
        };
        self.observer.direct.gesture.as_mut().unwrap().edit = Some(edit);
        self.inline_dirty();
        self.direct_tick();
    }
    pub(crate) fn direct_tick(&mut self) -> bool {
        if self.observer.direct.inline.is_some() {
            return self.inline_tick();
        }
        let direct = &mut self.observer.direct;
        let mut changed = false;
        if direct.task.as_ref().is_some_and(|h| h.is_finished())
            && let Ok((serial, _, pixels)) = direct.task.take().unwrap().join()
            && serial == direct.serial
            && direct.gesture.as_ref().is_some_and(|g| g.edit.is_some())
        {
            direct.preview = pixels;
            changed = true;
        }
        let doc = self.work.doc();
        if direct.task.is_none()
            && doc.width() * doc.height() <= 8_388_608
            && let Some(b) = direct.binding.filter(|b| b.matches(doc))
            && let Some(edit) = direct.gesture.as_ref().and_then(|m| m.edit)
            && direct.requested != Some(edit)
        {
            direct.requested = Some(edit);
            let snapshot = doc.clone();
            let serial = direct.serial;
            direct.task = thread::Builder::new()
                .name("irism-drag".into())
                .spawn(move || (serial, edit, snapshot.scene_preview_bgra(b.id, edit)))
                .ok();
        }
        changed
    }
    pub(crate) fn direct_finish(&mut self, cancel: bool) {
        if !self.hwnd.is_null() {
            unsafe {
                KillTimer(self.hwnd, 39);
            }
        }
        let direct = &mut self.observer.direct;
        direct.preview = None;
        direct.requested = None;
        let Some(g) = direct.gesture.take() else {
            return;
        };
        if direct.inline.is_some() {
            if !cancel && let Some(edit) = g.edit {
                self.inline_apply(edit);
            }
            self.inline_dirty();
            self.inline_tick();
            return;
        }
        if !cancel
            && let Some(edit) = g.edit
            && let Some(b) = direct.binding.filter(|b| b.matches(self.work.doc()))
            && self.work.doc().version() == g.version
        {
            self.work.e.edit_scene(b.id, edit);
        }
    }
}
