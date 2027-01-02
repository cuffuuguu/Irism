use super::*;

const GALLERY: &str = "desk.guide.pose_gallery";

impl App {
    pub(super) fn add_pose_choices(&self, menu: &mut Menu) {
        let l = self.work.lang();
        menu.add(
            GALLERY,
            five(
                l,
                [
                    "動作庫…",
                    "动作库…",
                    "ポーズ集…",
                    "Pose library…",
                    "포즈 모음…",
                ],
            ),
        )
        .divider = true;
    }
    pub(crate) unsafe fn guide_pose_source(&mut self, h: HWND) -> Result<(), String> {
        let lang = self.work.lang();
        let Some(scene) = super::super::scene_picker::choose(h, lang, true, None) else {
            return Ok(());
        };
        let Some(chosen) = scene.figures.first() else {return Ok(())};
        if !self.inline_active() {
            let target = self.work.doc().reference_id()
                .filter(|&id| self.work.doc().scene(id).is_some_and(|s| !s.figures.is_empty()));
            if !self.open_inline(target) {return Ok(())}
        }
        if !self.inline_motion(chosen.pose, chosen.gesture) {
            self.status = five(lang, ["動作未變更，請確認姿勢與四肢鎖定。","动作未更改，请检查姿势和四肢锁定。","ポーズと手足のロックを確認してください。","Pose unchanged. Check the pose and limb locks.","포즈와 팔다리 잠금을 확인하세요."]).into();
        }
        Ok(())
    }
}
