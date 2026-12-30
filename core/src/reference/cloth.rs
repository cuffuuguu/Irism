//! Fitted cloth in rig-local metres. Only the pattern parameters are stored.
//! A static pose always starts from the same cut, independent of frame rate.
use super::*;
mod body;
mod refine;
mod surface;
mod tailor;
mod wardrobe;
mod xpbd;
pub use wardrobe::{Bottom, GarmentCut};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Part {
    Bodice,
    Sleeve(usize),
    Trouser(usize),
    Skirt,
    Cape,
}
#[derive(Clone, Copy)]
struct Node {
    rest: Vec3,
    p: Vec3,
    pinned: bool,
    part: Part,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GarmentKind {
    #[default]
    Off,
    ShortSleeve,
    LongSleeve,
    Skirt,
    ShortDress,
    LongDress,
    Cape,
    Trousers,
}
impl GarmentKind {
    pub const ALL: [Self; 8] = [
        Self::Off,
        Self::ShortSleeve,
        Self::LongSleeve,
        Self::Skirt,
        Self::ShortDress,
        Self::LongDress,
        Self::Cape,
        Self::Trousers,
    ];
    pub fn name(self, l: Lang) -> &'static str {
        match self {
            Self::Off => l.text("無衣物", "なし", "Off"),
            Self::ShortSleeve => l.text("T 恤", "Tシャツ", "T-shirt"),
            Self::LongSleeve => l.text("襯衫", "シャツ", "Shirt"),
            Self::Trousers => l.text("褲子", "パンツ", "Trousers"),
            Self::Skirt => l.text("裙子", "スカート", "Skirt"),
            Self::ShortDress => l.text("短袖洋裝", "半袖ワンピース", "Short-sleeve dress"),
            Self::LongDress => l.text("長袖洋裝", "長袖ワンピース", "Long-sleeve dress"),
            Self::Cape => l.text("披風", "マント", "Cape"),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "StoredGarment")]
pub struct Garment {
    pub kind: GarmentKind,
    pub bottom: Bottom,
    pub pleats: u8,
    pub cut: GarmentCut,
    /// Ease, hem length and bending stiffness in [0,1].
    pub looseness: f32,
    pub length: f32,
    pub stiffness: f32,
    /// Fabric gauge, independent of sizing and bending stiffness.
    pub thickness: f32,
    /// Signed crosswind in the figure's local right direction.
    pub wind: f32,
}
// Projects and v1 presets share this read-only compatibility representation.
// The retired flag is type-checked but never stored in an editable scene.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredGarment {
    kind: GarmentKind,
    #[serde(default)]
    bottom: Bottom,
    #[serde(default)]
    pleats: u8,
    #[serde(default, rename = "sailor")]
    _legacy_collar: bool,
    #[serde(default)]
    cut: GarmentCut,
    looseness: f32,
    length: f32,
    stiffness: f32,
    #[serde(default = "default_thickness")]
    thickness: f32,
    wind: f32,
}
impl From<StoredGarment> for Garment {
    fn from(g: StoredGarment) -> Self {
        Self {
            kind: g.kind,
            bottom: g.bottom,
            pleats: g.pleats,
            cut: g.cut,
            looseness: g.looseness,
            length: g.length,
            stiffness: g.stiffness,
            thickness: g.thickness,
            wind: g.wind,
        }
    }
}
fn default_thickness() -> f32 {
    0.2
}
impl Default for Garment {
    fn default() -> Self {
        Self {
            kind: GarmentKind::Off,
            bottom: Bottom::Off,
            pleats: 0,
            cut: GarmentCut::default(),
            looseness: 0.45,
            length: 0.55,
            stiffness: 0.4,
            thickness: default_thickness(),
            wind: 0.,
        }
    }
}
impl Garment {
    pub const fn valid_pleats(count: u8) -> bool {
        matches!(count, 0 | 8..=24)
    }
    pub(super) fn valid(self) -> bool {
        [self.looseness, self.length, self.stiffness, self.thickness]
            .into_iter()
            .all(|v| (0.0..=1.).contains(&v))
            && self.wind.abs() <= 1.
            && self.cut.valid()
            && Self::valid_pleats(self.pleats)
            && (self.bottom == Bottom::Off
                || matches!(
                    self.kind,
                    GarmentKind::ShortSleeve | GarmentKind::LongSleeve
                ))
    }
}

// Cache the indexed lattice, never world-space triangles. Camera, lighting,
// placement, scale and yaw edits reuse it, including on different render threads.
pub(super) struct Panels {
    pub normals: Vec<Vec3>,
    pub faces: Vec<[usize; 3]>,
    pub points: Vec<Vec3>,
    pub trim: Vec<[bool; 3]>,
    pub lower: Vec<bool>,
    pub neckline: Vec<usize>,
    pub centreline: Vec<usize>,
}
pub(super) fn panels(f: &Figure, detail: bool, props: &[Prop]) -> Arc<Panels> {
    use std::sync::{LazyLock, Mutex};
    type Cache = Vec<(Figure, bool, Option<body::Seat>, Arc<Panels>)>;
    let seat = body::Seat::nearest(f, props);
    static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(|| Mutex::new(Vec::new()));
    let mut key = f.clone();
    key.position = Vec3::ZERO;
    key.scale = 1.;
    key.yaw = 0.;
    key.gaze = 0.;
    key.face = FaceShape::default();
    key.simple_face = false;
    {
        let mut cache = CACHE.lock().unwrap_or_else(|err| err.into_inner());
        if let Some(i) = cache
            .iter()
            .position(|(k, d, s, _)| *k == key && *d == detail && *s == seat)
        {
            let hit = cache.remove(i);
            let result = hit.3.clone();
            cache.push(hit);
            return result;
        }
    }
    let result = Arc::new(tailor::make(&key, detail, seat));
    let mut cache = CACHE.lock().unwrap_or_else(|err| err.into_inner());
    if cache.len() >= 12 {
        cache.remove(0);
    }
    cache.push((key, detail, seat, result.clone()));
    result
}
