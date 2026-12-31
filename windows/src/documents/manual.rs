//! Ctrl+S uses the canvas's normal checkpoint lane, then one native writer.
//! Editing or switching tabs cannot change a queued immutable snapshot. Once
//! the checkpoint has landed, autosaving can continue during the disk commit.
use super::*;
use migration::tr;
use std::{
    collections::VecDeque,
    os::windows::ffi::OsStrExt,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
mod progress;

mod wait;
use progress::{Progress, Step};

const MAX_QUEUED: usize = 4;

#[derive(Default)]
pub(super) struct Saves {
    active: Option<Flight>,
    waiting: VecDeque<Job>,
    pub(super) notices: VecDeque<(bool, String)>,

}

struct Target {
    progress: Progress,
    slot: PathBuf,
    doc: u128,
    version: u64,
    page: usize,
    layer: usize,
    path: PathBuf,
    expected: Option<Revision>,
    copy: bool,
}
impl Target {
    fn same_view(&self, d: &Snapshot) -> bool {
        self.doc == d.id()
            && self.version == d.version()
            && self.page == d.page_index()
            && self.layer == d.active()
    }
}

struct Job {
    target: Target,
    snapshot: Arc<Snapshot>,
    stage: Stage,
}
enum Stage {
    Waiting,
    Writing(mpsc::Receiver<Prepared>),
    Ready(Prepared),
}
#[derive(Default)]
struct Prepared {
    checkpointed: bool,
    bytes: u64,
    capture: Option<Result<versions::Capture, versions::Issue>>,
}

struct Flight {
    target: Target,
    low: Arc<AtomicBool>,
    warned: bool,
    prepared: Prepared,
    worker: thread::JoinHandle<io::Result<(Saved, &'static str)>>,
}

pub(super) fn busy(l: Lang) -> String {
    tr(
        l,
        [
            "已有檔案在儲存，請稍後重試。",
            "已有文件正在保存，请稍后重试。",
            "ほかの保存処理が終わってから、もう一度お試しください。",
            "A save is in progress. Try again shortly.",
            "저장 중입니다. 잠시 후 다시 시도하세요.",
        ],
    )
    .into()
}
fn saving(l: Lang) -> &'static str {
    tr(
        l,
        [
            "正在背景儲存…",
            "正在后台保存…",
            "バックグラウンドで保存中…",
            "Saving in the background…",
            "백그라운드에서 저장 중…",
        ],
    )
}
fn space_warning(l: Lang) -> &'static str {
    tr(
        l,
        [
            "磁碟空間不足，請準備其他儲存位置。",
            "磁盘空间不足，请准备其他保存位置。",
            "空き容量が少なくなっています。別の保存先を用意してください。",
            "Disk space is low. Prepare another save location.",
            "디스크 여유 공간이 부족합니다. 다른 저장 위치를 준비하세요.",
        ],
    )
}
fn required_space(previous: u64, incoming: u64) -> u64 {
    previous
        .saturating_add(incoming.max(previous))
        .saturating_add(128 * 1024 * 1024)
}
fn low_space(path: &Path, previous: u64, incoming: u64) -> bool {
    let Some(dir) = path.parent() else {
        return false;
    };
    let name: Vec<_> = dir.as_os_str().encode_wide().chain([0]).collect();
    let mut free = 0;
    (unsafe { GetDiskFreeSpaceExW(name.as_ptr(), &mut free, null_mut(), null_mut()) != 0 })
        && free < required_space(previous, incoming)
}

impl Saves {
    fn targets(&self) -> impl Iterator<Item = &Target> {
        self.active
            .iter()
            .map(|f| &f.target)
            .chain(self.waiting.iter().map(|j| &j.target))
    }
    pub(super) fn holds(&self, session: &Path) -> bool {
        self.targets().any(|s| s.slot == session)
    }
    pub(super) fn reserved(&self, path: &Path) -> bool {
        self.targets().any(|s| same_file(&s.path, path))
    }
    pub(super) fn owner(&self, path: &Path) -> Option<&Path> {
        self.targets()
            .find(|s| !s.copy && same_file(&s.path, path))
            .map(|s| s.slot.as_path())
    }
    pub(super) fn stage(
        &mut self,
        slot: &Path,
        checkpoint: &mut Checkpoint,
        history: &versions::Archive,
    ) -> bool {
        let Some(job) = self
            .waiting
            .iter_mut()
            .find(|j| j.target.slot == slot && matches!(j.stage, Stage::Waiting))
        else {
            return false;
        };
        if checkpoint.worker.is_some() {
            job.target.progress.set(Step::PreviousCheckpoint);
            return true;
        }
        let (tx, rx) = mpsc::channel();
        let snapshot = job.snapshot.clone();
        let progress = job.target.progress.clone();
        progress.set(Step::Preparing);
        let pinned = history.pinned.clone();
        let slot = slot.to_owned();
        let saved = checkpoint.saved;
        let worker = thread::Builder::new()
            .name("irism-save-checkpoint".into())
            .spawn(move || {
                let version = snapshot.version();
                if let Some(newer) = saved.filter(|v| *v > version) {
                    // A newer valid checkpoint takes precedence over this request.
                    progress.set(Step::Ready);
                    let _ = tx.send(Prepared {
                        checkpointed: true,
                        ..Default::default()
                    });
                    return Ok(newer);
                }
                progress.set(Step::SlotMetadata);
                if saved != Some(version) || !slot.is_file() {
                    progress.set(Step::Recovery);
                    snapshot
                        .save_recovery_slot(&slot)
                        .inspect_err(|e| progress.failed(e))?;
                }
                // Pin the exact session file before a subsequent stroke rotates it.
                progress.set(Step::Pinning);
                let bytes = fs::metadata(&slot).map_or(0, |m| m.len());
                let capture = versions::Capture::manual(&slot, &snapshot, pinned);
                progress.set(Step::Ready);
                let _ = tx.send(Prepared {
                    checkpointed: true,
                    bytes,
                    capture: Some(capture),
                });
                Ok(version)
            });
        checkpoint.started = Instant::now();
        checkpoint.dispatched = true;
        checkpoint.retry |= worker.is_err();
        checkpoint.worker = worker.ok();
        // A disconnected sender is a failed checkpoint. The manual save must
        // still be tried, including when the recovery drive is full or locked.
        job.stage = Stage::Writing(rx);
        true
    }
    fn start(&mut self, l: Lang) -> io::Result<()> {
        if self.active.is_some() {
            return Ok(());
        }
        let Some(job) = self.waiting.front_mut() else {
            return Ok(());
        };
        if let Stage::Writing(rx) = &job.stage {
            job.stage = match rx.try_recv() {
                Ok(value) => Stage::Ready(value),
                Err(mpsc::TryRecvError::Empty) => return Ok(()),
                Err(mpsc::TryRecvError::Disconnected) => Stage::Ready(Prepared::default()),
            };
        }
        if !matches!(job.stage, Stage::Ready(_)) {
            return Ok(());
        }
        let Job {
            target,
            snapshot,
            stage,
        } = self.waiting.pop_front().unwrap();
        let Stage::Ready(prepared) = stage else {
            unreachable!()
        };
        let path = target.path.clone();
        let expected = target.expected;
        let copy = target.copy;
        let low = Arc::new(AtomicBool::new(false));
        let flag = low.clone();
        let bytes = prepared.bytes;
        let progress = target.progress.clone();
        progress.set(Step::Launching);

        let worker = thread::Builder::new()
            .name("irism-save".into())
            .spawn(move || {
                progress.set(Step::FreeSpace);
                flag.store(
                    low_space(&path, expected.map_or(0, |s| s.len), bytes),
                    Ordering::Relaxed,
                );
                progress.set(Step::Native);

                let result = snapshot
                    .save_checked(&path, expected)
                    .inspect_err(|e| progress.failed(e))?;
                progress.set(Step::Committed);
                Ok((result, dialogs::native_saved(l, &snapshot, copy)))
            })?;
        self.active = Some(Flight {
            target,
            worker,
            prepared,
            low,
            warned: false,
        });
        Ok(())
    }
}

impl App {
    pub(crate) fn saving_target(&self) -> Option<PathBuf> {
        self.documents
            .saves
            .targets()
            .find(|t| t.slot == self.session && !t.copy)
            .map(|t| t.path.clone())
    }
    pub(crate) fn queue_native(&mut self, path: PathBuf, copy: bool) -> Result<(), String> {

        let progress = Progress::default();
        progress.set(Step::Validate);
        let l = self.work.lang();
        if self.work.busy() || self.work.e.is_drawing() {
            return Err(tr(
                l,
                [
                    "請先結束目前筆畫。",
                    "请先结束当前笔画。",
                    "線を描き終えてから保存してください。",
                    "Finish the current stroke first.",
                    "현재 획을 마무리한 뒤 저장하세요.",
                ],
            )
            .into());
        }
        for earlier in self.documents.saves.targets() {
            let same = earlier.slot == self.session;
            if same_file(&earlier.path, &path) {
                if !same || copy || earlier.copy {
                    return Err(busy(l));
                }
                if earlier.same_view(self.work.doc()) {
                    self.status = saving(l).into();
                    return Ok(());
                }
            } else if same && !copy && !earlier.copy {
                return Err(busy(l));
            }
        }
        let expected = if copy {
            if self.copy_name_reserved(&path) {
                return Err(busy(l));
            }
            None
        } else {
            self.check_save_target(&path)?
        };
        if self.documents.saves.waiting.len() >= MAX_QUEUED {
            return Err(busy(l));
        }
        if !copy {
            self.protect_damaged_slot(true);
        }
        let queue = &mut self.documents.saves;
        progress.set(Step::Snapshot);
        let snapshot = Arc::new(self.work.e.snapshot().ok_or_else(|| busy(l))?);
        progress.set(Step::Queued);
        let target = Target {
            progress,
            slot: self.session.clone(),
            doc: snapshot.id(),
            version: snapshot.version(),
            page: snapshot.page_index(),
            layer: snapshot.active(),
            path,
            expected,
            copy,
        };
        let stage = if copy {
            Stage::Ready(Prepared::default())
        } else {
            Stage::Waiting
        };
        let job = Job {
            target,
            snapshot,
            stage,
        };
        queue.waiting.push_back(job);
        self.status = saving(l).into();
        self.tick_documents();
        Ok(())
    }

    fn save_fault(&mut self, detail: String) {
        let l = self.work.lang();
        let prefix = tr(
            l,
            [
                "儲存失敗，請另存新檔。",
                "保存失败，请另存为新文件。",
                "保存できませんでした。別名で保存してください。",
                "Save failed. Save to a new file.",
                "저장하지 못했습니다. 다른 이름으로 저장하세요.",
            ],
        );
        self.status = format!("{prefix}\n{detail}");
        self.documents
            .saves
            .notices
            .push_back((true, self.status.clone()));
    }
    fn finish_save(&mut self, flight: Flight) {
        let l = self.work.lang();
        let Flight {
            target,
            worker,
            prepared,
            low,
            ..
        } = flight;
        let (out, message) = match worker.join() {
            Ok(Ok(saved)) => saved,
            Ok(Err(e)) => {
                self.save_fault(format!(
                    "{}\n{}",
                    target.path.display(),
                    dialogs::file_message(l, "save", &e)
                ));
                return;
            }
            Err(_) => {
                self.save_fault(target.path.display().to_string());
                return;
            }
        };
        target.progress.set(Step::Apply);
        let name = name_of(&out.path);
        self.status = format!("{message}  ·  {name}");
        if !target.copy {
            let (title, origin, manual, checkpoint, doc) = if self.session == target.slot {
                (
                    &mut self.title,
                    &mut self.origin,
                    &mut self.manual,
                    &mut self.checkpoint,
                    self.work.doc(),
                )
            } else if let Some(t) = self
                .documents
                .parked
                .iter_mut()
                .find(|t| t.session == target.slot)
            {
                (
                    &mut t.title,
                    &mut t.origin,
                    &mut t.manual,
                    &mut t.checkpoint,
                    t.engine.doc(),
                )
            } else {
                self.save_fault(out.path.display().to_string());
                return;
            };
            if doc.id() != target.doc {
                self.save_fault(out.path.display().to_string());
                return;
            }
            *title = name.clone();
            *origin = Some((out.path.clone(), out.revision));
            *manual = Some(target.version);
            checkpoint.detached = false;
            if doc.version() != target.version {
                self.status = format!(
                    "{name} · {}",
                    tr(
                        l,
                        [
                            "已儲存先前版本，後續修改尚未儲存。",
                            "已保存先前版本，后续修改尚未保存。",
                            "保存開始後の変更はまだ保存されていません。",
                            "Saved. Later edits remain unsaved.",
                            "저장을 시작한 후의 변경 사항은 아직 저장되지 않았습니다."
                        ]
                    )
                );
            }
            // A second Ctrl+S follows the actual first commit, including a
            // conflict sibling. Never refresh its stamp by reading the disk.
            for job in &mut self.documents.saves.waiting {
                if job.target.slot == target.slot && !job.target.copy {
                    job.target.path = out.path.clone();
                    job.target.expected = Some(out.revision);
                }
            }
            target.progress.set(Step::Recent);
            self.note_recent(&out.path);
            // write_tabs withholds a new origin until the recovery version
            // catches up; on failure this also detaches a stale Save As target.
            target.progress.set(Step::Tabs);
            self.record_tabs();
            if prepared.checkpointed {
                target.progress.set(Step::History);
                if let Err(note) =
                    self.documents
                        .history
                        .commit(&target.slot, name, prepared.capture, l)
                {
                    self.status = note.into();
                }
            } else {
                self.status = tr(
                    l,
                    [
                        "作品已儲存，自動保存失敗。",
                        "作品已保存，自动保存失败。",
                        "原稿は保存しましたが、自動保存に失敗しました。",
                        "Project saved. Recovery data could not be written.",
                        "작품은 저장했지만 자동 저장에 실패했습니다.",
                    ],
                )
                .into();
            }
        }
        if out.conflict {
            let text = tr(
                l,
                [
                    "原檔未更動，已另存副本至",
                    "原文件未更改，已另存副本至",
                    "元のファイルは上書きせず、次の場所に保存しました。",
                    "The original was kept. A separate copy was saved at",
                    "원본을 유지하고 다음 위치에 사본을 저장했습니다.",
                ],
            );
            self.status = format!("{text}\n{}", out.path.display());
            self.documents
                .saves
                .notices
                .push_back((false, self.status.clone()));
        } else if low.load(Ordering::Relaxed) {
            self.status = format!("{message}  ·  {}", space_warning(l));
        }
        target.progress.set(Step::Finished);
    }
    pub(super) fn poll_saves(&mut self) -> bool {
        let mut changed = false;
        let l = self.work.lang();
        if let Some(active) = &mut self.documents.saves.active {
            if active.worker.is_finished() && self.drag == Drag::Idle && !self.work.busy() {
                let flight = self.documents.saves.active.take().unwrap();
                self.finish_save(flight);
                changed = true;
            } else if !active.warned && active.low.load(Ordering::Relaxed) {
                active.warned = true;
                self.status = space_warning(l).into();
                changed = true;
            }
        }
        if let Err(e) = self.documents.saves.start(l) {
            self.save_fault(dialogs::file_message(l, "save", &e));
            changed = true;
        }
        changed || self.slow_save_notice()
    }
}
