//! Platform-independent tool state, gestures, commands and localization. No
//! file dialogs, OS device calibration or display pixels are in the artwork.
use crate::*;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, io, sync::Arc};
mod actions;
mod adaptive;
mod cursor;
pub use cursor::*;
mod cleanup;
pub use cleanup::VectorGuide;
mod commands;
pub use actions::*;
pub use commands::*;
mod display;
mod flat_tools;
pub use flat_tools::*;
mod brush_studio;
mod filter;
mod imported;
mod locales;
pub use brush_studio::*;
pub use filter::*;
mod layer_menu;
mod menus;
mod sample_tools;
mod bucket_tools;
pub use bucket_tools::BucketMode;
mod selection_ui;
pub use selection_ui::LassoMode;
mod view;
pub use display::*;
pub use menus::*;
pub use view::*;
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lang {
    #[default]
    Zh,
    ZhHans,
    Ja,
    En,
    Ko,
}
impl Lang {
    pub fn text<'a>(self, zh: &'a str, ja: &'a str, en: &'a str) -> &'a str {
        match self {
            Self::Zh => zh,
            Self::ZhHans => locales::lookup(zh, en, 0).unwrap_or(zh),
            Self::Ja => ja,
            Self::En => en,
            Self::Ko => locales::lookup(zh, en, 1).unwrap_or(en),
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            Self::Zh => "zh-Hant",
            Self::ZhHans => "zh-Hans",
            Self::Ja => "ja",
            Self::Ko => "ko",
            Self::En => "en",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Tool {
    #[default]
    Ink,
    Pencil,
    Erase,
    Airbrush,
    Flat,
    Water,
    Smudge,
    Blur,
    Chalk,
    Glaze,
    Marker,
    Spray,
    Bucket,
    Gradient,
    Radial,
    Pick,
    Rect,
    Ellipse,
    Lasso,
    Wand,
    Move,
    Line,
    Box,
    Oval,
    Pan,
    Rotate,
    Text,
    Balloon,
    Tail,
    Frame,
    Split,
    PanelMask,
    FocusLines,
    SpeedLines,
}
impl Tool {
    pub const BRUSHES: [Self; 12] = [
        Self::Ink,
        Self::Pencil,
        Self::Erase,
        Self::Airbrush,
        Self::Flat,
        Self::Water,
        Self::Smudge,
        Self::Blur,
        Self::Chalk,
        Self::Glaze,
        Self::Marker,
        Self::Spray,
    ];
    pub const ALL: [Self; 34] = [
        Self::Ink,
        Self::Pencil,
        Self::Erase,
        Self::Airbrush,
        Self::Flat,
        Self::Water,
        Self::Smudge,
        Self::Blur,
        Self::Chalk,
        Self::Glaze,
        Self::Marker,
        Self::Spray,
        Self::Bucket,
        Self::Gradient,
        Self::Radial,
        Self::Pick,
        Self::Rect,
        Self::Ellipse,
        Self::Lasso,
        Self::Wand,
        Self::Move,
        Self::Line,
        Self::Box,
        Self::Oval,
        Self::Pan,
        Self::Rotate,
        Self::Text,
        Self::Balloon,
        Self::Tail,
        Self::Frame,
        Self::Split,
        Self::PanelMask,
        Self::FocusLines,
        Self::SpeedLines,
    ];
    pub fn paints(self) -> bool {
        Self::BRUSHES.contains(&self)
    }
    pub fn selection(self) -> bool {
        matches!(self, Self::Rect | Self::Ellipse | Self::Lasso | Self::Wand)
    }
    pub fn code(self) -> &'static str {
        use Tool::*;
        match self {
            Ink => "ink",
            Pencil => "pencil",
            Erase => "erase",
            Airbrush => "air",
            Flat => "flat",
            Water => "water",
            Smudge => "smudge",
            Blur => "blur",
            Chalk => "chalk",
            Glaze => "glaze",
            Marker => "marker",
            Spray => "spray",
            Bucket => "bucket",
            Gradient => "gradient",
            Radial => "radial",
            Pick => "pick",
            Rect => "rect",
            Ellipse => "ellipse",
            Lasso => "lasso",
            Wand => "wand",
            Move => "move",
            Line => "line",
            Box => "box",
            Oval => "oval",
            Pan => "pan",
            Rotate => "rotate",
            Text => "text",
            Balloon => "balloon",
            Tail => "tail",
            Frame => "frame",
            Split => "split",
            PanelMask => "panelmask",
            FocusLines => "focuslines",
            SpeedLines => "speedlines",
        }
    }
    pub fn title(self, l: Lang) -> &'static str {
        use Tool::*;
        match self {
            Ink => l.text("沾水筆", "ペン", "Inking pen"),
            Pencil => l.text("鉛筆", "鉛筆", "Pencil"),
            Erase => l.text("橡皮擦", "消しゴム", "Eraser"),
            Airbrush => l.text("噴槍", "エアブラシ", "Airbrush"),
            Flat => match l {
                Lang::ZhHans => "厚涂",
                Lang::Ko => "두껍게 칠하기",
                _ => l.text("厚塗", "厚塗り", "Impasto"),
            },
            Water => l.text("水彩", "水彩", "Watercolour"),
            Smudge => l.text("混色", "色混ぜ", "Smudge"),
            Blur => l.text("模糊筆", "ぼかし", "Blur"),
            Chalk => l.text("粉彩", "パステル", "Pastel"),
            Glaze => l.text("藏色筆", "明度固定ブラシ", "Value glaze"),
            Marker => l.text("麥克筆", "マーカー", "Marker"),
            Spray => l.text("飛沫", "しぶき", "Scatter"),
            Bucket => l.text("油漆桶", "塗りつぶし", "Fill"),
            Gradient => l.text("線性漸層", "線形グラデーション", "Linear gradient"),
            Radial => l.text("放射漸層", "円形グラデーション", "Radial gradient"),
            Pick => l.text("滴管", "スポイト", "Eyedropper"),
            Rect => l.text("矩形選取", "長方形選択", "Marquee"),
            Ellipse => l.text("橢圓選取", "楕円選択", "Ellipse select"),
            Lasso => l.text("套索", "投げなわ", "Lasso"),
            Wand => l.text("魔術棒", "自動選択", "Magic wand"),
            Move => l.text("移動", "移動", "Move"),
            Line => l.text("直線", "直線", "Line"),
            Box => l.text("矩形", "長方形", "Rectangle"),
            Oval => l.text("橢圓", "楕円", "Ellipse"),
            Pan => l.text("平移", "手のひら", "Hand"),
            Rotate => l.text("旋轉畫布", "回転", "Rotate view"),
            Text => l.text("文字", "テキスト", "Text"),
            Balloon => l.text("對話框", "フキダシ", "Balloon"),
            Tail => l.text("對話框尾巴", "フキダシしっぽ", "Balloon tail"),
            Frame => l.text("分格框線", "コマ枠", "Frame border"),
            Split => l.text("分割畫格", "コマ枠分割", "Split panel"),
            PanelMask => l.text("畫格資料夾", "コマフォルダー", "Panel folder"),
            FocusLines => l.text("集中線", "集中線", "Focus lines"),
            SpeedLines => l.text("速度線", "流線", "Speed lines"),
        }
    }
    fn preset(self) -> (Tip, Dynamics, f32) {
        use Tool::*;
        let (nib, diameter) = match self {
            Pencil => (Nib::Round, 9.),
            Erase => (Nib::Round, 42.),
            Airbrush => (Nib::Airbrush, 128.),
            Flat => (Nib::Flat, 42.),
            Water => (Nib::Water, 72.),
            Smudge => (Nib::Smudge, 48.),
            Blur => (Nib::Blur, 32.),
            Chalk => (Nib::Chalk, 38.),
            Glaze => (Nib::Glaze, 90.),
            Marker => (Nib::Marker, 44.),
            Spray => (Nib::Spray, 80.),
            _ => (Nib::Round, 16.),
        };
        (
            match self {
                Pencil => Tip::Pencil,
                Erase => Tip::Eraser,
                _ => Tip::Ink,
            },
            Dynamics::preset(nib),
            diameter,
        )
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StoredBrush {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tip_controls: Option<TipControls>,
    pub name: String,
    pub tool: Tool,
    pub size: f32,
    pub opacity: u8,
    pub dynamics: Dynamics,
}
impl StoredBrush {
    pub fn valid(&self) -> bool {
        self.name.len() <= 180
            && self.library_id.is_none_or(|id| id > 0)
            && self.tip_controls.is_none_or(TipControls::valid)
            && self.tool.paints()
            && (0.25..=2048.).contains(&self.size)
            && self.opacity > 0
            && self.dynamics.valid()
    }
}
pub const MAX_SWATCHES: usize = 4096;
pub const MAX_SWATCH_GROUPS: usize = 128;
pub const MAX_SWATCH_LINKS: usize = MAX_SWATCHES * 2;

/// A single RGB value can be shared across imported sets without duplicating
/// global swatches. Appending new colours keeps every existing index stable.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwatchGroup {
    pub name: String,
    pub indices: Vec<u16>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub lang: Lang,
    pub ps: bool,
    pub keys: BTreeMap<String, String>,
    pub gamma: f32,
    pub brushes: BTreeMap<String, StoredBrush>,
    pub favorites: Vec<StoredBrush>,
    pub active_imported: Option<StoredBrush>,
    pub swatches: Vec<Rgb>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub swatch_groups: Vec<SwatchGroup>,
    pub fg: Rgb,
    pub bg: Rgb,
    pub tool: Tool,
    pub assists: bool,
    pub automatic_ideas: bool,
    pub adaptive_diameter: bool,
    pub brush_overflow: bool,
    pub brush_tolerance: u8,
    pub brush_expand: i8,
    pub sampling: SampleOptions,
    pub bucket_mode: BucketMode,
    pub bucket_multi: SampleSource,
    pub bucket_opacity: u8,
    pub bucket_diameter: f32,
    pub sample_gap: u8,
    pub sample_expand: i8,
    pub sample_tolerance: u8,
    pub wand_contiguous: bool,
    pub mask_alpha_brush: bool,
    pub hold_to_shape: bool,
    // Retire compact mode even when a named workspace was saved with it.
    #[serde(skip, default = "painter_workspace")]
    pub painter: bool,
    pub hide_brushes: bool,
    pub hide_colors: bool,
    pub hide_layers: bool,
    pub view: ViewPreferences,
}
fn painter_workspace() -> bool { true }
pub const PALETTE: [Rgb; 12] = [
    [31, 37, 53],
    [90, 100, 121],
    [178, 184, 193],
    [255, 255, 255],
    [170, 55, 79],
    [239, 119, 96],
    [249, 185, 96],
    [150, 101, 70],
    [42, 116, 100],
    [73, 174, 177],
    [72, 109, 212],
    [146, 93, 179],
];
impl Default for Preferences {
    fn default() -> Self {
        Self {
            lang: Lang::Zh,
            ps: false,
            keys: BTreeMap::new(),
            gamma: 1.,
            brushes: BTreeMap::new(),
            favorites: vec![],
            active_imported: None,
            swatches: PALETTE.into(),
            swatch_groups: Vec::new(),
            fg: Brush::default().rgb,
            bg: [255; 3],
            tool: Tool::Ink,
            assists: true,
            automatic_ideas: true,
            adaptive_diameter: false,
            brush_overflow: false,
            brush_tolerance: 0,
            brush_expand: 0,
            sampling: SampleOptions::default(),
            bucket_mode: BucketMode::Other,
            bucket_multi: SampleSource::Visible,
            bucket_opacity: 100,
            bucket_diameter: 40.,
            sample_gap: 0,
            sample_expand: 0,
            sample_tolerance: 18,
            wand_contiguous: true,
            mask_alpha_brush: false,
            hold_to_shape: false,
            painter: true,
            hide_brushes: false,
            hide_colors: false,
            hide_layers: false,
            view: ViewPreferences::default(),
        }
    }
}
impl Preferences {
    pub fn parse(data: &[u8]) -> Option<Self> {
        if data.len() > 512 * 1024 {
            return None;
        }
        let v: Self = serde_json::from_slice(data).ok()?;
        ((0.25..=4.).contains(&v.gamma)
            && v.sample_gap <= 32 && (-32..=32).contains(&v.sample_expand)
            && v.brush_tolerance < 255 && v.brush_expand.unsigned_abs() <= 16
            && v.bucket_opacity <= 100 && (1.0..=2048.).contains(&v.bucket_diameter)
            && v.view.valid()
            && v.favorites.len() <= 64
            && v.active_imported.as_ref().is_none_or(StoredBrush::valid)
            && v.brushes.len() <= 64
            && v.swatches.len() <= MAX_SWATCHES
            && v.swatch_groups.len() <= MAX_SWATCH_GROUPS
            && v.swatch_groups
                .iter()
                .map(|g| g.indices.len())
                .sum::<usize>()
                <= MAX_SWATCH_LINKS
            && v.swatch_groups.iter().all(|group| {
                group.name.len() <= 384
                    && !group.name.chars().any(char::is_control)
                    && !group.indices.is_empty()
                    && group
                        .indices
                        .iter()
                        .all(|&i| (i as usize) < v.swatches.len())
            })
            && v.keys.len() <= 256
            && v.favorites
                .iter()
                .chain(v.brushes.values())
                .all(StoredBrush::valid))
        .then_some(v)
    }
    pub fn shortcut(&self, chord: &str) -> Option<String> {
        if let Some(cmd) = self.keys.get(chord) {
            return (!cmd.is_empty()).then(|| cmd.clone());
        }
        let cmd = match chord {
            "CTRL+N" => "file.new",
            "CTRL+O" => "file.open",
            "CTRL+S" => "file.save",
            "CTRL+W" => "file.close",
            "CTRL+Q" => "file.exit",
            "CTRL+SHIFT+V" => "paste.view",
            "CTRL+TAB" => "tab.next",
            "CTRL+SHIFT+TAB" => "tab.previous",
            "CTRL+SHIFT+ALT+E" => "file.export",
            "CTRL+SHIFT+ALT+K" => "keys.custom",
            "CTRL+K" => "menu.preferences",
            "SHIFT+ALT+S" => "file.saveas",
            "SHIFT+TAB" => "desk.title",
            "F3" => "menu.quick",
            "CTRL+SHIFT+S" => "file.saveas",
            "CTRL+SHIFT+E" if !self.ps => "layer.merge_visible",
            "CTRL+SHIFT+E" => "file.export",
            "SHIFT+ALT+E" => "layer.merge_selected",
            "CTRL+SHIFT+]" => "layer.front",
            "CTRL+SHIFT+[" => "layer.back",
            "CTRL+Z" => "undo",
            "CTRL+Y" | "CTRL+SHIFT+Z" => "redo",
            "CTRL+A" => "sel.all",
            "CTRL+D" => "sel.none",
            "CTRL+SHIFT+D" => "sel.reselect",
            "CTRL+SHIFT+I" => "sel.invert",
            "CTRL+C" => "copy",
            "CTRL+SHIFT+C" => "copy.merged",
            "CTRL+V" => "paste",
            "CTRL+X" => "cut",
            "CTRL+T" => "transform",
            "CTRL+SHIFT+T" => "transform.free",
            "CTRL+SHIFT+H" => "stroke.fit",
            "CTRL+SHIFT+N" => "layer.add",
            "CTRL+J" => "layer.duplicate",
            "CTRL+G" => "layer.group",
            "CTRL+SHIFT+G" => "layer.ungroup",
            "CTRL+E" => "layer.merge",
            "CTRL+I" => "invert",
            "CTRL+U" => "hsv",
            "CTRL+L" => "levels",
            "CTRL+0" => "view.fit",
            "CTRL+1" | "CTRL+ALT+0" => "view.actual",
            "CTRL+R" => "view.rulers",
            "CTRL+`" => "view.center",
            "CTRL+[" => "layer.down",
            "CTRL+]" => "layer.up",
            "CTRL+P" => "file.print",
            "CTRL+SHIFT+P" => "view.proof",
            "ALT+DELETE" => "fill",
            "DELETE" => "clear",
            "SHIFT+DELETE" => "clear.outside",
            "[" => "brush.less",
            "]" => "brush.more",
            "X" => "color.swap",
            "D" => "color.reset",
            "F1" => "help",
            "F2" => "scene.compose",
            "F7" => "menu.aids",
            "F6" => "device",
            "SHIFT+F6" => "device.auto",
            "TAB" => "view.focus",
            "B" => {
                if self.ps {
                    "tool.ink"
                } else {
                    "tool.water"
                }
            }
            "P" => {
                if self.ps {
                    "tool.pencil"
                } else {
                    "tool.ink"
                }
            }
            "E" => "tool.erase",
            "T" => "tool.text",
            "N" => "tool.pencil",
            "I" => "tool.pick",
            "M" => "tool.rect",
            "L" => "tool.lasso",
            "W" => "tool.wand",
            "K" => "tool.move",
            "V" => {
                if self.ps {
                    "tool.move"
                } else {
                    "tool.line"
                }
            }
            "G" => {
                if self.ps {
                    "tool.gradient"
                } else {
                    "tool.bucket"
                }
            }
            "U" => "tool.box",
            "J" => "tool.air",
            "H" => "tool.pan",
            "R" => "tool.rotate",
            "F" => "view.flip",
            "A" => "tool.smudge",
            "ALT+BACKSPACE" => "fill",
            "CTRL+BACKSPACE" => "fill.bg",
            "+" | "CTRL++" | "CTRL+NUM+" => "view.in",
            "-" | "CTRL+-" | "CTRL+NUM-" => "view.out",
            _ => return None,
        };
        if self.keys.values().any(|v| v == cmd) {
            None
        } else {
            Some(cmd.into())
        }
    }
}
pub type GesturePath<'a> = (Tool, [f32; 2], [f32; 2], &'a [[f32; 2]]);
struct Gesture {
    cleanup: Option<u8>,
    tool: Tool,
    erase_fill: bool,
    sampling: SampleOptions,
    perspective: Option<view::PerspectiveStroke>,
    diameter: f32,
    start: Sample,
    last: Sample,
    combine: Combine,
    path: Vec<[f32; 2]>,
    repair_path: Vec<Sample>,
}
pub struct Studio {
    // Temporary mode, never persisted as the user's pen preset.
    smart_cleanup: Option<(u8, f32)>,
    cleanup_size: f32,
    repair: Option<LineRepair>,
    lasso_mode: LassoMode,
    pub e: Engine,
    pub prefs: Preferences,
    pub tool: Tool,
    pub brush: Brush,
    pub dynamics: Dynamics,
    library_path: Option<std::path::PathBuf>,
    pub(crate) imported: Option<Arc<ImportedBrush>>,
    pub(crate) last_ink: Option<RecentInk>,
    pub bg: Rgb,
    /// brush.rgb always holds the active ink. Swapping slots does not reorder
    /// the two physical wells on the tool rail or the colour wheel.
    pub secondary_ink: bool,
    /// Stable anchor for picker drags, independent of 8-bit rounding.
    pub value_lock: Option<Rgb>,
    /// Fixed, display-sRGB reference for perceptual picking. The existing
    /// document-grey lock is a separate option, never applied on top of this.
    pub lightness_lock: Option<Rgb>,
    pub wheel_locks: crate::spectrum::WheelLocks,
    pub tolerance: u8,
    pub merged: bool,
    pub combine: Combine,
    pub clip: Option<Clipboard>,
    pub preview: Preview,
    gamut_warning: bool,
    mask_overlay: Option<(u128, usize, u32)>,
    pub helpers: bool,
    pub flats: FlatTools,
    pub checkers: bool,
    pub mirror_x: bool,
    pub angle: f32,
    pub view: CanvasAids,
    pub status: String,
    display: Option<Pipeline>,
    gesture: Option<Gesture>,
}
impl Studio {
    pub fn new(e: Engine) -> Self {
        Self {
            smart_cleanup: None,
            cleanup_size: 48.,
            repair: None,
            lasso_mode: LassoMode::Freehand,
            e,
            prefs: Preferences::default(),
            tool: Tool::Ink,
            brush: Brush::default(),
            dynamics: Dynamics::default(),
            library_path: None,
            imported: None,
            last_ink: None,
            bg: [255; 3],
            secondary_ink: false,
            value_lock: None,
            lightness_lock: None,
            wheel_locks: Default::default(),
            tolerance: 18,
            merged: true,
            combine: Combine::Replace,
            clip: None,
            preview: Preview::Normal,
            gamut_warning: false,
            mask_overlay: None,
            helpers: true,
            flats: FlatTools::default(),
            checkers: false,
            mirror_x: false,
            angle: 0.,
            view: CanvasAids::default(),
            status: String::new(),
            display: None,
            gesture: None,
        }
    }
    pub fn lang(&self) -> Lang {
        self.prefs.lang
    }
    pub fn doc(&self) -> &Snapshot {
        self.e.doc()
    }
    pub fn install(&mut self, e: Engine) {
        self.leave_cleanup_brush();
        self.lasso_mode = LassoMode::Freehand;
        self.last_ink = None;
        self.e = e;
        self.repair = None;
        self.value_lock = None;
        self.lightness_lock = None;
        self.wheel_locks = Default::default();
        self.gesture = None;
        self.display = None;
        self.flats = FlatTools::default();
        self.preview = Preview::Normal;
        self.gamut_warning = false;
        self.mask_overlay = None;
        self.mirror_x = false;
        self.angle = 0.;
        self.view = CanvasAids::default();
        self.status.clear()
    }
    pub fn apply_prefs(&mut self, prefs: Preferences) {
        self.leave_cleanup_brush();
        self.merged = prefs.sampling.source != SampleSource::Current;
        self.tolerance = prefs.sample_tolerance;
        self.brush.rgb = prefs.fg;
        self.bg = prefs.bg;
        self.secondary_ink=false;
        let t = prefs.tool;
        self.prefs = prefs;
        self.imported = None;
        self.tool = Tool::Pan;
        self.set_tool(t);
        if let Some(preset) = self.prefs.active_imported.take()
            && preset.tool == t
            && preset.library_id.is_some()
            && self.apply_brush(&preset).is_err()
        {
            self.status = self.missing_custom().to_owned();
        }
    }
    pub fn settings_bytes(&mut self) -> Vec<u8> {
        self.remember();
        self.prefs.sampling.source = self.sample_source();
        self.prefs.sample_tolerance = self.tolerance;
        [self.prefs.fg,self.prefs.bg] = self.ink_slots();
        self.prefs.tool = self.tool;
        self.prefs.active_imported = self
            .imported
            .as_ref()
            .map(|b| self.current_brush(b.preset.name.clone()));
        serde_json::to_vec_pretty(&self.prefs).unwrap_or_default()
    }
    fn current_brush(&self, name: String) -> StoredBrush {
        StoredBrush {
            library_id: self.imported_id(),
            tip_controls: self.imported.as_ref().and_then(|b| b.preset.tip_controls),
            name,
            tool: self.tool,
            size: self.smart_cleanup.map_or(self.brush.diameter, |(_, original)| original),
            opacity: self.brush.opacity,
            dynamics: self.dynamics,
        }
    }
    fn remember(&mut self) {
        if self.tool.paints() && self.imported.is_none() {
            self.prefs
                .brushes
                .insert(self.tool.code().into(), self.current_brush(String::new()));
        }
    }
    pub fn start_cleanup_brush(&mut self, strength: u8) -> bool {
        if self.busy() || !self.prefs.assists || !self.e.can_cleanup_brush() {
            return false;
        }
        self.choose(Tool::Ink);
        self.smart_cleanup = Some((strength.clamp(1, 100), self.brush.diameter));
        self.brush.diameter = self.cleanup_size;
        true
    }
    pub fn cleanup_brush_strength(&self) -> Option<u8> {
        self.smart_cleanup.map(|(strength, _)| strength)
    }
    pub fn set_cleanup_brush_strength(&mut self, value: u8) {
        if let Some((strength, _)) = &mut self.smart_cleanup {
            *strength = value.clamp(1, 100);
        }
    }
    fn leave_cleanup_brush(&mut self) {
        if let Some((_, original)) = self.smart_cleanup.take() {
            self.cleanup_size = self.brush.diameter.clamp(1., 256.);
            self.brush.diameter = original;
        }
    }
    pub fn choose(&mut self, t: Tool) {
        if self.gesture.is_none() {
            self.leave_cleanup_brush();
            self.lasso_mode = LassoMode::Freehand;
            self.repair = None;
        }
        if !self.busy() && t == Tool::Bucket {
            self.flats.mode = FlatMode::Smart;
            if self.e.target() == Target::Divider {
                self.e.set_target(Target::Pixels);
            }
        }
        if t.paints() {
            self.resume_scene_draft();
        }
        self.set_tool(t)
    }
    fn set_tool(&mut self, t: Tool) {
        if self.gesture.is_some() || (t == self.tool && self.imported.is_none()) {
            return;
        }
        if self.e.quick_mask()
            && !t.paints()
            && !matches!(
                t,
                Tool::Pan | Tool::Rotate | Tool::Pick | Tool::Line | Tool::Box | Tool::Oval
            )
        {
            self.e.finish_quick_mask(true);
        }
        self.remember();
        self.imported = None;
        self.tool = t;
        if t.paints() {
            let (tip, d, size) = t.preset();
            self.brush.tip = tip;
            if let Some(b) = self.prefs.brushes.get(t.code()) {
                self.dynamics = b.dynamics;
                self.brush.diameter = b.size;
                self.brush.opacity = b.opacity
            } else {
                self.dynamics = d;
                self.brush.diameter = size;
                self.brush.opacity = if t == Tool::Marker { 150 } else { 255 }
            }
        }
    }
    pub fn resolve_foreground(&self, rgb: Rgb) -> Rgb {
        if let Some(base) = self.value_lock {
            return self.doc().glaze_color(rgb, base);
        }
        if self.lightness_lock.is_some() || self.wheel_locks.active() {
            let space = crate::spectrum::ColourSpace::new(self.doc());
            if let Some(c) = space.try_to_display(rgb) {
                let fallback = if self.wheel_locks.chroma.is_some() && c[0]==c[1] && c[1]==c[2] {
                    crate::spectrum::to_lch(space.to_display(self.brush.rgb))[2]
                } else { 0. };
                let held=self.wheel_locks.apply(c,self.lightness_lock,fallback);
                return space.try_to_working(held).unwrap_or(rgb);
            }
        }
        rgb
    }
    pub fn ink_slots(&self)->[Rgb;2] {
        if self.secondary_ink {[self.bg, self.brush.rgb]}else{[self.brush.rgb,self.bg]}
    }
    pub fn switch_ink(&mut self, secondary:bool) {
        if self.secondary_ink!=secondary{
            std::mem::swap(&mut self.brush.rgb,&mut self.bg);
            self.secondary_ink=secondary;
        }
    }
    pub fn color(&mut self, rgb: Rgb) {
        self.brush.rgb = self.resolve_foreground(rgb);
        if self.tool == Tool::Erase {
            self.choose(Tool::Ink)
        }
    }
    pub fn pick(&mut self, x: usize, y: usize) {
        let d = self.doc();
        let Some(color) = self.e.sample_from(x, y, self.sample_options()) else {
            self.status = self.sampling_warning().into();
            return;
        };
        let c = std::array::from_fn(|j| mix(d.settings.paper[j], color[j], color[3]));
        if self.status == self.sampling_warning() {
            self.status.clear();
        }
        self.color(c)
    }
    pub fn busy(&self) -> bool {
        self.gesture.is_some() || self.e.is_drawing()
    }
    pub fn is_brushing(&self) -> bool {
        self.e.is_drawing()
    }
    pub fn begin(&mut self, p: Sample, eraser: bool, combine: Option<Combine>) -> bool {
        self.begin_with_transparency(p, eraser, false, combine)
    }
    pub fn begin_with_transparency(
        &mut self,
        p: Sample,
        eraser: bool,
        transparent: bool,
        combine: Option<Combine>,
    ) -> bool {
        self.begin_with_input(p, eraser, transparent, combine, false)
    }
    /// A modifier can invert multiple-layer sampling for the current
    /// bucket/wand gesture. Neither release nor cancellation changes prefs.
    pub fn begin_with_input(
        &mut self,
        mut p: Sample,
        eraser: bool,
        transparent: bool,
        combine: Option<Combine>,
        toggle_sampling: bool,
    ) -> bool {
        if self.busy()
            || !p.valid()
            || p.x < 0.
            || p.y < 0.
            || p.x >= self.doc().w as f32
            || p.y >= self.doc().h as f32
        {
            return false;
        }
        self.repair = self.line_repair();
        let cleanup = self.cleanup_brush_strength().filter(|_| !eraser);
        if cleanup.is_some() && (!self.prefs.assists || !self.e.can_cleanup_brush()) {
            return false;
        }
        // In alpha mode transparent ink keeps the selected brush's stamp and dynamics.
        let alpha_mask = self.prefs.mask_alpha_brush
            && self.e.target() == Target::Mask
            && !self.e.quick_mask();
        let keep_tip = transparent && !eraser && self.tool.paints()
            && self.e.target() == Target::Pixels && !self.e.quick_mask();
        let eraser = eraser || cleanup.is_none() && transparent && self.tool.paints() && !alpha_mask;
        let tool = if eraser {
            Tool::Erase
        } else if self.repair.is_some() || cleanup.is_some() {
            Tool::Line
        } else {
            self.tool
        };
        if tool.paints() {
            self.resume_scene_draft();
        }
        if tool == Tool::Pan || tool == Tool::Rotate {
            return false;
        }
        let mut sampling = self.sample_options();
        let region_tool = tool == Tool::Wand || tool == Tool::Bucket && !self.smart_flats();
        if toggle_sampling && region_tool {
            sampling.source = if sampling.source == SampleSource::Current {
                SampleSource::Visible
            } else {
                SampleSource::Current
            };
        }
        if (region_tool || tool == Tool::Pick) && !self.e.sample_source_available(sampling)
        {
            self.status = self.sampling_warning().into();
            return false;
        }
        let mut b = self.brush;
        let dyns = self.dynamics;
        if eraser {
            b.tip = Tip::Eraser;
        }
        if tool.paints() && (!eraser || keep_tip) {
            b.diameter = self.effective_diameter([p.x, p.y], false);
        }
        p.pressure = p.pressure.clamp(0., 1.).powf(self.prefs.gamma);
        if self.status == self.overflow_warning() {
            self.status.clear();
        }
        let fence = if tool.paints() && self.prefs.brush_overflow
            && self.e.target() == Target::Pixels && !self.e.quick_mask()
        {
            let Some(fence) = self.e.brush_fence(p,self.prefs.brush_tolerance,self.prefs.brush_expand) else {
                self.status = self.overflow_warning().into();
                return false;
            };
            Some(fence)
        } else {
            None
        };
        if tool.paints()
            && !self.e.begin_guarded(
                b,
                dyns,
                p,
                if eraser && !keep_tip { None } else { self.imported.clone() },
                self.view.symmetry,
                self.bg,
                alpha_mask.then_some(if transparent || b.tip == Tip::Eraser { 0 } else { 255 }),
                fence,
                if keep_tip { self.brush.tip } else { b.tip },
            )
        {
            return false;
        }
        if tool == Tool::Pick {
            self.pick(p.x as usize, p.y as usize)
        }
        self.gesture = Some(Gesture {
            cleanup,
            tool,
            erase_fill: transparent,
            sampling,
            perspective: self.effective_ruler().stroke(
                [self.doc().width() as f32, self.doc().height() as f32],
                p,
                self.view.snap_enabled
                    && (tool.paints() || tool == Tool::Line && self.repair.is_none() && cleanup.is_none()),
            ),
            diameter: b.diameter,
            start: p,
            last: p,
            combine: combine.unwrap_or(self.combine),
            path: vec![[p.x, p.y]],
            repair_path: if self.repair.is_some() && tool == Tool::Line {
                vec![p]
            } else {
                vec![]
            },
        });
        true
    }
    pub fn update(&mut self, mut p: Sample) {
        if !p.valid() {
            return;
        }
        let Some(g) = self.gesture.as_mut() else {
            return;
        };
        if let Some(line) = &mut g.perspective {
            line.project(&mut p);
        }
        p.pressure = p.pressure.clamp(0., 1.).powf(self.prefs.gamma);
        if !g.repair_path.is_empty() && g.repair_path.len() < MAX_POINTS {
            g.repair_path.push(p);
            g.path.push([p.x, p.y]);
        }
        if (g.cleanup.is_some() || matches!(g.tool, Tool::Lasso | Tool::Bucket))
            && g.path.len() < 65536
            && (p.x - g.last.x).hypot(p.y - g.last.y) > 0.1
        {
            g.path.push([p.x, p.y])
        }
        if g.tool.paints() {
            if let Some(curve) = &g.perspective {
                curve.path(g.last,p,|q|self.e.push(q));
            }
            g.last=p;
            self.e.push(p)
        } else {
            g.last=p;
            if let Some(curve) = &g.perspective && g.tool==Tool::Line {
                g.path.truncate(1);
                curve.path(g.start,p,|q|g.path.push([q.x,q.y]));
                g.path.push([p.x,p.y]);
            }
        }
        if g.tool == Tool::Pick
            && p.x >= 0.
            && p.y >= 0.
            && p.x < self.e.doc().w as f32
            && p.y < self.e.doc().h as f32
        {
            self.pick(p.x as usize, p.y as usize)
        }
    }
    pub fn cancel(&mut self) {
        if self.gesture.is_none() {
            self.leave_cleanup_brush();
        }
        self.repair = None;
        self.gesture = None;
        self.e.cancel()
    }
    pub fn finish(&mut self) -> bool {
        let Some(g) = self.gesture.take() else {
            return false;
        };
        if g.tool.paints() {
            return self.finish_ink();
        }
        if let Some(strength) = g.cleanup {
            return self.e.cleanup_brush(&g.path, g.diameter.clamp(1., 256.), strength);
        }
        if let Some(repair) = self.repair
            && !g.repair_path.is_empty()
        {
            return self
                .e
                .repair_line(repair, &g.repair_path, self.brush.diameter);
        }
        let (x, y) = (g.start.x as usize, g.start.y as usize);
        let a = [g.start.x, g.start.y];
        let b = [g.last.x, g.last.y];
        let fg = self.fg();
        let bg = self.background();
        use Tool::*;
        match g.tool {
            Bucket if self.smart_flats() => self.finish_flats(&g.path, fg),
            Bucket => self.finish_bucket(&g.path, g.sampling, fg),
            Gradient | Radial => self.e.gradient(a, b, fg, bg, g.tool == Radial),
            Rect | Ellipse => self.e.select_rect(
                [
                    a[0].round() as i32,
                    a[1].round() as i32,
                    b[0].round() as i32,
                    b[1].round() as i32,
                ],
                g.tool == Ellipse,
                g.combine,
            ),
            Lasso => self.finish_lasso(g, fg),
            Wand => self.e.magic_wand_from(
                x, y, self.tolerance, g.sampling, self.prefs.sample_gap,
                self.prefs.sample_expand, self.prefs.wand_contiguous, g.combine,
            ),
            Line if g.perspective.is_some() && g.path.len()>2 => {
                let brush=Brush{tip:Tip::Ink,..self.brush};
                if !self.e.begin_symmetric(brush,Dynamics{stabilizer:0.,..Default::default()},Sample::new(a[0],a[1],1.),None,self.view.symmetry){return false;}
                for p in g.path.iter().skip(1){self.e.push(Sample::new(p[0],p[1],1.));}
                self.e.end()
            }
            Line | Box | Oval => {
                let shape = match g.tool {
                    Line => Shape::Line,
                    Box => Shape::Rectangle,
                    _ => Shape::Ellipse,
                };
                self.e.symmetric_shape(
                    shape,
                    a,
                    b,
                    Brush {
                        tip: Tip::Ink,
                        ..self.brush
                    },
                    Dynamics::default(),
                    self.view.symmetry,
                )
            }
            Move => {
                let (dx, dy) = ((b[0] - a[0]).round(), (b[1] - a[1]).round());
                (dx != 0. || dy != 0.)
                    && self
                        .e
                        .transform(Transform::translate(dx as f64, dy as f64), true)
            }
            _ => true,
        }
    }
    fn fg(&self) -> Rgba {
        let [r, g, b] = self.brush.rgb;
        [r, g, b, self.brush.opacity]
    }
    fn background(&self) -> Rgba {
        let [r, g, b] = self.bg;
        [r, g, b, self.brush.opacity]
    }
    pub fn gesture(&self) -> Option<GesturePath<'_>> {
        let g = self.gesture.as_ref()?;
        Some((
            g.tool,
            [g.start.x, g.start.y],
            [g.last.x, g.last.y],
            &g.path,
        ))
    }
    pub fn choose_layer(&mut self, i: usize) -> bool {
        if self.busy() || !self.e.select(i) {
            return false;
        }
        self.repair = None;
        self.leave_cleanup_brush();
        if self.preview == Preview::Mask {
            self.e.invalidate()
        }
        true
    }
    pub fn active_bounds(&self) -> [usize; 4] {
        crate::workbench::commands::active_bounds(&self.e)
    }
}
