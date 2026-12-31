use super::*;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[derive(PartialEq, Clone)]
struct Key(u128, usize, u64, Option<Selection>);
impl Key {
    fn new(a: &App) -> Self {
        let d = a.work.doc();
        Self(
            d.id(),
            d.page_index(),
            d.version(),
            a.work.e.selection().cloned(),
        )
    }
}
struct Worker {
    stop: Arc<AtomicBool>,
    job: thread::JoinHandle<Option<Vec<ColourCluster>>>,
}
#[derive(Default)]
pub(super) struct Samples {
    key: Option<Key>,
    job: Option<Worker>,
    colours: Vec<ColourCluster>,
    settled: bool,
}
impl Samples {
    pub(super) fn current(&self, a: &App) -> &[ColourCluster] {
        if !self.colours.is_empty() && self.key.as_ref() == Some(&Key::new(a)) {
            &self.colours
        } else {
            &[]
        }
    }
    fn cancel(&self) {
        if let Some(w) = &self.job {
            w.stop.store(true, Ordering::Relaxed);
        }
    }
}
impl Drop for Samples {
    fn drop(&mut self) {
        self.cancel();
    }
}
impl App {
    pub(crate) fn poll_spectrum(&mut self) -> bool {
        let o = self.spaces.colors.spectrum;
        let hwnd = self.aux[Pane::Wheel as usize];
        let active = o.lab
            && o.dots
            && !self.home.active
            && (!hwnd.is_null() || self.painter() && self.dock().area(Pane::Wheel).bottom > 0);
        let key = active.then(|| Key::new(self));
        let s = &mut self.spectrum_ui.samples;
        if s.key != key {
            s.cancel();
            s.key = key;
            s.colours.clear();
            s.settled = false;
            // Leave an idle tick between the last edit and cloning the snapshot.
            return false;
        }
        if let Some(w) = &s.job {
            if !w.job.is_finished() {
                return false;
            }
            let w = s.job.take().unwrap();
            if !w.stop.load(Ordering::Relaxed) {
                s.colours = w.job.join().ok().flatten().unwrap_or_default();
                s.settled = true;
                if !hwnd.is_null() {
                    unsafe {
                        InvalidateRect(hwnd, null_mut(), 0);
                    }
                }
                return true;
            }
        }
        if !active || s.settled || self.drag != Drag::Idle || self.work.busy() {
            return false;
        }
        let Some(snapshot) = self.work.e.snapshot() else {
            return false;
        };
        let selection = self.work.e.selection().cloned();
        let stop = Arc::new(AtomicBool::new(false));
        let cancel = stop.clone();
        if let Ok(job) = thread::Builder::new()
            .name("spectrum".into())
            .spawn(move || {
                spectrum_map::distribution_cancellable(&snapshot, selection.as_ref(), &cancel)
            })
        {
            s.job = Some(Worker { stop, job });
        } else {
            s.settled = true;
        }
        false
    }
}
