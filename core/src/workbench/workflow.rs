//! The desktop guide and native workspace shelves share semantic keys.
//! WorkflowKind is stored in IRSP. Stage selections and panel layouts are
//! local UI preferences and must never rewrite a document by themselves.
use crate::{Lang, WorkflowKind};
use serde::{Deserialize, Serialize};
use serde_json::json;
pub type Names = [&'static str; 5];
pub fn tr(l: Lang, s: Names) -> &'static str {
    s[match l {
        Lang::Zh => 0,
        Lang::ZhHans => 1,
        Lang::Ja => 2,
        Lang::En => 3,
        Lang::Ko => 4,
    }]
}

// Stable semantic keys keep comics and illustrations independent even for
// common stages. Indices are only used to cross the current workflow UI.
pub const ART: [(&str, Names); 7] = [
    ("art.compose", ["構圖", "构图", "構図", "Compose", "구도"]),
    ("art.draft", ["草稿", "草稿", "ラフ", "Sketch", "스케치"]),
    (
        "art.cleanup",
        ["清稿", "清稿", "清書", "Clean lines", "선 정리"],
    ),
    ("art.flats", ["底色", "底色", "下塗り", "Flats", "밑색"]),
    ("art.color", ["上色", "上色", "彩色", "Colour", "채색"]),
    (
        "art.lighting",
        ["光影", "光影", "光と影", "Light", "빛과 그림자"],
    ),
    ("art.polish", ["打磨", "打磨", "仕上げ", "Polish", "마무리"]),
];
pub const COMIC: [(&str, Names); 6] = [
    ("comic.pages", ["分頁", "分页", "ページ", "Pages", "페이지"]),
    (
        "comic.frames",
        ["分格", "分格", "コマ割り", "Panels", "칸 나누기"],
    ),
    ("comic.draft", ART[1].1),
    ("comic.cleanup", ART[2].1),
    (
        "comic.dialogue",
        ["對白", "对白", "セリフ", "Dialogue", "대사"],
    ),
    ("comic.tone", ["網點", "网点", "トーン", "Tone", "스크린톤"]),
];
pub fn stages(kind: WorkflowKind) -> &'static [(&'static str, Names)] {
    match kind {
        WorkflowKind::Blank => &[],
        WorkflowKind::Illustration => &ART,
        WorkflowKind::Comic => &COMIC,
    }
}
// The tutor accepts free text; use an editable, localised painting task
// rather than handing it a UI heading such as "Pages" or "Colour".
pub fn practice(l: Lang, key: &str) -> &'static str {
    tr(
        l,
        match key {
            "art.compose" | "comic.pages" => [
                "草稿的大明暗",
                "草稿的大明暗",
                "ラフの明暗",
                "Sketch light and dark masses",
                "스케치 명암",
            ],
            "art.draft" | "comic.draft" => ["草稿", "草稿", "ラフ", "Sketch", "스케치"],
            "art.cleanup" | "comic.cleanup" | "comic.frames" | "comic.dialogue" => [
                "清理線稿",
                "清理线稿",
                "線画を清書",
                "Clean up line art",
                "선화 정리",
            ],
            "art.flats" => [
                "大面積鋪底色",
                "大面积铺底色",
                "広い面の下塗り",
                "Block in flat colour",
                "넓은 면 밑색",
            ],
            "art.color" => [
                "用冷暖色塑造體積",
                "用冷暖色塑造体积",
                "色味で立体感を描く",
                "Model with warm and cool tints",
                "색온도로 입체감 표현",
            ],
            "art.lighting" => [
                "塑造明暗分組",
                "塑造明暗分组",
                "陰影付け",
                "Shading",
                "명암",
            ],
            "comic.tone" => [
                "細化顆粒肌理",
                "细化颗粒肌理",
                "粒の質感を仕上げる",
                "Detail the grain",
                "입자 디테일",
            ],
            _ => [
                "細化高光",
                "细化高光",
                "ハイライトの仕上げ",
                "Finishing highlights",
                "하이라이트 마무리",
            ],
        },
    )
}

pub const WORKFLOWS: [(&str, WorkflowKind); 3] = [
    ("desk.guide.illustration", WorkflowKind::Illustration),
    ("desk.guide.comic", WorkflowKind::Comic),
    ("desk.guide.blank", WorkflowKind::Blank),
];
pub const COMIC_STEPS: [&str; 6] = [
    "desk.guide.pages",
    "desk.guide.frames",
    "desk.guide.draft",
    "desk.guide.cleanup",
    "desk.guide.dialogue",
    "desk.guide.tone",
];
pub fn steps(kind: WorkflowKind) -> &'static [&'static str] {
    match kind {
        WorkflowKind::Blank => &[],
        WorkflowKind::Illustration => &ART_STEPS,
        WorkflowKind::Comic => &COMIC_STEPS,
    }
}
pub const ART_STEPS: [&str; 7] = [
    "desk.guide.compose",
    "desk.guide.draft",
    "desk.guide.cleanup",
    "desk.guide.flats",
    "desk.guide.color",
    "desk.guide.lighting",
    "desk.guide.polish",
];
pub const OPTIONS: [&str; 7] = [
    "desk.guide.step.0",
    "desk.guide.step.1",
    "desk.guide.step.2",
    "desk.guide.step.3",
    "desk.guide.step.4",
    "desk.guide.step.5",
    "desk.guide.step.6",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pane {
    Brush,
    Properties,
    Sizes,
    Navigator,
    Swatches,
    Wheel,
    Layers,
    Sliders,
    Intermediate,
    Approximate,
    ColorHistory,
    Mixing,
    SubView,
    Info,
}
impl Pane {
    pub const ALL: [Pane; 14] = [
        Self::Brush,
        Self::Properties,
        Self::Sizes,
        Self::Navigator,
        Self::Swatches,
        Self::Wheel,
        Self::Layers,
        Self::Sliders,
        Self::Intermediate,
        Self::Approximate,
        Self::ColorHistory,
        Self::Mixing,
        Self::SubView,
        Self::Info,
    ];
    pub fn title(self, l: Lang) -> &'static str {
        match self {
            Self::Brush => l.text("輔助工具", "サブツール", "Sub tool"),
            Self::Properties => l.text("工具屬性", "ツールプロパティ", "Tool property"),
            Self::Sizes => l.text("筆刷尺寸", "ブラシサイズ", "Brush size"),
            Self::Navigator => l.text("導航器", "ナビゲーター", "Navigator"),
            Self::Swatches => l.text("色板", "カラーセット", "Colour set"),
            Self::Wheel => l.text("色環", "カラーサークル", "Colour wheel"),
            Self::Layers => l.text("圖層", "レイヤー", "Layers"),
            Self::Sliders => l.text("顏色滑桿", "カラースライダー", "Colour slider"),
            Self::Intermediate => l.text("中間色", "中間色", "Intermediate colour"),
            Self::Approximate => l.text("近似色", "近似色", "Approximate colour"),
            Self::ColorHistory => l.text("顏色歷史記錄", "カラーヒストリー", "Colour history"),
            Self::Mixing => l.text("色彩混合", "色混ぜ", "Colour mixing"),
            Self::SubView => tr(l, ["參考圖", "参考图", "サブビュー", "Sub view", "서브 뷰"]),
            Self::Info => l.text("資訊", "情報", "Information"),
        }
    }
    pub fn min_h(self) -> i32 {
        match self {
            Self::Brush => 126,
            Self::Properties => 200,
            Self::Sizes => 60,
            Self::Navigator => 138,
            Self::Swatches => 140,
            Self::Wheel => 248,
            Self::Layers => 182,
            Self::Sliders => 128,
            Self::Intermediate | Self::Approximate => 150,
            Self::ColorHistory => 98,
            Self::Mixing | Self::SubView => 180,
            Self::Info => 136,
        }
    }
    pub fn home(self) -> usize {
        match self {
            Self::Brush | Self::Properties | Self::Sizes => 0,
            Self::Navigator | Self::Swatches | Self::Wheel => 2,
            Self::Layers | Self::Info => 3,
            _ => 1,
        }
    }
    pub fn virtual_left(self) -> i32 {
        -6000 - 5000 * self as i32
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Slot {
    pub pane: Pane,
    pub weight: u32,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Column {
    pub width: i32,
    pub collapsed: bool,
    pub stack: Vec<Slot>,
}
impl Column {
    fn new(width: i32, entries: &[(Pane, u32)]) -> Self {
        Self {
            width,
            collapsed: false,
            stack: entries
                .iter()
                .map(|&(pane, weight)| Slot { pane, weight })
                .collect(),
        }
    }
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Float {
    pub pane: Pane,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Arrangement {
    pub columns: [Column; 4],
    pub floating: Vec<Float>,
    pub hidden: Vec<Pane>,
}
impl Default for Arrangement {
    fn default() -> Self {
        use Pane::*;
        Self {
            columns: [
                Column::new(174, &[(Brush, 53), (Properties, 33), (Sizes, 14)]),
                Column::new(178, &[]),
                Column::new(215, &[(Navigator, 27), (Swatches, 23), (Wheel, 50)]),
                Column::new(210, &[(Layers, 100)]),
            ],
            floating: vec![],
            hidden: Pane::ALL[7..].to_vec(),
        }
    }
}
impl Arrangement {
    pub fn pane_visible(&self, p: Pane) -> bool {
        !self.hidden.contains(&p)
            && (self
                .column(p)
                .is_some_and(|idx| !self.columns[idx].collapsed)
                || self.floating.iter().any(|f| f.pane == p))
    }
    pub fn reveal(&mut self, p: Pane) {
        if self.hidden.contains(&p) {
            self.dock(p, p.home(), None);
        } else if let Some(idx) = self.column(p) {
            self.columns[idx].collapsed = false;
        }
    }
    pub fn migrate(&mut self) {
        // New optional panes start hidden in every saved layout. Older
        // layouts must still account for the original seven panes.
        for &p in &Pane::ALL[7..] {
            if self.column(p).is_none()
                && !self.hidden.contains(&p)
                && !self.floating.iter().any(|f| f.pane == p)
            {
                self.hidden.push(p);
            }
        }
    }
    pub fn valid(&self) -> bool {
        let mut seen = [false; Pane::ALL.len()];
        let mut take = |p: Pane| !std::mem::replace(&mut seen[p as usize], true);
        self.columns.iter().all(|c| {
            (142..=550).contains(&c.width)
                && c.stack
                    .iter()
                    .all(|s| (1..=100000).contains(&s.weight) && take(s.pane))
        }) && self.floating.iter().all(|f| {
            (144..=2400).contains(&f.width) && (60..=3600).contains(&f.height) && take(f.pane)
        }) && self.hidden.iter().copied().all(take)
            && seen.iter().all(|p| *p)
    }
    pub fn column(&self, p: Pane) -> Option<usize> {
        self.columns
            .iter()
            .position(|c| c.stack.iter().any(|s| s.pane == p))
    }
    fn detach(&mut self, p: Pane) {
        for col in &mut self.columns {
            col.stack.retain(|s| s.pane != p)
        }
        self.hidden.retain(|&k| k != p);
        self.floating.retain(|f| f.pane != p);
    }
    pub fn dock(&mut self, p: Pane, col: usize, where_: Option<(Pane, bool)>) {
        if col >= 4 || where_.is_some_and(|(q, _)| q == p) {
            return;
        }
        self.detach(p);
        let c = &mut self.columns[col];
        c.collapsed = false;
        let i = where_
            .and_then(|(q, below)| {
                c.stack
                    .iter()
                    .position(|s| s.pane == q)
                    .map(|i| i + usize::from(below))
            })
            .unwrap_or(c.stack.len());
        let weight = if c.stack.is_empty() {
            100
        } else {
            (c.stack.iter().map(|s| s.weight).sum::<u32>() / c.stack.len() as u32).max(1)
        };
        c.stack.insert(i, Slot { pane: p, weight });
    }
    pub fn float(&mut self, p: Pane, x: i32, y: i32) {
        self.detach(p);
        self.floating.push(Float {
            pane: p,
            x,
            y,
            width: if matches!(p, Pane::Mixing | Pane::SubView) {
                380
            } else {
                245
            },
            height: match p {
                Pane::Brush => 530,
                Pane::Properties => 332,
                Pane::Sizes => 230,
                Pane::Layers => 540,
                Pane::Swatches => 245,
                Pane::Mixing | Pane::SubView => 428,
                Pane::Info | Pane::Sliders | Pane::ColorHistory => 222,
                _ => 320,
            },
        })
    }
    pub fn hide(&mut self, p: Pane) {
        self.detach(p);
        self.hidden.push(p)
    }
    pub fn reorder(&mut self, p: Pane, up: bool) {
        if let Some(c) = self.column(p) {
            let list = &mut self.columns[c].stack;
            let i = list.iter().position(|s| s.pane == p).unwrap();
            let to = if up {
                i.saturating_sub(1)
            } else {
                (i + 1).min(list.len() - 1)
            };
            list.swap(i, to)
        }
    }
}

pub const QUICK_LIMIT: usize = 32;
pub const DESK_LIMIT: usize = 24;
pub const DEFAULT_QUICK: [&str; 9] = [
    "layer.add",
    "layer.duplicate",
    "layer.clip",
    "sel.none",
    "transform",
    "view.flip",
    "view.grey",
    "brush.library",
    "file.saveas",
];
pub fn commands_valid(command_count: usize, bar: &[usize], buttons: &[String]) -> bool {
    bar.len() <= command_count
        && bar.iter().all(|&i| i < command_count)
        && buttons.len() <= QUICK_LIMIT
        && buttons.iter().all(|s| {
            s.len() <= 70
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'))
        })
}
pub fn valid_name(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= 180 && !s.contains(['\0', '\n', '\r'])
}

/// Layout installation must preserve the receiving artist's calibration and UI language.
pub fn install_preferences(
    mut saved: crate::Preferences,
    current: &crate::Preferences,
) -> crate::Preferences {
    saved.gamma = current.gamma;
    saved.lang = current.lang;
    saved
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Chrome {
    pub tools: bool,
    pub commands: bool,
    pub tabs: bool,
}
impl Default for Chrome {
    fn default() -> Self {
        Self {
            tools: true,
            commands: true,
            tabs: true,
        }
    }
}
impl Chrome {
    pub fn toggle(&mut self, key: &str) -> bool {
        let value = match key {
            "desk.tools" => &mut self.tools,
            "desk.bar" => &mut self.commands,
            "desk.tabs" => &mut self.tabs,
            _ => return false,
        };
        *value = !*value;
        true
    }
}

pub fn guide_title(id: &str, lang: Lang) -> Option<&'static str> {
    [WorkflowKind::Illustration, WorkflowKind::Comic]
        .into_iter()
        .find_map(|kind| {
            let step = steps(kind).iter().position(|key| *key == id)?;
            Some(tr(lang, stages(kind)[step].1))
        })
}

/// Desktop preferences still contain two old composition toggles and a value
/// study switch. They jointly enable the single modern composition step.
pub fn enabled(
    kind: WorkflowKind,
    values: bool,
    legacy: [bool; 5],
    painting: [bool; 3],
    comics: [bool; 6],
) -> Vec<bool> {
    match kind {
        WorkflowKind::Blank => vec![],
        WorkflowKind::Illustration => {
            let mut flags = vec![values || legacy[0] || legacy[1]];
            flags.extend_from_slice(&legacy[2..]);
            flags.extend_from_slice(&painting);
            flags
        }
        WorkflowKind::Comic => comics.to_vec(),
    }
}

pub fn toggle_step(visible: &mut [bool], index: usize) -> bool {
    if index >= visible.len()
        || visible[index] && !visible.iter().enumerate().any(|(i, &v)| i != index && v)
    {
        return false;
    }
    visible[index] = !visible[index];
    true
}

pub fn previous(visible: &[bool], from: usize) -> Option<usize> {
    visible[..from.min(visible.len())].iter().rposition(|&v| v)
}
pub fn next(visible: &[bool], from: usize) -> Option<usize> {
    visible
        .get(from..)?
        .iter()
        .position(|&v| v)
        .map(|index| from + index)
}

const WORKSPACE_KINDS: [(WorkflowKind, &str, Names); 3] = [
    (
        WorkflowKind::Blank,
        "blank",
        [
            "自由繪圖",
            "自由绘图",
            "自由に描く",
            "Free drawing",
            "자유 그리기",
        ],
    ),
    (
        WorkflowKind::Illustration,
        "art",
        ["插畫", "插画", "イラスト", "Illustration", "일러스트"],
    ),
    (
        WorkflowKind::Comic,
        "comic",
        ["漫畫", "漫画", "マンガ", "Comics", "만화"],
    ),
];

/// The 0..7 slot IDs are already used by the deployed experimental clients'
/// brush databases. The semantic key, not a slot or localized label, is used
/// for independent per-workflow tool choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct StageTools {
    pub slot: u8,
    pub tool: u8,
    pub brush: u8,
}
pub fn tools_for(key: &str) -> Option<StageTools> {
    let (slot, tool, brush) = match key {
        "blank" | "comic.pages" => (0, 0, 0),
        "art.compose" => (5, 0, 13),
        "art.draft" | "comic.draft" => (1, 0, 13),
        "art.cleanup" | "comic.cleanup" => (2, 0, 10),
        "art.flats" => (6, 5, 0),
        "art.color" => (3, 0, 17),
        "art.lighting" => (7, 0, 16),
        "art.polish" => (4, 0, 11),
        "comic.frames" => (5, 20, 0),
        "comic.dialogue" => (6, 22, 0),
        "comic.tone" => (7, 0, 15),
        _ => return None,
    };
    Some(StageTools { slot, tool, brush })
}

/// Static, localized UI metadata only. No drawing, file path, workflow
/// preference, or installed brush name is included in this description.
pub fn catalog(lang: Lang) -> String {
    let workflows: Vec<_> = WORKSPACE_KINDS
        .iter()
        .enumerate()
        .map(|(id, &(kind, key, name))| {
            // Free drawing has no desktop guide action, but uses one preferences
            // slot to retain the last freehand tool on native clients.
            let free = [(key, name)];
            let phases = if kind == WorkflowKind::Blank {
                &free[..]
            } else {
                stages(kind)
            };
            let all = vec![true; phases.len()];
            let stages: Vec<_> = phases
                .iter()
                .enumerate()
                .map(|(i, &(key, titles))| {
                    let tools = tools_for(key).expect("unregistered stage");
                    json!({
                        "id":i,"key":key,"title":tr(lang,titles),
                        "slot":tools.slot,"tool":tools.tool,"brush":tools.brush,
                        "prev":previous(&all,i).unwrap_or(i),
                        "next":next(&all,i+1).unwrap_or(i),
                        "command":steps(kind).get(i).copied().unwrap_or_default(),
                    })
                })
                .collect();
            json!({"id":id,"key":key,"title":tr(lang,name),"stages":stages})
        })
        .collect();
    let desktop = Arrangement::default();
    let panes: Vec<_> = Pane::ALL
        .into_iter()
        .map(|p| {
            let home = p.home();
            let weight = desktop.columns[home]
                .stack
                .iter()
                .find(|slot| slot.pane == p)
                .map_or(100, |slot| slot.weight);
            json!({
                "id":p as usize,"key":p,"title":p.title(lang),"minHeight":p.min_h(),
                "column":home,"visible":desktop.pane_visible(p),"weight":weight
            })
        })
        .collect();
    let chrome = Chrome::default();
    json!({
        "version":1,"lang":lang.id(),"workflows":workflows,
        "columns":desktop.columns.map(|column|column.width),"panes":panes,
        "tools":chrome.tools,"commands":chrome.commands,"tabs":chrome.tabs,
        "quick":DEFAULT_QUICK
    })
    .to_string()
}
