//! Persistent document model. All raster channels use sparse, copy-on-write tiles.
//! Opacity is straight alpha. Pixel values are in the document RGB colour space.
use crate::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::{Deref, DerefMut},
    sync::Arc,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};
pub const SIDE: usize = 64;
pub const AREA: usize = SIDE * SIDE;
pub const BYTES: usize = AREA * 4;
/// Limits a single tile grid (including extremely narrow canvases).
pub const MAX_GRID_TILES: usize = 65_536;
/// Structural limit, independent of the lower, configurable working budget.
pub const MAX_TILES: usize = 1_048_576;
pub const MAX_LAYERS: usize = 2048;
pub const MAX_PAGES: usize = 256;
pub const MAX_PIXELS: usize = 96_000_000;
pub const MAX_DIM: usize = 300_000;
pub const MAX_DEPTH: usize = 16;
pub(crate) type Tile = Arc<Vec<u8>>;
pub type Rgba = [u8; 4];
pub type Rgb = [u8; 3];
pub(crate) fn shape_ok(w: usize, h: usize) -> bool {
    (1..=MAX_DIM).contains(&w)
        && (1..=MAX_DIM).contains(&h)
        && w * h <= MAX_PIXELS
        && w.div_ceil(SIDE) * h.div_ceil(SIDE) <= MAX_GRID_TILES
}
static NEXT: AtomicU64 = AtomicU64::new(0);
pub(crate) fn fresh_id() -> u128 {
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    (time << 48)
        | ((std::process::id() as u128) << 24)
        | (NEXT.fetch_add(1, Ordering::Relaxed) as u128 & 0xffffff)
}
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub(crate) struct Plane<const N: usize>(Arc<BTreeMap<u32, Tile>>);
#[cfg(feature = "clip-interop")]
pub(crate) struct WeakPlane<const N: usize>(std::sync::Weak<BTreeMap<u32, Tile>>);
#[cfg(feature = "clip-interop")]
impl<const N: usize> WeakPlane<N> {
    pub(crate) fn upgrade(&self) -> Option<Plane<N>> {
        self.0.upgrade().map(Plane)
    }
}
pub(crate) type Ink = Plane<4>;
impl Plane<4> {
    pub(crate) fn solid(w: usize, h: usize, rgba: Rgba) -> Self {
        let full = Arc::new(rgba.repeat(AREA));
        let cols = w.div_ceil(SIDE);
        let mut grid = Self::default();
        for ty in 0..h.div_ceil(SIDE) {
            for tx in 0..cols {
                let ww = (w - tx * SIDE).min(SIDE);
                let hh = (h - ty * SIDE).min(SIDE);
                let key = (ty * cols + tx) as u32;
                if ww == SIDE && hh == SIDE {
                    grid.insert(key, full.clone());
                    continue;
                }
                let tile = grid.edit(key, 0);
                for row in tile.as_chunks_mut::<{ SIDE * 4 }>().0.iter_mut().take(hh) {
                    row[..ww * 4].copy_from_slice(&full[..ww * 4])
                }
            }
        }
        grid
    }
}
pub(crate) type Matte = Plane<1>;
impl<const N: usize> Deref for Plane<N> {
    type Target = BTreeMap<u32, Tile>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl<const N: usize> DerefMut for Plane<N> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        Arc::make_mut(&mut self.0)
    }
}
#[inline]
pub(crate) fn at(cols: usize, x: usize, y: usize) -> (u32, usize) {
    (
        ((y / SIDE) * cols + x / SIDE) as u32,
        y % SIDE * SIDE + x % SIDE,
    )
}
impl<const N: usize> Plane<N> {
    #[cfg(feature = "clip-interop")]
    pub(crate) fn downgrade(&self) -> WeakPlane<N> {
        WeakPlane(Arc::downgrade(&self.0))
    }
    pub(crate) fn read(&self, cols: usize, x: usize, y: usize, default: u8) -> [u8; N] {
        let (k, j) = at(cols, x, y);
        self.get(&k)
            .map_or([default; N], |t| t[j * N..(j + 1) * N].try_into().unwrap())
    }
    pub(crate) fn edit(&mut self, key: u32, default: u8) -> &mut [u8] {
        Arc::make_mut(
            self.entry(key)
                .or_insert_with(|| Arc::new(vec![default; AREA * N])),
        )
        .as_mut_slice()
    }
    pub(crate) fn set(&mut self, cols: usize, x: usize, y: usize, c: [u8; N], default: u8) {
        let (k, j) = at(cols, x, y);
        if c == [default; N] && !self.contains_key(&k) {
            return;
        }
        self.edit(k, default)[j * N..(j + 1) * N].copy_from_slice(&c)
    }
    pub(crate) fn compact(&mut self, k: u32, default: u8) {
        if self
            .get(&k)
            .is_some_and(|v| v.iter().all(|&b| b == default))
        {
            self.remove(&k);
        }
    }
    pub(crate) fn from_bytes(w: usize, h: usize, pixels: &[u8], default: u8) -> Self {
        debug_assert_eq!(pixels.len(), w * h * N);
        let mut out = Self::default();
        let cols = w.div_ceil(SIDE);
        for ty in 0..h.div_ceil(SIDE) {
            for tx in 0..cols {
                let key = (ty * cols + tx) as u32;
                let width = (w - tx * SIDE).min(SIDE) * N;
                for row in 0..(h - ty * SIDE).min(SIDE) {
                    let pos = ((ty * SIDE + row) * w + tx * SIDE) * N;
                    let src = &pixels[pos..pos + width];
                    if src.iter().any(|&b| b != default) {
                        let d = row * SIDE * N;
                        out.edit(key, default)[d..d + width].copy_from_slice(src);
                    }
                }
            }
        }
        out
    }
    pub(crate) fn bytes(&self, w: usize, h: usize, default: u8) -> Vec<u8> {
        let mut out = vec![default; w * h * N];
        let cols = w.div_ceil(SIDE);
        for (&k, t) in self.iter() {
            let x = k as usize % cols * SIDE;
            let y = k as usize / cols * SIDE;
            let width = (w - x).min(SIDE) * N;
            for row in 0..(h - y).min(SIDE) {
                let pos = ((y + row) * w + x) * N;
                let s = row * SIDE * N;
                out[pos..pos + width].copy_from_slice(&t[s..s + width]);
            }
        }
        out
    }
    pub(crate) fn diff(&self, other: &Self, keys: &mut BTreeSet<u32>) -> usize {
        if Arc::ptr_eq(&self.0, &other.0) {
            return 0;
        }
        let mut n = 0;
        for (&k, t) in self.iter() {
            if !other.get(&k).is_some_and(|a| Arc::ptr_eq(a, t)) {
                keys.insert(k);
                n += 1;
            }
        }
        for &k in other.keys() {
            if !self.contains_key(&k) {
                keys.insert(k);
                n += 1;
            }
        }
        n
    }
}
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum Blend {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    SoftLight,
    HardLight,
    ColorDodge,
    ColorBurn,
    Add,
    Subtract,
    Difference,
    Exclusion,
    LinearBurn,
    Hue,
    Saturation,
    Color,
    Luminosity,
    HardMix,
    VividLight,
    LinearLight,
    PinLight,
    LighterColor,
    DarkerColor,
    Divide,
    GlowDodge,
    AddGlow,
}
impl Blend {
    // Command IDs and user key bindings rely on the original indices.
    pub const ALL: [Self; 28] = [
        Self::Normal,
        Self::Multiply,
        Self::Screen,
        Self::Overlay,
        Self::Darken,
        Self::Lighten,
        Self::SoftLight,
        Self::HardLight,
        Self::ColorDodge,
        Self::ColorBurn,
        Self::Add,
        Self::Subtract,
        Self::Difference,
        Self::Exclusion,
        Self::LinearBurn,
        Self::Hue,
        Self::Saturation,
        Self::Color,
        Self::Luminosity,
        Self::HardMix,
        Self::VividLight,
        Self::LinearLight,
        Self::PinLight,
        Self::LighterColor,
        Self::DarkerColor,
        Self::Divide,
        Self::GlowDodge,
        Self::AddGlow,
    ];
}
#[derive(Clone, Copy, Default, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Role {
    #[default]
    Artwork,
    Reference,
    Guide,
    Practice,
}
#[derive(Clone, Copy, Default, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Paint,
    Group,
    Scene,
    Cleanup,
    Flats,
    Glaze,
    Adjustment,
    Lettering,
    Vector,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct LayerInfo {
    pub id: u32,
    pub name: String,
    pub parent: Option<u32>,
    pub kind: Kind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adjustment: Option<ToneAdjustment>,
    pub role: Role,
    pub hidden: bool,
    pub opacity: u8,
    pub blend: Blend,
    pub clip: bool,
    #[serde(default)]
    pub pass_through: bool,
    pub locked: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub position_locked: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mask_unlinked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub palette_color: Option<Rgb>,
    pub alpha_lock: bool,
    pub mask: bool,
    pub mask_enabled: bool,
    pub mask_default: u8,
    pub source: Option<u32>,
    pub strength: u8,
    pub local: bool,
}
impl LayerInfo {
    pub(crate) fn new(id: u32, name: String) -> Self {
        Self {
            id,
            name,
            parent: None,
            kind: Kind::Paint,
            adjustment: None,
            role: Role::Artwork,
            hidden: false,
            opacity: 255,
            blend: Blend::Normal,
            clip: false,
            pass_through: false,
            locked: false,
            position_locked: false,
            mask_unlinked: false,
            palette_color: None,
            alpha_lock: false,
            mask: false,
            mask_enabled: true,
            mask_default: 255,
            source: None,
            strength: 128,
            local: false,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Trace {
    pub brush: Brush,
    pub dynamics: Dynamics,
    pub path: Vec<Sample>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imported_brush: Option<String>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Extra {
    pub traces: Vec<Arc<Trace>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flats: Option<FlatData>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene: Option<reference::Scene>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub selection_layer: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sample_reference: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lettering: Option<Lettering>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vector: Option<VectorDrawing>,
    /// An independent tint grid follows the ordinary four grids in IRSP2.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_pigment: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glaze_tuning: Option<GlazeTuning>,
    /// Immutable RGB sub-channel lookups. The editable master curve lives
    /// on the adjustment. No external file is required when reopening IRSP.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip_curve_channels: Option<Arc<Vec<[f32; 3]>>>,
    /// Additional knots of a CSP master curve, interleaved with the controls.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip_curve_points: Option<Arc<Vec<[u16; 2]>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rgb_curves: Option<Arc<RgbCurves>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip_gradient_map: Option<Arc<ClipMap>>,
    /// CSP gradient geometry in layer coordinates, with the original stop
    /// definitions kept solely in the source document.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip_gradient: Option<(i64, [f64; 7])>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spatial_fill: Option<SpatialFill>,
    #[serde(default, skip_serializing_if = "SpatialStops::is_empty")]
    pub spatial_stops: SpatialStops,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_style: Option<LayerStyle>,
}
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub(crate) struct Outside {
    pub tiles: Ink,
    pub mask: Matte,
    pub guard: Matte,
    pub divider: Matte,
    pub pigment: Ink,
}
#[derive(Clone, Debug)]
pub(crate) struct Layer {
    pub outside: Arc<Outside>,
    /// Derived at edit and load boundaries for constant-time layer panel badges.
    pub vector_outside: bool,
    pub info: LayerInfo,
    pub tiles: Ink,
    pub mask: Matte,
    pub guard: Matte,
    pub divider: Matte,
    pub pigment: Ink,
    pub extra: Arc<Extra>,
}
impl Layer {
    pub(crate) fn new(id: u32, name: impl Into<String>) -> Self {
        Self {
            outside: Arc::default(),
            vector_outside: false,
            info: LayerInfo::new(id, name.into()),
            tiles: Ink::default(),
            mask: Matte::default(),
            guard: Matte::default(),
            divider: Matte::default(),
            pigment: Ink::default(),
            extra: Arc::default(),
        }
    }
    pub(crate) fn count(&self) -> usize {
        self.tiles.len()
            + self.outside.count()
            + self.mask.len()
            + self.guard.len()
            + self.divider.len()
            + self.pigment.len()
    }
    pub(crate) fn keys(&self) -> impl Iterator<Item = u32> + '_ {
        self.tiles
            .keys()
            .chain(self.mask.keys())
            .chain(self.guard.keys())
            .chain(self.divider.keys())
            .chain(self.pigment.keys())
            .copied()
    }
}
impl Deref for Layer {
    type Target = LayerInfo;
    fn deref(&self) -> &LayerInfo {
        &self.info
    }
}
impl DerefMut for Layer {
    fn deref_mut(&mut self) -> &mut LayerInfo {
        &mut self.info
    }
}
#[derive(Clone, Copy, Default, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Intent {
    #[default]
    Relative,
    Perceptual,
    Saturation,
    Absolute,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Settings {
    pub dpi: u16,
    pub intent: Intent,
    pub profile_name: String,
    pub proof_name: String,
    pub paper: Rgb,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            dpi: 300,
            intent: Intent::Relative,
            profile_name: "sRGB".into(),
            proof_name: String::new(),
            paper: [255; 3],
        }
    }
}
#[derive(Clone, Debug)]
pub struct Page {
    pub(crate) comps: crate::delivery::LayerComps,
    pub(crate) w: usize,
    pub(crate) h: usize,
    pub(crate) layers: Vec<Layer>,
    pub(crate) active: usize,
    pub(crate) label: String,
    pub(crate) next: u32,
}
impl Page {
    pub(crate) fn new(w: usize, h: usize, layers: usize) -> Option<Self> {
        if !shape_ok(w, h) || !(1..=MAX_LAYERS).contains(&layers) {
            return None;
        }
        Some(Self {
            comps: Default::default(),
            w,
            h,
            layers: (1..=layers)
                .map(|i| Layer::new(i as u32, format!("Layer {i}")))
                .collect(),
            active: 0,
            label: "1".into(),
            next: layers as u32 + 1,
        })
    }
    pub fn width(&self) -> usize {
        self.w
    }
    pub fn height(&self) -> usize {
        self.h
    }
    pub fn label(&self) -> &str {
        &self.label
    }
    pub fn layer_count(&self) -> usize {
        self.layers.len()
    }
    pub fn active(&self) -> usize {
        self.active
    }
    pub fn info(&self, i: usize) -> Option<&LayerInfo> {
        self.layers.get(i).map(|l| &l.info)
    }
    pub fn current(&self) -> &LayerInfo {
        &self.layers[self.active].info
    }
    pub fn traces(&self, i: usize) -> Option<&[Arc<Trace>]> {
        self.layers.get(i).map(|l| l.extra.traces.as_slice())
    }
    pub fn find(&self, id: u32) -> Option<usize> {
        self.layers.iter().position(|l| l.id == id)
    }
    pub fn tile_count(&self) -> usize {
        self.layers.iter().map(Layer::count).sum()
    }
    pub fn visible(&self, i: usize) -> bool {
        self.cleanup_source_shown(i)
            && self
                .chain(i)
                .is_some_and(|c| c.iter().all(|&j| !self.layers[j].hidden))
    }
    pub fn editable(&self, i: usize) -> bool {
        self.cleanup_source_shown(i)
            && self.chain(i).is_some_and(|c| {
                c.iter()
                    .all(|&j| !self.layers[j].hidden && !self.layers[j].locked)
            })
    }
    pub fn depth(&self, i: usize) -> usize {
        self.chain(i).map_or(0, |c| c.len() - 1)
    }
    pub(crate) fn chain(&self, i: usize) -> Option<Vec<usize>> {
        let mut v = vec![i];
        let mut l = self.layers.get(i)?;
        while let Some(id) = l.parent {
            let j = self.find(id)?;
            if j <= *v.last()? || self.layers[j].kind != Kind::Group || v.len() > MAX_DEPTH {
                return None;
            }
            v.push(j);
            l = &self.layers[j];
        }
        Some(v)
    }
    pub(crate) fn start(&self, i: usize) -> usize {
        if self.layers[i].kind != Kind::Group {
            return i;
        }
        let mut j = i;
        while j > 0 && self.chain(j - 1).is_some_and(|c| c.contains(&i)) {
            j -= 1
        }
        j
    }
    pub(crate) fn fresh(&mut self, name: impl Into<String>) -> Layer {
        let id = self.next;
        self.next += 1;
        Layer::new(id, name)
    }
    pub(crate) fn cols(&self) -> usize {
        self.w.div_ceil(SIDE)
    }
    pub(crate) fn span(&self) -> usize {
        self.cols() * self.h.div_ceil(SIDE)
    }
    pub fn pixel(&self, layer: usize, x: usize, y: usize) -> Rgba {
        if x >= self.w || y >= self.h {
            return [0; 4];
        }
        self.layers
            .get(layer)
            .map_or([0; 4], |l| l.tiles.read(self.cols(), x, y, 0))
    }
    pub fn mask_at(&self, i: usize, x: usize, y: usize) -> u8 {
        if x >= self.w || y >= self.h {
            return 0;
        }
        self.layers
            .get(i)
            .filter(|l| l.mask_enabled && l.info.mask)
            .map_or(255, |l| l.mask.read(self.cols(), x, y, l.mask_default)[0])
    }
    pub fn layer_rgba(&self, i: usize) -> Option<Vec<u8>> {
        Some(self.layers.get(i)?.tiles.bytes(self.w, self.h, 0))
    }
    pub(crate) fn valid(&self) -> bool {
        if !shape_ok(self.w, self.h)
            || self.active >= self.layers.len()
            || self.layers.len() > MAX_LAYERS
            || self.next > u32::MAX - 1024
            || self.label.len() > 1024
        {
            return false;
        }
        let mut ids = BTreeSet::new();
        let mut parents = vec![];
        for (i, l) in self.layers.iter().enumerate().rev() {
            if l.kind == Kind::Cleanup
                && (i == 0
                    || self.layers[i - 1].kind != Kind::Paint
                    || Some(self.layers[i - 1].id) != l.source
                    || self.layers[i - 1].parent != l.parent)
            {
                return false;
            }
            if l.id == 0
                || l.id >= self.next
                || !ids.insert(l.id)
                || l.name.len() > 1024
                || l.name.contains('\0')
                || matches!(l.kind, Kind::Group | Kind::Adjustment) && !l.tiles.is_empty()
                || (l.kind == Kind::Adjustment) != l.adjustment.is_some()
                || l.adjustment.is_some_and(|op| !op.valid())
                || l.extra.layer_style.is_some_and(|style| {
                    !style.valid() || !matches!(l.kind, Kind::Paint | Kind::Vector | Kind::Lettering | Kind::Flats)
                })
                || !l.extra.spatial_stops.valid()
                || !l.extra.spatial_stops.is_empty() && l.extra.spatial_fill.is_none()
                || l.extra.spatial_fill.is_some_and(|fill| {
                    l.kind != Kind::Paint || l.extra.clip_gradient.is_some() || !fill.valid()
                })
                || l.extra.clip_gradient.is_some_and(|(_,v)| {
                    l.kind != Kind::Paint || v.iter().any(|n| !n.is_finite() || n.abs() > 1.0e9)
                })
                || l.extra.rgb_curves.is_some() != matches!(l.adjustment, Some(ToneAdjustment::RgbCurves))
                || l.extra.rgb_curves.as_ref().is_some_and(|c| !c.valid())
                || l.extra.clip_gradient_map.is_some() != matches!(l.adjustment, Some(ToneAdjustment::ClipGradientMap))
                || l.extra.clip_gradient_map.as_ref().is_some_and(|m| !m.valid())
                || l.extra.clip_curve_points.as_ref().is_some_and(|points| {
                    !l.adjustment.is_some_and(|op| op.valid_clip_points(Some(points.as_slice())))
                })
                || l.extra.clip_curve_channels.as_ref().is_some_and(|table| {
                    !matches!(l.adjustment, Some(ToneAdjustment::ClipLevels(_) | ToneAdjustment::ClipCurves(..)))
                        || table.len() != 256
                        || table.iter().flatten().any(|v| !(0.0..=255.0).contains(v))
                })
                || (l.kind == Kind::Lettering) != l.extra.lettering.is_some()
                || l.extra.lettering.as_ref().is_some_and(|o| !o.valid())
                || (l.kind == Kind::Vector) != l.extra.vector.is_some()
                || l.extra.vector.as_ref().is_some_and(|v| !v.valid())
                || l.extra.flats.as_ref().is_some_and(|f| !f.valid())
            {
                return false;
            }
            while !parents.is_empty() && parents.last().copied() != l.parent {
                parents.pop();
            }
            if parents.last().copied() != l.parent || parents.len() > MAX_DEPTH {
                return false;
            }
            if l.kind == Kind::Group {
                parents.push(l.id)
            }
            if !l.info.mask && (!l.mask.is_empty() || !l.outside.mask.is_empty())
                || !l.extra.has_pigment && !l.outside.pigment.is_empty()
                || matches!(l.kind,Kind::Group | Kind::Adjustment | Kind::Vector) && !l.outside.tiles.is_empty() {
                return false;
            }
            if (l.kind == Kind::Scene) != l.extra.scene.is_some()
                || l.extra
                    .scene
                    .as_ref()
                    .is_some_and(|s| l.role != Role::Reference || !s.valid())
                || l.extra.traces.len() > MAX_TRACES
                || l.extra.traces.iter().any(|t| {
                    !t.brush.valid()
                        || !t.dynamics.valid()
                        || t.path.len() > MAX_POINTS
                        || !t.path.iter().all(Sample::valid)
                })
            {
                return false;
            }
        }
        crate::glaze::valid(self)
    }
}
pub const MAX_TRACES: usize = 512;
pub const MAX_POINTS: usize = 8192;
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub(crate) page: Page,
    pub(crate) others: Vec<Arc<Page>>,
    pub(crate) index: usize,
    pub(crate) id: u128,
    pub(crate) version: u64,
    pub(crate) settings: Settings,
    pub(crate) book: BookSettings,
    pub(crate) workflow: WorkflowKind,
    pub(crate) rgb_profile: Arc<Vec<u8>>,
    pub(crate) proof_profile: Arc<Vec<u8>>,
}
impl Deref for Snapshot {
    type Target = Page;
    fn deref(&self) -> &Page {
        &self.page
    }
}
impl DerefMut for Snapshot {
    fn deref_mut(&mut self) -> &mut Page {
        &mut self.page
    }
}
impl Snapshot {
    pub fn id(&self) -> u128 {
        self.id
    }
    pub fn version(&self) -> u64 {
        self.version
    }
    pub fn settings(&self) -> &Settings {
        &self.settings
    }
    pub fn page_index(&self) -> usize {
        self.index
    }
    pub fn page_count(&self) -> usize {
        self.others.len() + 1
    }
    pub fn sheet(&self, i: usize) -> Option<&Page> {
        if i == self.index {
            Some(&self.page)
        } else {
            self.others
                .get(i - usize::from(i > self.index))
                .map(Arc::as_ref)
        }
    }
    pub fn sheets(&self) -> impl Iterator<Item = &Page> {
        (0..self.page_count()).map(|i| self.sheet(i).unwrap())
    }
    pub fn total_tiles(&self) -> usize {
        self.sheets().map(Page::tile_count).sum()
    }
    pub(crate) fn fresh(page: Page) -> Self {
        Self {
            page,
            others: vec![],
            index: 0,
            id: fresh_id(),
            version: 0,
            settings: Settings::default(),
            book: BookSettings::default(),
            workflow: WorkflowKind::Blank,
            rgb_profile: Arc::default(),
            proof_profile: Arc::default(),
        }
    }
    pub(crate) fn switch(&mut self, i: usize) {
        if i == self.index {
            return;
        }
        let next = self.others.remove(i - usize::from(i > self.index));
        let old = std::mem::replace(&mut self.page, Arc::unwrap_or_clone(next));
        self.others
            .insert(self.index - usize::from(i < self.index), Arc::new(old));
        self.index = i
    }
}
