//! Face editing uses the observer's private camera and the regular scene
//! history. A preset contains only the selected actor's signed face offsets.
use super::*;
use std::io::Read;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Group {
    #[default]
    Shape,
    Eyes,
    NoseMouth,
}
#[derive(Default)]
pub(super) struct State {
    pub group: Group,
    pub previous: Option<Camera>,
}
const IDS: [&str; FaceShape::LEN] = [
    "face_width",
    "face_length",
    "face_cheek",
    "face_jaw",
    "face_chin",
    "face_eye_y",
    "face_spacing",
    "face_eye_width",
    "face_open",
    "face_tilt",
    "face_nose_height",
    "face_nose_width",
    "face_mouth_width",
    "face_mouth_y",
    "face_nose_y",
    "face_brow",
];
pub(super) fn index(key: &str) -> Option<usize> {
    IDS.iter().position(|&id| id == key)
}
pub(super) fn title(i: usize, l: Lang) -> &'static str {
    match i {
        0 => l.text("臉寬", "顔幅", "Face width"),
        1 => l.text("臉長", "顔の長さ", "Face length"),
        2 => l.text("顴骨", "頬骨", "Cheekbones"),
        3 => l.text("下顎寬", "顎幅", "Jaw width"),
        4 => l.text("下巴", "顎先", "Chin"),
        5 => l.text("眼睛高低", "目の位置", "Eye level"),
        6 => l.text("眼距", "目の間隔", "Eye spacing"),
        7 => l.text("眼寬", "目幅", "Eye width"),
        8 => l.text("睜眼幅度", "目の開き", "Eye opening"),
        9 => l.text("眼尾傾斜", "目尻の傾き", "Eye tilt"),
        10 => l.text("鼻樑高度", "鼻の高さ", "Nose depth"),
        11 => l.text("鼻寬", "鼻幅", "Nose width"),
        12 => l.text("嘴寬", "口幅", "Mouth width"),
        13 => l.text("嘴部高低", "口の位置", "Mouth level"),
        14 => l.text("鼻部高低", "鼻の位置", "Nose level"),
        15 => l.text("眉毛", "眉", "Brows"),
        _ => unreachable!(),
    }
}
pub(super) fn panel(p: &mut Panel, a: &App, s: &Scene, editable: bool) {
    let o = &a.observer;
    let l = a.work.lang();
    let h = p.h;
    let f = s.figures.get(o.figure);
    let simple = f.is_some_and(|f| f.simple_face);
    let can = editable && !s.locks.pose && f.is_some();
    let face = f.map_or_else(FaceShape::default, |f| f.face);
    let group = o.face.group;
    p.view.bottom -= 60;
    p.row(
        h - 184,
        &[
            (
                "actor",
                &format!(
                    "{} {} / {} ▾",
                    l.text("人偶", "人形", "Figure"),
                    if f.is_some() { o.figure + 1 } else { 0 },
                    s.figures.len()
                ),
                false,
                !s.figures.is_empty(),
            ),
            (
                "face_front",
                if p.w < 465 {
                    l.text("正面", "正面", "Front")
                } else {
                    l.text("正面近景", "顔の正面", "Front close-up")
                },
                false,
                f.is_some(),
            ),
            (
                "face_side",
                if p.w < 465 {
                    l.text("側面", "側面", "Side")
                } else {
                    l.text("側面近景", "顔の側面", "Side close-up")
                },
                false,
                f.is_some(),
            ),
            (
                "simple_face",
                l.text("簡化五官", "顔を簡略化", "Simple face"),
                simple,
                can,
            ),
        ],
    );
    p.row(
        h - 154,
        &[
            (
                "face_shape",
                l.text("臉型", "輪郭", "Face shape"),
                group == Group::Shape,
                true,
            ),
            (
                "face_eyes",
                l.text("眉眼", "眉と目", "Eyes & brows"),
                group == Group::Eyes,
                true,
            ),
            (
                "face_features",
                l.text("鼻口", "鼻と口", "Nose & mouth"),
                group == Group::NoseMouth,
                true,
            ),
        ],
    );
    let items: &[usize] = match group {
        Group::Shape => &[0, 1, 2, 3, 4],
        Group::Eyes => &[5, 6, 7, 8, 9, 15],
        Group::NoseMouth => &[10, 11, 14, 12, 13],
    };
    for (r, indices) in items.chunks(3).enumerate() {
        let labels: Vec<_> = indices
            .iter()
            .map(|&i| format!("{} {:+.0}", title(i, l), face[i] * 100.))
            .collect();
        let controls: Vec<_> = indices
            .iter()
            .zip(&labels)
            .map(|(&i, label)| {
                let visible = !simple || matches!(i, 0..=5 | 10 | 11 | 14);
                (IDS[i], label.as_str(), false, can && visible)
            })
            .collect();
        p.row(h - 124 + r as i32 * 30, &controls);
    }
    p.row(
        h - 64,
        &[
            (
                "face_reset",
                l.text("重設臉型", "顔をリセット", "Reset face"),
                false,
                can && face != FaceShape::default(),
            ),
            (
                "face_load",
                l.text("匯入臉型…", "顔を読込…", "Import face…"),
                false,
                can,
            ),
            (
                "face_save",
                l.text("匯出臉型…", "顔を保存…", "Export face…"),
                false,
                f.is_some(),
            ),
            (
                "lockpose",
                l.text("鎖姿勢", "姿勢固定", "Lock pose"),
                s.locks.pose,
                editable,
            ),
        ],
    );
    p.row(
        h - 33,
        &[
            (
                "undo",
                l.text("復原", "元に戻す", "Undo"),
                false,
                a.work.e.can_undo(),
            ),
            (
                "redo",
                l.text("重做", "やり直す", "Redo"),
                false,
                a.work.e.can_redo(),
            ),
            (
                "reset",
                l.text("回到構圖", "構図へ戻る", "Reset view"),
                false,
                true,
            ),
            (
                "layers",
                if p.w < 465 {
                    l.text("圖層 ▾", "レイヤー ▾", "Layers ▾")
                } else {
                    l.text("切換參考層 ▾", "参照レイヤー ▾", "Switch layer ▾")
                },
                false,
                true,
            ),
        ],
    );
}

// Transport the torso's forward axis to the head, compensating for the
// standing rig's neck angle before applying the individual gaze rotation.
pub(super) fn close_up(f: &Figure, side: bool) -> Camera {
    use Joint::*;
    let world = |j| f.world(f[j]);
    let up = (world(Neck) - world(Pelvis))
        .try_normalize()
        .unwrap_or(Vec3::Y);
    let forward = (world(ShoulderL) - world(ShoulderR))
        .cross(up)
        .try_normalize()
        .unwrap_or_else(|| up.any_orthonormal_vector());
    let neck = (world(Head) - world(Neck)).try_normalize().unwrap_or(up);
    let axis = up.cross(neck);
    let transported = forward
        + axis.cross(forward)
        + axis.cross(axis.cross(forward)) / (1. + up.dot(neck)).max(1e-5);
    let straight = transported.try_normalize().unwrap_or(forward);
    let (sin, cos) = 0.14_f32.sin_cos();
    let face_up = neck * cos - straight * sin;
    let (turn, front) = (f.gaze + if side { 90. } else { 0. })
        .to_radians()
        .sin_cos();
    let normal = (straight * cos + neck * sin) * front + neck.cross(straight) * turn;
    let yaw = normal.x.atan2(normal.z);
    let pitch = normal.y.clamp(-1., 1.).asin().to_degrees().clamp(-85., 89.);
    let right = vec3(yaw.cos(), 0., -yaw.sin());
    let roll = (-face_up.dot(right))
        .atan2(face_up.dot(normal.cross(right)))
        .to_degrees();
    let size = f.scale * 7.5 / f.shape().heads
        * if f.style == ModelStyle::Anime {
            1.115
        } else {
            1.
        };
    let distance = (0.83 * size).max(0.32);
    Camera {
        focus: world(Head).clamp(Vec3::splat(-24.), Vec3::splat(24.)),
        yaw: yaw.to_degrees(),
        pitch,
        roll,
        distance,
        fov: (2. * (0.17 * size / distance).atan().to_degrees()).clamp(12., 55.),
    }
}

pub(super) fn read(path: &Path, l: Lang) -> Result<FaceShape, String> {
    let error = l.text(
        "無法讀取臉型預設。",
        "顔のプリセットを読み込めません。",
        "Cannot read this face preset.",
    );
    const LIMIT: u64 = 16 * 1024;
    let mut text = String::new();
    std::fs::File::open(path)
        .map_err(|_| error)?
        .take(LIMIT + 1)
        .read_to_string(&mut text)
        .map_err(|_| error)?;
    if text.len() > LIMIT as usize {
        return Err(error.into());
    }
    FaceShape::from_json(&text).map_err(|_| error.into())
}
pub(super) unsafe fn file(
    h: HWND,
    l: Lang,
    open: bool,
    face: FaceShape,
) -> Result<Option<FaceShape>, String> {
    let Some(path) = dialogs::choose_file(
        h,
        open,
        "Irism Face (*.json)\0*.json\0",
        "json",
        if open { "" } else { "irism-face.json" },
    ) else {
        return Ok(None);
    };
    if open {
        return read(&path, l).map(Some);
    }
    let error = l.text(
        "無法儲存臉型預設。",
        "顔のプリセットを保存できません。",
        "Cannot save the face preset.",
    );
    let text = face.to_json().map_err(|_| error)?;
    std::fs::write(path, text).map_err(|_| error)?;
    Ok(None)
}
