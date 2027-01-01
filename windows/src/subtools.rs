//! Paint-tool families share one row model in docked and floating palettes.
//! Catalogue decoding and thumbnail reads run on a single per-library worker.
use super::*;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, mpsc};
pub(crate) mod bucket;


pub(super) const READY: u32 = WM_APP + 153;
const CAPACITY: usize = 256;

enum Update {
    List(Arc<[BrushSummary]>),
    Stamp(i64, Option<Arc<[u8]>>),
}
struct Loader {
    requests: mpsc::SyncSender<i64>,
    replies: mpsc::Receiver<Update>,
}
struct Stamp {
    alpha: Arc<[u8]>,
    pixels: RefCell<(u32, u32, Vec<u32>)>,
}

#[derive(Default)]
pub(super) struct Shelf {
    entries: Arc<[BrushSummary]>,
    groups: [Vec<usize>; Tool::BRUSHES.len()],
    by_id: HashMap<i64, usize>,
    loader: Option<Loader>,
    pending: RefCell<HashSet<i64>>,
    stamps: HashMap<i64, Option<Stamp>>,
    order: VecDeque<i64>,
}

fn group(tool: Tool) -> usize {
    Tool::BRUSHES
        .iter()
        .position(|&t| t == tool)
        .expect("paint tool")
}

impl Shelf {
    fn open(path: PathBuf, hwnd: HWND, starter: Option<Lang>, language:Lang) -> Self {
        if starter.is_none() && !path.is_file() {
            return Self::default();
        }
        let (requests, queue) = mpsc::sync_channel::<i64>(CAPACITY);
        let (tx, replies) = mpsc::channel();
        let window = hwnd as usize;
        let task = thread::Builder::new()
            .name("irism-subtools".into())
            .spawn(move || {
                let Ok(mut db) = BrushLibrary::open(&path) else {
                    return;
                };
                // Keep the artist's existing catalogue usable even if a
                // read-only workspace cannot install the optional brushes.
                if let Some(lang) = starter {
                    let _ = db.install_essentials(lang);
                }
                let db=db.in_language(language);
                let Ok(entries) = db.catalogue() else {
                    return;
                };
                let wake = || {
                    if window != 0 {
                        unsafe {
                            PostMessageW(window as HWND, READY, 0, 0);
                        }
                    }
                };
                if tx.send(Update::List(entries)).is_err() {
                    return;
                }
                wake();
                while let Ok(id) = queue.recv() {
                    let pixels = db.preview_cached(id).ok();
                    if tx.send(Update::Stamp(id, pixels)).is_err() {
                        break;
                    }
                    wake();
                }
            });
        let loader = task.ok().map(|_| Loader { requests, replies });
        Self {
            loader,
            ..Self::default()
        }
    }
    pub(super) fn install(&mut self, entries: Arc<[BrushSummary]>) {
        self.groups = Default::default();
        self.by_id.clear();
        self.entries = entries;
        for (index, entry) in self.entries.iter().enumerate() {
            let category = entry.category();
            if !category.paints() {
                continue;
            }
            self.groups[group(category)].push(index);
            self.by_id.insert(entry.id, index);
        }
    }
    pub(super) fn entry(&self, id: i64) -> Option<&BrushSummary> {
        self.entries.get(*self.by_id.get(&id)?)
    }
    pub(super) fn count(&self, t: Tool) -> usize {
        self.groups[group(t)].len() + 1
    }
    pub(super) fn row(&self, t: Tool, index: usize) -> Option<Click> {
        if index == 0 {
            return Some(Click::SubTool(t));
        }
        let entry = self.entries.get(*self.groups[group(t)].get(index - 1)?)?;
        Some(Click::LibraryBrush(entry.id))
    }
    fn selected_index(&self, t: Tool, id: i64) -> Option<usize> {
        let index = self.by_id.get(&id)?;
        self.groups[group(t)]
            .binary_search(index)
            .ok()
            .map(|i| i + 1)
    }
    fn receive(&mut self) -> (bool, bool) {
        let (mut changed, mut list) = (false, false);
        while let Some(update) = self
            .loader
            .as_ref()
            .and_then(|loader| loader.replies.try_recv().ok())
        {
            changed = true;
            match update {
                Update::List(entries) => {
                    self.install(entries);
                    list = true;
                }
                Update::Stamp(id, pixels) => {
                    self.pending.get_mut().remove(&id);
                    if self.order.len() == CAPACITY
                        && let Some(old) = self.order.pop_front()
                    {
                        self.stamps.remove(&old);
                    }
                    self.order.push_back(id);
                    self.stamps.insert(
                        id,
                        pixels.filter(|p| p.len() == 224 * 48).map(|alpha| Stamp {
                            alpha,
                            pixels: RefCell::new(Default::default()),
                        }),
                    );
                }
            }
        }
        (changed, list)
    }
    fn request(&self, id: i64) {
        if self.stamps.contains_key(&id) {
            return;
        }
        if let Some(loader) = &self.loader {
            let mut pending = self.pending.borrow_mut();
            if !pending.contains(&id) && loader.requests.try_send(id).is_ok() {
                pending.insert(id);
            }
        }
    }
    pub(super) unsafe fn draw(&self, id: i64, dc: HDC, r: RECT, bg: u32, ink: u32) {
        let Some(Some(stamp)) = self.stamps.get(&id) else {
            self.request(id);
            return;
        };
        let mut cached = stamp.pixels.borrow_mut();
        let (old_bg, old_ink, pixels) = &mut *cached;
        if *old_bg != bg || *old_ink != ink || pixels.is_empty() {
            *old_bg = bg;
            *old_ink = ink;
            pixels.clear();
            pixels.extend(stamp.alpha.iter().map(|&a| {
                let a = u32::from(a);
                let channel = |s: u32| {
                    ((((ink >> s) & 255) * a + ((bg >> s) & 255) * (255 - a) + 127) / 255) << s
                };
                channel(0) | channel(8) | channel(16)
            }));
        }
        paint::dib(dc, r, 224, 48, pixels.as_ptr().cast(), true);
    }
}

impl App {
    pub(super) fn reload_subtools(&mut self) {
        self.load_subtools(None);
    }
    pub(super) fn load_subtools(&mut self, starter: Option<Lang>) {
        let mut next = Shelf::open(self.session.with_file_name("brushes.sqlite3"), self.hwnd, starter, starter.unwrap_or_else(||self.work.lang()));
        // Keep the current rows clickable while refreshing after an import.
        if next.loader.is_some() {
            next.entries = std::mem::take(&mut self.shelf.entries);
            next.by_id = std::mem::take(&mut self.shelf.by_id);
            next.groups = std::mem::take(&mut self.shelf.groups);
        }
        self.shelf = next;
        self.sub_scroll = 0;
    }
    pub(super) fn poll_subtools(&mut self) -> bool {
        if self.drag != Drag::Idle || self.work.busy() {
            return false;
        }
        let (changed, list) = self.shelf.receive();
        if list {
            self.reveal_subtool();
        }
        changed
    }
    pub(super) fn brush_group(&self) -> Tool {
        self.work
            .imported_id()
            .and_then(|id| self.shelf.entry(id))
            .map_or(self.work.tool, BrushSummary::category)
    }
    pub(super) fn subtool_count(&self) -> usize {
        let t = self.brush_group();
        if t == Tool::Bucket {
            BucketMode::ALL.len()
        } else if t.paints() {
            self.shelf.count(t)
        } else {
            Dock::subtools(self).len()
        }
    }
    pub(super) fn reveal_subtool(&mut self) {
        let t = self.brush_group();
        if !t.paints() {
            self.sub_scroll = 0;
            return;
        }
        let Some(id) = self.work.imported_id() else {
            self.sub_scroll = self.row_order().and_then(|v|v.iter().position(|id|*id==0)).unwrap_or(0).saturating_sub(self.dock().brush_rows.saturating_sub(1));
            return;
        };
        let Some(index) = self.shelf.selected_index(t, id) else {
            return;
        };
        let index=self.row_order().and_then(|v|v.iter().position(|&saved|saved==id)).unwrap_or(index);
        let rows = self.dock().brush_rows.max(1);
        let offset = self
            .sub_scroll
            .min(self.shelf.count(t).saturating_sub(rows));
        self.sub_scroll = offset.min(index).max((index + 1).saturating_sub(rows));
        if self.flow.last_brush[group(t)] != Some(id) {
            self.flow.last_brush[group(t)] = Some(id);
            self.save_due = true;
        }
    }
    pub(super) fn select_tip(&mut self, id: i64) -> bool {
        if self.work.busy() {
            return false;
        }
        if self.work.imported_id() != Some(id)
            && let Err(e) = self.work.select_library_brush(id)
        {
            self.status = e.message(self.work.lang()).to_string();
            return false;
        }
        self.transparent = false;
        self.status = self.work.brush_title().to_string();
        self.reveal_subtool();
        self.save_due = true;
        true
    }
    pub(super) fn choose_group(&mut self, t: Tool, restore: bool) {
        if self.work.busy() {
            return;
        }
        self.cancel_polygon();
        if t.paints() {
            let index = group(t);
            if restore
                && let Some(id) = self.flow.last_brush[index]
                && self
                    .shelf
                    .entry(id)
                    .is_none_or(|entry| entry.category() == t)
                && self.select_tip(id)
            {
                return;
            }
            self.flow.last_brush[index] = None;
        }
        self.work.choose(t);
        self.sub_scroll = 0;
        self.transparent = false;
        self.save_due = true;
    }
    pub(super) fn group_menu(&self) -> Menu {
        let l = self.work.lang();
        let mut m = Menu::new("brush.groups", category_title(l));
        m.add("brush.library", search_title(l));
        for t in Tool::BRUSHES {
            let title = format!("{}  ({})", t.title(l), self.shelf.count(t));
            let key = format!("tool.{}", t.code());
            let entry = m.mark(&key, &title, self.brush_group() == t);
            entry.divider = t == Tool::Ink;
            if let Some(k) = ('A'..='Z')
                .map(|c| c.to_string())
                .find(|s| self.work.prefs.shortcut(s).as_deref() == Some(&key))
            {
                entry.shortcut = k;
            }
        }
        m
    }
}
pub(super) fn search_title(l: Lang) -> &'static str {
    match l {
        Lang::Zh => "搜尋筆刷",
        Lang::ZhHans => "搜索笔刷",
        Lang::Ja => "ブラシを検索",
        Lang::Ko => "브러시 검색",
        Lang::En => "Search brushes",
    }
}
pub(super) fn location(l: Lang) -> &'static str {
    match l {
        Lang::Zh => "筆刷已按筆種列在「輔助工具」。可按「搜尋筆刷」跨類搜尋。",
        Lang::ZhHans => "笔刷已按笔种列在“辅助工具”。可按“搜索笔刷”跨类搜索。",
        Lang::Ja => {
            "ブラシは「サブツール」で種類別に表示されます。「ブラシを検索」で全種類を検索できます。"
        }
        Lang::Ko => {
            "보조 도구에 종류별로 표시됩니다. 브러시 검색으로 모든 종류를 찾을 수 있습니다."
        }
        Lang::En => "Brushes are grouped in Sub tool. Search brushes looks across all categories.",
    }
}
pub(super) fn category_title(l: Lang) -> &'static str {
    match l {
        Lang::Zh => "筆刷分類",
        Lang::ZhHans => "笔刷分类",
        Lang::Ja => "ブラシ分類",
        Lang::Ko => "브러시 종류",
        Lang::En => "Brush category",
    }
}
mod reorder;
