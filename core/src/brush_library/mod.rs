//! Local brush materials. Only the resulting pixels, stroke settings and optional
//! display name go into a document. The library never follows source paths or URLs.
use crate::{Dynamics, Engine, Lang, Nib, Sample, StoredBrush, Tool};
use serde::{Deserialize, Serialize};
use std::{
    io::{Cursor, Read},
    path::Path,
    sync::Arc,
};

mod adobe;
mod csp;
mod dual;
mod edge;
mod pattern;
mod ribbon;
pub(crate) mod spray;
pub use dual::BrushNotice;
mod library;
mod mask;
mod native;
pub use native::TipSource;
mod procreate;
mod sut;
pub use library::*;
use mask::{Mask, Polarity};
#[cfg(feature="experimental-workspace")]
pub use sut::decode_staged_todb;
pub use sut::{import_local_todb, import_local_todb_with_legacy};

const MIB: usize = 1024 * 1024;
const MAX_FILE: usize = 256 * MIB;
const MAX_BITMAPS: usize = 256 * MIB;
const MAX_MASK: usize = 24 * MIB;
const MAX_PRESETS: usize = 2048;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrushIssue {
    Invalid,
    Unsupported,
    MissingTip,
    TooLarge,
    Storage,
    Read,
}
impl BrushIssue {
    pub fn message(self, l: Lang) -> &'static str {
        match self {
            Self::Invalid => l.text("無法辨識筆刷資料，請檢查檔案。","ブラシデータを読み取れません。ファイルを確認してください。","Could not read brush data. Check the file."),
            Self::Unsupported => match l {
                Lang::Zh => "支援 Irism 筆刷與筆刷組、SUT、ABR、BRUSH、BRUSHSET 及 PNG。",
                Lang::ZhHans => "支持 Irism 画笔及画笔组、SUT、ABR、BRUSH、BRUSHSET 和 PNG。",
                Lang::Ja => "Irism ブラシ・ブラシセット、SUT、ABR、BRUSH、BRUSHSET、PNG に対応しています。",
                Lang::En => "Choose an Irism brush or set, SUT, ABR, BRUSH, BRUSHSET or PNG file.",
                Lang::Ko => "Irism 브러시와 브러시 세트, SUT, ABR, BRUSH, BRUSHSET, PNG를 지원합니다.",
            },
            Self::MissingTip => l.text("缺少可讀取的筆尖圖像。請在原軟體中將筆尖另存為透明 PNG 再匯入。","使用できる先端画像がありません。元のアプリで透過 PNG に書き出して読み込んでください。","No readable brush tip. Export the tip as a transparent PNG from the original app and import that file."),
            Self::TooLarge => l.text("超過筆刷匯入上限。每檔 256 MiB、2048 支。單張最多 8192 px／24 Mpx。","読み込み上限を超えました。1 ファイル 256 MiB・2048 本、1 画像 8192 px・24 Mpx まで。","Import limit exceeded. Up to 256 MiB and 2048 brushes per file, 8192 px and 24 Mpx per image."),
            Self::Storage => l.text("無法存取本機筆刷庫。請確認可用空間及權限。","ローカルのブラシライブラリを開けません。空き容量と権限を確認してください。","Cannot access the local brush library. Check disk space and permissions."),
            Self::Read => l.text("無法開啟筆刷檔案。","ブラシファイルを開けません。","Cannot open the brush file."),
        }
    }
}
impl From<rusqlite::Error> for BrushIssue {
    fn from(_: rusqlite::Error) -> Self {
        Self::Storage
    }
}
type Result<T> = std::result::Result<T, BrushIssue>;

pub(crate) fn clean_name(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars().filter(|c| !c.is_control()) {
        if out.len() + c.len_utf8() > 180 {
            break;
        }
        out.push(c)
    }
    out
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum BrushFormat {
    Sut,
    Abr,
    Brush,
    Brushset,
    Png,
    Irism,
    IrismImport,
}
impl BrushFormat {
    pub fn label(self) -> &'static str {
        match self {
            Self::Sut => "SUT",
            Self::Abr => "ABR",
            Self::Brush => "BRUSH",
            Self::Brushset => "BRUSHSET",
            Self::Png => "PNG",
            Self::Irism => "Irism",
            Self::IrismImport => "IRBRUSH",
        }
    }
}

/// Normalized CSP paint settings. These are independent of opacity and flow.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CspPaint {
    pub amount: f32,
    pub density: f32,
    pub stretch: f32,
    pub bleed: f32,
}
impl CspPaint {
    pub fn valid(self) -> bool {
        [self.amount, self.density, self.stretch, self.bleed]
            .into_iter()
            .all(|p| (0.0..=1.).contains(&p))
    }
}
impl Default for CspPaint {
    fn default() -> Self {
        Self {
            amount: 0.7,
            density: 0.77,
            stretch: 0.44,
            bleed: 0.001,
        }
    }
}

/// User-adjustable material settings, independent of the original import.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TipControls {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub csp: Option<CspPaint>,
    pub dual_depth: f32,
    pub dual_scale: f32,
    pub dual_angle: f32,
    pub grain_scale: f32,
    pub grain_angle: f32,
    pub grain_depth: f32,
    pub invert_grain: bool,
    pub reverse_x: bool,
    pub reverse_y: bool,
    pub follow: bool,
    pub random_tips: bool,
}
impl Default for TipControls {
    fn default() -> Self {
        Self {
            csp: None,
            grain_scale: 1.,
            dual_depth: 1.,
            dual_scale: 1.,
            dual_angle: 0.,
            grain_angle: 0.,
            grain_depth: 1.,
            invert_grain: false,
            reverse_x: false,
            reverse_y: false,
            follow: false,
            random_tips: false,
        }
    }
}
impl TipControls {
    pub fn valid(self) -> bool {
        self.csp.is_none_or(CspPaint::valid)
            && (0.01..=100.).contains(&self.grain_scale)
            && (0.0..=1.).contains(&self.dual_depth)
            && (0.05..=10.).contains(&self.dual_scale)
            && self.dual_angle.abs() <= 3600.
            && self.grain_angle.abs() <= 3600.
            && (0.0..=1.).contains(&self.grain_depth)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Mapping {
    // Local catalogue provenance, never accepted from a portable file.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    created_here: bool,
    // Local provenance only. A portable brush cannot opt into factory updates.
    #[serde(skip_serializing_if = "Option::is_none")]
    stock_slot: Option<u8>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    paired_here: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    user_named: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    collection: Option<String>,
    // Only the installed profile reader sets this. Old SUT files and hand-made
    // brushes must never authorize replacing the artist's library entries.
    #[serde(skip_serializing_if = "Option::is_none")]
    installed_schema: Option<u8>,
    // Raw stored values are retained only during the current import, to check
    // legacy profiles before changing their displayed size.
    #[serde(skip)]
    legacy_diameter: Option<f32>,
    #[serde(skip)]
    legacy_particle: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    csp_icon: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    dual: Option<dual::DualSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    spray: Option<spray::SpraySettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ribbon: Option<ribbon::RibbonSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    edge: Option<edge::EdgeSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pattern: Option<pattern::PatternSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    csp: Option<csp::CspMapping>,
    notices: Vec<BrushNotice>,
    secondary: Option<dual::Geometry>,
    controls: TipControls,
    size_curve: Vec<[f32; 2]>,
    opacity_curve: Vec<[f32; 2]>,
    flow_pressure: f32,
    angle_jitter: f32,
    size_jitter: f32,
}
impl Mapping {
    fn valid(&self) -> bool {
        self.collection.as_ref().is_none_or(|s| !s.is_empty() && clean_name(s)==*s)
            && self.controls.valid()
            && self.dual.as_ref().is_none_or(|v| v.valid())
            && self.spray.as_ref().is_none_or(|v| v.valid())
            && self.ribbon.as_ref().is_none_or(|v| v.valid())
            && self.edge.as_ref().is_none_or(|v| v.valid())
            && self.pattern.as_ref().is_none_or(|v| v.valid())
            && self.csp.as_ref().is_none_or(|c| c.valid())
            && self
                .secondary
                .is_none_or(|g| (0.05..=1.).contains(&g.aspect))
            && [self.flow_pressure, self.angle_jitter, self.size_jitter]
                .into_iter()
                .all(|x| (0.0..=1.).contains(&x))
            && [&self.size_curve, &self.opacity_curve].iter().all(|c| {
                c.len() <= 64
                    && c.windows(2).all(|p| p[0][0] < p[1][0])
                    && c.iter().flatten().all(|v| (0.0..=1.).contains(v))
            })
    }
}

#[derive(Clone, Debug)]
pub struct ImportedBrush {
    pub preset: StoredBrush,
    pub format: BrushFormat,
    /// Some image data was absent or could only be read at preview resolution.
    pub partial: bool,
    shapes: Vec<Mask>,
    secondary: Option<Mask>,
    dual_frames: Vec<Mask>,
    dual_grain: Option<Mask>,
    grain: Option<Mask>,
    mapping: Mapping,
}
impl ImportedBrush {
    pub fn collection(&self) -> Option<&str> {
        self.mapping.collection.as_deref()
    }
    fn new(name: &str, format: BrushFormat) -> Self {
        Self {
            preset: StoredBrush {
                name: clean_name(name),
                tool: Tool::Ink,
                size: 64.,
                opacity: 255,
                dynamics: Dynamics {
                    tilt: false,
                    ..Dynamics::default()
                },
                library_id: None,
                tip_controls: None,
            },
            format,
            partial: false,
            shapes: vec![],
            secondary: None,
            dual_frames: vec![],
            dual_grain: None,
            grain: None,
            mapping: Mapping::default(),
        }
    }
    pub fn tip_count(&self) -> usize {
        self.shapes.len()
    }
    pub fn controls(&self) -> TipControls {
        self.preset.tip_controls.unwrap_or(self.mapping.controls)
    }
    pub fn tip_size(&self) -> Option<[usize; 2]> {
        self.shapes.first().map(Mask::size)
    }
    pub fn grain_size(&self) -> Option<[usize; 2]> {
        self.grain.as_ref().map(Mask::size)
    }
    fn valid(&self) -> bool {
        self.preset.valid()
            && !self.preset.name.is_empty()
            && self.mapping.valid()
            && self.shapes.len() <= 64
            && self.mapping.dual.as_ref().map_or_else(
                || {
                    self.dual_frames.is_empty()
                        && self.dual_grain.is_none()
                        && self.secondary.is_some() == self.mapping.secondary.is_some()
                        && (self.secondary.is_none() || !self.shapes.is_empty())
                },
                |d| {
                    self.mapping.secondary.is_none()
                        && d.pattern == self.secondary.is_some()
                        && d.additional == self.dual_frames.len()
                        && d.texture.is_some() == self.dual_grain.is_some()
                },
            )
    }
    pub(crate) fn memory(&self) -> usize {
        self.shapes
            .iter()
            .chain(self.grain.iter())
            .chain(self.secondary.iter())
            .chain(self.dual_frames.iter())
            .chain(self.dual_grain.iter())
            .map(Mask::memory)
            .sum()
    }
    /// A stamped tip followed by a pressure sweep, sampled with the painting
    /// engine. This never touches the user's canvas, history or selected colour.
    pub fn preview(&self) -> Vec<u8> {
        let (pixels,substrate)=self.render_preview();
        pixels.as_chunks::<4>().0.iter().enumerate().map(|(i,p)| {
            substrate.as_ref().map_or(p[3], |old|p[0].abs_diff(old[i*4]).saturating_mul(2))
        }).collect()
    }
    fn render_preview(&self) -> (Vec<u8>,Option<Vec<u8>>) {
        let mut e = Engine::new(224, 48, 1).expect("valid preview dimensions");
        let b = crate::Brush {
            diameter: 32.,
            opacity: self.preset.opacity,
            ..Default::default()
        };
        let d = self.preset.dynamics;
        // A blender with no pigment cannot mark a blank canvas. Give only
        // the catalogue thumbnail a striped substrate, then display the
        // difference it actually makes, not an invented opaque ink mark.
        let substrate = if self
            .controls()
            .csp
            .is_some_and(|p| p.amount == 0. || p.density == 0.)
        {
            for x in (0..224).step_by(12) {
                let v = if x % 24 == 0 { 16 } else { 238 };
                e.select_rect(
                    [x, 0, (x + 12).min(224), 48],
                    false,
                    crate::Combine::Replace,
                );
                e.fill([v, v, v, 255]);
            }
            e.deselect();
            Some(e.doc().rgba(false))
        } else {
            None
        };
        let brush = Arc::new(self.clone());
        e.begin_imported(b, d, Sample::new(23., 24., 1.), Some(brush.clone()));
        e.end();
        let at = |x: f32| {
            let t = x / 142.;
            let a = t * std::f32::consts::TAU;
            Sample::new(63. + x, 24. - a.sin() * 6., 0.08 + 0.92 * (a * 0.5).sin())
        };
        e.begin_imported(b, d, at(0.), Some(brush));
        for i in 1..=71 {
            e.push(at(2. * i as f32));
        }
        e.end();
        (e.doc().rgba(false),substrate)
    }
}

#[derive(Debug, Default)]
pub struct BrushPack {
    pub brushes: Vec<ImportedBrush>,
    pub skipped: usize,
    bytes: usize,
}
impl BrushPack {
    fn push(&mut self, mut brush: ImportedBrush) -> Result<()> {
        if brush.preset.name.is_empty() {
            brush.preset.name = format!("{} {}", brush.format.label(), self.brushes.len() + 1);
        }
        if !brush.valid() {
            self.skipped += 1;
            return Ok(());
        }
        self.bytes += brush.memory();
        if self.bytes > MAX_BITMAPS || self.brushes.len() >= MAX_PRESETS {
            return Err(BrushIssue::TooLarge);
        }
        self.brushes.push(brush);
        Ok(())
    }
}

pub fn import_brush_file(path: &Path) -> Result<BrushPack> {
    let file = std::fs::File::open(path).map_err(|_| BrushIssue::Read)?;
    if file.metadata().map_err(|_| BrushIssue::Read)?.len() > MAX_FILE as u64 {
        return Err(BrushIssue::TooLarge);
    }
    let mut bytes = Vec::new();
    file.take(MAX_FILE as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| BrushIssue::Read)?;
    decode_brushes(path, &bytes)
}
pub fn decode_brushes(path: &Path, data: &[u8]) -> Result<BrushPack> {
    if data.len() > MAX_FILE {
        return Err(BrushIssue::TooLarge);
    }
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let pack = match ext.as_str() {
        "irbrush" | "irbrushset" => {
            let mut group=native::decode(data,ext=="irbrushset")?;
            let label=clean_name(&name);
            if ext=="irbrushset" && !label.is_empty() {
                for brush in &mut group.brushes {
                    brush.mapping.collection=Some(label.clone());
                }
            }
            group
        }
        "sut" => sut::decode(data, &name)?,
        "abr" => adobe::decode(data, &name)?,
        "brush" | "brushset" => procreate::decode(data, &name, ext == "brushset")?,
        "png" => {
            if !data.starts_with(b"\x89PNG\r\n\x1a\n") {
                return Err(BrushIssue::Invalid);
            }
            let mut entry = ImportedBrush::new(&name, BrushFormat::Png);
            let mask = Mask::decode(data, Polarity::Auto)?;
            entry.preset.size = mask.diameter().min(2048.);
            entry.shapes.push(mask);
            let mut pack = BrushPack::default();
            pack.push(entry)?;
            pack
        }
        _ => return Err(BrushIssue::Unsupported),
    };
    if pack.brushes.is_empty() {
        return Err(BrushIssue::MissingTip);
    }
    Ok(pack)
}
