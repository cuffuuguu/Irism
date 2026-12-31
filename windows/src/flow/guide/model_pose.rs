use super::*;

const GALLERY: &str = "desk.guide.pose_gallery";
const MODEL: &str = "desk.guide.text_pose";

impl App {
    pub(super) fn add_pose_choices(&self, menu: &mut Menu) {
        let l = self.work.lang();
        menu.add(
            GALLERY,
            five(
                l,
                [
                    "姿勢圖庫…",
                    "姿势图库…",
                    "ポーズ一覧…",
                    "Pose gallery…",
                    "포즈 모음…",
                ],
            ),
        )
        .divider = true;
        let available = crate::pose_bridge::available();
        let title = if available {
            five(
                l,
                [
                    "文字擺姿勢…",
                    "文字摆姿势…",
                    "文章でポーズ…",
                    "Pose from text…",
                    "텍스트로 포즈 설정…",
                ],
            )
        } else {
            five(
                l,
                [
                    "文字擺姿勢（未安裝模型）",
                    "文字摆姿势（未安装模型）",
                    "文章でポーズ（モデル未導入）",
                    "Pose from text (model not installed)",
                    "텍스트로 포즈 설정 (모델 미설치)",
                ],
            )
        };
        menu.add(MODEL, title).enabled = available;
    }
    pub(super) unsafe fn guide_pose_source(&mut self, h: HWND, model: bool) -> Result<(), String> {
        let l = self.work.lang();
        let mut p = self.flow.guide.resolve(self.work.doc());
        let doc = self.work.doc();
        if let Some(id) = p.scene
            && (doc.find(id).is_none_or(|row| !doc.editable(row))
                || doc.scene(id).is_none_or(|scene| scene.locks.pose))
        {
            return Err(five(
                l,
                [
                    "請先顯示並解鎖參考圖層與姿勢。",
                    "请先显示并解锁参考图层与姿势。",
                    "参照レイヤーを表示し、レイヤーとポーズのロックを解除してください。",
                    "Show and unlock the reference layer and pose first.",
                    "참조 레이어를 표시하고 레이어와 포즈의 잠금을 해제하세요.",
                ],
            )
            .into());
        }
        let changed = if model {
            if !crate::pose_bridge::available() {
                return Ok(());
            }
            let Some(joints) = crate::pose_bridge::choose(h, l)? else {
                return Ok(());
            };
            self.install_model_pose(joints, &mut p)?
        } else {
            let existing = p
                .scene
                .and_then(|id| doc.scene(id))
                .filter(|s| !s.figures.is_empty());
            let Some(scene) = super::super::scene_picker::choose(h, l, true, existing) else {
                return Ok(());
            };
            self.guide_scene(scene, existing.is_some(), &mut p)?
        };
        if changed {
            if self.work.doc().workflow() == WorkflowKind::Illustration {
                p.next = 1;
                p.explicit = false;
            }
            self.flow.guide.store(p);
            self.work.helpers = true;
            self.status = l
                .text(
                    "姿勢已設定，可開始草稿。",
                    "ポーズを設定しました。ラフを描けます。",
                    "Pose ready. Start sketching.",
                )
                .into();
        } else {
            self.status = five(
                l,
                [
                    "未變更姿勢。",
                    "未更改姿势。",
                    "ポーズは変更されませんでした。",
                    "Pose unchanged.",
                    "포즈가 변경되지 않았습니다.",
                ],
            )
            .into();
        }
        Ok(())
    }
    fn install_model_pose(
        &mut self,
        joints: [[f32; 3]; 20],
        p: &mut Progress,
    ) -> Result<bool, String> {
        if let Some(id) = p.scene {
            return Ok(self.work.e.apply_model_pose(id, joints));
        }
        let mut scene = Scene {
            figures: Vec::new(),
            ..Scene::default()
        };
        if !scene.apply_model_pose(joints) {
            return Ok(false);
        }
        self.guide_scene(scene, false, p)
    }
}
