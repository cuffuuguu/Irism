//! Offline mannequin reference. Scene descriptions select authored poses,
//! parametric geometry and a light rig. No textures, model weights or network.
use super::*;
use glam::Quat;
pub use glam::{Vec3, vec3};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
mod asset;
mod learned;
pub use learned::*;
mod actor_prompts;
pub use actor_prompts::{actor_prompts,pose_targets,actor_revisions};
pub mod atlas;
mod cloth;
mod face;
pub mod light_fit;
pub use asset::*;
pub use cloth::{Bottom, Garment, GarmentCut, GarmentKind};
pub use face::FaceShape;
pub const MAX_SCENE_TRIANGLES: usize = 98_304;
mod layer;
mod mesh;
mod parser;
mod pose;
mod photo;
pub use photo::{PhotoPose,pose_photo};
mod sign;
pub use sign::HandSign;
mod render;
pub use layer::*;
use mesh::*;
pub use parser::*;
pub use pose::*;
pub use render::*;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Camera {
    pub focus: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub fov: f32,
    pub roll: f32,
}
impl Default for Camera {
    fn default() -> Self {
        Self {
            focus: vec3(0., 0.91, 0.),
            yaw: 22.,
            pitch: 8.,
            distance: 3.15,
            fov: 39.,
            roll: 0.,
        }
    }
}
impl Camera {
    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.yaw = (self.yaw + dx).rem_euclid(360.);
        self.pitch = (self.pitch + dy).clamp(-80., 88.);
    }
    pub fn pan(&mut self, x: f32, y: f32) {
        let (right, up, _) = self.basis();
        self.focus = (self.focus + right * x + up * y).clamp(Vec3::splat(-20.), Vec3::splat(20.))
    }
    pub fn zoom(&mut self, factor: f32) {
        self.distance = (self.distance * factor).clamp(0.32, 45.)
    }
    pub fn eye(self) -> Vec3 {
        self.focus - self.basis().2 * self.distance
    }
    pub(crate) fn basis(self) -> (Vec3, Vec3, Vec3) {
        let (s, c) = self.yaw.to_radians().sin_cos();
        let (p, q) = self.pitch.to_radians().sin_cos();
        let forward = vec3(-s * q, -p, -c * q);
        let right = vec3(c, 0., -s);
        let up = right.cross(forward);
        let (a, b) = self.roll.to_radians().sin_cos();
        (right * b + up * a, up * b - right * a, forward)
    }
    pub fn valid(&self) -> bool {
        finite(self.focus, 24.)
            && self.yaw.abs() <= 3600.
            && (-85.0..=89.).contains(&self.pitch)
            && (0.25..=50.).contains(&self.distance)
            && (12.0..=105.).contains(&self.fov)
            && self.roll.abs() <= 360.
    }
}
fn finite(v: Vec3, limit: f32) -> bool {
    v.is_finite() && v.abs().max_element() <= limit
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Environment {
    #[default]
    Studio,
    Sun,
    Sunset,
    Night,
    Overcast,
    Forest,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Light {
    pub position: Vec3,
    pub aim: Vec3,
    pub power: f32,
    pub ambient: f32,
    pub warmth: f32,
    pub cone: f32,
}
impl Default for Light {
    fn default() -> Self {
        Self {
            position: vec3(-1.4, 2.7, 1.85),
            aim: vec3(0., 0.9, 0.),
            power: 1.08,
            ambient: 0.24,
            warmth: 0.15,
            cone: 76.,
        }
    }
}
impl Light {
    pub fn valid(self) -> bool {
        finite(self.position, 24.)
            && finite(self.aim, 24.)
            && (0.0..=8.).contains(&self.power)
            && (0.0..=2.).contains(&self.ambient)
            && self.warmth.abs() <= 1.
            && (8.0..=120.).contains(&self.cone)
    }
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Locks {
    pub pose: bool,
    pub objects: bool,
    pub camera: bool,
    pub light: bool,
}
impl Locks {
    pub fn all(locked: bool) -> Self {
        Self {
            pose: locked,
            objects: locked,
            camera: locked,
            light: locked,
        }
    }
    pub fn locked(&self) -> bool {
        self.pose && self.objects && self.camera && self.light
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PropKind {
    Box,
    Sphere,
    Cylinder,
    Plane,
    Wall,
    Bench,
    Chair,
    Table,
    Shelter,
    Window,
    Steps,
    Platform,
    Umbrella,
    Book,
    Cup,
}
impl PropKind {
    pub const ALL: [Self; 15] = [
        Self::Box,
        Self::Sphere,
        Self::Cylinder,
        Self::Plane,
        Self::Wall,
        Self::Bench,
        Self::Chair,
        Self::Table,
        Self::Shelter,
        Self::Window,
        Self::Steps,
        Self::Platform,
        Self::Umbrella,
        Self::Book,
        Self::Cup,
    ];
    pub fn name(self, l: Lang) -> &'static str {
        use PropKind::*;
        match self {
            Box => l.text("方塊", "立方体", "Box"),
            Sphere => l.text("球體", "球体", "Sphere"),
            Cylinder => l.text("圓柱", "円柱", "Cylinder"),
            Plane => l.text("平面", "平面", "Plane"),
            Wall => l.text("牆", "壁", "Wall"),
            Bench => l.text("長椅", "ベンチ", "Bench"),
            Chair => l.text("椅子", "椅子", "Chair"),
            Table => l.text("桌子", "テーブル", "Table"),
            Shelter => l.text("候車亭", "バス停", "Bus shelter"),
            Window => l.text("窗", "窓", "Window"),
            Steps => l.text("階梯", "階段", "Stairs"),
            Platform => l.text("平台", "台", "Platform"),
            Umbrella => l.text("傘", "傘", "Umbrella"),
            Book => l.text("書", "本", "Book"),
            Cup => l.text("杯子", "カップ", "Cup"),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Prop {
    pub kind: PropKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<Arc<MeshAsset>>,
    pub position: Vec3,
    pub scale: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
    pub tint: Rgb,
}
impl Prop {
    pub fn name(&self, l: Lang) -> String {
        if self.asset.is_some() {
            format!(
                "{} · {}",
                self.kind.name(l),
                l.text("已匯入", "読込済み", "Imported")
            )
        } else {
            self.kind.name(l).into()
        }
    }
    pub fn new(kind: PropKind, position: Vec3) -> Self {
        Self {
            kind,
            asset: None,
            position,
            scale: Vec3::ONE,
            yaw: 0.,
            pitch: 0.,
            roll: 0.,
            tint: match kind {
                PropKind::Shelter | PropKind::Platform | PropKind::Wall => [102, 120, 140],
                PropKind::Chair | PropKind::Table | PropKind::Bench => [164, 125, 92],
                PropKind::Cup | PropKind::Umbrella => [211, 112, 68],
                _ => [158, 172, 185],
            },
        }
    }
    fn valid(&self) -> bool {
        finite(self.position, 40.)
            && self.asset.as_ref().is_none_or(|m| m.valid())
            && finite(self.scale, 16.)
            && self.scale.min_element() > 0.01
            && self.yaw.abs() <= 3600.
            && self.pitch.abs() <= 3600.
            && self.roll.abs() <= 3600.
    }
    pub fn handle(&self) -> Vec3 {
        use PropKind::*;
        let y = match self.kind {
            Chair | Bench => 0.425,
            Plane => 0.,
            Table => 0.744,
            Shelter => 2.23,
            Cup | Book => 0.,
            Wall | Window => 1.27,
            _ => 0.28,
        };
        let rotation = Quat::from_rotation_y(self.yaw.to_radians())
            * Quat::from_rotation_x(self.pitch.to_radians())
            * Quat::from_rotation_z(self.roll.to_radians());
        self.position + rotation * (Vec3::Y * y * self.scale.y)
    }
    pub fn handheld(f: &Figure) -> Option<Self> {
        use Joint::*;
        if let Some(grip)=f.reach {return Some(grip.guide(f));}
        let center = (f[HandL] + f[HandR]) * 0.5;
        let (kind, local) = match f.gesture {
            Gesture3::Cup => (PropKind::Cup, center - f.axes() * vec3(0., 0., 0.024)),
            Gesture3::Read => (PropKind::Book, center + f.axes() * vec3(0., 0.046, 0.)),
            Gesture3::Umbrella => (
                PropKind::Umbrella,
                f[HandR] + f.axes() * vec3(0.023, 0., 0.),
            ),
            _ => return None,
        };
        let mut p = Self::new(kind, f.world(local));
        p.scale = Vec3::splat(f.scale);
        p.yaw = f.yaw;
        if kind == PropKind::Book {
            p.pitch = 26.
        }
        Some(p)
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub description: String,
    /// Registration against the painted page after a crop or canvas resize.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registration: Option<Registration>,
    pub figures: Vec<Figure>,
    pub props: Vec<Prop>,
    pub camera: Camera,
    pub light: Light,
    pub locks: Locks,
    pub environment: Environment,
    #[serde(default)]
    pub directional: bool,
    pub rain: bool,
    pub grid: bool,
    /// Independent drawing guide, never a user asset. Older files open
    /// without a new surface appearing in their stored composition.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub seat_guides: bool,
    pub monochrome: bool,
    pub construction: bool,
    /// A view switch. Keep every prop and contact constraint in the saved scene.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub figures_only: bool,
}
impl Default for Scene {
    fn default() -> Self {
        Self {
            description: String::new(),
            registration: None,
            figures: vec![Figure::new(Pose::Stand, Gesture3::Relax)],
            props: vec![],
            camera: Camera::default(),
            light: Light::default(),
            locks: Locks::default(),
            environment: Environment::Studio,
            directional: false,
            rain: false,
            grid: true,
            seat_guides: true,
            monochrome: false,
            construction: false,
            figures_only:false,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SceneEdit {
    WalkTogether,
    Estimate(usize, JointSet, Pose),
    /// A camera-facing gesture also needs its saved palm normals.
    StudyPose(usize, JointSet, Pose, [Option<Vec3>;2],f32),
    Pose(usize, Pose),
    Arms(usize, Gesture3),
    Sign(usize, HandSign),
    LimbLocks(usize, [bool;4]),
    AdjustLimb(usize, usize, Vec3, Vec3),
    Reach(usize, ReachGrip),
    Joint(usize, Joint, Vec3),
    Figure(usize, Vec3, f32, f32),
    Gaze(usize, f32),
    Build(usize, f32),
    Body(usize, BodyShape),
    Bust(usize, f32),
    Style(usize, ModelStyle),
    SimpleFace(usize, bool),
    Face(usize, FaceShape),
    Garment(usize, Garment),
    AddFigure,
    RemoveFigure(usize),
    Prop(usize, Vec3, Vec3, f32),
    PropAngles(usize, f32, f32),
    Tint(usize, Rgb),
    AddProp(PropKind),
    RemoveProp(usize),
    RemoveAsset(usize),
    Rain(bool),
    Directional(bool),
    Camera(Camera),
    Light(Light),
    Environment(Environment),
    Locks(Locks),
    Grid(bool),
    SeatGuides(bool),
    Monochrome(bool),
    Construction(bool),
    FiguresOnly(bool),
}
impl Scene {
    pub fn valid(&self) -> bool {
        self.description.len() <= 4096
            && self.registration.is_none_or(Registration::valid)
            && self.figures.len() <= 6
            && self.props.len() <= 48
            && self.figures.iter().all(Figure::valid)
            && self.props.iter().all(Prop::valid)
            && self.mesh_triangles() <= MAX_SCENE_TRIANGLES
            && self.camera.valid()
            && self.light.valid()
    }
    pub fn mesh_triangles(&self) -> usize {
        self.props
            .iter()
            .filter_map(|p| p.asset.as_ref())
            .map(|m| m.triangle_count())
            .sum()
    }
    pub fn replace_asset(&mut self, index: usize, mesh: Arc<MeshAsset>) -> bool {
        if self.locks.objects || index >= self.props.len() || !mesh.valid() {
            return false;
        }
        let mut copy = self.clone();
        copy.props[index].asset = Some(mesh);
        if !copy.valid() || *self == copy {
            return false;
        }
        *self = copy;
        true
    }
    pub fn apply(&mut self, edit: SceneEdit) -> bool {
        let mut copy = self.clone();
        if !copy.modify(edit) {
            return false;
        }
        if !matches!(edit, SceneEdit::LimbLocks(..) | SceneEdit::RemoveFigure(_))
            && copy.figures.iter().zip(&self.figures).any(|(new,old)| !new.respects_limb_locks(old)) {
            return false;
        }
        if !self.locks.objects && !self.props.is_empty() {
            use SceneEdit::*;
            let moved = match edit {
                WalkTogether => 0..self.figures.len(),
                Estimate(i,..) | StudyPose(i,..) | Pose(i, _) | Arms(i, _) | Reach(i,_) | Figure(i, ..) | Joint(i, ..) | Body(i, _) | AdjustLimb(i,..) | Sign(i,_) => i..i+1,
                _ => 0..0,
            };
            for i in moved {
                let from = self::Prop::handheld(&self.figures[i]);
                let to = self::Prop::handheld(&copy.figures[i]);
                let index = from.as_ref().and_then(|origin| {
                    copy.props.iter().position(|p| {
                        p.kind == origin.kind
                            && p.position.distance_squared(origin.position) < 1e-8
                            && p.scale == origin.scale
                            && p.yaw == origin.yaw
                            && p.pitch == origin.pitch
                            && p.roll == origin.roll
                    })
                });
                // Follow an existing hand anchor only. Changing the gesture
                // must never create, replace or remove the artist's asset.
                if let (Some(idx), Some(mut p)) = (index, to)
                    && p.kind == copy.props[idx].kind
                {
                    p.tint = copy.props[idx].tint;
                    p.asset = copy.props[idx].asset.clone();
                    copy.props[idx] = p;
                }
            }
        }
        if !copy.valid() || *self == copy {
            return false;
        }
        *self = copy;
        true
    }
    fn modify(&mut self, edit: SceneEdit) -> bool {
        use SceneEdit::*;
        let allow = self.locks;
        match edit {
            LimbLocks(i,locks) if !allow.pose => return self.figures.get_mut(i).is_some_and(|f|f.set_limb_locks(locks)),
            AdjustLimb(i,j,delta,angles) if !allow.pose => return self.figures.get_mut(i).is_some_and(|f|f.adjust_limb(j,delta,angles)),
            Estimate(i,joints,pose)=>return self.apply_estimate(i,joints,pose),
            StudyPose(i,points,pose,normals,gaze) if !allow.pose => {
                if !self.apply_estimate(i,points,pose){return false;}
                self.figures[i].peace=normals;
                self.figures[i].gaze=gaze;
            }
            Sign(i, sign) if !allow.pose => {
                let Some(f) = self.figures.get_mut(i) else {return false;};
                return sign.apply(f,self.camera);
            }
            WalkTogether if !allow.pose => return arrange_walking_group(self),
            Pose(i, pose) if !allow.pose => {
                let Some(f) = self.figures.get_mut(i) else {
                    return false;
                };
                f.set_pose(pose, f.gesture)
            }
            Reach(i,grip) if !allow.pose=>{
                let Some(f)=self.figures.get_mut(i)else{return false;};
                f.set_reach(grip);
            }
            Arms(i, g) if !allow.pose => {
                let Some(f) = self.figures.get_mut(i) else {
                    return false;
                };
                f.set_gesture(g)
            }
            Joint(i, j, offset) if !allow.pose => {
                let Some(f) = self.figures.get_mut(i) else {
                    return false;
                };
                return f.move_joint(j, offset);
            }
            Figure(i, offset, yaw, scale) if !allow.pose => {
                let Some(f) = self.figures.get_mut(i) else {
                    return false;
                };
                f.position = offset;
                f.yaw = yaw;
                f.scale = scale
            }
            Gaze(i, angle) if !allow.pose && i < self.figures.len() => self.figures[i].gaze = angle,
            Build(i, width) if !allow.pose && i < self.figures.len() => {
                self.figures[i].build = width
            }
            Body(i, shape) if !allow.pose && i < self.figures.len() => {
                return self.figures[i].set_shape(shape);
            }
            Bust(i, amount)
                if !allow.pose
                    && i < self.figures.len()
                    && self.figures[i].base == BodyBase::Female =>
            {
                self.figures[i].bust = amount;
            }
            Style(i, style) if !allow.pose && i < self.figures.len() => {
                self.figures[i].style = style;
            }
            SimpleFace(i, simple) if !allow.pose && i < self.figures.len() => {
                self.figures[i].simple_face = simple;
            }
            SceneEdit::Face(i, shape) if !allow.pose && i < self.figures.len() => {
                self.figures[i].face = shape;
            }
            Garment(i, garment) if !allow.pose && i < self.figures.len() => {
                self.figures[i].garment = garment;
            }
            AddFigure if !allow.pose && self.figures.len() < 6 => {
                let mut f = pose::Figure::new(pose::Pose::Stand, Gesture3::Relax);
                let n = self.figures.len();
                f.position.x = if n == 0 {
                    0.
                } else {
                    n.div_ceil(2) as f32 * if n.is_multiple_of(2) { -0.64 } else { 0.64 }
                };
                self.figures.push(f)
            }
            RemoveFigure(i) if !allow.pose && i < self.figures.len() => {
                self.figures.remove(i);
            }
            Prop(i, position, scale, yaw) if !allow.objects => {
                let Some(p) = self.props.get_mut(i) else {
                    return false;
                };
                p.position = position;
                p.scale = scale;
                p.yaw = yaw
            }
            PropAngles(i, pitch, roll) if !allow.objects && i < self.props.len() => {
                self.props[i].pitch = pitch;
                self.props[i].roll = roll
            }
            Tint(i, rgb) if !allow.objects && i < self.props.len() => self.props[i].tint = rgb,
            Rain(rain) if !allow.light => self.rain = rain,
            Directional(enabled) if !allow.light => self.directional = enabled,
            AddProp(kind) if !allow.objects && self.props.len() < 48 => {
                self.figures_only=false;
                self.props.push(self::Prop::new(kind, vec3(0.63, 0., 0.)))
            }
            RemoveProp(i) if !allow.objects && i < self.props.len() => {
                self.props.remove(i);
            }
            RemoveAsset(i) if !allow.objects && i < self.props.len() => self.props[i].asset = None,
            Camera(c) if !allow.camera => self.camera = c,
            Light(l) if !allow.light => self.light = l,
            Environment(env) if !allow.light => self.environment = env,
            Locks(l) => self.locks = l,
            FiguresOnly(g) if !g || !self.figures.is_empty() => {
                self.figures_only = g;
                if g && !allow.objects {
                    self.grid = false;
                    self.seat_guides = false;
                }
            }
            Grid(g) if !allow.objects => self.grid = g,
            SeatGuides(g) if !allow.objects => self.seat_guides = g,
            Monochrome(g) if !allow.light => self.monochrome = g,
            Construction(g) if !allow.pose => self.construction = g,
            _ => return false,
        }
        true
    }
    pub fn joint_world(&self, i: usize, j: Joint) -> Option<Vec3> {
        let f = self.figures.get(i)?;
        Some(f.world(f.joint(j)))
    }
}
