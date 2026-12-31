//! A single low-priority writer for all tabs. A snapshot stays in the
//! undo stack until a complete, checksummed scratch file is available.
//! Files are held by handle, never reopened by a user-controlled path.
use super::*;
use std::fs::{File, OpenOptions};
use std::io::{self, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak, mpsc};

type Ticket = OnceLock<io::Result<Archive>>;
struct Job {
    folder: PathBuf,
    state: Snapshot,
    ticket: Weak<Ticket>,
}
struct Archive {
    file: Mutex<File>,
    revision: Revision,
    id: u128,
    version: u64,
}
static CACHED: AtomicUsize = AtomicUsize::new(0);

impl Drop for Archive {
    fn drop(&mut self) {
        CACHED.fetch_sub(self.revision.len as usize, Ordering::Relaxed);
    }
}
impl Archive {
    fn save(folder: &Path, state: &Snapshot) -> io::Result<Self> {
        let path = folder.join(format!(".irism-undo-{:x}.tmp", crate::model::fresh_id()));
        let mut opts = OpenOptions::new();
        opts.read(true).write(true).create_new(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            // FILE_FLAG_DELETE_ON_CLOSE: also unlinks on abrupt process exit.
            opts.share_mode(0).custom_flags(0x0400_0000);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        if !folder.is_dir() {
            return Err(io::ErrorKind::NotFound.into());
        }
        let mut file = opts.open(&path)?;
        #[cfg(not(windows))]
        std::fs::remove_file(path)?;
        let room = memory::budget_bytes()
            .min(8usize.saturating_mul(1024 * memory::MIB))
            .saturating_sub(CACHED.load(Ordering::Acquire));
        let mut sink = Limited {
            file: &mut file,
            room,
        };
        let revision =
            state.write_irsp_mode(io::BufWriter::with_capacity(256 * 1024, &mut sink), true)?;
        if file.metadata()?.len() != revision.len {
            return Err(io::ErrorKind::WriteZero.into());
        }
        CACHED.fetch_add(revision.len as usize, Ordering::Relaxed);
        Ok(Self {
            file: Mutex::new(file),
            revision,
            id: state.id,
            version: state.version,
        })
    }
    fn restore(&self) -> io::Result<Snapshot> {
        use std::io::Read;
        let mut file = self.file.lock().map_err(|_| io::ErrorKind::InvalidData)?;
        if file.metadata()?.len() != self.revision.len {
            return Err(io::ErrorKind::InvalidData.into());
        }
        file.seek(SeekFrom::End(-4))?;
        let mut checksum = [0; 4];
        file.read_exact(&mut checksum)?;
        if checksum != self.revision.digest.to_le_bytes() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        file.rewind()?;
        // The user may have reduced the budget. Never replace the current
        // drawing before validating the entire earlier state.
        let d = Engine::decode_native(
            io::BufReader::with_capacity(256 * 1024, &mut *file),
            self.revision.len,
            memory::tile_limit(),
        )?;
        if d.state.id != self.id || d.state.version != self.version {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(d.state)
    }
}
struct Limited<'a> {
    file: &'a mut File,
    room: usize,
}
impl io::Write for Limited<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.len() > self.room {
            return Err(io::ErrorKind::StorageFull.into());
        }
        let n = self.file.write(buf)?;
        self.room -= n;
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}
fn queue() -> Option<&'static mpsc::SyncSender<Job>> {
    static TX: OnceLock<Option<mpsc::SyncSender<Job>>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel::<Job>(1);
        std::thread::Builder::new()
            .name("irism-undo".into())
            .spawn(move || {
                for job in rx {
                    if let Some(ticket) = job.ticket.upgrade() {
                        let _ = ticket.set(Archive::save(&job.folder, &job.state));
                    }
                }
            })
            .ok()?;
        Some(tx)
    })
    .as_ref()
}

pub(super) struct Frame {
    hot: Option<Snapshot>,
    ticket: Option<Arc<Ticket>>,
}
impl Frame {
    pub(super) fn new(d: Snapshot) -> Self {
        Self {
            hot: Some(d),
            ticket: None,
        }
    }
    pub(super) fn resident(&self) -> Option<&Snapshot> {
        self.hot.as_ref()
    }
    pub(super) fn load(&mut self) -> io::Result<&mut Snapshot> {
        if self.hot.is_none() {
            let file = self
                .ticket
                .as_ref()
                .and_then(|t| t.get())
                .and_then(|v| v.as_ref().ok())
                .ok_or(io::ErrorKind::InvalidData)?;
            self.hot = Some(file.restore()?);
        }
        // A pending writer is allowed to finish, but must not overwrite
        // a different revision after undo or redo.
        self.ticket = None;
        Ok(self.hot.as_mut().unwrap())
    }
    fn schedule(&mut self, folder: &Path) {
        if let Some(state) = self.hot.as_ref()
            && self.ticket.is_none()
            && let Some(tx) = queue()
        {
            let ticket = Arc::new(Ticket::new());
            if tx
                .try_send(Job {
                    folder: folder.to_owned(),
                    state: state.clone(),
                    ticket: Arc::downgrade(&ticket),
                })
                .is_ok()
            {
                self.ticket = Some(ticket)
            }
        }
    }
    fn collect(&mut self) -> io::Result<bool> {
        if self.hot.is_none() {
            return Ok(false);
        }
        match self.ticket.as_deref().map(|t| t.get()) {
            Some(None) => Ok(true),
            Some(Some(Ok(_))) => {
                self.hot = None;
                Ok(false)
            }
            Some(Some(Err(e))) => {
                let kind = e.kind();
                self.ticket = None;
                Err(kind.into())
            }
            None => Ok(false),
        }
    }
}

pub(super) struct Pool {
    pub tile_limit: usize,
    pub history_limit: usize,
    folder: Option<PathBuf>,
    pub(super) warning: bool,
    paused: bool,
}
impl Default for Pool {
    fn default() -> Self {
        Self {
            tile_limit: usize::MAX,
            history_limit: UNDO_TILES,
            folder: None,
            warning: false,
            paused: false,
        }
    }
}

impl Engine {
    /// The desktop reserves space for other open documents, composite
    /// buffers and rollback. A smaller allowance never discards the drawing.
    pub fn set_working_set(
        &mut self,
        document_bytes: usize,
        history_bytes: usize,
        folder: Option<&Path>,
    ) {
        let pool = &mut self.pool;
        pool.tile_limit = memory::tiles_for(document_bytes);
        pool.history_limit = (history_bytes / BYTES).max(1);
        if pool.folder.as_deref() != folder {
            pool.folder = folder.map(Path::to_owned);
            pool.paused = false;
        }
        self.maintain_history();
    }
    pub(crate) fn allocation_limit(&self) -> usize {
        self.pool
            .tile_limit
            .min(memory::tile_limit())
            .max(self.active_tiles.min(MAX_TILES))
    }
    pub(crate) fn pool_capacity(&self) -> usize {
        self.pool.tile_limit.min(memory::tile_limit())
    }
    pub fn budget_warning(&mut self) -> bool {
        std::mem::take(&mut self.pool.warning)
    }
    pub fn retry_scratch(&mut self) {
        self.pool.paused = false
    }
    pub fn history_usage(&self) -> (usize, usize) {
        self.undo
            .iter()
            .chain(&self.redo)
            .fold((0usize, 0usize), |(mut hot, mut cold), c| {
                if c.frame.hot.is_some() {
                    hot = hot.saturating_add(c.cost.saturating_mul(BYTES))
                } else if let Some(Ok(a)) = c.frame.ticket.as_ref().and_then(|t| t.get()) {
                    cold = cold.saturating_add(a.revision.len as usize)
                }
                (hot, cold)
            })
    }
    pub fn maintain_history(&mut self) {
        let mut pending = false;
        let mut hot = 0usize;
        for c in self.undo.iter_mut().chain(&mut self.redo) {
            match c.frame.collect() {
                Ok(b) => pending |= b,
                Err(_) => {
                    self.pool.warning = true;
                    self.pool.paused = true;
                }
            }
            if c.frame.hot.is_some() {
                hot = hot.saturating_add(c.cost)
            }
        }
        // Always keep the latest step on each side ready to swap in RAM.
        let limit = self.pool.history_limit;
        if hot > limit
            && !pending
            && !self.pool.paused
            && let Some(path) = self.pool.folder.as_deref()
        {
            let n = self.undo.len().saturating_sub(1);
            let r = self.redo.len().saturating_sub(1);
            if let Some(c) = self
                .undo
                .iter_mut()
                .take(n)
                .chain(self.redo.iter_mut().take(r))
                .find(|v| v.frame.hot.is_some())
            {
                c.frame.schedule(path)
            }
        }
        let cost = |c: &Change| if c.frame.hot.is_some() { c.cost } else { 0 };
        let pinned = self
            .undo
            .back()
            .map_or(0, cost)
            .saturating_add(self.redo.last().map_or(0, cost));
        let slack = if self.pool.folder.is_some() && !self.pool.paused {
            limit
        } else {
            0
        };
        // Evicting archived entries can never reduce the cost of the two
        // in-memory steps next to the current drawing. Keep those revisions
        // accessible even after an unusually large edit or a budget change.
        let cap = limit.max(pinned).saturating_add(slack);
        let mut undo_excess = self
            .undo
            .iter()
            .rev()
            .skip(1)
            .map(cost)
            .fold(0, usize::saturating_add);
        while self.undo.len() > UNDO_STEPS || hot > cap {
            let c = if self.undo.len() > UNDO_STEPS || undo_excess > 0 {
                let step = self.undo.pop_front().unwrap();
                undo_excess = undo_excess.saturating_sub(cost(&step));
                step
            } else if self.redo.len() > 1 {
                self.redo.remove(0)
            } else {
                break;
            };
            hot = hot.saturating_sub(cost(&c));
        }
    }
}
