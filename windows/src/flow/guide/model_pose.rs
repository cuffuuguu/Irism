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

#[cfg(test)]
mod tests {
    use super::*;
    use irism_core::reference::{
        BodyShape, Bottom, Figure, GarmentKind, Gesture3, Joint, ModelStyle, Pose, Prop, PropKind,
        vec3,
    };

    fn app() -> App {
        let mut app = App::init(
            std::env::temp_dir().join(format!("irism-model-pose-{}", blank().doc().id())),
        );
        app.work.install(Engine::new(96, 96, 1).unwrap());
        app
    }
    fn joints(pose: Pose) -> [[f32; 3]; 20] {
        let source = Figure::new(pose, Gesture3::Wave);
        Joint::ALL.map(|j| source[j].to_array())
    }

    #[test]
    fn model_pose_creates_one_reference_without_props_and_keeps_gallery_available() {
        let mut app = app();
        for l in [Lang::Zh, Lang::ZhHans, Lang::Ja, Lang::En, Lang::Ko] {
            app.work.prefs.lang = l;
            let mut m = Menu::new("flow", "Flow");
            app.add_workflow_choices(&mut m);
            assert!(
                m.items
                    .iter()
                    .any(|item| item.key == GALLERY && item.enabled)
            );
            assert_eq!(
                m.items
                    .iter()
                    .find(|item| item.key == MODEL)
                    .unwrap()
                    .enabled,
                crate::pose_bridge::available()
            );
        }
        let mut p = app.flow.guide.resolve(app.work.doc());
        let current = app.work.doc().current().id;
        let points = joints(Pose::Walk);
        assert!(app.install_model_pose(points, &mut p).unwrap());
        let d = app.work.doc();
        assert_eq!(d.current().id, current);
        assert_eq!(d.layer_count(), 2);
        let scene = d.scene(p.scene.unwrap()).unwrap();
        assert!(scene.props.is_empty());
        assert_eq!(Joint::ALL.map(|j| scene.figures[0][j].to_array()), points);
        assert!(app.work.e.undo());
        assert_eq!(app.work.doc().layer_count(), 1);
        assert!(app.work.e.redo());
        assert!(app.work.doc().scene(p.scene.unwrap()).is_some());
    }
    #[test]
    fn model_pose_retargets_only_first_actor_and_respects_pose_and_layer_locks() {
        let mut app = app();
        let mut scene = Scene::default();
        assert!(scene.apply(SceneEdit::AddFigure));
        scene
            .props
            .push(Prop::new(PropKind::Chair, vec3(0.25, 0., 0.7)));
        scene.camera.yaw = 64.;
        scene.locks.objects = true;
        scene.locks.camera = true;
        let f = &mut scene.figures[0];
        f.position = vec3(0.27, 0.05, -0.14);
        f.style = ModelStyle::Anime;
        f.face.jaw = 0.28;
        f.scale = 1.23;
        f.garment = f
            .garment
            .with_clothes(GarmentKind::LongSleeve, Bottom::Trousers, true);
        assert!(f.set_shape(BodyShape {
            legs: 1.16,
            shoulders: 1.13,
            ..f.shape()
        }));
        let id = app.work.e.add_scene("art", scene.clone(), 128).unwrap();
        let mut p = app.flow.guide.resolve(app.work.doc());
        let v = app.work.doc().version();
        assert!(app.install_model_pose(joints(Pose::Leap), &mut p).unwrap());
        assert_eq!(app.work.doc().version(), v + 1);
        let next = app.work.doc().scene(id).unwrap();
        assert_ne!(
            next.figures[0].joint(Joint::WristR),
            scene.figures[0].joint(Joint::WristR)
        );
        let mut expected = scene.clone();
        for j in Joint::ALL {
            expected.figures[0][j] = next.figures[0][j];
        }
        assert_eq!(next, &expected);
        assert!(app.work.e.undo());
        assert_eq!(app.work.doc().scene(id), Some(&scene));
        let mut broken = joints(Pose::Walk);
        broken[1][1] = f32::NAN;
        assert!(!app.work.e.apply_model_pose(id, broken));
        assert!(!app.work.e.apply_model_pose(id, [[0.; 3]; 20]));
        let mut locks = scene.locks;
        locks.pose = true;
        assert!(app.work.e.edit_scene(id, SceneEdit::Locks(locks)));
        assert!(!app.work.e.apply_model_pose(id, joints(Pose::Run)));
        assert!(app.work.e.undo());
        let row = app.work.doc().find(id).unwrap();
        assert!(app.work.choose_layer(row));
        assert!(app.work.e.lock(true));
        assert!(!app.work.e.apply_model_pose(id, joints(Pose::Run)));
        assert_eq!(app.work.doc().scene(id), Some(&scene));
    }
}
