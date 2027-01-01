//! The workspace lives in a per-device file. Editor panels can be docked
//! independently, hidden or moved to a native, resizable tool window.
use super::*;
use serde::{Deserialize, Serialize};

pub use irism_core::workbench::workflow::{Arrangement, Pane};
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
            && v.named.len() <= irism_core::workbench::workflow::DESK_LIMIT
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
        if self.named.len() >= irism_core::workbench::workflow::DESK_LIMIT {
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
                rect: rect(f.pane.virtual_left(), 0, f.width, f.height),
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
