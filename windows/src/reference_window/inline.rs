//! Temporary on-canvas scene editor. Its draft never enters the live
//! layer stack until accepted. There is only one outstanding preview per editor.
use super::limb_ui::tr;
use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(1);
const ALPHA: u8 = 176;
const EDIT_LIMIT: usize = 4096;
type Identity = (u128, usize, u64, u32);
fn identity(d: &Snapshot) -> Identity {
    (d.id(), d.page_index(), d.version(), d.current().id)
}
fn generation() -> u64 {
    NEXT.fetch_add(1, Ordering::Relaxed)
}
type PreviewJob = thread::JoinHandle<(u64, Option<(Vec<u8>, [usize; 2])>)>;

pub(super) struct Editor {
    anchor: Identity,
    original: Scene,
    pub(super) scene: Scene,
    pub(super) target: Option<u32>,
    pub(super) pan: bool,
    pub(super) selection: Option<Handle>,
    edits: Vec<Vec<SceneEdit>>,
    cursor: usize,
    epoch: u64,
    revision: u64,
    requested: u64,
    worker: Option<PreviewJob>,
    pub(super) image: Option<Vec<u8>>,
    size: [usize; 2],
    helpers: bool,
}
impl Editor {
    fn new(d: &Snapshot, scene: Scene, target: Option<u32>, helpers: bool) -> Self {
        Self {
            anchor: identity(d),
            original: scene.clone(),
            scene,
            target,
            pan: false,
            selection: None,
            edits: vec![],
            cursor: 0,
            epoch: generation(),
            revision: 1,
            requested: 0,
            worker: None,
            image: None,
            size: [0, 0],
            helpers,
        }
    }
    fn changed(&mut self) {
        self.epoch = generation();
        self.revision = self.revision.wrapping_add(1);
    }
    fn apply_batch(&mut self, edits: &[SceneEdit]) -> bool {
        if edits.is_empty()
            || self.edits[..self.cursor]
                .iter()
                .map(Vec::len)
                .sum::<usize>()
                + edits.len()
                > EDIT_LIMIT
        {
            return false;
        }
        let mut next = self.scene.clone();
        if !edits.iter().all(|edit| next.apply(*edit)) || !next.valid() {
            return false;
        }
        self.edits.truncate(self.cursor);
        self.edits.push(edits.to_vec());
        self.cursor += 1;
        self.scene = next;
        self.changed();
        true
    }
    fn history(&mut self, redo: bool) -> bool {
        let next = if redo {
            self.cursor + 1
        } else {
            self.cursor.saturating_sub(1)
        };
        if next > self.edits.len() || next == self.cursor {
            return false;
        }
        let mut scene = self.original.clone();
        for edit in self.edits[..next].iter().flatten() {
            if !scene.apply(*edit) {
                return false;
            }
        }
        self.cursor = next;
        self.scene = scene;
        self.changed();
        true
    }
}

impl App {
    pub(crate) fn inline_active(&self) -> bool {
        self.observer
            .direct
            .inline
            .as_ref()
            .is_some_and(|f| f.anchor == identity(self.work.doc()))
    }
    pub(crate) fn inline_generation(&self) -> u64 {
        self.observer
            .direct
            .inline
            .as_ref()
            .filter(|_| self.inline_active())
            .map_or(0, |f| f.epoch)
    }
    pub(super) fn inline_scene(&self) -> Option<&Scene> {
        self.observer
            .direct
            .inline
            .as_ref()
            .filter(|_| self.inline_active())
            .map(|d| &d.scene)
    }
    pub(crate) fn inline_bitmap(&self) -> Option<(&[u8], [usize; 2], f32)> {
        let f = self
            .observer
            .direct
            .inline
            .as_ref()
            .filter(|_| self.inline_active())?;
        let image = f.image.as_deref()?;
        let doc = self.work.doc();
        let divisor = doc.width().max(doc.height()) as f32 / f.size[0].max(f.size[1]) as f32;
        Some((image, f.size, divisor))
    }
    pub(crate) fn inline_new(&mut self) -> bool {
        self.open_inline(None)
    }
    pub(crate) fn inline_edit(&mut self) -> bool {
        let Some(id) = self.work.doc().reference_id() else {
            self.status = tr(
                self.work.lang(),
                [
                    "請先新增人偶",
                    "请先新增人偶",
                    "先に人形を追加してください",
                    "Add a figure first",
                    "먼저 인형을 추가하세요",
                ],
            )
            .into();
            return false;
        };
        self.open_inline(Some(id))
    }
    pub(crate) fn open_inline(&mut self, target: Option<u32>) -> bool {
        if self.work.busy()
            || self.work.e.quick_mask()
            || self.liquify.is_some()
            || self.transform_ui.is_some()
        {
            return false;
        }
        if self.inline_active() {
            if self
                .observer
                .direct
                .inline
                .as_ref()
                .is_some_and(|e| e.target == target)
            {
                self.observer.direct.tab = Tab::Pose;
                return true;
            }
            if !self.inline_finish(true) {
                return false;
            }
        }
        let d = self.work.doc();
        let size = [d.width(), d.height()];
        let scene = if let Some(id) = target {
            let Some(i) = d.find(id) else { return false };
            if !d.visible(i) || !d.editable(i) {
                self.status = tr(
                    self.work.lang(),
                    [
                        "請先顯示並解鎖參考層",
                        "请先显示并解锁参考层",
                        "参照レイヤーを表示し、ロックを解除してください",
                        "Show and unlock the reference layer",
                        "참조 레이어를 표시하고 잠금을 해제하세요",
                    ],
                )
                .into();
                return false;
            }
            let Some(scene) = d.scene(id) else {
                return false;
            };
            scene.clone()
        } else {
            let mut scene = Scene {
                figures_only: true,
                grid: false,
                ..Default::default()
            };
            scene.fit_new_study(size);
            scene
        };
        let editor = Editor::new(d, scene, target, self.work.helpers);
        self.direct_exit();
        self.observer.direct.inline = Some(Box::new(editor));
        self.work.helpers = true;
        self.observer.direct.tab = Tab::Pose;
        self.observer.figure = 0;
        self.observer.limb = None;
        self.status.clear();
        self.inline_tick();
        true
    }
    pub(crate) fn inline_finish(&mut self, apply: bool) -> bool {
        if self.observer.direct.inline.is_none() {
            return true;
        }
        if apply {
            return self.accept_inline().is_some();
        }
        if let Some(edit) = self.observer.direct.inline.take() {
            self.work.helpers = edit.helpers;
            self.direct_exit();
            self.status.clear();
        }
        true
    }
    // Use the actual committed layer ID even if another figure is selected
    // or a clipping chain moved the insertion point.
    fn accept_inline(&mut self) -> Option<u32> {
        let mut edit = self.observer.direct.inline.take()?;
        if edit.anchor != identity(self.work.doc()) || self.work.busy() || self.drag == Drag::Scene
        {
            self.observer.direct.inline = Some(edit);
            return None;
        }
        let changed = edit.target.is_none() || edit.scene != edit.original;
        let ok = if let Some(id) = edit.target {
            !changed
                || self.work.e.commit_inline_scene(
                    id,
                    &edit.original,
                    &edit.edits[..edit.cursor]
                        .iter()
                        .flatten()
                        .copied()
                        .collect::<Vec<_>>(),
                )
        } else {
            let label = tr(
                self.work.lang(),
                [
                    "3D 人偶",
                    "3D 人偶",
                    "3Dデッサン人形",
                    "3D figure",
                    "3D 인형",
                ],
            );
            edit.target = self.work.e.add_scene(label, edit.scene.clone(), ALPHA);
            edit.target.is_some()
        };
        if !ok {
            self.observer.direct.inline = Some(edit);
            self.status = tr(
                self.work.lang(),
                [
                    "無法套用人偶，請確認圖層鎖定與畫布大小。",
                    "无法应用人偶，请检查图层锁定和画布大小。",
                    "レイヤーのロックとキャンバスサイズを確認してください。",
                    "Check the layer locks and canvas size before applying.",
                    "레이어 잠금과 캔버스 크기를 확인하세요.",
                ],
            )
            .into();
            return None;
        }
        self.direct_exit();
        if changed {
            self.modified();
        }
        edit.target
    }
    pub(crate) fn inline_motion(&mut self, pose: Pose, arms: Gesture3) -> bool {
        if !self.inline_active() {return false}
        let Some(editor) = self.observer.direct.inline.as_mut() else {return false};
        let (actor, _) = selected_control(editor);
        let Some(edits) = motion_steps(&editor.scene, actor, pose, arms) else {return false};
        if edits.is_empty() {return true}
        if !editor.apply_batch(&edits) {return false}
        self.inline_tick();
        true
    }
    pub(crate) fn inline_change(&mut self, text: &str) -> Result<(), String> {
        let l = self.work.lang();
        let Some(s) = self.inline_scene() else {
            return Err(EditIssue::Figure.message(l).into());
        };
        let changes =
            interpret_revision(s, text.trim()).map_err(|(_, issue)| issue.message(l).to_owned())?;
        if self
            .observer
            .direct
            .inline
            .as_mut()
            .is_some_and(|v| v.apply_batch(&changes))
        {
            self.inline_tick();
            Ok(())
        } else {
            Err(EditIssue::NoChange.message(l).into())
        }
    }
    pub(super) fn inline_apply(&mut self, edit: SceneEdit) -> bool {
        if !self.inline_active() {
            return false;
        }
        let Some(editor) = self.observer.direct.inline.as_mut() else {
            return false;
        };
        let result = editor.apply_batch(&[edit]);
        if result {
            self.inline_tick();
        }
        result
    }
    fn rig_history(&mut self, redo: bool) {
        if let Some(editor) = self.observer.direct.inline.as_mut()
            && editor.history(redo)
        {
            self.inline_tick();
        }
    }
    pub(super) fn inline_dirty(&mut self) {
        if let Some(editor) = self.observer.direct.inline.as_mut() {
            editor.revision = editor.revision.wrapping_add(1);
        }
    }
    pub(super) fn inline_tick(&mut self) -> bool {
        if !self.inline_active() {
            if self.drag != Drag::Scene && self.observer.direct.inline.is_some() {
                self.inline_finish(false);
                return true;
            }
            return false;
        }
        let d = &mut self.observer.direct;
        let f = d.inline.as_mut().unwrap();
        let mut repaint = false;
        if f.worker.as_ref().is_some_and(|job| job.is_finished()) {
            if let Ok((token, Some((frame, size)))) = f.worker.take().unwrap().join() {
                // During a long drag publish every completed preview. After
                // release only publish a frame matching the accepted state.
                if token == f.revision || d.gesture.is_some() {
                    f.image = Some(frame);
                    f.size = size;
                    repaint = true;
                }
            }
        }
        if f.worker.is_none() && f.requested != f.revision {
            let current = f.revision;
            f.requested = current;
            let motion = d.gesture.as_ref().and_then(|g| g.edit);
            let scene = irism_core::workbench::pose::Draft::preview(&f.scene, motion);
            let quality = if motion.is_some() {
                Quality::Drag
            } else {
                Quality::Preview
            };
            let target = f.target;
            let doc = self.work.doc().clone();
            f.worker = thread::Builder::new()
                .name("irism-inline-rig".into())
                .spawn(move || {
                    (
                        current,
                        doc.inline_scene_preview(target, &scene, ALPHA, quality),
                    )
                })
                .ok();
        }
        repaint
    }
    pub(crate) fn inline_before_brush(&mut self) -> bool {
        if !self.inline_active() {
            return true;
        }
        let Some(id) = self.accept_inline() else {
            return false;
        };
        // Inserting a figure keeps the drawing layer selected. When the user
        // explicitly selected the figure, only reuse its immediate sibling.
        // Never pick a hidden, locked or unrelated layer from another group.
        let d = self.work.doc();
        let Some(reference) = d.find(id) else {
            return false;
        };
        let drawable = |i: usize| {
            d.info(i).is_some_and(|layer| {
                matches!(layer.kind, Kind::Paint | Kind::Vector)
                    && layer.role == Role::Artwork
                    && layer.opacity > 0
                    && d.editable(i)
            })
        };
        if !(d.active() > reference && drawable(d.active())) {
            let above = reference + 1;
            let reuse = drawable(above)
                && d.info(above).is_some_and(|layer| {
                    !layer.clip
                        && !layer.alpha_lock
                        && d.info(reference)
                            .is_some_and(|rig| rig.parent == layer.parent)
                });
            let row = if reuse { above } else { reference };
            if row != d.active() && !self.work.choose_layer(row) {
                return false;
            }
            if !reuse {
                let name = tr(
                    self.work.lang(),
                    ["圖層", "图层", "レイヤー", "Layer", "레이어"],
                );
                if !self.work.e.add_layer(name) {
                    self.status = tr(
                        self.work.lang(),
                        [
                            "請選擇可繪製的圖層",
                            "请选择可绘制的图层",
                            "描画可能なレイヤーを選択してください",
                            "Select a drawable layer",
                            "그릴 수 있는 레이어를 선택하세요",
                        ],
                    )
                    .into();
                    return false;
                }
                self.modified();
            }
        }
        self.work.e.set_target(Target::Pixels);
        self.transparent = false;
        if !self.work.tool.paints()
            || matches!(
                self.work.tool,
                Tool::Erase | Tool::Blur | Tool::Smudge | Tool::Glaze
            )
        {
            self.work.choose(Tool::Pencil);
        }
        true
    }
    pub(crate) fn inline_before_command(&mut self, id: &str) -> bool {
        if !self.inline_active() {
            return false;
        }
        match id {
            "undo" | "edit.undo" => {
                self.rig_history(false);
                true
            }
            "redo" | "edit.redo" => {
                self.rig_history(true);
                true
            }
            "desk.guide.compose"
            | "desk.guide.pose_gallery"
            | "desk.guide.regenerate"
            | "desk.guide.adjust"
            | "desk.guide.fold"
            | "desk.guide.rig"
            | "desk.guide.rig_edit" => false,
            _ if id.starts_with("desk.guide.pick.") => false,
            "desk.guide.draw" => {
                self.inline_before_brush();
                true
            }
            "desk.guide.toggle" => self.guide_enabled() && !self.inline_before_brush(),
            _ if id.starts_with("tool.") || id.starts_with("brush.") => !self.inline_before_brush(),
            _ if id.starts_with("view.") || id.starts_with("zoom") || id.starts_with("color.") => {
                false
            }
            _ => !self.inline_finish(true),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Button {
    Library,
    Pose,
    Orbit,
    Pan,
    Light,
    More,
    Apply,
    Cancel,
    Target,
    Depth(i32),
    Turn(i32),
    Pin,
    Free,
    Sign,
}
fn limb(j: Joint) -> Option<usize> {
    use Joint::*;
    match j {
        WristR | HandR | ElbowR | ShoulderR => Some(0),
        WristL | HandL | ElbowL | ShoulderL => Some(1),
        AnkleR | ToeR | KneeR | HipR => Some(2),
        AnkleL | ToeL | KneeL | HipL => Some(3),
        _ => None,
    }
}
fn adjust(scene: &Scene, selected: Handle, action: Button) -> Option<SceneEdit> {
    let (i, joint) = match selected {
        Handle::Joint(i, j) => (i, j),
        Handle::Body(i) => (i, Joint::Pelvis),
        _ => return None,
    };
    let f = scene.figures.get(i)?;
    let step = |sign: i32| sign as f32;
    let part = limb(joint);
    Some(match action {
        Button::Turn(n) if joint == Joint::Head || joint == Joint::Neck => {
            SceneEdit::Gaze(i, f.gaze + 5. * step(n))
        }
        Button::Turn(n) if part.is_some() => {
            SceneEdit::AdjustLimb(i, part?, Vec3::ZERO, Vec3::Y * 5. * step(n))
        }
        Button::Turn(n) => SceneEdit::Figure(i, f.position, f.yaw + step(n) * 5., f.scale),
        Button::Depth(n) if part.is_some() => {
            SceneEdit::AdjustLimb(i, part?, Vec3::Z * (0.01 * step(n)), Vec3::ZERO)
        }
        Button::Depth(n) if joint == Joint::Pelvis => {
            SceneEdit::Figure(i, f.position + Vec3::Z * (0.03 * step(n)), f.yaw, f.scale)
        }
        Button::Depth(n) => SceneEdit::Joint(i, joint, f.joint(joint) + Vec3::Z * (0.01 * step(n))),
        Button::Pin => {
            let mut locks = [true; 4];
            locks[part?] = false;
            SceneEdit::LimbLocks(i, locks)
        }
        Button::Free => SceneEdit::LimbLocks(i, [false; 4]),
        Button::Sign if part.is_some_and(|p| p < 2) => {
            let mut hands = f.peace.map(|normal| normal.is_some());
            hands[part?] ^= true;
            SceneEdit::Sign(
                i,
                HandSign {
                    hands,
                    forward: true,
                    energetic: false,
                },
            )
        }
        _ => return None,
    })
}

type Entry = (RECT, Button, String, bool);
impl App {
    fn inline_controls(&self) -> Vec<Entry> {
        let Some(f) = self
            .observer
            .direct
            .inline
            .as_deref()
            .filter(|_| self.inline_active())
        else {
            return vec![];
        };
        let area = self.projection().area;
        let width = area.right - area.left;
        let height = area.bottom - area.top;
        if width < 126 || height < 74 {
            return vec![];
        }
        let l = self.work.lang();
        let mut items = Vec::new();
        let mut strip = |top: bool, buttons: Vec<(Button, String, bool)>| {
            let n = buttons.len() as i32;
            let span = (width - 14).min(n * 69);
            let columns = if span >= n * 41 {
                n
            } else {
                (span / 47).max(3)
            };
            let rows = (n + columns - 1) / columns;
            let unit = (span / columns).min(78);
            let start = area.left + (width - columns * unit) / 2;
            let base = if top {
                area.top + 9
            } else {
                area.bottom - rows * 29 - 9
            };
            if !top && base < area.top + 92 {
                return;
            }
            for (index, (b, mut name, active)) in buttons.into_iter().enumerate() {
                let index = index as i32;
                let r = rect(
                    start + index % columns * unit,
                    base + index / columns * 29,
                    unit - 2,
                    27,
                );
                if r.bottom > area.bottom {
                    continue;
                }
                if unit < 60 {
                    name = match b {
                        Button::Library => "▦",
                        Button::Pose => tr(l, ["人偶", "人偶", "人形", "Pose", "인형"]),
                        Button::Orbit => tr(l, ["旋轉", "旋转", "回転", "Orbit", "회전"]),
                        Button::Light => tr(l, ["打光", "灯光", "光", "Light", "빛"]),
                        Button::Apply => "✓",
                        Button::Cancel => "×",
                        Button::More => "•••",
                        Button::Pin => "⇥",
                        Button::Free => "↔",
                        _ => &name,
                    }
                    .to_owned();
                }
                items.push((r, b, name, active));
            }
        };
        let tab = self.observer.direct.tab;
        strip(
            true,
            vec![
                (
                    Button::Library,
                    tr(l, ["動作庫", "动作库", "ポーズ集", "Poses", "포즈 모음"]).to_owned(),
                    false,
                ),
                (
                    Button::Pose,
                    tr(l, ["人偶", "人偶", "ポーズ", "Pose", "인형"]).to_owned(),
                    tab == Tab::Pose,
                ),
                (
                    Button::Orbit,
                    tr(l, ["旋轉", "旋转", "回転", "Orbit", "회전"]).to_owned(),
                    tab == Tab::Camera && !f.pan,
                ),
                (
                    Button::Pan,
                    tr(l, ["平移", "平移", "移動", "Pan", "이동"]).to_owned(),
                    tab == Tab::Camera && f.pan,
                ),
                (
                    Button::Light,
                    tr(l, ["打光", "灯光", "光源", "Light", "조명"]).to_owned(),
                    tab == Tab::Light,
                ),
                (
                    Button::More,
                    tr(l, ["進階…", "高级…", "詳細…", "More…", "상세…"]).to_owned(),
                    false,
                ),
                (
                    Button::Apply,
                    tr(l, ["套用", "应用", "確定", "Apply", "적용"]).to_owned(),
                    true,
                ),
                (
                    Button::Cancel,
                    tr(l, ["取消", "取消", "取消", "Cancel", "취소"]).to_owned(),
                    false,
                ),
            ],
        );
        if tab == Tab::Pose
            && let Some(sel) = f.selection
        {
            let (actor, joint) = match sel {
                Handle::Body(i) => (i, Joint::Pelvis),
                Handle::Joint(i, j) => (i, j),
                _ => return items,
            };
            let Some(person) = f.scene.figures.get(actor) else {
                return items;
            };
            let mut tools = vec![
                (Button::Target, joint.name(l).to_string(), true),
                (Button::Depth(-1), "Z −".to_string(), false),
                (Button::Depth(1), "Z +".to_string(), false),
                (Button::Turn(-1), "−5°".to_string(), false),
                (Button::Turn(1), "+5°".to_string(), false),
            ];
            if let Some(part) = limb(joint) {
                if part < 2 {
                    tools.push((
                        Button::Sign,
                        tr(l, ["V 手勢", "V 手势", "ピース", "V sign", "브이"]).to_owned(),
                        person.peace[part].is_some(),
                    ));
                }
                tools.push((
                    Button::Pin,
                    tr(
                        l,
                        ["鎖其他", "锁其他", "他を固定", "Isolate", "다른 곳 잠금"],
                    )
                    .to_owned(),
                    person.limb_locks.iter().filter(|v| **v).count() == 3
                        && !person.limb_locks[part],
                ));
                tools.push((
                    Button::Free,
                    tr(l, ["解鎖", "解锁", "固定解除", "Unlock", "잠금 해제"]).to_owned(),
                    false,
                ));
            }
            strip(false, tools);
        }
        items
    }

    pub(crate) unsafe fn inline_bar(&self, dc: HDC) {
        if !self.inline_active() {
            return;
        }
        for (r, b, s, active) in self.inline_controls() {
            let on = self.hover.is_some_and(|(x, y)| hit(r, x, y));
            let (bg, fg) = if b == Button::Apply {
                (0x82dbd1, 0x111f2a)
            } else if active {
                (0x275867, 0xa6f6ff)
            } else if on {
                (0x48555f, 0xf2f6fc)
            } else {
                (0x303439, 0xe4e9ee)
            };
            paint::boxy(
                dc,
                rect(
                    r.left - 1,
                    r.top - 1,
                    r.right - r.left + 2,
                    r.bottom - r.top + 2,
                ),
                0x191c20,
                5,
            );
            paint::boxy(dc, r, bg, 4);
            paint::label(dc, r, &s, fg, 12, active, true);
        }
    }
    pub(crate) unsafe fn inline_bar_click(&mut self, h: HWND, x: i32, y: i32) -> bool {
        let Some((_, b, _, _)) = self
            .inline_controls()
            .into_iter()
            .find(|(r, ..)| hit(*r, x, y))
        else {
            return false;
        };
        match b {
            Button::Cancel => {
                self.inline_finish(false);
            }
            Button::Apply => {
                self.inline_before_brush();
            }
            Button::Library => {
                if let Err(message) = self.guide_pose_source(h) { self.status=message; }
            }
            Button::More => {
                let part = self
                    .observer
                    .direct
                    .inline
                    .as_ref()
                    .and_then(|q| q.selection);
                if let Some(id) = self.accept_inline() {
                    self.observer.choose(self.work.doc(), id);
                    self.observer.compact = false;
                    self.observer.tab = Tab::Pose;
                    if let Some(Handle::Joint(actor, j)) = part {
                        self.observer.figure = actor;
                        self.observer.limb = limb(j);
                        if j == Joint::Head || j == Joint::Neck {
                            self.observer.tab = Tab::Face;
                        }
                    }
                    if let Err(err) = self.scene_text(h, "scene.open", "") {
                        self.status = err;
                    }
                }
            }
            Button::Pan | Button::Orbit | Button::Pose | Button::Light => {
                let d = &mut self.observer.direct;
                if let Some(f) = &mut d.inline {
                    f.pan = b == Button::Pan;
                }
                d.tab = match b {
                    Button::Pose => Tab::Pose,
                    Button::Light => Tab::Light,
                    _ => Tab::Camera,
                };
            }
            Button::Target => {}
            _ => {
                let edit = self
                    .observer
                    .direct
                    .inline
                    .as_ref()
                    .and_then(|f| adjust(&f.scene, f.selection?, b));
                if !edit.is_some_and(|op| self.inline_apply(op)) {
                    self.status = tr(
                        self.work.lang(),
                        [
                            "此部位已鎖定或到達極限",
                            "该部位已锁定或达到极限",
                            "固定中、または可動範囲外です",
                            "Locked or at movement limit",
                            "잠겨 있거나 이동 한계에 도달했습니다",
                        ],
                    )
                    .into();
                } else {
                    self.status.clear();
                }
            }
        }
        true
    }
}

// The ordinary Properties dock temporarily shows the active 3D component.
// Keep the same rectangles for painting and hit testing, including floating panes.
#[derive(Clone, Copy)]
enum Local {
    Nudge(usize, f32),
    Roll(usize, f32),
    BodySize(f32),
    Gaze(f32),
    Lamp(f32),
    Camera(f32),
    Angle(f32),
    Lock,
    Others,
    Release,
    Undo,
    Redo,
}
struct LocalRow {
    title: String,
    actions: Vec<(&'static str, Local)>,
}
impl LocalRow {
    fn pair(title: impl Into<String>, make: impl Fn(f32) -> Local) -> Self {
        Self {
            title: title.into(),
            actions: vec![("−", make(-1.)), ("+", make(1.))],
        }
    }
    fn single(title: &'static str, action: Local) -> Self {
        Self {
            title: String::new(),
            actions: vec![(title, action)],
        }
    }
}
pub(super) fn motion_steps(scene: &Scene, actor: usize, pose: Pose, arms: Gesture3) -> Option<Vec<SceneEdit>> {
    let rig = scene.figures.get(actor)?;
    if scene.locks.pose || rig.limb_locks.contains(&true) {return None}
    // Skip redundant steps so changing only the arms also works.
    let mut probe = scene.clone();
    let edits: Vec<_> = [SceneEdit::Pose(actor, pose), SceneEdit::Arms(actor, arms)]
        .into_iter().filter(|edit| probe.apply(*edit)).collect();
    (probe.figures[actor].pose == pose && probe.figures[actor].gesture == arms).then_some(edits)
}

fn selected_control(f: &Editor) -> (usize, Joint) {
    match f.selection {
        Some(Handle::Joint(i, j)) => (i, j),
        Some(Handle::Body(i)) => (i, Joint::Pelvis),
        _ => (0, Joint::Pelvis),
    }
}
impl App {
    fn local_rows(&self) -> Vec<LocalRow> {
        let Some(f) = self.observer.direct.inline.as_ref() else {
            return vec![];
        };
        let l = self.work.lang();
        let (i, joint) = selected_control(f);
        let mut rows = vec![];
        let header = |title: String| LocalRow {
            title,
            actions: vec![],
        };
        match self.observer.direct.tab {
            Tab::Light => {
                rows.push(header(
                    tr(l, ["打光", "灯光", "光源", "Light", "조명"]).into(),
                ));
                rows.push(LocalRow::pair(
                    tr(l, ["光源強度", "光源强度", "光の強さ", "Power", "광량"]),
                    Local::Lamp,
                ));
            }
            Tab::Camera => {
                rows.push(header(
                    tr(l, ["鏡頭", "镜头", "カメラ", "Camera", "카메라"]).into(),
                ));
                rows.push(LocalRow::pair(
                    tr(l, ["鏡頭距離", "镜头距离", "距離", "Distance", "거리"]),
                    Local::Camera,
                ));
                rows.push(LocalRow::pair(
                    tr(l, ["鏡頭旋轉", "镜头旋转", "回転", "Roll", "회전"]),
                    Local::Angle,
                ));
            }
            _ => {
                let Some(p) = f.scene.figures.get(i) else {
                    return vec![];
                };
                rows.push(header(format!("#{}   {}", i + 1, joint.name(l))));
                if joint == Joint::Pelvis {
                    rows.push(LocalRow::pair(
                        tr(l, ["人偶大小", "人偶大小", "全体の大きさ", "Scale", "크기"]),
                        Local::BodySize,
                    ));
                }
                if joint == Joint::Head || joint == Joint::Neck {
                    rows.push(LocalRow::pair(
                        tr(l, ["轉頭", "转头", "顔の向き", "Gaze", "머리 방향"]),
                        Local::Gaze,
                    ));
                }
                if let Some(part) = limb(joint) {
                    let label = if p.limb_locks[part] {
                        tr(
                            l,
                            ["解除鎖定", "解除锁定", "固定解除", "Unlock", "잠금 해제"],
                        )
                    } else {
                        tr(
                            l,
                            [
                                "鎖定此部位",
                                "锁定此部位",
                                "この部位を固定",
                                "Lock this limb",
                                "이 부위 고정",
                            ],
                        )
                    };
                    rows.push(LocalRow::single(label, Local::Lock));
                    rows.push(LocalRow {
                        title: String::new(),
                        actions: vec![
                            (
                                tr(
                                    l,
                                    ["鎖其他", "锁其他", "他を固定", "Isolate", "나머지 잠금"],
                                ),
                                Local::Others,
                            ),
                            (
                                tr(l, ["全解鎖", "全解锁", "全解除", "Release", "모두 해제"]),
                                Local::Release,
                            ),
                        ],
                    });
                }
                for (axis, title) in ["X", "Y", "Z"].iter().enumerate() {
                    rows.push(LocalRow::pair(format!("{}   1 cm", title), |v| {
                        Local::Nudge(axis, v)
                    }));
                }
                if limb(joint).is_some() {
                    for (axis, title) in ["X", "Y", "Z"].iter().enumerate() {
                        rows.push(LocalRow::pair(format!("{}   5°", title), |v| {
                            Local::Roll(axis, v)
                        }));
                    }
                }
            }
        }
        rows.push(LocalRow {
            title: String::new(),
            actions: vec![
                (
                    tr(l, ["復原", "撤销", "取り消し", "Undo", "실행 취소"]),
                    Local::Undo,
                ),
                (
                    tr(l, ["重做", "重做", "やり直し", "Redo", "다시 실행"]),
                    Local::Redo,
                ),
            ],
        });
        rows
    }

    fn inline_panel(&self, r: RECT, mut part: impl FnMut(RECT, &str, Option<Local>)) {
        let rows = self.local_rows();
        let w = r.right - r.left - 12;
        if w < 68 || rows.is_empty() {
            return;
        }
        let height = ((r.bottom - r.top - 28) / rows.len() as i32).clamp(20, 31);
        for (i, row) in rows.iter().enumerate() {
            let y = r.top + 25 + i as i32 * height;
            if y + height >= r.bottom {
                break;
            }
            let bw = if row.title.is_empty() {
                w / row.actions.len().max(1) as i32
            } else {
                (w / 4).min(39)
            };
            let tw = w - bw * row.actions.len() as i32;
            if !row.title.is_empty() {
                part(rect(r.left + 6, y, tw, height - 2), &row.title, None);
            }
            for (idx, (name, action)) in row.actions.iter().enumerate() {
                part(
                    rect(r.left + 6 + tw + idx as i32 * bw, y, bw - 2, height - 2),
                    name,
                    Some(*action),
                );
            }
        }
    }

    pub(crate) unsafe fn paint_inline_properties(&self, dc: HDC, r: RECT) {
        self.inline_panel(r, |tile, title, action| {
            let button = action.is_some();
            if button {
                let hover = self.hover.is_some_and(|(x, y)| hit(tile, x, y));
                paint::boxy(dc, tile, if hover { 0x405560 } else { 0x26282c }, 3);
            }
            paint::label(
                dc,
                tile,
                title,
                if button { 0xe5e8eb } else { 0x91e3ee },
                12,
                !button,
                button,
            );
        });
    }
    pub(crate) fn inline_properties_down(&mut self, u: i32, v: i32) -> bool {
        if !self.inline_active() || !self.painter() || self.focus {
            return false;
        }
        let r = self.dock().area(Pane::Properties);
        if v < r.top + 22 || !hit(r, u, v) {
            return false;
        }
        let mut chosen = None;
        self.inline_panel(r, |tile, _, action| {
            if hit(tile, u, v) {
                chosen = action;
            }
        });
        let Some(action) = chosen else {
            return true;
        };
        if matches!(action, Local::Undo | Local::Redo) {
            self.rig_history(matches!(action, Local::Redo));
            return true;
        }
        let f = self.observer.direct.inline.as_ref().unwrap();
        let (actor, joint) = selected_control(f);
        let scene = &f.scene;
        let edit = match action {
            Local::Lamp(v) => {
                let mut light = scene.light;
                light.power = (light.power + v * 0.1).clamp(0., 8.);
                SceneEdit::Light(light)
            }
            Local::Camera(v) => {
                let mut cam = scene.camera;
                cam.zoom((-0.1 * v).exp());
                SceneEdit::Camera(cam)
            }
            Local::Angle(v) => {
                let mut cam = scene.camera;
                cam.roll = (cam.roll + v * 5.).clamp(-180., 180.);
                SceneEdit::Camera(cam)
            }
            _ => {
                let Some(p) = scene.figures.get(actor) else {
                    return true;
                };
                let axis = |i| [Vec3::X, Vec3::Y, Vec3::Z][i];
                match action {
                    Local::Nudge(i, v) => {
                        let delta = axis(i) * 0.01 * v;
                        if joint == Joint::Pelvis {
                            SceneEdit::Figure(actor, p.position + delta, p.yaw, p.scale)
                        } else {
                            SceneEdit::Joint(actor, joint, p.joint(joint) + delta)
                        }
                    }
                    Local::BodySize(v) => SceneEdit::Figure(
                        actor,
                        p.position,
                        p.yaw,
                        (p.scale + v * 0.05).clamp(0.25, 4.),
                    ),
                    Local::Gaze(v) => SceneEdit::Gaze(actor, (p.gaze + v * 5.).clamp(-95., 95.)),
                    Local::Roll(i, v) => SceneEdit::AdjustLimb(
                        actor,
                        limb(joint).unwrap_or(0),
                        Vec3::ZERO,
                        axis(i) * 5. * v,
                    ),
                    Local::Lock | Local::Others | Local::Release => {
                        let Some(index) = limb(joint) else {
                            return true;
                        };
                        let mut locks = p.limb_locks;
                        match action {
                            Local::Lock => locks[index] ^= true,
                            Local::Others => {
                                locks.fill(true);
                                locks[index] = false;
                            }
                            _ => locks.fill(false),
                        }
                        SceneEdit::LimbLocks(actor, locks)
                    }
                    _ => return true,
                }
            }
        };
        self.inline_apply(edit);
        true
    }
}
