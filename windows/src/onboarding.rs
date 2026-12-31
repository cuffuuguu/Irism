use super::{App, HWND, Lang, is_rc};

/// Both setup pages are modal. Show transfer progress in the existing title
/// bar without changing pen coordinates, focus, or keyboard capture.
#[derive(Default)]
pub(crate) struct LibraryTitle {
    read: Option<Box<dyn Fn() -> String>>,
    title: String,
    previous: String,
}
pub(crate) const LIBRARY_TIMER: usize = 0x49524c;
impl LibraryTitle {
    pub(crate) fn new(read: impl Fn() -> String + 'static) -> Self {
        Self { read: Some(Box::new(read)), ..Default::default() }
    }
    pub(crate) unsafe fn attach(&mut self, h: HWND) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowTextW, SetTimer};
        if self.read.is_none() || h.is_null() { return; }
        let mut buf = [0; 256];
        let len = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32);
        if len <= 0 { return; }
        self.title = String::from_utf16_lossy(&buf[..len as usize]);
        self.update(h);
        SetTimer(h, LIBRARY_TIMER, 500, None);
    }
    pub(crate) unsafe fn update(&mut self, h: HWND) {
        use windows_sys::Win32::UI::WindowsAndMessaging::SetWindowTextW;
        let Some(read) = &self.read else { return; };
        let text = read();
        if text != self.previous && !self.title.is_empty() {
            SetWindowTextW(h, super::wide(&format!("{}    |    {text}", self.title)).as_ptr());
            self.previous = text;
        }
    }
}

// Windows LANGID uses the low ten bits for the primary language. Prefer the
// UI language to the user's time, keyboard and number formatting region.
pub(super) fn initial_language(id: u16) -> Lang {
    match id & 0x03ff {
        0x11 => Lang::Ja,
        0x12 => Lang::Ko,
        0x04 if matches!(id, 0x0004 | 0x0804 | 0x1004) => Lang::ZhHans,
        0x04 | 0 => Lang::Zh,
        _ => Lang::En,
    }
}
use std::{
    fs,
    path::{Path, PathBuf},
};

fn marker(dir: &Path, rc: bool) -> PathBuf {
    if rc && let Some(root) = dir.parent() {
        return root.join("rc-onboarding-v1.done");
    }
    dir.join("pen-intro-v1.done")
}

fn visited(dir: &Path, rc: bool) -> bool {
    let legacy = "pen-intro-v1.done";
    if marker(dir, rc).is_file() || dir.join(legacy).is_file() {
        return true;
    }
    rc && dir
        .parent()
        .and_then(|root| fs::read_dir(root).ok())
        .is_some_and(|entries| {
            entries.flatten().any(|e| {
                e.file_name().to_string_lossy().starts_with("Workspace-RC-")
                    && e.file_type().is_ok_and(|v| v.is_dir())
                    && e.path().join(legacy).is_file()
            })
        })
}

pub(super) fn show(dir: &Path, rc: bool, skip: bool, force: bool) -> bool {
    !skip && (force || !visited(dir, rc))
}

impl App {
    pub(super) unsafe fn onboard(&mut self, h: HWND) -> Result<(), String> {
        if self.drag != crate::Drag::Idle
            || self.pointer.is_some()
            || self.tablet_down
            || self.work.busy()
        {
            return Ok(());
        }
        if unsafe { self.pressure_intro(h)? }.is_some() {
            unsafe {
                self.gesture_intro(h)?;
            }
        }
        if let Some(dir) = self.session.parent() {
            fs::write(marker(dir, is_rc()), b"1").map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}
