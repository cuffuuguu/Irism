//! Metre-scale rigs. The mannequin faces +Z, its own left side lies on +X.
//! Joint coordinates are figure-local. IK preserves segment lengths and
//! transports hands and feet when a chain moves.
use super::*;
mod reach;
mod arm_drag;
mod limb;
pub use reach::ReachGrip;

macro_rules! named {
    ($name:ident, $count:literal, $( $key:ident $zh:literal $ja:literal $en:literal ),* $(,)?) => {
        #[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
        pub enum $name { $($key),* }
        impl $name {
            pub const ALL: [Self; $count] = [$(Self::$key),*];
            pub fn name(self,l:Lang) -> &'static str {
                match self { $(Self::$key=>l.text($zh,$ja,$en)),* }
            }
        }
    };
}

/// The rendering style is independent of the IK rig, garment and anatomy
/// controls. Legacy scenes use natural contours.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModelStyle {
    #[default]
    Natural,
    Anime,
}
impl ModelStyle {
    pub const ALL: [Self; 2] = [Self::Natural, Self::Anime];
    pub fn name(self, l: Lang) -> &'static str {
        match (self, l) {
            (Self::Natural, Lang::Ko) => "실사",
            (Self::Anime, Lang::Ko) => "애니",
            (Self::Natural, _) => l.text("真人", "リアル", "Natural"),
            (Self::Anime, _) => l.text("二次元", "アニメ", "Anime"),
        }
    }
}

named!(Pose, 13,
    Stand "站立" "立つ" "Standing",
    Balance "單腿承重" "片足に重心" "Contrapposto",
    Sit "坐姿" "座る" "Seated",
    Kneel "單膝跪地" "片膝立ち" "Kneeling",
    Squat "蹲下" "しゃがむ" "Squatting",
    Walk "行走" "歩く" "Walking",
    Run "奔跑" "走る" "Running",
    Leap "跳躍" "跳ぶ" "Leaping",
    Lean "前傾" "前かがみ" "Leaning forward",
    Recline "仰躺" "仰向け" "Lying down",
    Lunge "弓步" "踏み込む" "Lunge",
    Stretch "側身伸展" "横に伸ばす" "Side stretch",
    DrawCut "跨步扭身" "踏み込みとひねり" "Twisting step",
);
named!(Gesture3, 14,
    Relax "自然放鬆" "自然に下ろす" "Relaxed",
    Cup "雙手捧杯" "両手でカップ" "Cup in both hands",
    Read "捧書" "本を読む" "Reading",
    Wave "右手揮手" "右手を振る" "Wave right",
    WaveLeft "左手揮手" "左手を振る" "Wave left",
    Raise "舉起雙手" "両手を挙げる" "Hands up",
    Hips "雙手叉腰" "腰に手を当てる" "Hands on hips",
    Fold "雙臂交叉" "腕を組む" "Arms folded",
    Umbrella "右手撐傘" "右手で傘を差す" "Hold umbrella",
    Point "右手向前" "右手を前に伸ばす" "Reach forward",
    Open "雙臂張開" "両腕を広げる" "Arms out",
    DrawCut "橫向揮臂" "腕を横に振る" "Arm sweep",
    Strike "出拳" "パンチ" "Punch",
    Counter "反擊" "カウンター" "Counter",
);

named!(Joint,20,
    Pelvis "骨盆" "骨盤" "Pelvis",
    Chest "胸腔" "胸郭" "Chest",
    Neck "頸部" "首" "Neck",
    Head "頭部" "頭" "Head",
    ShoulderR "右肩" "右肩" "R shoulder",
    ElbowR "右肘" "右肘" "R elbow",
    WristR "右腕" "右手首" "R wrist",
    HandR "右手" "右手" "R hand",
    ShoulderL "左肩" "左肩" "L shoulder",
    ElbowL "左肘" "左肘" "L elbow",
    WristL "左腕" "左手首" "L wrist",
    HandL "左手" "左手" "L hand",
    HipR "右髖" "右股関節" "R hip",
    KneeR "右膝" "右膝" "R knee",
    AnkleR "右踝" "右足首" "R ankle",
    ToeR "右腳尖" "右つま先" "R toes",
    HipL "左髖" "左股関節" "L hip",
    KneeL "左膝" "左膝" "L knee",
    AnkleL "左踝" "左足首" "L ankle",
    ToeL "左腳尖" "左つま先" "L toes",
);

use Joint::*;
pub(super) const ARMS: [[Joint; 4]; 2] = [
    [ShoulderR, ElbowR, WristR, HandR],
    [ShoulderL, ElbowL, WristL, HandL],
];
pub(super) const LEGS: [[Joint; 4]; 2] = [[HipR, KneeR, AnkleR, ToeR], [HipL, KneeL, AnkleL, ToeL]];
const THIGH: f32 = 0.432;
const SHIN: f32 = 0.434;
const UPPER_ARM: f32 = 0.302;
const FOREARM: f32 = 0.258;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BodyBase {
    Male,
    #[default]
    Female,
}

impl BodyBase {
    pub const ALL: [Self; 2] = [Self::Male, Self::Female];
    pub fn shape(self) -> BodyShape {
        match self {
            Self::Male => BodyShape::MALE,
            Self::Female => BodyShape::FEMALE,
        }
    }
}
pub(super) const HAND: f32 = 0.105;
pub(super) const FOOT: f32 = 0.172;

/// Proportions at fixed nominal standing height. Legs is the leg-to-spine
/// ratio relative to the default rig, independent of the world scale.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BodyShape {
    pub heads: f32,
    pub shoulders: f32,
    pub hips: f32,
    pub legs: f32,
}
impl Default for BodyShape {
    fn default() -> Self {
        Self::FEMALE
    }
}
impl BodyShape {
    // Editable starting proportions. Keeping these as ordinary BodyShape
    // values lets manual edits retain their effect across pose changes.
    // Unscaled joint coordinates for IK and pre-proportions documents.
    const REST: Self = Self {
        heads: 7.5,
        shoulders: 1.,
        hips: 1.,
        legs: 1.,
    };
    pub const MALE: Self = Self {
        heads: 7.85,
        shoulders: 1.105,
        hips: 0.935,
        legs: 0.98,
    };
    pub const FEMALE: Self = Self {
        heads: 7.35,
        shoulders: 0.885,
        hips: 1.13,
        legs: 1.045,
    };

    /// Blend soft-tissue contours continuously with the skeletal proportions.
    pub fn taper(self) -> f32 {
        let difference = self.shoulders - self.hips;
        (difference / if difference > 0. { 0.135 } else { 0.2 }).clamp(-1., 1.)
    }
    fn valid(self) -> bool {
        (5.5..=9.).contains(&self.heads)
            && (0.75..=1.3).contains(&self.shoulders)
            && (0.75..=1.3).contains(&self.hips)
            && (0.8..=1.2).contains(&self.legs)
    }
    pub(super) fn head(self) -> f32 {
        7.5 / self.heads
    }
    pub(super) fn spine(self) -> f32 {
        (0.564 + 0.856 + 0.235 * (1. - self.head())) / (0.564 + 0.856 * self.legs)
    }
    pub(super) fn leg(self) -> f32 {
        self.legs * self.spine()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "StoredFigure")]
pub struct Figure {
    pub pose: Pose,
    pub gesture: Gesture3,
    /// Palm normals in rig space, indexed by ARMS (right, left).
    #[serde(default,skip_serializing_if="no_sign")]
    pub peace: [Option<Vec3>; 2],
    /// In character order: right arm, left arm, right leg, left leg.
    #[serde(default, skip_serializing_if="limb::unlocked")]
    pub limb_locks: [bool; 4],
    /// Axial twist around the wrist → palm or ankle → toe axis, in degrees.
    #[serde(default, skip_serializing_if="limb::neutral")]
    pub limb_roll: [f32; 4],
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub reach:Option<ReachGrip>,
    pub position: Vec3,
    pub yaw: f32,
    pub scale: f32,
    pub gaze: f32,
    pub build: f32,
    pub base: BodyBase,
    /// Local anterior chest fullness on the female base. Retained while
    /// another base is selected, independent of the build and clothing.
    pub bust: f32,
    #[serde(default)]
    pub style: ModelStyle,
    #[serde(default)]
    pub simple_face: bool,
    pub face: FaceShape,
    #[serde(default)]
    pub garment: Garment,
    #[serde(default)]
    shape: BodyShape,
    joints: [Vec3; Joint::ALL.len()],
}

// Older documents have proportions but no base. Do not replace their joint
// positions or infer a new preset by rebuilding the rig on load.
#[derive(Deserialize)]
struct StoredFigure {
    pose: Pose,
    gesture: Gesture3,
    #[serde(default)]
    peace: [Option<Vec3>; 2],
    #[serde(default)]
    limb_locks: [bool; 4],
    #[serde(default)]
    limb_roll: [f32; 4],
    #[serde(default)]
    reach:Option<ReachGrip>,
    position: Vec3,
    yaw: f32,
    scale: f32,
    gaze: f32,
    build: f32,
    base: Option<BodyBase>,
    bust: Option<f32>,
    #[serde(default)]
    style: ModelStyle,
    #[serde(default)]
    simple_face: bool,
    #[serde(default)]
    face: FaceShape,
    #[serde(default)]
    garment: Garment,
    shape: Option<BodyShape>,
    joints: [Vec3; Joint::ALL.len()],
}

fn no_sign(sign:&[Option<Vec3>;2])->bool{ *sign == [None;2] }
impl From<StoredFigure> for Figure {
    fn from(raw: StoredFigure) -> Self {
        let StoredFigure {
            pose,
            gesture,
            peace,
            limb_locks,
            limb_roll,
            reach,
            position,
            yaw,
            scale,
            gaze,
            build,
            base,
            bust,
            style,
            simple_face,
            face,
            garment,
            shape,
            joints,
        } = raw;
        let shape = shape.unwrap_or_else(|| base.map(BodyBase::shape).unwrap_or(BodyShape::REST));
        let old_base = if shape.shoulders > shape.hips {
            BodyBase::Male
        } else {
            BodyBase::Female
        };
        let bust = bust.unwrap_or(if base.is_none() && old_base == BodyBase::Female {
            0.
        } else {
            0.5
        });
        Self {
            pose,
            gesture,
            peace,
            limb_locks,
            limb_roll,
            reach,
            position,
            yaw,
            scale,
            gaze,
            build,
            base: base.unwrap_or(old_base),
            bust,
            style,
            simple_face,
            face,
            garment,
            shape,
            joints,
        }
    }
}

impl std::ops::Index<Joint> for Figure {
    type Output = Vec3;
    fn index(&self, j: Joint) -> &Self::Output {
        &self.joints[j as usize]
    }
}
impl std::ops::IndexMut<Joint> for Figure {
    fn index_mut(&mut self, j: Joint) -> &mut Vec3 {
        &mut self.joints[j as usize]
    }
}

/// Analytic two-link chain. The pole chooses the bending side, and a
/// small angular limit keeps the plane defined at full extension.
pub(super) fn solve(base: Vec3, target: Vec3, pole: Vec3, a: f32, b: f32) -> (Vec3, Vec3) {
    let v = target - base;
    let n = v.try_normalize().unwrap_or(Vec3::NEG_Y);
    let d = v.length().clamp((a - b).abs() + 0.011, a + b - 0.0003);
    let f = (a * a - b * b + d * d) / (2. * d);
    let u = pole - base;
    let perp = (u - n * u.dot(n))
        .try_normalize()
        .unwrap_or_else(|| n.any_orthonormal_vector());
    let mid = base + n * f + perp * (a * a - f * f).max(0.).sqrt();
    (mid, base + n * d)
}
impl Figure {
    pub fn new(pose: Pose, gesture: Gesture3) -> Self {
        let mut f = Self {
            pose,
            gesture,
            peace: [None; 2],
            limb_locks: [false; 4],
            limb_roll: [0.; 4],
            reach:None,
            position: Vec3::ZERO,
            yaw: 0.,
            scale: 1.,
            gaze: 0.,
            build: 1.,
            base: BodyBase::Female,
            bust: 0.5,
            style: ModelStyle::default(),
            simple_face: false,
            face: FaceShape::default(),
            garment: Garment::default(),
            shape: BodyShape::default(),
            joints: [Vec3::ZERO; Joint::ALL.len()],
        };
        f.set_pose(pose, gesture);
        f
    }
    pub fn joint(&self, j: Joint) -> Vec3 {
        self[j]
    }
    pub fn world(&self, v: Vec3) -> Vec3 {
        self.position + Quat::from_rotation_y(self.yaw.to_radians()) * (v * self.scale)
    }
    pub fn local(&self, v: Vec3) -> Vec3 {
        Quat::from_rotation_y(-self.yaw.to_radians()) * (v - self.position) / self.scale
    }
    pub(super) fn valid(&self) -> bool {
        finite(self.position, 32.)
            && self.limb_roll.iter().all(|v| (-180.0..=180.0).contains(v))
            && self.peace.iter().flatten().all(|v| v.is_finite() && (0.99..=1.01).contains(&v.length_squared()))
            && self.yaw.abs() <= 3600.
            && (0.25..=4.).contains(&self.scale)
            && self.gaze.abs() <= 95.
            && (0.7..=1.5).contains(&self.build)
            && (0.0..=1.).contains(&self.bust)
            && self.shape.valid()
            && self.face.valid()
            && (self.reach.is_none() || self.gesture==Gesture3::Point)
            && self.garment.valid()
            && self.joints.iter().all(|&v| finite(v, 5.))
    }
    pub fn shape(&self) -> BodyShape {
        self.shape
    }

    /// Forward displacement in metres. Apply on the front half only, after
    /// evaluating the base rib cage. Skin and fabric use this same profile.
    pub(super) fn bust_relief(&self, t: f32, s: f32) -> f32 {
        self.chest_profile(t, s, true)
    }

    /// The pattern is measured upright, even when its wearer is reclining.
    pub(super) fn bust_cut(&self, t: f32, s: f32) -> f32 {
        self.chest_profile(t, s, false)
    }

    pub(super) fn chest_expansion(&self) -> f32 {
        if self.style == ModelStyle::Anime && self.base == BodyBase::Female {
            (2. * self.bust - 1.).max(0.)
        } else {
            0.
        }
    }

    pub(super) fn pectoral_weight(&self) -> f32 {
        if self.style == ModelStyle::Anime && self.base == BodyBase::Female {
            0.18 + 0.82 * (2. * self.bust).min(1.)
        } else {
            1.
        }
    }
    fn chest_profile(&self, t: f32, s: f32, posed: bool) -> f32 {
        if self.base != BodyBase::Female || self.bust <= 0. {
            return 0.;
        }
        let weight = |x: f32| (1. - x * x).max(0.).powi(2);
        let level = 0.381 - 0.017 * self.bust;
        let y = weight((t - level) / (0.098 + 0.019 * self.bust));
        let side = weight((s.abs() - 0.47) / (0.425 + 0.045 * self.bust));
        let bridge = weight(s / 0.80);
        let original = 0.042 * self.bust * self.build.sqrt() * y * (0.91 * side + 0.19 * bridge);
        let extra = self.chest_expansion();
        if extra == 0. {
            return original;
        }
        // A long upper slope and shorter lower return share the rib cage.
        // The additional volume settles towards the waist when upright;
        // reclining spreads it laterally and reduces forward projection.
        let axis = if posed { self.axes() } else { Quat::IDENTITY };
        let upright = (axis * Vec3::Y).y.clamp(-1., 1.);
        let lift = (axis * Vec3::Z).y.clamp(-1., 1.);
        let apex = 0.362 - 0.039 * extra * upright;
        let height = if t < apex {
            0.096 + 0.012 * extra
        } else {
            0.485 - apex
        };
        // Redistribute the additional volume on both sides of the crest.
        // Keeping a small curvature there avoids a point under taut fabric.
        let u = (t - apex) / height;
        let longitudinal = weight(u) * (1. + 1.63 * u * u);
        let lateral = weight((s.abs() - 0.46 - 0.038 * lift.max(0.)) / 0.49);
        let transverse = 0.86 * lateral + 0.30 * weight(s / 0.80);
        original
            + 0.091
                * extra.powf(1.48)
                * self.build.sqrt()
                * (1. - 0.29 * lift.max(0.))
                * longitudinal
                * transverse
    }

    pub(super) fn head_scale(&self) -> f32 {
        self.shape.head()
            * if self.style == ModelStyle::Anime {
                1.115
            } else {
                1.
            }
    }

    /// Shared by skin and garment contact. The independent axes are nominal
    /// spine distance, half width, half depth, forward offset and guide mark.
    pub(super) fn torso_profile(&self) -> [(f32, f32, f32, f32, bool); 19] {
        let w = self.build;
        let form = self.shape.taper();
        let stylized = self.style == ModelStyle::Anime;
        let depth = w.sqrt() * if stylized { 0.88 } else { 1. };
        let hip =
            (if stylized { 0.059 } else { 0.070 }) * w + 0.097 * self.shape.hips - 0.007 * form;
        let waist = if stylized {
            (0.106 + 0.015 * form) * w
        } else {
            (0.133 + 0.015 * form) * w
        };
        let rib = (if stylized { 0.078 } else { 0.094 }) * w
            + 0.073 * self.shape.shoulders
            + 0.009 * form;
        let neck = (0.060 + 0.008 * form) * if stylized { 0.94 } else { 1. };
        [
            (-0.104, 0., 0., -0.028, false),
            (-0.096, hip * 0.39, 0.042, -0.028, false),
            (-0.071, hip * 0.71, 0.083, -0.023, false),
            (-0.028, hip * 0.94, 0.107, -0.018, false),
            (0.018, hip, 0.117, -0.013, true),
            (0.066, hip * 0.97, 0.114, -0.008, false),
            (0.119, hip * 0.46 + waist * 0.54, 0.105, -0.002, false),
            (0.165, waist * 1.02, 0.099 + 0.005 * form, 0.001, false),
            (0.206, waist, 0.096 + 0.006 * form, 0.001, true),
            (
                0.251,
                waist * 0.66 + rib * 0.34,
                0.101 + 0.005 * form,
                -0.003,
                false,
            ),
            (0.315, rib * 0.92, 0.111 + 0.002 * form, -0.004, false),
            (0.37, rib, 0.121 - 0.004 * form, 0.001, true),
            (0.409, rib * 1.017, 0.119, -0.001, false),
            (0.457, rib * 1.014, 0.103, -0.006, false),
            (0.488, rib * 1.045, 0.088, -0.008, false),
            (0.509, rib * 1.005, 0.076, -0.01, false),
            (0.526, rib * 0.846, 0.068, -0.011, false),
            (0.541, rib * 0.57, 0.061, -0.01, false),
            (0.561, neck * depth, 0.054 + 0.004 * form, -0.005, false),
        ]
        .map(|(t, rx, rz, d, mark)| {
            // A smoother, higher waist and a shallow side profile on the anime
            // cut. Its stations still follow the same spine and belt anchors.
            let cinch = if stylized {
                1. - 0.085 * (1. - ((t - 0.206_f32) / 0.12).powi(2)).max(0.)
            } else {
                1.
            };
            (t, rx, rz * depth * cinch, d, mark)
        })
    }

    pub(super) fn limb_thickness(&self, t: f32, leg: bool) -> f32 {
        let taper = self.shape.taper();
        let proximal = (1.55 - t * 0.72).clamp(0.1, 1.);
        let contour = if leg { -0.042 * taper } else { 0.106 * taper };
        let stylize = if self.style == ModelStyle::Anime {
            // Slender forearms and calves, retaining wrist and ankle contact.
            let tissue = if leg { 0.14 } else { 0.21 };
            let distal = (1. - ((t - 1.26) / 0.65).powi(2)).max(0.);
            1. - tissue * (proximal + 0.27 * distal).min(1.)
        } else {
            1.
        };
        (1. + (self.build - 1.) * proximal) * (1. + contour * proximal) * stylize
    }

    /// Retarget the current pose without discarding hand-placed controls.
    /// Preserve the seat height when sitting and the support ankle otherwise.
    pub fn set_shape(&mut self, shape: BodyShape) -> bool {
        if self.limb_locks.contains(&true) {return false;}
        let prev = self.shape;
        let base = if shape == BodyShape::MALE {
            BodyBase::Male
        } else if shape == BodyShape::FEMALE {
            BodyBase::Female
        } else {
            self.base
        };
        if !shape.valid() || (prev == shape && self.base == base) {
            return false;
        }
        if prev == shape {
            self.base = base;
            return true;
        }
        let old = self.clone();
        let spine = shape.spine() / prev.spine();
        let leg = shape.leg() / prev.leg();
        let anchor = match self.pose {
            Pose::Sit | Pose::Recline => self[Pelvis],
            _ => Vec3::Y * self[AnkleR].y.min(self[AnkleL].y),
        };
        self[Pelvis] = old[Pelvis] + Vec3::Y * ((old[Pelvis].y - anchor.y) * (leg - 1.));
        for k in [Chest, Neck] {
            self[k] = self[Pelvis] + (old[k] - old[Pelvis]) * spine;
        }
        self[Head] = self[Neck]
            + (old[Head] - old[Neck]) * (1. + 0.116 / 0.159 * (shape.head() - 1.))
                / (1. + 0.116 / 0.159 * (prev.head() - 1.));
        let shoulder_mid = (old[ShoulderR] + old[ShoulderL]) * 0.5;
        let top = self[Pelvis] + (shoulder_mid - old[Pelvis]) * spine;
        for [shoulder, elbow, wrist, hand] in ARMS {
            self[shoulder] =
                top + (old[shoulder] - shoulder_mid) * (shape.shoulders / prev.shoulders);
            let shift = if matches!(
                self.gesture,
                Gesture3::Cup | Gesture3::Read | Gesture3::Fold | Gesture3::Hips
            ) {
                top - shoulder_mid
            } else {
                self[shoulder] - old[shoulder]
            };
            (self[elbow], self[wrist]) = solve(
                self[shoulder],
                old[wrist] + shift,
                old[elbow] + shift,
                UPPER_ARM,
                FOREARM,
            );
            self[hand] = self[wrist] + (old[hand] - old[wrist]);
        }
        for [hip, knee, ankle, toe] in LEGS {
            self[hip] = self[Pelvis] + (old[hip] - old[Pelvis]) * (shape.hips / prev.hips);
            self[knee] = self[hip] + (old[knee] - old[hip]) * leg;
            self[ankle] = self[hip] + (old[ankle] - old[hip]) * leg;
            if self.pose == Pose::Sit && (old[ankle].y - 0.078).abs() < 0.001 {
                let target = self[ankle].with_y(0.078);
                (self[knee], self[ankle]) = solve(
                    self[hip],
                    target,
                    self[knee],
                    THIGH * shape.leg(),
                    SHIN * shape.leg(),
                );
            }
            self[toe] = self[ankle] + (old[toe] - old[ankle]);
        }
        self.shape = shape;
        self.base = base;
        if !self.valid() {
            *self = old;
            return false;
        }
        true
    }
    pub fn set_pose(&mut self, pose: Pose, gesture: Gesture3) {
        if self.limb_locks.contains(&true) {return;}
        use Pose::*;
        // Pose coordinates are authored for the original unscaled skeleton.
        let shape = std::mem::replace(&mut self.shape, BodyShape::REST);
        self.pose = pose;
        self.gaze = 0.;
        // pelvis centre, sagittal tilt, lateral tilt, pelvic cant, right/left ankle
        let (center, tilt, lean, cant, ankles): (Vec3, f32, f32, f32, [Vec3; 2]) = match pose {
            Stand => (
                vec3(0., 0.934, 0.),
                1.,
                0.,
                0.,
                [vec3(-0.151, 0.078, 0.034), vec3(0.139, 0.078, -0.045)],
            ),
            Balance => (
                vec3(0.055, 0.915, -0.005),
                -3.,
                7.,
                8.,
                [vec3(-0.181, 0.078, 0.142), vec3(0.099, 0.078, -0.037)],
            ),
            Sit => (
                vec3(0., 0.53, 0.),
                9.,
                0.,
                0.,
                [vec3(-0.172, 0.078, 0.503), vec3(0.149, 0.078, 0.38)],
            ),
            Kneel => (
                vec3(0., 0.459, 0.),
                10.,
                0.,
                -2.,
                [vec3(-0.157, 0.078, 0.406), vec3(0.109, 0.091, -0.576)],
            ),
            Squat => (
                vec3(0., 0.297, -0.121),
                36.,
                0.,
                0.,
                [vec3(-0.201, 0.078, 0.132), vec3(0.223, 0.078, 0.135)],
            ),
            Walk => (
                vec3(0., 0.876, 0.),
                6.,
                -3.,
                -1.,
                [vec3(-0.114, 0.078, 0.314), vec3(0.101, 0.119, -0.305)],
            ),
            Run => (
                vec3(0., 0.851, 0.),
                24.,
                -2.,
                -4.,
                [vec3(-0.099, 0.316, 0.391), vec3(0.121, 0.184, -0.504)],
            ),
            Leap => (
                vec3(0., 1.145, 0.),
                8.,
                8.,
                -4.,
                [vec3(-0.21, 0.736, 0.391), vec3(0.231, 0.586, -0.58)],
            ),
            Lean => (
                vec3(0., 0.898, -0.156),
                46.,
                0.,
                0.,
                [vec3(-0.169, 0.078, 0.055), vec3(0.157, 0.078, -0.183)],
            ),
            Recline => (
                vec3(0., 0.119, 0.),
                -90.,
                0.,
                0.,
                [vec3(-0.153, 0.059, 0.847), vec3(0.153, 0.059, 0.848)],
            ),
            Lunge => (
                vec3(0., 0.619, -0.101),
                16.,
                -3.,
                0.,
                [vec3(-0.197, 0.078, 0.425), vec3(0.201, 0.138, -0.779)],
            ),
            DrawCut => (
                vec3(-0.043, 0.599, -0.028),
                27.,
                13.,
                -4.,
                [vec3(-0.324, 0.078, 0.444), vec3(0.503, 0.097, -0.501)],
            ),
            Stretch => (
                vec3(0.058, 0.895, 0.),
                0.,
                33.,
                -6.,
                [vec3(-0.206, 0.078, 0.051), vec3(0.31, 0.078, -0.042)],
            ),
        };
        let q = Quat::from_rotation_z(lean.to_radians()) * Quat::from_rotation_x(tilt.to_radians());
        // Shoulder girdle and pelvis rotate in opposition in the draw.
        let (q, hip_yaw) = if pose == DrawCut {
            self.gaze = -46.;
            (q * Quat::from_rotation_y(25_f32.to_radians()), -11_f32)
        } else {
            (q, 0.)
        };
        let hips =
            Quat::from_rotation_y(hip_yaw.to_radians()) * Quat::from_rotation_z(cant.to_radians());
        self[Pelvis] = center;
        self[Chest] = center + q * vec3(0., 0.343, 0.);
        self[Neck] = center + q * vec3(0., 0.564, -0.008);
        let look = if pose == Recline {
            q
        } else {
            Quat::from_rotation_x((tilt * 0.49 + 6.).to_radians())
        };
        self[Head] = self[Neck] + look * vec3(0., 0.159, 0.009);
        for (i, &s) in [-1., 1.].iter().enumerate() {
            self[ARMS[i][0]] = center + q * vec3(s * 0.186, 0.49, -0.008);
            let [hip, knee, ankle, toe] = LEGS[i];
            self[hip] = center + hips * vec3(s * 0.097, 0., 0.);
            let mut pole = vec3(s * 0.188, 0.48, 1.);
            if pose == Kneel && i == 1 {
                pole = vec3(0.113, 0., -0.128)
            }
            if pose == DrawCut {
                pole = if i == 0 {
                    vec3(-0.46, 0.28, 1.)
                } else {
                    vec3(0.81, 0.23, 0.1)
                };
            }
            if pose == Squat {
                pole.x = s * 0.49
            }
            if pose == Recline {
                pole = vec3(s * 0.149, 1., 0.406)
            }
            let (m, e) = solve(self[hip], ankles[i], pole, THIGH, SHIN);
            self[knee] = m;
            self[ankle] = e;
            let toe_axis = match pose {
                Recline => vec3(s * 0.28, 1., 0.102),
                Kneel if i == 1 => vec3(0., -0.319, -1.),
                Leap => vec3(s * 0.121, -1., 0.242),
                DrawCut if i == 1 => vec3(0.161, -(e.y - 0.032), 0.077),
                DrawCut => vec3(-0.061, -(e.y - 0.032), 0.154),
                Run if i == 1 => vec3(s * 0.03, -1., 0.36),
                _ => vec3(s * 0.047, -(e.y - 0.032), 0.164),
            };
            self[toe] = e + toe_axis.normalize() * FOOT;
        }
        let keep=self.reach.filter(|_|gesture==Gesture3::Point);
        self.set_gesture(gesture);
        self.set_shape(shape);
        if let Some(grip)=keep {self.set_reach(grip);}
    }
    pub fn set_gesture(&mut self, gesture: Gesture3) {
        if self.limb_locks[..2].contains(&true) {return;}
        use Gesture3::*;
        self.peace = [None; 2];
        let axis = self.axes();
        self.gesture=gesture;
        self.reach=None;
        for (i, &s) in [-1., 1.].iter().enumerate() {
            let [shoulder, elbow, wrist, palm] = ARMS[i];
            let q = |x: f32, y: f32, z: f32| vec3(x * s, y, z);
            // Wrist target relative to the shoulder line, elbow pole, palm axis
            let (target, pole, direction) = match gesture {
                Cup => (
                    q(0.084, -0.242, 0.287),
                    q(0.252, -0.525, -0.07),
                    q(-0.267, 0.17, 1.),
                ),
                Read => (
                    q(0.096, -0.261, 0.348),
                    q(0.25, -0.51, 0.),
                    q(-0.21, 0.29, 1.),
                ),
                Raise => (
                    q(0.321, 0.535, 0.026),
                    q(0.45, 0.37, -0.17),
                    q(-0.035, 1., 0.02),
                ),
                Hips => (
                    q(0.177 + (self.build - 1.) * 0.105, -0.295, 0.052),
                    q(0.511, -0.207, -0.064),
                    q(0.21, -1., 0.44),
                ),
                Fold => (
                    // Stack the forearms across the chest. The lower palm
                    // tucks under the opposite elbow, the upper rests on
                    // the other arm. Leave room for both sleeves.
                    q(
                        -0.072,
                        -0.162 + s * 0.063,
                        0.226 + s * 0.016 + (self.build - 1.) * 0.095,
                    ),
                    q(0.348, -0.386 + s * 0.032, 0.294),
                    q(-1., -0.12, if s < 0. { -0.45 } else { -0.53 }),
                ),
                Wave if i == 0 => (
                    q(0.457, 0.147, 0.123),
                    q(0.529, -0.239, 0.),
                    q(0.34, 1., 0.),
                ),
                WaveLeft if i == 1 => (
                    q(0.457, 0.147, 0.123),
                    q(0.529, -0.239, 0.),
                    q(0.34, 1., 0.),
                ),
                Point if i == 0 => (
                    q(0.162, 0.023, 0.558),
                    q(0.34, -0.226, 0.286),
                    q(-0.07, 0.08, 1.),
                ),
                Umbrella if i == 0 => (
                    q(0.143, -0.153, 0.291),
                    q(0.293, -0.532, 0.),
                    q(0.04, 0.308, 1.),
                ),
                DrawCut if i == 0 => (
                    vec3(-0.546, 0.081, 0.405),
                    vec3(-0.71, -0.157, 0.068),
                    vec3(-0.056, 0.152, 1.),
                ),
                DrawCut => (
                    vec3(0.262, -0.398, 0.027),
                    vec3(0.478, -0.196, -0.342),
                    vec3(-0.165, -0.94, 0.35),
                ),
                Strike if i == 0 => (
                    q(0.042, 0.145, 0.532),
                    q(0.37, 0.023, 0.25),
                    q(0.01, 0.17, 1.),
                ),
                Counter if i == 1 => (
                    q(0.071, 0.014, 0.553),
                    q(0.421, -0.214, 0.195),
                    q(0.05, -0.012, 1.),
                ),
                Strike | Counter => (
                    q(0.141, 0.047, 0.19),
                    q(0.358, -0.32, 0.111),
                    q(-0.26, 0.91, 0.293),
                ),
                Open => (q(0.745, -0.006, 0.), q(0.538, -0.17, -0.299), q(1., 0., 0.)),
                _ => match self.pose {
                    Pose::Sit => (
                        q(0.161, -0.386, 0.282),
                        q(0.262, -0.55, -0.17),
                        q(-0.399, -0.241, 1.),
                    ),
                    Pose::Kneel | Pose::Squat => (
                        q(0.252, -0.31, 0.4),
                        q(0.349, -0.529, 0.08),
                        q(-0.15, -0.49, 1.),
                    ),
                    Pose::Walk => (
                        q(0.234, -0.509, 0.208 * s),
                        q(0.299, -0.299, -0.251),
                        q(0., -1., 0.208 * s),
                    ),
                    Pose::Run | Pose::Leap if i == 0 => (
                        q(0.266, -0.313, -0.137),
                        q(0.33, -0.182, -0.32),
                        q(0., -0.568, 1.),
                    ),
                    Pose::Run | Pose::Leap => (
                        q(0.104, 0.006, 0.436),
                        q(0.292, -0.27, 0.279),
                        q(-0.42, 0.71, 0.59),
                    ),
                    Pose::Stretch if i == 1 => {
                        (q(0.179, 0.53, 0.038), q(0.42, 0.47, -0.148), q(-1., 1., 0.))
                    }
                    Pose::Recline => (
                        q(0.342, -0.524, -0.042),
                        q(0.34, -0.31, -0.051),
                        q(0.12, -1., 0.),
                    ),
                    _ => (
                        q(0.277, -0.541, 0.052),
                        q(0.315, -0.395, -0.276),
                        q(0.019, -1., 0.159),
                    ),
                },
            };
            let top = (self[ShoulderL] + self[ShoulderR]) * 0.5;
            let spread = match gesture {
                Cup | Fold | Read | Hips => Vec3::ZERO,
                _ => Vec3::X * (s * 0.186 * (self.shape.shoulders - 1.)),
            };
            let (mid, end) = solve(
                self[shoulder],
                top + axis * (target + spread),
                top + axis * (pole + spread),
                UPPER_ARM,
                FOREARM,
            );
            self[elbow] = mid;
            self[wrist] = end;
            self[palm] = end + axis * direction.normalize() * HAND;
        }
    }
    pub(super) fn axes(&self) -> Quat {
        let up = (self[Neck] - self[Pelvis])
            .try_normalize()
            .unwrap_or(Vec3::Y);
        let forward = (self[ShoulderL] - self[ShoulderR])
            .cross(up)
            .try_normalize()
            .unwrap_or_else(|| up.any_orthonormal_vector());
        Quat::from_mat3(&glam::Mat3::from_cols(up.cross(forward), up, forward))
    }
    /// Move one control to a local point. Moving the central spine transports
    /// its children. Wrists, palms and ankles are IK handles, elbows and knees can
    /// be positioned directly while the attached extremity follows.
    pub fn move_joint(&mut self, j: Joint, target: Vec3) -> bool {
        if self.joint_locked(j) || !finite(target, 5.) || self[j].distance_squared(target) < 1e-10 {
            return false;
        }
        let old = self.clone();
        let index = j as usize;
        let unit = |base: Vec3, v: Vec3| (v - base).try_normalize().unwrap_or(Vec3::Y);
        if index < 4 {
            let v = if j == Pelvis {
                target
            } else {
                let anchor = self.joints[index - 1];
                anchor + unit(anchor, target) * self[j].distance(anchor)
            };
            let shift = v - self[j];
            for k in Joint::ALL {
                if j == Pelvis
                    || (index..4).contains(&(k as usize))
                    || (j == Chest && (4..12).contains(&(k as usize)))
                {
                    self[k] += shift;
                }
            }
        } else {
            let leg = index >= 12;
            let [anchor, bend, end, tip] = if leg {
                LEGS[(index - 12) / 4]
            } else {
                ARMS[(index - 4) / 4]
            };
            // The model and manually adjusted rigs can have non-preset lengths.
            let (a,b,t)=(self[anchor].distance(self[bend]), self[bend].distance(self[end]),
                         self[end].distance(self[tip]));
            if a.min(b) <= 0.006 {
                return false;
            }
            let root = self[anchor];
            if j == anchor {
                let socket = if leg { self[Pelvis] } else { self[Chest] };
                self[anchor] = socket + unit(socket, target) * socket.distance(root);
                let delta = self[anchor] - root;
                for k in [bend, end, tip] {
                    self[k] += delta;
                }
            } else if j == bend {
                self[bend] = root + unit(root, target) * a;
                let delta = self[bend] - old[bend];
                self[end] += delta;
                self[tip] += delta;
            } else if j == end || !leg {
                // The palm is a second grab point on the wrist chain. Moving
                // it should not be limited to one hand length around the wrist.
                let target = target - (old[j] - old[end]);
                // Transport the existing bend plane with the handle direction.
                // Direct projection of the old elbow can reverse its pole
                // after even a small drag near full extension.
                let from = unit(root, self[end]);
                let to = (target - root).try_normalize().unwrap_or(from);
                let rotation = Quat::from_rotation_arc(from, to);
                let reach = target.distance(root).max(0.00001);
                let mut pole = root + rotation * (self[bend] - root);
                if !leg {
                    // On a deep fold the elbow hangs below and to the outside
                    // of the rib cage. Keep the transported pole near extension.
                    let side = if anchor == ShoulderL { 1. } else { -1. };
                    let down = self.axes() * vec3(0.46 * side, -1., -0.15);
                    let bias = (1. - reach / (a + b)).clamp(0., 0.65);
                    pole += down * a * bias;
                }
                let (m, e) = solve(root, root + to * reach, pole, a, b);
                self[bend] = m;
                self[end] = e;
                if !leg && j == end {
                    let aligned = Quat::from_rotation_arc(unit(old[bend], old[end]), unit(m, e));
                    self[tip] = e + aligned * (old[tip] - old[end]);
                    let side=(index-4)/4;
                    self.peace[side]=old.peace[side].map(|n|(aligned*n).normalize_or_zero());
                } else {
                    self[tip] += e - old[end];
                }
            } else {
                self[tip] = self[end] + unit(self[end], target) * t;
            }
        }
        if !self.valid() || !self.respects_limb_locks(&old) {
            *self = old;
            return false;
        }
        *self != old
    }
}
