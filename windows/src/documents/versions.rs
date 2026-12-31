//! Optional local opening baselines and manual versions. The crash recovery
//! checkpoint is authoritative and never waits on this independent queue.
use super::*;
use migration::tr;
use std::os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use windows_sys::Win32::{
    Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
        GetFileInformationByHandle, MoveFileExW,
    },
    System::SystemInformation::GetLocalTime,
};
mod db;
mod panel;

const FILE: &str = "version-history-v1.sqlite3";
const MIB: u64 = 1024 * 1024;
const LIMITS: [u64; 5] = [0, 256, 1024, 2048, 4096];

pub(super) fn title(l: Lang) -> &'static str {
    tr(
        l,
        [
            "版本記錄",
            "版本记录",
            "バージョン履歴",
            "Version history",
            "버전 기록",
        ],
    )
}

pub(super) fn reserved(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| {
            let name = name.to_ascii_lowercase();
            matches!(
                name.strip_prefix(FILE),
                Some("" | "-wal" | "-shm" | "-journal")
            )
        })
}

fn regular(path: &Path) -> io::Result<fs::File> {
    let f = fs::OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    if !f.metadata()?.is_file() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(f)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Issue {
    Unavailable,
    Unreadable,
    Full,
    Limit,
    Busy,
}

impl From<io::Error> for Issue {
    fn from(_: io::Error) -> Self {
        Self::Unavailable
    }
}

impl Issue {
    fn text(self, l: Lang) -> &'static str {
        tr(
            l,
            match self {
                Self::Unavailable => [
                    "無法寫入版本記錄，請檢查磁碟。",
                    "无法写入版本记录，请检查磁盘。",
                    "履歴に書き込めません。ディスクを確認してください。",
                    "Cannot write version history. Check the disk.",
                    "버전 기록을 저장할 수 없습니다. 디스크를 확인하세요.",
                ],
                Self::Unreadable => [
                    "此版本已損壞或無法讀取。",
                    "此版本已损坏或无法读取。",
                    "この版を読み込めません。",
                    "This version is missing or damaged.",
                    "이 버전이 없거나 손상되었습니다.",
                ],
                Self::Full => [
                    "空間或版本數已達上限，未保留這次的副本。",
                    "空间或版本数已达上限，未保留本次副本。",
                    "容量または件数の上限に達したため、今回のコピーはありません。",
                    "Storage or version limit reached. No copy was kept this time.",
                    "저장 공간이나 버전 수가 한도에 도달해 이번 사본은 남지 않습니다.",
                ],
                Self::Limit => [
                    "現有版本超過新上限，請先清除不需要的版本。",
                    "现有版本超过新上限，请先清除不需要的版本。",
                    "新しい上限を超えています。不要な履歴を先に削除してください。",
                    "Remove versions before lowering the limit below current usage.",
                    "현재 사용량보다 낮은 한도를 적용하려면 먼저 버전을 삭제하세요.",
                ],
                Self::Busy => [
                    "版本記錄忙碌，這次未建立副本。",
                    "版本记录忙碌，本次未建立副本。",
                    "履歴処理中のため、今回のコピーはありません。",
                    "Version history is busy. No copy was made.",
                    "버전 기록이 사용 중이라 이번 사본을 만들지 못했습니다.",
                ],
            },
        )
    }
}

#[derive(Clone, Debug)]
struct Entry {
    id: i64,
    doc: String,
    version: String,
    title: String,
    stamp: String,
    opened: bool,
    bytes: u64,
    digest: u32,
    width: usize,
    height: usize,
    dpi: u32,
    page: usize,
    layer: usize,
    retained: bool,
}

impl Entry {
    fn valid(&self) -> bool {
        self.doc.len() == 32
            && self.doc.bytes().all(|b| b.is_ascii_hexdigit())
            && self.version.parse::<u64>().is_ok()
            && self.title.len() <= 2048
            && !self.title.contains(char::is_control)
            && self.stamp.len() == 19
            && !self.stamp.contains(char::is_control)
            && (57..=NATIVE_LIMIT as u64).contains(&self.bytes)
            && self.bytes <= LIMITS[LIMITS.len() - 1] * MIB
            && self.width > 0
            && self.height > 0
            && self.width.saturating_mul(self.height) <= MAX_PIXELS
            && self.page < MAX_PAGES
            && self.layer < MAX_LAYERS
            && (1..=9600).contains(&self.dpi)
    }
}

#[derive(Default)]
struct Catalog {
    items: Vec<Entry>,
    limit: u64,
    warning: Option<Issue>,
}
impl Catalog {
    fn bytes(&self) -> u64 {
        self.items.iter().map(|v| v.bytes).sum()
    }
}

pub(super) struct Capture {
    file: fs::File,
    entry: Entry,
    reservation: Option<Arc<AtomicU64>>,
}

impl Drop for Capture {
    fn drop(&mut self) {
        if let Some(pinned) = self.reservation.take() {
            pinned.fetch_sub(self.entry.bytes, Ordering::Relaxed);
        }
    }
}

impl Capture {
    fn new(app: &App, opened: bool) -> Result<Self, Issue> {
        Self::pin(&app.session, app.work.doc(), app.title.clone(), opened)
    }

    pub(super) fn manual(path: &Path, d: &Snapshot, pinned: Arc<AtomicU64>) -> Result<Self, Issue> {
        let mut capture = Self::pin(path, d, String::new(), false)?;
        capture.reserve(pinned)?;
        Ok(capture)
    }

    // A queued save can keep a rotated slot alive even before the native
    // writer commits. Count those handles together with the archive backlog.
    fn reserve(&mut self, pinned: Arc<AtomicU64>) -> Result<(), Issue> {
        if self.reservation.is_some() {
            return Ok(());
        }
        let bytes = self.entry.bytes;
        if bytes > LIMITS[LIMITS.len() - 1] * MIB {
            return Err(Issue::Full);
        }
        let mut old = pinned.load(Ordering::Relaxed);
        loop {
            let next = old.saturating_add(bytes);
            if next > (2048 * MIB).max(bytes) {
                return Err(Issue::Busy);
            }
            match pinned.compare_exchange_weak(old, next, Ordering::Relaxed, Ordering::Relaxed) {
                Ok(_) => break,
                Err(value) => old = value,
            }
        }
        self.reservation = Some(pinned);
        Ok(())
    }

    fn pin(path: &Path, d: &Snapshot, title: String, opened: bool) -> Result<Self, Issue> {
        // The workspace promotes a new file rather than rewriting its old
        // contents. An open handle follows these exact bytes across renames,
        // tab changes and closes. Never queue an artist's original path.
        let file = regular(path)?;
        let bytes = file.metadata()?.len();
        let mut t = SYSTEMTIME::default();
        unsafe { GetLocalTime(&mut t) };
        let stamp = format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
        );
        Ok(Self {
            file,
            reservation: None,
            entry: Entry {
                id: 0,
                doc: format!("{:032x}", d.id()),
                version: d.version().to_string(),
                title,
                stamp,
                opened,
                bytes,
                digest: 0,
                width: d.width(),
                height: d.height(),
                dpi: d.settings().dpi as u32,
                page: d.page_index(),
                layer: d.active(),
                retained: false,
            },
        })
    }
}

// Never clean up or publish a file that another process has substituted.
fn file_id(f: &fs::File) -> io::Result<[u32; 3]> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    if unsafe { GetFileInformationByHandle(f.as_raw_handle(), &mut info) } == 0
        || info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || info.nNumberOfLinks != 1
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok([
        info.dwVolumeSerialNumber,
        info.nFileIndexHigh,
        info.nFileIndexLow,
    ])
}

struct Part {
    path: PathBuf,
    id: [u32; 3],
}
impl Part {
    fn create(path: PathBuf) -> io::Result<(Self, fs::File)> {
        let file = fs::File::create_new(&path)?;
        let id = file_id(&file)?;
        Ok((Self { path, id }, file))
    }
    fn owned(&self) -> bool {
        !self.path.as_os_str().is_empty()
            && regular(&self.path).and_then(|f| file_id(&f)).ok() == Some(self.id)
    }
    fn publish(&mut self, dest: &Path) -> io::Result<()> {
        if !self.owned() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let native = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
        // No MOVEFILE_REPLACE_EXISTING. A concurrent occupant always wins.
        if unsafe { MoveFileExW(native(&self.path).as_ptr(), native(dest).as_ptr(), 0) } == 0 {
            return Err(io::Error::last_os_error());
        }
        self.path.clear();
        Ok(())
    }
}
impl Drop for Part {
    fn drop(&mut self) {
        if self.owned() {
            let _ = fs::remove_file(&self.path);
        }
    }
}

struct Prepared {
    engine: Engine,
    title: String,
    part: Part,
    session: PathBuf,
    screen: Option<Vec<u8>>,
}

impl Prepared {
    fn stage(
        c: &rusqlite::Connection,
        id: i64,
        session: PathBuf,
        screen_len: usize,
    ) -> Result<Self, Issue> {
        let path = session.with_extension("version.part");
        let (part, mut file) = Part::create(path)?;
        let (engine, v) = db::stream(c, id, &mut file)?;
        file.sync_all()?;
        drop(file);
        let n = v.width * v.height * 4;
        let screen = if n > screen_len {
            let mut pixels = vec![];
            pixels
                .try_reserve_exact(n)
                .map_err(|_| Issue::Unavailable)?;
            pixels.resize(n, 255);
            Some(pixels)
        } else {
            None
        };
        Ok(Self {
            engine,
            title: v.title,
            part,
            session,
            screen,
        })
    }

    fn install(mut self, app: &mut App) -> Result<(), String> {
        app.prepare_tab()?;
        self.part
            .publish(&self.session)
            .map_err(|e| app.recovery_error(e))?;
        if let Some(pixels) = self.screen {
            app.screen = pixels;
        }
        let title = tr(
            app.work.lang(),
            [
                "復原副本",
                "恢复副本",
                "復元コピー",
                "Recovered",
                "복구 사본",
            ],
        );
        let mut tab = Canvas::new(
            self.engine,
            self.session,
            format!("{title} · {}", self.title),
        );
        tab.checkpoint.detached = true;
        app.install_tab(tab);
        Ok(())
    }
}

enum Change {
    Limit(u64),
    Remove(Option<i64>),
}
enum Request {
    List,
    Change(Change),
    Preview(i64),
    Open(i64, PathBuf, usize),
}
enum Answer {
    List(Catalog),
    Preview((usize, usize, Vec<u8>)),
    Open(Box<Prepared>),
}
type Reply = Result<Answer, Issue>;
enum Task {
    Save(Capture),
    Query(Request, mpsc::Sender<Reply>),
}

fn query(path: &Path, op: Request) -> Reply {
    let mut c = db::connect(path)?;
    match op {
        Request::List => Ok(Answer::List(db::catalog(&c)?)),
        Request::Change(change) => Ok(Answer::List(db::configure(&mut c, change)?)),
        Request::Preview(id) => {
            let (e, _) = db::stream(&c, id, io::sink())?;
            Ok(Answer::Preview(e.doc().framing_preview(240)))
        }
        Request::Open(id, session, screen) => Ok(Answer::Open(Box::new(Prepared::stage(
            &c, id, session, screen,
        )?))),
    }
}

#[derive(Default)]
pub(super) struct Archive {
    tx: Option<SyncSender<Task>>,
    errors: Option<Receiver<Issue>>,
    finished: Option<Receiver<()>>,
    pub(super) pinned: Arc<AtomicU64>,

}

impl Archive {
    fn channel(&mut self, slot: &Path) -> Result<SyncSender<Task>, Issue> {
        if let Some(tx) = &self.tx {
            return Ok(tx.clone());
        }
        let path = slot.with_file_name(FILE);
        let (tx, rx) = mpsc::sync_channel(12);
        let (send, errors) = mpsc::sync_channel(1);
        let (exit, finished) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("irism-versions".into())
            .spawn(move || {
                let mut warning = None;
                while let Ok(task) = rx.recv() {
                    match task {
                        Task::Save(job) => {
                            let result = db::connect(&path)
                                .and_then(|mut db| db::capture(&mut db, &path, job));
                            warning = result.err();
                            if let Some(e) = warning {
                                let _ = send.try_send(e);
                            }
                        }
                        Task::Query(op, response) => {
                            let mut reply = query(&path, op);
                            if let Ok(Answer::List(ref mut book)) = reply {
                                book.warning = warning.take();
                            }
                            let _ = response.send(reply);
                        }
                    }
                }
                let _ = exit.send(());
            })?;

        drop(worker);
        self.errors = Some(errors);
        self.finished = Some(finished);
        self.tx = Some(tx.clone());
        Ok(tx)
    }

    fn enqueue(&mut self, slot: &Path, mut job: Capture) -> Result<(), Issue> {
        let tx = self.channel(slot)?;
        job.reserve(self.pinned.clone())?;
        if tx.try_send(Task::Save(job)).is_err() {
            return Err(Issue::Busy);
        }
        Ok(())
    }

    pub(super) fn notice(&self, l: Lang) -> Option<&'static str> {
        self.errors.as_ref()?.try_recv().ok().map(|err| err.text(l))
    }

    pub(super) fn commit(
        &mut self,
        slot: &Path,
        title: String,
        capture: Option<Result<Capture, Issue>>,
        l: Lang,
    ) -> Result<(), &'static str> {
        let mut capture = capture
            .unwrap_or(Err(Issue::Unavailable))
            .map_err(|e| e.text(l))?;
        capture.entry.title = title;
        self.enqueue(slot, capture).map_err(|e| e.text(l))
    }
}

// Tests remove their synthetic workspace as soon as an App goes out of scope.

impl App {
    // Called only after the last native window has closed. Never block the
    // input thread or an installer indefinitely on an optional history write.
    pub(crate) fn finish_versions(&mut self) {
        self.documents.history.tx.take();
        if let Some(done) = self.documents.history.finished.take() {
            let _ = done.recv_timeout(std::time::Duration::from_millis(1500));
        }
    }
    pub(crate) fn record_opened_version(&mut self, path: &Path) {
        if !self.is_recovery_path(path) {
            self.capture_version(true);
        }
    }
    pub(super) fn capture_version(&mut self, opened: bool) {
        let result = Capture::new(self, opened)
            .and_then(|job| self.documents.history.enqueue(&self.session, job));
        if let Err(err) = result {
            self.status = err.text(self.work.lang()).into();
        }
    }
    pub(super) unsafe fn version_history(&mut self, h: HWND) -> Result<(), String> {
        let l = self.work.lang();
        let tx = self
            .documents
            .history
            .channel(&self.session)
            .map_err(|e| e.text(l).to_string())?;
        let mut page = panel::History::new(l, tx, self.new_session(), self.screen.len());
        if page.form().show(h, true, &mut page)? == 1
            && let Some(job) = page.loaded
        {
            job.install(self)?;
        }
        Ok(())
    }
}
