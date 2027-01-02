//! On-demand composition controls. No document metadata is required to use them.
use super::*;
use irism_core::reference::{Scene, SceneEdit};
mod contact;
mod model_pose;
pub(crate) mod narrative;

mod studies;

use irism_core::workbench::workflow::tr as five;

#[derive(Default, Clone, Copy)]
struct Progress {
    page: (u128, usize),
    draft: Option<u32>,
    scene: Option<u32>,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Guide {
    // Import cleanup strength once from pre-RC workspace preferences.
    pub(super) strength: Option<u8>,
    #[serde(skip)]
    open: bool,
    #[serde(skip)]
    narrative: narrative::Input,
    #[serde(skip)]
    study_tray: studies::Tray,
    #[serde(skip)]
    pages: Vec<Progress>,
}
impl Guide {
    fn resolve(&self, d: &Snapshot) -> Progress {
        let page = (d.id(), d.page_index());
        let mut progress = self
            .pages
            .iter()
            .find(|p| p.page == page)
            .copied()
            .unwrap_or_default();
        progress.page = page;
        progress.draft = progress.draft.filter(|&id| {
            d.find(id)
                .and_then(|i| d.info(i))
                .is_some_and(|l| l.kind == Kind::Paint)
        });
        progress.scene = if d.current().kind == Kind::Scene {
            Some(d.current().id)
        } else {
            progress
                .scene
                .filter(|&id| d.scene(id).is_some())
                .or_else(|| d.reference_id())
        };
        progress
    }
    fn store(&mut self, p: Progress) {
        self.pages.retain(|item| item.page != p.page);
        if self.pages.len() >= 128 {
            self.pages.remove(0);
        }
        self.pages.push(p);
    }
}

impl App {
    pub(crate) fn composition_title(&self, width: i32) -> &'static str {
        if width >= 134 {
            five(
                self.work.lang(),
                [
                    "人偶與構圖",
                    "人偶与构图",
                    "人形と構図",
                    "Figures & composition",
                    "인형과 구도",
                ],
            )
        } else if width >= 78 {
            five(
                self.work.lang(),
                [
                    "人偶與構圖",
                    "人偶与构图",
                    "人形と構図",
                    "3D figures",
                    "인형과 구도",
                ],
            )
        } else {
            "3D"
        }
    }
    pub(crate) fn guide_enabled(&self) -> bool {
        self.flow.guide.open
    }
    pub(crate) fn guide_visible(&self) -> bool {
        self.guide_enabled()
    }
    pub(crate) fn guide_tip(&self, click: Click) -> Option<(&'static str, &'static str)> {
        let l = self.work.lang();
        match click {
            Click::Menu("guide") => Some((
                five(
                    l,
                    [
                        "人偶與構圖",
                        "人偶与构图",
                        "人形と構図",
                        "Figures & composition",
                        "인형과 구도",
                    ],
                ),
                five(
                    l,
                    [
                        "更多工具",
                        "更多工具",
                        "その他のツール",
                        "More tools",
                        "도구 더 보기",
                    ],
                ),
            )),
            Click::Cmd("desk.guide.compose") => Some((
                five(l, ["構圖", "构图", "構図", "Composition", "구도"]),
                self.narrative_hint(),
            )),
            Click::Cmd(id) => narrative::editor_label(id, l),
            _ => None,
        }
    }
    pub(crate) fn guide_height(&self) -> i32 {
        if self.focus || !self.guide_visible() {
            return 0;
        }
        let width = if self.painter() {
            let regions = self.regions();
            regions.right - regions.left
        } else {
            self.w - PANEL - RAIL
        };
        if width < 180 {
            0
        } else if self.narrative_previews() {
            165
        } else {
            65 + self.study_tray_height(width)
        }
    }
    fn guide_area(&self) -> RECT {
        let y = if self.painter() {
            DARK_HEADER - 19
        } else {
            HEADER
        };
        rect(
            self.left() + 3,
            y,
            (self.right() - self.left() - 6).max(0),
            self.guide_height(),
        )
    }
    pub(crate) fn guide_elements(&self) -> Vec<Element> {
        let area = self.guide_area();
        let h = area.bottom - area.top;
        if h == 0 {
            return vec![];
        }
        self.narrative_elements(area)
    }
    pub(crate) unsafe fn paint_guide(&self, dc: HDC) {
        if self.guide_height() == 0 {
            return;
        }
        paint::fill(
            dc,
            self.guide_area(),
            if self.painter() { 0x313336 } else { 0xe7eaf0 },
        );
        self.paint_narrative(dc);
    }
    pub(super) fn guide_menu(&self) -> Menu {
        let l = self.work.lang();
        let g = &self.flow.guide;
        let mut m = Menu::new(
            "guide",
            five(
                l,
                [
                    "人偶與構圖",
                    "人偶与构图",
                    "人形と構図",
                    "Figures & composition",
                    "인형과 구도",
                ],
            ),
        );
        self.add_pose_choices(&mut m);
        if self.work.prefs.assists {
            m.add(
                "desk.guide.rig",
                five(
                    l,
                    [
                        "＋ 3D 人偶",
                        "＋ 3D 人偶",
                        "＋ 3Dデッサン人形",
                        "＋ 3D figure",
                        "＋ 3D 인형",
                    ],
                ),
            );
            m.add(
                "desk.guide.rig_edit",
                five(
                    l,
                    [
                        "調整人偶",
                        "调整人偶",
                        "人形を編集",
                        "Edit figure",
                        "인형 편집",
                    ],
                ),
            )
            .enabled = g.resolve(self.work.doc()).scene.is_some();
            m.add(
                "desk.guide.images",
                five(
                    l,
                    [
                        "參考圖片…",
                        "参考图片…",
                        "参考画像…",
                        "Reference images…",
                        "참고 이미지…",
                    ],
                ),
            );
            m.add(
                "values.study",
                five(
                    l,
                    [
                        "明暗小稿…",
                        "明暗小稿…",
                        "明暗ラフ…",
                        "Value studies…",
                        "명암 스케치…",
                    ],
                ),
            );
        }
        m.add("desk.guide.studies", studies::title(l));
        m.add("photo.pose", photo_pose::title(l)).enabled = self.work.prefs.assists;
        m.add(
            "desk.guide.cameras",
            five(
                l,
                [
                    "更多鏡位…",
                    "更多机位…",
                    "別のカメラ…",
                    "More camera angles…",
                    "다른 카메라…",
                ],
            ),
        )
        .enabled = g.resolve(self.work.doc()).scene.is_some();
        m
    }
    pub(super) unsafe fn guide_command(&mut self, h: HWND, id: &str) -> Result<(), String> {
        if self.work.busy() || self.work.e.quick_mask() {
            return Ok(());
        }
        if id == "desk.guide.toggle" {
            if self.guide_enabled() {
                self.end_narrative(h, false);
                self.cancel_narrative();
                self.flow.guide.study_tray = Default::default();
                self.direct_exit();
            }
            self.flow.guide.open ^= true;
            return Ok(());
        }
        if matches!(id, "desk.guide.text_pose" | "desk.guide.pose_gallery") {
            return self.guide_pose_source(h, id == "desk.guide.text_pose");
        }
        if id.starts_with("desk.guide.pick.") {
            self.apply_narrative_pick(id);
            return Ok(());
        }
        match id {
            "desk.guide.compose" => self.begin_narrative(h, !self.can_adjust_narrative()),
            "desk.guide.adjust" | "desk.guide.regenerate" => {
                self.prompt_narrative(h, id == "desk.guide.regenerate")
            }
            "desk.guide.rig" => {
                self.inline_new();
            }
            "desk.guide.rig_edit" => {
                self.inline_edit();
            }
            "desk.guide.images" => {
                self.subview_action(h, colors_panel::Control::Load);
                if !h.is_null() && (self.loading_reference() || self.colors.reference.is_some()) {
                    self.spaces.current.reveal(Pane::SubView);
                    self.save_due = true;
                }
            }
            _ => return self.composition_command(h, id),
        }
        Ok(())
    }

    unsafe fn composition_command(&mut self, h: HWND, id: &str) -> Result<(), String> {
        let l = self.work.lang();
        if id == "desk.guide.ruler" {
            if let Some(scene) = self.flow.guide.resolve(self.work.doc()).scene {
                let r = self.work.effective_ruler();
                if r.linked() && r.visible {
                    self.work.view.perspective.visible = false;
                    self.work.view.perspective.enabled = false;
                } else {
                    self.work.link_ruler(scene);
                }
                self.perspective_hint();
            }
            return Ok(());
        }
        let mut progress = self.flow.guide.resolve(self.work.doc());
        if matches!(id, "desk.guide.compare" | "desk.guide.studies") {
            return self.open_studies(h, progress.scene);
        }
        if id.starts_with("desk.guide.shot.") {
            self.choose_study_tray(id);
            return Ok(());
        }
        if id == "desk.guide.draw" {
            self.flow.guide.study_tray = Default::default();
        }
        if let Some(scene) = progress.scene {
            if matches!(
                id,
                "desk.guide.camera" | "desk.guide.people" | "desk.guide.light"
            ) {
                self.direct_select(scene, id);
                return Ok(());
            }
            if id == "desk.guide.clothing" {
                return self.quick_outfit(h, scene);
            }
            if id == "desk.guide.import3d" {
                return self.import_reference_mesh(h, scene);
            }
            if id == "desk.guide.cameras" {
                let doc = self.work.doc();
                let Some(s) = doc.scene(scene) else {
                    return Ok(());
                };
                if !doc.find(scene).is_some_and(|i| doc.editable(i)) {
                    return Err(l
                        .text(
                            "請顯示參考並解除圖層鎖定。",
                            "参照を表示してレイヤーを解除してください。",
                            "Show and unlock the reference layer.",
                        )
                        .into());
                }
                if s.locks.camera {
                    return Err(l
                        .text("鏡頭已鎖定", "視点が固定されています", "Camera locked")
                        .into());
                }
                let Some(cam) = contact::choose(h, l, s, doc.width() as f32 / doc.height() as f32)?
                else {
                    return Ok(());
                };
                if cam != s.camera {
                    self.work.e.edit_scene(scene, SceneEdit::Camera(cam));
                }
                return Ok(());
            }
            if id == "desk.guide.details" {
                return self.direct_details(h, scene);
            }
            if id == "desk.guide.draw" {
                // Enter sketch mode in one action, including a writable pixel
                // target. Re-selecting a brush would clear its imported preset.
                if !self.prepare_sketch(&mut progress, true) {
                    self.status = l
                        .text(
                            "無法建立草稿圖層。",
                            "ラフ用のレイヤーを作成できません。",
                            "Cannot prepare a sketch layer.",
                        )
                        .into();
                    return Ok(());
                }
                self.direct_exit();
                self.transparent = false;
                self.flow.guide.store(progress);
                self.status.clear();
                return Ok(());
            }
        }
        Ok(())
    }
    fn guide_scene(
        &mut self,
        scene: Scene,
        existing: bool,
        p: &mut Progress,
    ) -> Result<bool, String> {
        if existing {
            let Some(id) = p.scene else {
                return Ok(false);
            };
            let Some(f) = scene.figures.first() else {
                return Ok(false);
            };
            if self.work.doc().scene(id).is_some_and(|s| s.locks.pose) {
                return Ok(false);
            }
            Ok(self.work.doc().scene(id) == Some(&scene)
                || self.work.e.edit_scene(id, SceneEdit::Pose(0, f.pose)))
        } else {
            let d = self.work.doc();
            let blank = (d.layer_count() == 1
                && d.tile_count() == 0
                && d.current().kind == Kind::Paint
                && d.editable(d.active()))
            .then_some(d.current().id);
            let name = format!("3D · {}", scene.brief(self.work.lang()));
            let Some(id) = self.work.e.add_scene(&name, scene, 128) else {
                return Ok(false);
            };
            p.scene = Some(id);
            if blank.is_some() {
                p.draft = blank;
            }
            self.work.helpers = true;
            Ok(true)
        }
    }
    pub(crate) fn activate_photo_scene(&mut self, id: u32, blank: bool) {
        let mut progress = self.flow.guide.resolve(self.work.doc());
        progress.scene = Some(id);
        if self.work.doc().current().kind == Kind::Paint && blank {
            progress.draft = Some(self.work.doc().current().id);
        }
        self.flow.guide.store(progress);
        if self.guide_visible() {
            self.direct_select(id, "desk.guide.people");
            self.start_study_tray(id);
        }
    }
    pub(crate) fn start_sketch(&mut self) {
        let d = self.work.doc();
        if d.tile_count() != 0 || d.current().kind != Kind::Paint || !d.editable(d.active()) {
            return;
        }
        self.work.e.set_target(Target::Pixels);
        self.transparent = false;
        self.choose_group(Tool::Pencil, true);
        self.reveal_subtool();
    }
    fn prepare_sketch(&mut self, p: &mut Progress, keep_brush: bool) -> bool {
        let d = self.work.doc();
        let known = p
            .draft
            .and_then(|id| d.find(id))
            .filter(|&i| d.editable(i) && d.flat_data(i).is_none());
        if let Some(i) = known {
            if !self.work.choose_layer(i) {
                return false;
            }
        } else if !(d.layer_count() == 1
            && d.tile_count() == 0
            && d.current().kind == Kind::Paint
            && d.editable(d.active()))
        {
            let name = self.work.lang().text("草稿", "ラフ", "Sketch");
            if !self.work.e.add_layer(name) {
                return false;
            }
        }
        p.draft = Some(self.work.doc().current().id);
        self.work.e.set_target(Target::Pixels);
        if !keep_brush
            || !self.work.tool.paints()
            || matches!(
                self.work.tool,
                Tool::Erase | Tool::Blur | Tool::Smudge | Tool::Glaze
            )
        {
            self.work.choose(Tool::Pencil);
        }
        true
    }
}
