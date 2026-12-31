//! The workspace lives in a per-device file. Editor panels can be docked
//! independently, hidden or moved to a native, resizable tool window.
use super::*;
use serde::{Deserialize, Serialize};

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
            Self::SubView => crate::migration::tr(l, ["參考圖", "参考图", "サブビュー", "Sub view", "서브 뷰"]),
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
impl Float {
    pub fn area(self) -> RECT {
        rect(self.pane.virtual_left(), 0, self.width, self.height)
    }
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
    pub(super) fn pane_visible(&self,p:Pane)->bool {
        !self.hidden.contains(&p)
            && (self.column(p).is_some_and(|idx|!self.columns[idx].collapsed)
                || self.floating.iter().any(|f|f.pane==p))
    }
    pub(super) fn reveal(&mut self,p:Pane){
        if self.hidden.contains(&p) {
            self.dock(p,p.home(),None);
        } else if let Some(idx)=self.column(p){
            self.columns[idx].collapsed=false;
        }
    }
    fn migrate(&mut self) {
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
    fn valid(&self) -> bool {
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
#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Workspaces {
    #[serde(default)]
    pub(super) calibration:calibration::Profile,
    #[serde(default)]
    pub(super) pen:pen_keys::Bindings,
    #[serde(default)]
    pub(super) rows:std::collections::BTreeMap<String, Vec<i64>>,
    #[serde(default)]
    pub colors: colors_panel::ColorSettings,
    pub current: Arrangement,
    pub named: Vec<(String, Arrangement)>,
}
impl Workspaces {
    pub fn from_data(data: &[u8]) -> Option<Self> {
        if data.len() > 256 * 1024 {
            return None;
        }
        let mut v: Self = serde_json::from_slice(data).ok()?;
        v.current.migrate();
        for (_, saved) in &mut v.named {
            saved.migrate();
        }
        v.colors.normalize();
        (v.current.valid()
            && v.named.len() <= 24
            && v.named
                .iter()
                .all(|(n, w)| n.len() <= 90 && !n.is_empty() && w.valid()))
        .then_some(v)
    }
    pub fn snapshot(&mut self, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() || name.len() > 90 {
            return false;
        }
        if let Some((_, v)) = self.named.iter_mut().find(|(n, _)| n == name) {
            *v = self.current.clone();
            return true;
        }
        if self.named.len() >= 24 {
            return false;
        }
        self.named.push((name.into(), self.current.clone()));
        true
    }
    pub fn menu(&self, l: Lang, visible:impl Fn(Pane)->bool) -> Menu {
        let mut m = Menu::new(
            "workspaces",
            l.text("工作區", "ワークスペース", "Workspace"),
        );
        m.add(
            "ws.save",
            l.text(
                "登錄目前工作區…",
                "ワークスペースを登録…",
                "Save workspace…",
            ),
        );
        m.add(
            "ws.reset",
            l.text("還原預設布局", "初期配置に戻す", "Restore default layout"),
        );
        m.add(
            "ws.collect",
            l.text(
                "收回所有浮動面板",
                "フローティングを戻す",
                "Dock all floating panels",
            ),
        );
        for (i, (n, _)) in self.named.iter().enumerate() {
            m.add(&format!("ws.load.{i}"), n).divider = i == 0;
        }
        if !self.named.is_empty() {
            m.add(
                "ws.remove",
                l.text("移除已存配置…", "登録を削除…", "Remove saved layout…"),
            );
        }
        for (i, p) in Pane::ALL.into_iter().enumerate() {
            m.mark(
                &format!("ws.toggle.{i}"),
                p.title(l),
                visible(p),
            )
            .divider = i == 0
        }
        m
    }
}
#[derive(Clone, Copy)]
pub struct Zone {
    pub pane: Pane,
    pub rect: RECT,
    pub col: Option<usize>,
}
pub struct Regions {
    pub left: i32,
    pub right: i32,
    pub panels: Vec<Zone>,
    pub columns: [Option<RECT>; 4],
}
impl Regions {
    pub fn calculate(layout: &Arrangement, w: i32, h: i32) -> Self {
        let height = (h - STATUS - 42).max(160);
        let mut out = Self {
            left: DK_RAIL,
            right: w,
            panels: vec![],
            columns: [None; 4],
        };
        let widths = layout.columns.each_ref().map(|c| {
            if c.stack.is_empty() {
                0
            } else if c.collapsed {
                14
            } else {
                c.width
            }
        });
        let wanted = widths.iter().sum::<i32>();
        let space = (w - DK_RAIL - 288).max(1);
        let scale = if wanted > space {
            space as f32 / wanted as f32
        } else {
            1.
        };
        for idx in [0, 1, 3, 2] {
            let col = &layout.columns[idx];
            if col.stack.is_empty() {
                continue;
            }
            let width = if col.collapsed {
                14
            } else {
                ((col.width as f32 * scale) as i32).max(121)
            };
            let x = if idx < 2 {
                let x = out.left;
                out.left += width;
                x
            } else {
                out.right -= width;
                out.right
            };
            out.columns[idx] = Some(rect(x, 27, width, height + 15));
            if col.collapsed {
                continue;
            }
            let mut y = 42;
            let mut weight = col.stack.iter().map(|s| s.weight as i32).sum::<i32>();
            let mut remaining = height;
            let mut mins = col.stack.iter().map(|s| s.pane.min_h()).sum::<i32>();
            let compress = (height as f32 / mins as f32).min(1.);
            let heights: Vec<i32> = col
                .stack
                .iter()
                .map(|s| (s.pane.min_h() as f32 * compress) as i32)
                .collect();
            mins = heights.iter().sum();
            for (s, min) in col.stack.iter().zip(heights) {
                let height =
                    (remaining * s.weight as i32 / weight).clamp(min, remaining - mins + min);
                out.panels.push(Zone {
                    pane: s.pane,
                    rect: rect(x, y, width, height),
                    col: Some(idx),
                });
                weight -= s.weight as i32;
                remaining -= height;
                mins -= min;
                y += height
            }
        }
        for f in &layout.floating {
            out.panels.push(Zone {
                pane: f.pane,
                rect: f.area(),
                col: None,
            })
        }
        out
    }
    pub fn area(&self, p: Pane) -> Option<RECT> {
        self.panels.iter().find(|z| z.pane == p).map(|z| z.rect)
    }
    pub fn zone(&self, x: i32, y: i32) -> Option<Zone> {
        self.panels.iter().copied().find(|z| hit(z.rect, x, y))
    }
    pub fn placement(&self, p: Pane, x: i32, y: i32) -> Option<(usize, Option<(Pane, bool)>)> {
        if let Some(z) = self.zone(x, y)
            && let Some(col) = z.col
        {
            return Some((col, Some((z.pane, y > (z.rect.top + z.rect.bottom) / 2))));
        }
        for (i, r) in self.columns.iter().enumerate() {
            if r.is_some_and(|r| hit(r, x, y)) {
                return Some((i, None));
            }
        }
        if (self.left..self.left + 38).contains(&x) {
            return Some((1, None));
        }
        if (self.right - 38..self.right).contains(&x) {
            return Some((2, None));
        }
        if y < DARK_HEADER && x >= 0 {
            return Some((p.home(), None));
        }
        None
    }
}
impl App {
    pub fn regions(&self) -> Regions {
        Regions::calculate(&self.spaces.current, self.w, self.h)
    }
    pub fn workspace_changed(&mut self) {
        self.windows_dirty = true;
        self.save_due = true;
        self.show_active();
    }
    pub(super) fn palette_checked(&self,p:Pane)->bool{
        self.painter() && !self.focus && self.spaces.current.pane_visible(p)
            && !(p==Pane::Layers && self.history)
    }
    pub fn pane_menu(&self, p: Pane) -> Menu {
        let l = self.work.lang();
        let mut m = Menu::new("panel", p.title(l));
        for (i, title) in [
            l.text("靠左側", "左端に配置", "Dock left"),
            l.text("靠左內側", "左内側に配置", "Dock inner left"),
            l.text("靠右內側", "右内側に配置", "Dock inner right"),
            l.text("靠右側", "右端に配置", "Dock right"),
        ]
        .into_iter()
        .enumerate()
        {
            m.mark(
                &format!("pin.{i}"),
                title,
                self.spaces.current.column(p) == Some(i),
            );
        }
        m.add(
            "float",
            l.text("獨立浮動視窗", "フローティング", "Float in window"),
        )
        .divider = true;
        m.add("up", l.text("面板上移", "上へ移動", "Move up"));
        m.add("down", l.text("面板下移", "下へ移動", "Move down"));
        m.add("hide", l.text("隱藏面板", "パレットを隠す", "Hide panel"));
        m.add(
            "spaces",
            l.text("工作區…", "ワークスペース…", "Workspaces…"),
        )
        .divider = true;
        m
    }
    pub unsafe fn pane_action(&mut self, h: HWND, p: Pane) {
        if let Some(item) = dialogs::popup(h, &self.pane_menu(p), None) {
            match item.key.as_str() {
                "spaces" => self.show_menu(h, "workspaces", None),
                "hide" => self.spaces.current.hide(p),
                "float" => {
                    let mut pt = POINT::default();
                    GetCursorPos(&mut pt);
                    self.spaces.current.float(p, pt.x - 90, pt.y - 16)
                }
                "up" | "down" => self.spaces.current.reorder(p, item.key == "up"),
                s if s.starts_with("pin.") => {
                    if let Ok(i) = s[4..].parse() {
                        self.spaces.current.dock(p, i, None)
                    }
                }
                _ => (),
            }
            self.workspace_changed()
        }
    }
    pub fn drop_panel(&mut self, p: Pane, x: i32, y: i32) {
        if let Some((to, at)) = self.regions().placement(p, x, y) {
            self.spaces.current.dock(p, to, at)
        } else {
            let mut pt = POINT {
                x: x * self.dpi / 96,
                y: y * self.dpi / 96,
            };
            if !self.hwnd.is_null() {
                unsafe {
                    ClientToScreen(self.hwnd, &mut pt);
                }
            }
            self.spaces.current.float(p, pt.x - 55, pt.y - 20);
        }
        self.workspace_changed();
    }
}
