//! A tab owns an Engine (undo, selection and current page), its view, native
//! revision and one independent recovery stream. Tools, clipboard, workspace
//! and the large presentation bitmap stay with the window.
use super::*;
use std::{fs, io, mem::swap};
mod store;
pub(crate) mod strip;
#[cfg(test)]
mod tests;
use store::{name_of, same_file};

#[derive(Default)]
pub(super) struct Documents {
    // In display order, excluding the active canvas held in App.work.
    parked: Vec<Canvas>,
    active: usize,
    pub(super) recent: Vec<PathBuf>,
}

struct Canvas {
    engine: Engine,
    session: PathBuf,
    origin: Option<(PathBuf, Revision)>,
    manual: Option<u64>,
    title: String,
    checkpoint: Checkpoint,
    zoom: f32,
    pan: (i32, i32),
    angle: f32,
    mirror: bool,
    aids: CanvasAids,
    helpers: bool,
    checkers: bool,
    preview: Preview,
    scroll: usize,
    history_scroll: usize,
}

impl Canvas {
    fn new(e: Engine, session: PathBuf, title: String) -> Self {
        let version = e.doc().version();
        Self {
            scroll: e.doc().active().saturating_sub(2),
            engine: e,
            session,
            title,
            origin: None,
            manual: None,
            checkpoint: Checkpoint::new(Some(version)),
            zoom: 0.,
            aids: CanvasAids::default(),
            pan: (0, 0),
            angle: 0.,
            mirror: false,
            helpers: true,
            checkers: false,
            preview: Preview::Normal,
            history_scroll: 0,
        }
    }
}

pub(super) struct Checkpoint {
    saved: Option<u64>,
    worker: Option<thread::JoinHandle<io::Result<u64>>>,
    retry: bool,
    pub(super) changed: Instant,
    pub(super) started: Instant,
}

impl Checkpoint {
    pub(super) fn new(saved: Option<u64>) -> Self {
        Self {
            saved,
            worker: None,
            retry: false,
            changed: Instant::now(),
            started: Instant::now(),
        }
    }

    fn poll(&mut self, wait: bool) -> Option<bool> {
        if !wait && !self.worker.as_ref()?.is_finished() {
            return None;
        }
        if let Ok(Ok(version)) = self.worker.take()?.join() {
            self.saved = Some(version);
            self.retry = false;
            Some(true)
        } else {
            self.changed = Instant::now();
            self.started = self.changed;
            self.retry = true;
            Some(false)
        }
    }

    fn schedule(&mut self, e: &Engine, path: &Path, parked: bool) -> io::Result<()> {
        if self.worker.is_none()
            && self.saved != Some(e.doc().version())
            && (!self.retry || self.started.elapsed().as_secs() >= 5)
            && (parked
                || self.changed.elapsed().as_millis() >= 650
                || self.started.elapsed().as_secs() >= 5)
            && let Some(snapshot) = e.snapshot()
        {
            let path = path.to_owned();
            self.started = Instant::now();
            self.worker = Some(thread::Builder::new().spawn(move || {
                snapshot.save(&path)?;
                Ok(snapshot.version())
            })?);
        }
        Ok(())
    }

    fn flush(&mut self, e: &Engine, path: &Path) -> io::Result<()> {
        self.poll(true);
        if e.is_drawing() {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        if self.saved != Some(e.doc().version()) || !path.is_file() {
            e.doc().save(path)?;
            self.saved = Some(e.doc().version());
            self.retry = false;
        }
        Ok(())
    }
}

impl App {
    // Keep working files, imports and recovered data. Older releases always
    // materialised one clean, untitled 2048-square canvas at launch.
    pub(super) fn prepare_launch(&mut self) {
        let d = self.work.doc();
        if self.documents.parked.is_empty() && self.origin.is_none()
            && self.manual == Some(0) && d.version()==0 && d.tile_count()==0
            && d.layer_count()==1 && d.page_count()==1 && d.workflow()==WorkflowKind::Blank
            && (self.checkpoint.saved.is_none() || d.width()==2048 && d.height()==2048) {
            self.home.active = true;
            self.screen.clear();
            self.screen.shrink_to_fit();
        }
    }

    fn tab_count(&self) -> usize {
        self.documents.parked.len() + usize::from(!self.home.active)
    }

    fn parked(&self, index: usize) -> Option<&Canvas> {
        if index == self.documents.active {
            return None;
        }
        self.documents
            .parked
            .get(index - usize::from(index > self.documents.active))
    }

    pub(crate) fn tab_info(&self, index: usize) -> (&str, bool) {
        if let Some(t) = self.parked(index) {
            (&t.title, t.manual != Some(t.engine.doc().version()))
        } else {
            (&self.title, self.manual != Some(self.work.doc().version()))
        }
    }

    // All per-canvas host state crosses this one boundary. Other tools can
    // extend Canvas and swap their document-scoped overlays here.
    fn exchange_document(&mut self, tab: &mut Canvas) {
        debug_assert!(!self.work.busy());
        swap(&mut self.work.e, &mut tab.engine);
        swap(&mut self.session, &mut tab.session);
        swap(&mut self.origin, &mut tab.origin);
        swap(&mut self.manual, &mut tab.manual);
        swap(&mut self.title, &mut tab.title);
        swap(&mut self.checkpoint, &mut tab.checkpoint);
        swap(&mut self.zoom, &mut tab.zoom);
        swap(&mut self.pan, &mut tab.pan);
        swap(&mut self.work.angle, &mut tab.angle);
        swap(&mut self.work.mirror_x, &mut tab.mirror);
        swap(&mut self.work.view, &mut tab.aids);
        swap(&mut self.work.helpers, &mut tab.helpers);
        swap(&mut self.work.checkers, &mut tab.checkers);
        swap(&mut self.work.preview, &mut tab.preview);
        swap(&mut self.scroll, &mut tab.scroll);
        swap(&mut self.history_scroll, &mut tab.history_scroll);
        self.last_click = None;
        self.hover = None;
        self.work.status.clear();
        let d = self.work.doc();
        self.screen.resize(d.width() * d.height() * 4, 255);
        // Even equal-sized documents can have different pixels at every tile.
        self.work.e.invalidate();
        self.show_active();
        self.status = self
            .work
            .lang()
            .text("已開啟畫布", "キャンバスを表示", "Canvas ready")
            .into();
    }

    fn activate(&mut self, index: usize) {
        let old = self.documents.active;
        if old == index || index >= self.tab_count() || self.work.busy() {
            return;
        }
        let mut target = self
            .documents
            .parked
            .remove(index - usize::from(index > old));
        self.exchange_document(&mut target);
        self.documents
            .parked
            .insert(old - usize::from(old > index), target);
        self.documents.active = index;
        self.record_tabs();
    }

    pub(super) fn focus_open_file(&mut self, path: &Path) -> bool {
        let index = (0..self.tab_count()).find(|&i| {
            self.parked(i)
                .map_or(&self.origin, |t| &t.origin)
                .as_ref()
                .is_some_and(|(p, _)| same_file(p, path))
        });
        if let Some(index) = index {
            self.activate(index);
            self.note_recent(path);
            return true;
        }
        false
    }

    fn untitled(&self) -> String {
        let prefix = self.work.lang().text("未命名", "名称未設定", "Untitled");
        for i in 1.. {
            let name = if i == 1 {
                prefix.to_string()
            } else {
                format!("{prefix} {i}")
            };
            if !(0..self.tab_count()).any(|n| self.tab_info(n).0 == name) {
                return name;
            }
        }
        unreachable!()
    }

    pub(super) fn add_document(
        &mut self,
        engine: Engine,
        title: Option<String>,
        origin: Option<(PathBuf, Revision)>,
        clean: bool,
    ) -> Result<(), String> {
        if self.work.busy() {
            return Err(self
                .work
                .lang()
                .text(
                    "請先完成目前的操作",
                    "操作を完了してください",
                    "Finish the current gesture first",
                )
                .into());
        }
        // A first tab may not have had its first timer tick yet. Never publish
        // an index pointing to a missing slot or a damaged legacy session.
        if !self.home.active && self.checkpoint.saved.is_none() {
            self.checkpoint
                .flush(&self.work.e, &self.session)
                .map_err(|e| self.recovery_error(e))?;
        }
        let path = self.new_session();
        engine
            .doc()
            .save(&path)
            .map_err(|err| self.recovery_error(err))?;
        let mut tab = Canvas::new(engine, path, title.unwrap_or_else(|| self.untitled()));
        tab.origin = origin;
        tab.manual = clean.then(|| tab.engine.doc().version());
        self.exchange_document(&mut tab);
        if self.home.active {
            self.home = Default::default();
            self.windows_dirty = true;
        } else {
            self.documents.parked.insert(self.documents.active, tab);
        }
        self.documents.active = self.documents.parked.len();
        self.record_tabs();
        Ok(())
    }

    fn recovery_error(&self, err: io::Error) -> String {
        format!(
            "{}\n{err}",
            self.work.lang().text(
                "無法寫入復原資料，請另存作品。",
                "復元データを書き込めません。別名で保存してください。",
                "Could not write recovery data. Save a copy."
            )
        )
    }

    pub(super) fn tick_documents(&mut self) -> bool {
        if self.home.active { return false; }
        let l = self.work.lang();
        let done = self.checkpoint.poll(false);
        let mut failed = done == Some(false)
            || self
                .checkpoint
                .schedule(&self.work.e, &self.session, false)
                .is_err();
        // Do not launch a fleet of encoders when rapidly cycling between tabs.
        let mut busy = self
            .documents
            .parked
            .iter()
            .any(|t| t.checkpoint.worker.is_some());
        for t in &mut self.documents.parked {
            failed |= t.checkpoint.poll(false) == Some(false);
            if !busy {
                failed |= t.checkpoint.schedule(&t.engine, &t.session, true).is_err();
                busy = t.checkpoint.worker.is_some();
            }
        }
        if failed {
            self.status = l
                .text(
                    "有畫布自動保存失敗，請立即另存",
                    "自動保存失敗。別名で保存してください",
                    "A canvas could not autosave. Save a copy now.",
                )
                .into();
        } else if done == Some(true) && self.checkpoint.saved == Some(self.work.doc().version()) {
            self.status = l.text("已自動保存", "自動保存済み", "Autosaved").into();
        }
        failed || done.is_some()
    }

    pub(super) fn flush(&mut self) -> bool {
        if self.home.active { return true; }
        let mut ok = self.checkpoint.flush(&self.work.e, &self.session).is_ok();
        for t in &mut self.documents.parked {
            ok &= t.checkpoint.flush(&t.engine, &t.session).is_ok();
        }
        ok && self.write_tabs().is_ok()
    }

    // A failure in any inactive tab must not be masked by saving the front one.
    pub(super) unsafe fn save_before_exit(&mut self, h: HWND) -> bool {
        for index in 0..self.tab_count() {
            if self.tab_info(index).1 {
                self.activate(index);
                if self.documents.active != index || !self.save_as(h, false) {
                    return false;
                }
            }
        }
        true
    }

    pub(super) fn copy_name_reserved(&self, path: &Path) -> bool {
        self.is_recovery_path(path)
            || self
                .origin
                .as_ref()
                .is_some_and(|(p, _)| same_file(p, path))
            || self
                .documents
                .parked
                .iter()
                .any(|t| t.origin.as_ref().is_some_and(|(p, _)| same_file(p, path)))
    }
    pub(super) fn save_native(&mut self, path: &Path) -> Result<Saved, String> {
        let l = self.work.lang();
        if self.is_recovery_path(path) {
            return Err(l
                .text(
                    "請勿覆寫工作階段的復原檔。",
                    "復元用ファイルには上書きできません。",
                    "Choose a name outside the recovery files.",
                )
                .into());
        }
        if self
            .documents
            .parked
            .iter()
            .any(|t| t.origin.as_ref().is_some_and(|(p, _)| same_file(p, path)))
        {
            return Err(l
                .text(
                    "另一個分頁已開啟此檔，請另選檔名。",
                    "別のタブで開いています。別名を指定してください。",
                    "Another tab owns this file. Choose another name.",
                )
                .into());
        }
        let stamp = self
            .origin
            .as_ref()
            .filter(|(p, _)| same_file(p, path))
            .map(|(_, revision)| *revision)
            .or_else(|| Revision::read(path).ok().flatten());
        let out = self
            .work
            .doc()
            .save_checked(path, stamp)
            .map_err(|e| e.to_string())?;
        self.title = name_of(&out.path);
        self.origin = Some((out.path.clone(), out.revision));
        self.manual = Some(self.work.doc().version());
        self.status = l
            .text("已儲存原生專案", "保存しました", "Project saved")
            .into();
        self.note_recent(&out.path);
        // Do not publish a newer expected origin against stale recovery artwork.
        match self.checkpoint.flush(&self.work.e, &self.session) {
            Ok(()) => self.record_tabs(),
            Err(err) => self.status = self.recovery_error(err),
        }
        Ok(out)
    }

    fn revert_saved(&mut self) -> Result<(), String> {
        let l = self.work.lang();
        let unavailable = || {
            l.text(
                "無法還原，請確認原檔仍可讀取。",
                "保存元を読み込めません。",
                "Could not restore. Check the saved file.",
            )
            .to_owned()
        };
        let (path, _) = self.origin.as_ref().ok_or_else(unavailable)?;
        let rev = Revision::read(path)
            .ok()
            .flatten()
            .ok_or_else(unavailable)?;
        let saved = Engine::open(path).map_err(|_| unavailable())?;
        // Preserve even edits made after the last autosave. They become the
        // previous checkpoint and remain recoverable across a restart.
        self.checkpoint
            .flush(&self.work.e, &self.session)
            .map_err(|e| self.recovery_error(e))?;
        if !self.work.e.revert_from(saved) {
            return Err(unavailable());
        }
        self.origin = Some((path.clone(), rev));
        self.manual = Some(self.work.doc().version());
        self.checkpoint
            .flush(&self.work.e, &self.session)
            .map_err(|e| self.recovery_error(e))?;
        self.record_tabs();
        Ok(())
    }

    unsafe fn close_document(&mut self, h: HWND) -> Result<(), String> {
        if self.manual != Some(self.work.doc().version()) {
            let question = self.work.lang().text(
                "要在關閉前儲存變更嗎？選擇「否」會捨棄未儲存的內容。",
                "閉じる前に変更を保存しますか？「いいえ」を選ぶと未保存の内容は失われます。",
                "Save changes before closing? Choosing No discards unsaved changes.",
            );
            match msg(
                h,
                &format!("{}\n\n{question}", self.title),
                MB_YESNOCANCEL | MB_ICONQUESTION,
            ) {
                IDYES if self.save_document(h, false)? => (),
                IDNO => (),
                _ => return Ok(()),
            }
        }
        self.close_confirmed()
    }

    fn close_confirmed(&mut self) -> Result<(), String> {
        self.checkpoint.poll(true);
        let old_index = self.documents.active;
        let last = self.documents.parked.is_empty();
        let index = old_index.min(self.documents.parked.len().saturating_sub(1));
        let mut tab = if last {
            let title = self
                .work
                .lang()
                .text("未命名", "名称未設定", "Untitled")
                .into();
            let mut tab = Canvas::new(Engine::new(1, 1, 1).unwrap(), self.new_session(), title);
            tab.manual = Some(0);
            tab
        } else {
            self.documents.parked.remove(index)
        };
        self.exchange_document(&mut tab);
        self.documents.active = index;
        self.home.active = last;
        if let Err(err) = self.write_tabs() {
            self.home.active = false;
            self.exchange_document(&mut tab);
            self.documents.active = old_index;
            if !last {
                self.documents.parked.insert(index, tab);
            } else {
                self.remove_slot(&tab.session);
            }
            return Err(self.recovery_error(err));
        }
        // Only discard this app's verified recovery slots, never an origin.
        self.remove_slot(&tab.session);
        if last {
            self.focus = false;
            self.screen.clear();
            self.screen.shrink_to_fit();
            self.windows_dirty = true;
            unsafe { self.hide_home_reference(); }
        }
        Ok(())
    }

    pub(super) unsafe fn document_action(&mut self, h: HWND, id: &str) -> Result<(), String> {
        if self.work.busy() {
            return Ok(());
        }
        let l = self.work.lang();
        let n = self.tab_count();
        if n==0 && (id.starts_with("tab.") || matches!(id, "file.close"|"file.revert")) {
            return Ok(());
        }
        let active = self.documents.active;
        match id {
            "tab.next" => self.activate((active + 1) % n),
            "tab.previous" => self.activate((active + n - 1) % n),
            "file.clipboard" => {
                let e = self.work.clip.as_ref()
                    .and_then(|c| Engine::from_rgba(c.w, c.h, &c.rgba))
                    .ok_or_else(|| l.text("剪貼簿裡沒有可使用的圖片。", "クリップボードに使用可能な画像がありません。", "No usable image on the clipboard.").to_owned())?;
                self.add_document(e, None, None, false)?;
            }
            "file.close" => self.close_document(h)?,
            "file.revert" => {
                if self.origin.is_some() && msg(h, l.text(
                    "還原至磁碟上的儲存版本？可用「復原」取回目前的修改。",
                    "保存した状態に戻しますか？「取り消し」で現在の編集に戻せます。",
                    "Revert to the saved file on disk? Use Undo to bring back your current edits."),
                    MB_OKCANCEL | MB_ICONQUESTION) == IDOK {
                    self.revert_saved()?;
                }
            }
            "recent.clear" => self.clear_recent()?,
            key if key.starts_with("recovery.") => self.open_recovery(key)?,
            _ => {
                if let Some((command, index)) = id.rsplit_once('.')
                    && let Ok(index) = index.parse::<usize>()
                {
                    match command {
                        "tab.select" => self.activate(index),
                        "tab.close" if index < n => {
                            self.activate(index);
                            self.close_document(h)?;
                        }
                        "recent.open" => {
                            if let Some(path) = self.documents.recent.get(index).cloned() {
                                if !store::local_path(&path) || self.is_recovery_path(&path) {
                                    return Err(l.text("請重新選擇本機檔案。", "ローカルファイルを選び直してください。", "Choose a local file again.").into());
                                }
                                self.open_or_create(h, "file.open", Some(path))?;
                            }
                        }
                        _ => (),
                    }
                }
            }
        }
        Ok(())
    }
}
