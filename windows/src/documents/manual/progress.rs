//! Progress stays in memory. Observing a slow save never probes the volume
//! being written, acquires its locks, or mutates the snapshot.
use super::*;

use std::sync::atomic::{AtomicI32, AtomicU8};

#[derive(Clone, Copy)]
#[repr(u8)]
pub(super) enum Step {
    Validate,
    Snapshot,
    Queued,
    PreviousCheckpoint,
    Preparing,
    SlotMetadata,
    Recovery,
    Pinning,
    Ready,
    Launching,
    FreeSpace,
    Native,
    Committed,
    Apply,
    Recent,
    Tabs,
    History,
    Finished,
    Error,
}

struct State {
    started: Instant,
    phase: AtomicU8,
    os_error: AtomicI32,

}

#[derive(Clone)]
pub(in crate::documents) struct Progress(Arc<State>);

impl Default for Progress {
    fn default() -> Self {
        Self(Arc::new(State {
            started: Instant::now(),
            phase: AtomicU8::new(Step::Validate as u8),
            os_error: AtomicI32::new(0),

        }))
    }
}

impl Progress {
    pub(super) fn set(&self, step: Step) {

        self.0.phase.store(step as u8, Ordering::Release);
    }
    pub(super) fn failed(&self, error: &io::Error) {
        self.0
            .os_error
            .store(error.raw_os_error().unwrap_or(-1), Ordering::Relaxed);
        self.set(Step::Error);
    }

}

impl App {

    pub(super) fn slow_save_notice(&mut self) -> bool {
        self.manual_notice_at(Instant::now())
    }
    pub(super) fn manual_notice_at(&mut self, now: Instant) -> bool {
        let Some(target) = self.documents.saves.targets().next() else {
            return false;
        };
        let elapsed = now
            .saturating_duration_since(target.progress.0.started)
            .as_secs();
        if elapsed < 5 || self.drag != Drag::Idle || self.work.busy() {
            return false;
        }
        let l = self.work.lang();
        let message = tr(
            l,
            [
                "儲存仍在進行，請勿強制關閉。可以繼續繪製。",
                "保存仍在进行，请勿强制关闭。可以继续绘制。",
                "保存中です。強制終了せず、そのまま描画を続けられます。",
                "Still saving. You can keep drawing. Do not force quit.",
                "저장 중입니다. 강제 종료하지 마세요. 계속 그릴 수 있습니다.",
            ],
        );
        let note = format!("{} · {message} ({} s)", name_of(&target.path), elapsed);
        if self.status == note {
            return false;
        }
        self.status = note;
        true
    }
}
