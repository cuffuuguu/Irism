//! Named combinations of the built-in, hand-authored rig controls.
use crate::{Lang, reference::*};

pub struct Motion {
    pose: Pose,
    arms: Gesture3,
    labels: [&'static str; 5],
}

impl Motion {
    pub fn name(&self, lang: Lang) -> &'static str {
        self.labels[match lang {
            Lang::Zh => 0,
            Lang::ZhHans => 1,
            Lang::Ja => 2,
            Lang::En => 3,
            Lang::Ko => 4,
        }]
    }
    pub fn apply(&self, scene: &mut Scene, actor: usize) -> bool {
        let Some(f) = scene.figures.get(actor) else {
            return false;
        };
        if scene.locks.pose || f.limb_locks.contains(&true) {
            return false;
        }
        let mut draft = scene.clone();
        draft.apply(SceneEdit::Pose(actor, self.pose));
        draft.apply(SceneEdit::Arms(actor, self.arms));
        let applied = &draft.figures[actor];
        if applied.pose != self.pose || applied.gesture != self.arms || !draft.valid() {
            return false;
        }
        *scene = draft;
        true
    }
    fn study(&self, w: usize, h: usize) -> Scene {
        let rig = Figure::new(self.pose, self.arms);
        let mut scene = Scene {
            figures: vec![rig],
            props: vec![],
            grid: false,
            ..Scene::default()
        };
        let lying = self.pose == Pose::Recline;
        scene.camera.yaw = if lying { 56. } else { 25. };
        scene.camera.pitch = if lying { 46. } else { 9. };
        scene.frame_motion(w as f32 / h.max(1) as f32);
        scene
    }
    pub fn thumbnail(&self, w: usize, h: usize) -> Vec<u8> {
        let scene = self.study(w,h);
        scene.render(scene.camera, w, h, Quality::Drag)
    }
}
const fn preset(pose: Pose, arms: Gesture3, labels: [&'static str; 5]) -> Motion {
    Motion { pose, arms, labels }
}
pub const MOTIONS: [Motion; 16] = {
    use Gesture3::*;
    use Pose::*;
    [
        preset(Stand, Relax, ["站立", "站立", "立ち姿", "Standing", "서기"]),
        preset(
            Balance,
            Hips,
            [
                "叉腰",
                "叉腰",
                "腰に手を当てる",
                "Hands on hips",
                "허리에 손",
            ],
        ),
        preset(Sit, Relax, ["坐姿", "坐姿", "座り姿", "Seated", "앉기"]),
        preset(Walk, Relax, ["行走", "行走", "歩く", "Walking", "걷기"]),
        preset(Run, Relax, ["奔跑", "奔跑", "走る", "Running", "달리기"]),
        preset(Leap, Open, ["跳躍", "跳跃", "ジャンプ", "Jump", "점프"]),
        preset(
            Kneel,
            Relax,
            [
                "單膝跪地",
                "单膝跪地",
                "片膝立ち",
                "Kneeling",
                "한쪽 무릎 꿇기",
            ],
        ),
        preset(
            Squat,
            Relax,
            ["蹲下", "蹲下", "しゃがむ", "Crouching", "쪼그리기"],
        ),
        preset(
            Balance,
            Wave,
            ["揮手", "挥手", "手を振る", "Waving", "손 흔들기"],
        ),
        preset(
            Stand,
            Fold,
            ["抱臂", "抱臂", "腕組み", "Arms folded", "팔짱"],
        ),
        preset(
            Lean,
            Point,
            ["伸手", "伸手", "手を伸ばす", "Reaching", "손 뻗기"],
        ),
        preset(
            Stretch,
            Raise,
            ["伸展", "伸展", "背伸び", "Stretching", "기지개"],
        ),
        preset(
            Sit,
            Read,
            [
                "坐著閱讀",
                "坐着阅读",
                "座って読む",
                "Reading",
                "앉아서 읽기",
            ],
        ),
        preset(
            Recline,
            Relax,
            ["仰躺", "仰躺", "仰向け", "Lying down", "바로 눕기"],
        ),
        preset(
            Lunge,
            Strike,
            [
                "弓步出拳",
                "弓步出拳",
                "踏み込みパンチ",
                "Punch",
                "내딛고 펀치",
            ],
        ),
        preset(
            Pose::DrawCut,
            Gesture3::DrawCut,
            [
                "轉身揮臂",
                "转身挥臂",
                "振り抜き",
                "Arm sweep",
                "팔 휘두르기",
            ],
        ),
    ]
};
