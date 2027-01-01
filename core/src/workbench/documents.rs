//! Shared document identity, checkpoint scheduling and asynchronous save accounting.
use crate::{Engine, Snapshot};
use std::{
    collections::VecDeque,
    io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{Duration, Instant},
};

const QUIET: Duration = Duration::from_millis(200);
const MAX_PENDING: Duration = Duration::from_secs(2);
const RETRY: Duration = Duration::from_secs(5);
pub const KEEP_AUTOMATIC: u32 = 12;
pub fn retain_version(rank: u32, pinned: bool, writing: bool) -> bool {
    protected_version(pinned, writing) || rank < KEEP_AUTOMATIC
}

/// Automatic retention never discards an explicitly locked or live copy.
/// Desktops can impose their own database quotas in addition to this rule.
fn protected_version(pinned: bool, writing: bool) -> bool {
    pinned || writing
}

#[derive(Clone, Copy)]
pub struct ArchiveEntry<'a> {
    pub doc: &'a str,
    pub id: i64,
    pub bytes: u64,
    pub opened: bool,
    pub pinned: bool,
}

/// Plan removal without mutating the archive. Input order is newest first.
/// A new manual save cannot evict the latest opening baseline or another
/// document. When no valid plan exists, the database transaction must abort.
pub fn archive_victims(
    items: &[ArchiveEntry<'_>],
    incoming: ArchiveEntry<'_>,
    budget: u64,
    per_doc: usize,
    max_rows: usize,
) -> Option<Vec<i64>> {
    let mut bytes = items
        .iter()
        .try_fold(incoming.bytes, |sum, v| sum.checked_add(v.bytes))?;
    let mut count = 1 + items.iter().filter(|v| v.doc == incoming.doc).count();
    let mut rows = items.len() + 1;
    let baseline = items
        .iter()
        .find(|v| v.doc == incoming.doc && v.opened)
        .filter(|_| !incoming.opened)
        .map(|v| v.id);
    let mut ids = Vec::new();
    for item in items.iter().rev() {
        if bytes <= budget && count <= per_doc && rows <= max_rows {
            break;
        }
        if item.doc == incoming.doc && !protected_version(item.pinned, Some(item.id) == baseline) {
            ids.push(item.id);
            bytes -= item.bytes;
            count -= 1;
            rows -= 1;
        }
    }
    (bytes <= budget && rows <= max_rows && count <= per_doc).then_some(ids)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewStamp {
    pub doc: u128,
    pub version: u64,
    pub page: usize,
    pub layer: usize,
}
impl ViewStamp {
    pub fn of(doc: &Snapshot) -> Self {
        Self {
            doc: doc.id(),
            version: doc.version(),
            page: doc.page_index(),
            layer: doc.active(),
        }
    }
    pub fn owns(self, doc: &Snapshot) -> bool {
        self.doc == doc.id()
    }
    pub fn unchanged(self, doc: &Snapshot) -> bool {
        self.owns(doc) && self.version == doc.version()
    }
}
pub fn dirty<T: PartialEq>(saved: Option<T>, current: T) -> bool {
    saved != Some(current)
}

/// Desktop checkpoints preserve the Windows revision-only policy. Private
/// mobile drafts include page and layer navigation in their saved stamp.
pub struct Schedule<T> {
    pub saved: Option<T>,
    pub retry: bool,
    pub disk_full: bool,
    pub dispatched: bool,
    pub started: Instant,
    pub changed: Instant,
}
impl<T: Copy + Eq> Schedule<T> {
    pub fn new(saved: Option<T>) -> Self {
        let now = Instant::now();
        Self {
            saved,
            retry: false,
            disk_full: false,
            dispatched: false,
            changed: now,
            started: now,
        }
    }
    fn wait(&self, now: Instant, parked: bool) -> Duration {
        let age = now.saturating_duration_since(self.started);
        let retry = if self.retry {
            RETRY.saturating_sub(age)
        } else {
            Duration::ZERO
        };
        let quiet = if !self.dispatched || parked {
            Duration::ZERO
        } else {
            QUIET
                .saturating_sub(now.saturating_duration_since(self.changed))
                .min(MAX_PENDING.saturating_sub(age))
        };
        retry.max(quiet)
    }
    pub fn start(&mut self, now: Instant) {
        self.started = now;
        self.dispatched = true;
    }
    pub fn complete(&mut self, result: Result<T, io::ErrorKind>, now: Instant) -> bool {
        match result {
            Ok(written) => {
                self.saved = Some(written);
                self.retry = false;
                self.disk_full = false;
                true
            }
            Err(error) => {
                self.retry = true;
                self.disk_full = error == io::ErrorKind::StorageFull;
                self.changed = now;
                self.started = now;
                false
            }
        }
    }
}

/// One desktop tab owns a recovery slot and an encoder. OS dialogs, window
/// focus, file ownership and the tab index remain with the native host.
pub struct Checkpoint {
    pub detached: bool,
    pub protected: bool,
    pub previous_slot: Option<PathBuf>,
    pub worker: Option<thread::JoinHandle<io::Result<u64>>>,
    schedule: Schedule<u64>,
}
impl std::ops::Deref for Checkpoint {
    type Target = Schedule<u64>;
    fn deref(&self) -> &Self::Target {
        &self.schedule
    }
}
impl std::ops::DerefMut for Checkpoint {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.schedule
    }
}
impl Checkpoint {
    pub fn new(saved: Option<u64>) -> Self {
        Self {
            detached: false,
            protected: false,
            previous_slot: None,
            worker: None,
            schedule: Schedule::new(saved),
        }
    }
    pub fn poll(&mut self, wait: bool) -> Option<bool> {
        if !wait && !self.worker.as_ref()?.is_finished() {
            return None;
        }
        let result = match self.worker.take()?.join() {
            Ok(Ok(version)) => Ok(version),
            Ok(Err(e)) => Err(e.kind()),
            Err(_) => Err(io::ErrorKind::Other),
        };
        Some(self.schedule.complete(result, Instant::now()))
    }
    pub fn launch(
        &mut self,
        job: io::Result<thread::JoinHandle<io::Result<u64>>>,
    ) -> io::Result<()> {
        self.schedule.start(Instant::now());
        // Preserve a visible warning until the retry actually succeeds.
        self.schedule.retry |= job.is_err();
        self.worker = Some(job?);
        Ok(())
    }
    pub fn schedule(&mut self, engine: &Engine, path: &Path, parked: bool) -> io::Result<()> {
        if self.worker.is_none()
            && dirty(self.saved, engine.doc().version())
            && self.schedule.wait(Instant::now(), parked).is_zero()
            && let Some(snapshot) = engine.snapshot()
        {
            let path = path.to_owned();
            self.launch(thread::Builder::new().spawn(move || {
                snapshot.save_recovery_slot(&path)?;
                Ok(snapshot.version())
            }))?;
        }
        Ok(())
    }
    pub fn flush(&mut self, engine: &Engine, path: &Path) -> io::Result<()> {
        self.poll(true);
        if engine.is_drawing() {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        let current = engine.doc().version();
        if self.protected {
            return if !dirty(self.saved, current) {
                Ok(())
            } else {
                Err(io::ErrorKind::WouldBlock.into())
            };
        }
        if dirty(self.saved, current) || !path.is_file() {
            let result = engine.doc().save_recovery_slot(path);
            self.schedule.complete(
                result.as_ref().map(|_| current).map_err(io::Error::kind),
                Instant::now(),
            );
            result?;
        }
        Ok(())
    }
}

/// The native writer is serial per slot. Callbacks may arrive out of order
/// (for instance snapshot creation can fail on the UI thread).
struct Ticket {
    id: u64,
    view: ViewStamp,
    done: Option<Result<(), io::ErrorKind>>,
}
pub struct Recovery {
    observed: ViewStamp,
    schedule: Schedule<ViewStamp>,
    queue: VecDeque<Ticket>,
}
impl Recovery {
    pub fn new(view: ViewStamp, saved: bool) -> Self {
        Self {
            observed: view,
            schedule: Schedule::new(saved.then_some(view)),
            queue: VecDeque::new(),
        }
    }
    pub fn state(&self, view: ViewStamp, busy: bool) -> u32 {
        if view.doc != self.observed.doc {
            return 32;
        }
        dirty(self.schedule.saved, view) as u32
            | ((!self.queue.is_empty() as u32) << 1)
            | ((self.schedule.retry as u32) << 2)
            | ((self.schedule.disk_full as u32) << 3)
            | ((busy as u32) << 4)
    }
    fn observe(&mut self, now: Instant, view: ViewStamp) -> bool {
        if view.doc != self.observed.doc {
            return false;
        }
        if view != self.observed {
            self.observed = view;
            self.schedule.changed = now;
        }
        let latest = self.queue.back().map(|q| q.view).or(self.schedule.saved);
        dirty(latest, view) || self.queue.is_empty() && self.schedule.retry
    }
    pub fn delay(&mut self, now: Instant, view: ViewStamp, busy: bool) -> u32 {
        if !self.observe(now, view) || !self.queue.is_empty() {
            return u32::MAX;
        }
        if busy {
            return 200;
        }
        self.schedule
            .wait(now, false)
            .as_nanos()
            .div_ceil(1_000_000) as u32
    }
    pub fn begin(&mut self, now: Instant, view: ViewStamp, busy: bool, force: bool) -> u64 {
        if busy || !self.observe(now, view) {
            return 0;
        }
        if !force && (!self.queue.is_empty() || !self.schedule.wait(now, false).is_zero()) {
            return 0;
        }
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        if id == 0 {
            return 0;
        }
        self.queue.push_back(Ticket {
            id,
            view,
            done: None,
        });
        self.schedule.start(now);
        id
    }
    pub fn finish(&mut self, now: Instant, id: u64, result: Result<(), io::ErrorKind>) -> bool {
        let Some(ticket) = self
            .queue
            .iter_mut()
            .find(|q| q.id == id && q.done.is_none())
        else {
            return false;
        };
        ticket.done = Some(result);
        while self.queue.front().is_some_and(|q| q.done.is_some()) {
            let ticket = self.queue.pop_front().unwrap();
            self.schedule
                .complete(ticket.done.unwrap().map(|_| ticket.view), now);
        }
        true
    }
}
