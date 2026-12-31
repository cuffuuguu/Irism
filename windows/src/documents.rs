//! A tab owns an Engine (undo, selection and current page), its view, native
//! revision and one independent recovery stream. Tools, clipboard, workspace
//! and the large presentation bitmap stay with the window.
use super::*;
use std::{fs, io, mem::swap};
mod manual;
mod store;
pub(crate) mod strip;
mod versions;

use store::{name_of, same_file};

#[derive(Default)]
pub(super) struct Documents {
    // In display order, excluding the active canvas held in App.work.
    parked: Vec<Canvas>,
    active: usize,
    pub(super) recent: Vec<PathBuf>,
    history: versions::Archive,
    saves: manual::Saves,
    next_checkpoint: usize,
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
    // History copies never inherit a save target, including after restart.
    detached: bool,
    // A broken or foreign neighbour is evidence, not disposable staging.
    // Fork lazily on the first edit and publish its slot only after success.
    protected: bool,
    previous_slot: Option<PathBuf>,
    saved: Option<u64>,
    worker: Option<thread::JoinHandle<io::Result<u64>>>,
    retry: bool,
    disk_full: bool,
    // The first committed stroke can be checkpointed immediately. During a
    // burst keep at most one encoder per canvas and coalesce later versions.
    dispatched: bool,
    pub(super) changed: Instant,
    pub(super) started: Instant,
}

impl Checkpoint {
    pub(super) fn new(saved: Option<u64>) -> Self {
        Self {
            detached: false,
            protected: false,
            previous_slot: None,
            saved,
            worker: None,
            retry: false,
            disk_full: false,
            dispatched: false,
            changed: Instant::now(),
            started: Instant::now(),
        }
    }

    fn poll(&mut self, wait: bool) -> Option<bool> {
        if !wait && !self.worker.as_ref()?.is_finished() {
            return None;
        }
        let result = self.worker.take()?.join();
        if let Ok(Ok(version)) = result {
            self.saved = Some(version);
            self.retry = false;
            self.disk_full = false;
            Some(true)
        } else {
            self.disk_full = matches!(result, Ok(Err(ref e)) if e.kind()==io::ErrorKind::StorageFull);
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
            && (!self.dispatched
                || parked
                || self.changed.elapsed().as_millis() >= 200
                || self.started.elapsed().as_secs() >= 2)
            && let Some(snapshot) = e.snapshot()
        {
            let path = path.to_owned();
            self.started = Instant::now();
            self.dispatched = true;
            let job = thread::Builder::new().spawn(move || {
                snapshot.save_recovery_slot(&path)?;
                Ok(snapshot.version())
            });
            // Keep the warning visible while a retry is in flight.
            self.retry |= job.is_err();
            self.worker = Some(job?);
        }
        Ok(())
    }

    fn flush(&mut self, e: &Engine, path: &Path) -> io::Result<()> {
        self.poll(true);
        if e.is_drawing() {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        if self.protected {
            return if self.saved==Some(e.doc().version()) {Ok(())} else {Err(io::ErrorKind::WouldBlock.into())};
        }
        if self.saved != Some(e.doc().version()) || !path.is_file() {
            if let Err(err) = e.doc().save_recovery_slot(path) {
                self.started = Instant::now();
                self.retry = true;
                self.disk_full = err.kind()==io::ErrorKind::StorageFull;
                return Err(err);
            }
            self.saved = Some(e.doc().version());
            self.retry = false;
            self.disk_full = false;
        }
        Ok(())
    }
}

impl App {
    fn protect_damaged_slot(&mut self,force:bool) {
        if self.checkpoint.protected && (force || self.checkpoint.saved!=Some(self.work.doc().version())) {
            let next=self.new_session();
            let old=std::mem::replace(&mut self.session,next);
            let detached=self.checkpoint.detached;
            self.checkpoint=Checkpoint::new(None);
            self.checkpoint.detached=detached;
            self.checkpoint.previous_slot=Some(old);
        }
    }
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

    pub(crate) fn parked_engines(&self) -> impl Iterator<Item = &Engine> {
        self.documents.parked.iter().map(|tab| &tab.engine)
    }

    pub(crate) fn parked_engines_mut(&mut self) -> impl Iterator<Item = &mut Engine> {
        self.documents.parked.iter_mut().map(|tab| &mut tab.engine)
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
        self.reduction.clear();
        self.navigation=Default::default();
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
            .text("已開啟畫布", "キャンバスを開きました", "Canvas ready")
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
        // The formerly active canvas may have coalesced its last few strokes.
        self.tick_documents();
    }

    pub(super) fn focus_open_file(&mut self, path: &Path) -> bool {
        if let Some(slot)=self.documents.saves.owner(path)
            && let Some(index)=(0..self.tab_count()).find(|&i| {
                self.parked(i).map_or(&self.session,|t|&t.session)==slot
            })
        {
            self.activate(index);
            return true;
        }
        let index = (0..self.tab_count()).find(|&i| {
            let (origin, engine) = self.parked(i)
                .map_or((&self.origin, &self.work.e), |t| (&t.origin, &t.engine));
            origin.as_ref().is_some_and(|(p, _)| same_file(p, path))
                || engine.source_path().is_some_and(|p| same_file(p, path))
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

    fn prepare_tab(&mut self) -> Result<(), String> {
        if self.work.busy() {
            return Err(self
                .work
                .lang()
                .text(
                    "請先完成目前的操作",
                    "現在の操作を終えてから切り替えてください。",
                    "Finish the current gesture first",
                )
                .into());
        }
        // A first tab may not have had its first timer tick yet. Never publish
        // an index pointing to a missing slot or a damaged legacy session.
        self.protect_damaged_slot(false);
        if !self.home.active && self.checkpoint.saved.is_none() {
            self.checkpoint
                .flush(&self.work.e, &self.session)
                .map_err(|e| self.recovery_error(e))?;
        }
        Ok(())
    }

    pub(super) fn add_document(
        &mut self,
        engine: Engine,
        title: Option<String>,
        origin: Option<(PathBuf, Revision)>,
        clean: bool,
    ) -> Result<(), String> {
        self.prepare_tab()?;
        let path = self.new_session();
        engine
            .doc()
            .save(&path)
            .map_err(|err| self.recovery_error(err))?;
        let mut tab = Canvas::new(engine, path, title.unwrap_or_else(|| self.untitled()));
        tab.origin = origin;
        tab.manual = clean.then(|| tab.engine.doc().version());
        self.install_tab(tab);
        Ok(())
    }

    fn install_tab(&mut self, mut tab: Canvas) {
        self.exchange_document(&mut tab);
        if self.home.active {
            self.home = Default::default();
            self.windows_dirty = true;
        } else {
            self.documents.parked.insert(self.documents.active, tab);
        }
        self.documents.active = self.documents.parked.len();
        self.record_tabs();
    }

    fn recovery_error(&self, err: io::Error) -> String {
        let err = dialogs::file_message(self.work.lang(), "recovery", &err);
        format!(
            "{}\n{err}",
            self.work.lang().text(
                "無法寫入復原資料，請另存作品。",
                "復元用データを保存できませんでした。原稿を別名で保存してください。",
                "Could not write recovery data. Save a copy."
            )
        )
    }

    pub(super) fn tick_documents(&mut self) -> bool {
        if self.home.active { return false; }
        self.protect_damaged_slot(false);
        let l = self.work.lang();
        let retrying = self.checkpoint.retry;
        let done = self.checkpoint.poll(false);
        let mut publish = done == Some(true) && self.checkpoint.previous_slot.take().is_some();
        if !self.documents.saves.stage(&self.session,&mut self.checkpoint,&self.documents.history) {
            let _ = self.checkpoint.schedule(&self.work.e, &self.session, false);
        }
        // Reap all completed jobs before choosing the next parked canvas.
        // Alternate the starting slot so a busy first tab cannot starve others.
        let mut parked_retried = false;
        for t in &mut self.documents.parked {
            let retrying = t.checkpoint.retry;
            let completed = t.checkpoint.poll(false) == Some(true);
            parked_retried |= completed && retrying;
            publish |= completed && t.checkpoint.previous_slot.take().is_some();
        }
        let n = self.documents.parked.len();
        if !self.documents.parked.iter().any(|t|t.checkpoint.worker.is_some()) {
            for offset in 0..n {
                let i = (self.documents.next_checkpoint + offset) % n;
                let t = &mut self.documents.parked[i];
                if !self.documents.saves.stage(&t.session,&mut t.checkpoint,&self.documents.history) {
                    let _ = t.checkpoint.schedule(&t.engine, &t.session, true);
                }
                if t.checkpoint.worker.is_some() {
                    self.documents.next_checkpoint = (i + 1) % n;
                    break;
                }
            }
        }
        if publish || parked_retried || retrying && done==Some(true) {self.record_tabs();}
        let saved = self.poll_saves();
        if let Some(title) = self.failed_tab() {
            let full = if self.checkpoint.retry {self.checkpoint.disk_full} else {
                self.documents.parked.iter().find(|t|t.checkpoint.retry).is_some_and(|t|t.checkpoint.disk_full)
            };
            let note = format!("{} · {}", migration::tr(l, if full {[
                "自動保存空間不足，請另存到其他磁碟。","自动保存空间不足，请另存到其他磁盘。",
                "自動保存先の空き容量が不足しています。別のドライブに保存してください。",
                "Recovery disk full. Save to another drive.","자동 저장 공간이 부족합니다. 다른 드라이브에 저장하세요.",
            ]}else{[
                "自動保存失敗，請立即另存","自动保存失败，请立即另存。",
                "自動保存に失敗しました。すぐに別名で保存してください",
                "Autosave failed. Save a copy now","자동 저장에 실패했습니다. 즉시 다른 이름으로 저장하세요.",
            ]}),title);
            if self.status != note {
                self.status = note;
                return true;
            }
        } else if saved {
            return true;
        } else if let Some(note) = self.documents.history.notice(l) {
            self.status = note.into();
            return true;
        } else if done == Some(true) && self.checkpoint.saved == Some(self.work.doc().version())
            && !self.documents.saves.holds(&self.session) {
            self.status = l.text("已自動保存", "自動保存済み", "Autosaved").into();
        } else if parked_retried {
            self.status = l.text("背景畫布已恢復自動保存", "他のキャンバスの自動保存を再開しました", "Background autosave resumed").into();
        }
        saved || parked_retried || done.is_some()
    }

    fn failed_tab(&self) -> Option<&str> {
        if self.checkpoint.retry {
            return Some(&self.title);
        }
        self.documents.parked.iter()
            .find(|t| t.checkpoint.retry)
            .map(|t| t.title.as_str())
    }

    pub(super) fn flush(&mut self) -> bool {
        if self.pending_manual() { return false; }
        if self.home.active { return true; }
        self.protect_damaged_slot(false);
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

    fn foreign_source_in_use(&self, path: &Path) -> bool {
        self.work.e.source_path().is_some_and(|p| same_file(p, path))
            || self.documents.parked.iter().any(|t| {
                t.engine.source_path().is_some_and(|p| same_file(p, path))
            })
    }

    pub(super) fn copy_name_reserved(&self, path: &Path) -> bool {
        (self.checkpoint.detached && path.try_exists().unwrap_or(true))
            || self.documents.saves.reserved(path)
            || self.is_recovery_path(path)
            || self.foreign_source_in_use(path)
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
    fn check_save_target(&self, path: &Path) -> Result<Option<Revision>, String> {
        let l = self.work.lang();
        if self.work.e.is_drawing() {
            return Err(l.text(
                "請先完成目前的筆畫，再儲存。",
                "線を描き終えてから保存してください。",
                "Finish the current stroke before saving.",
            ).into());
        }
        if self.foreign_source_in_use(path) {
            return Err(l.text(
                "這是已開啟的來源檔，請另存為新的 .irsp。",
                "読み込み元のファイルには上書きできません。別の名前で Irism 形式（.irsp）に保存してください。",
                "An open document uses this source. Save to a different .irsp file.",
            ).into());
        }
        if self.is_recovery_path(path) {
            return Err(l
                .text(
                    "請勿覆寫工作階段的復原檔。",
                    "復元用データには上書きできません。別の保存先を選んでください。",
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
                    "このファイルは別のタブで開いています。別の名前を指定してください。",
                    "Another tab owns this file. Choose another name.",
                )
                .into());
        }
        let stamp = if self.checkpoint.detached {
            if path.try_exists().unwrap_or(true) {
                return Err(migration::tr(l, [
                    "請為復原副本選擇尚未使用的檔名。", "请为恢复副本选择未使用的文件名。",
                    "復元した原稿は、まだ使われていない名前で保存してください。",
                    "Choose an unused name for the recovered copy.", "복구한 사본의 새 파일 이름을 선택하세요.",
                ]).into());
            }
            None
        } else {
            // Only an explicitly opened or saved target has a trusted stamp.
            // A newly chosen name may be occupied by the time the worker runs.
            self.origin.as_ref().filter(|(p, _)| same_file(p, path))
                .map(|(_, revision)| *revision)
        };
        Ok(stamp)
    }

    // The crash harness deliberately stops between commit and UI bookkeeping.

    fn revert_saved(&mut self) -> Result<(), String> {
        self.protect_damaged_slot(true);
        let l = self.work.lang();
        let unavailable = || {
            l.text(
                "無法還原，請確認原檔仍可讀取。",
                "最後に保存したファイルを読み込めませんでした。",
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
        if saved.doc().id() != self.work.doc().id()
            || Revision::read(path).ok().flatten() != Some(rev)
        {
            return Err(l.text(
                "原檔已被替換或正在改寫，保留目前畫布。請用副本確認。",
                "保存済みのファイルが変更されたため、読み直しを中止しました。現在のキャンバスはそのままです。別のコピーで確認してください。",
                "The source was replaced or changed during reload. The current canvas was kept. Check a separate copy.",
            ).into());
        }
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
        if !self.wait_for_saves(h,false) {return Ok(());}
        if self.manual != Some(self.work.doc().version()) {
            let question = self.work.lang().text(
                "要在關閉前儲存變更嗎？選擇「否」會捨棄未儲存的內容。",
                "変更を保存してから閉じますか？［いいえ］を選ぶと、保存していない変更は失われます。",
                "Save changes before closing? Choosing No discards unsaved changes.",
            );
            match msg(
                h,
                &format!("{}\n\n{question}", self.title),
                MB_YESNOCANCEL | MB_ICONQUESTION,
            ) {
                IDYES if self.save_document(h, false)? && self.wait_for_saves(h,false)
                    && self.manual == Some(self.work.doc().version()) => (),
                IDNO => (),
                _ => return Ok(()),
            }
        }
        self.close_confirmed()
    }

    fn close_confirmed(&mut self) -> Result<(), String> {
        if self.documents.saves.holds(&self.session) {
            return Err(manual::busy(self.work.lang()));
        }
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
                self.remove_slot(&tab.session, tab.engine.doc());
            }
            return Err(self.recovery_error(err));
        }
        // Only discard this app's verified recovery slots, never an origin.
        if !tab.checkpoint.protected {
            self.remove_slot(&tab.session, tab.engine.doc());
        }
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
                if !self.wait_for_saves(h,false) {return Ok(());}
                if self.origin.is_some() && msg(h, l.text(
                    "還原至磁碟上的儲存版本？可用「復原」取回目前的修改。",
                    "最後に保存した状態に戻しますか？［取り消し］で現在の状態に戻せます。",
                    "Revert to the saved file on disk? Use Undo to bring back your current edits."),
                    MB_OKCANCEL | MB_ICONQUESTION) == IDOK {
                    self.revert_saved()?;
                }
            }
            "recent.clear" => self.clear_recent()?,
            key if key.starts_with("recovery.") => {
                if !self.wait_for_saves(h,false) {return Ok(());}
                if key=="recovery.versions" {
                    self.version_history(h)?;
                } else {
                    self.open_recovery(key)?;
                }
            }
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
