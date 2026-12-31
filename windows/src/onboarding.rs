use super::{App, HWND, Lang, is_rc, Mode, Preferences, calibration, pen_keys, gesture_setup};

pub(super) unsafe fn present<T:crate::publishing::Panel>(h:HWND, form:crate::publishing::Form, ui:&mut T)->Result<isize,String>{

    form.show(h,true,ui)
}

pub(super) fn replay_title(l:Lang)->&'static str {
    super::migration::tr(l,["重新執行初始設定（筆壓與快捷鍵）…","重新运行初始设置（笔压与快捷键）…",
        "初期設定をやり直す（筆圧・ショートカット）…","Run initial setup again (pressure and shortcuts)…",
        "초기 설정 다시 실행 (필압 및 단축키)…"])
}

// Both first launch and Start learning enter this same sequence. Nested
// runs work exclusively on the owning settings dialog's unsaved values.
pub(super) unsafe fn run(
    h: HWND, prefs:&mut Preferences, pen:&mut pen_keys::Bindings, profile:&mut calibration::Profile,
    mode:Mode, nested:bool, progress:impl Fn()->LibraryTitle,
) -> Result<bool,String> {
    let original=(*profile,prefs.gamma);
    let old_keys=prefs.keys.clone();
    let previous=pen.clone();
    if calibration::pressure_page(h,prefs,pen,profile,mode,progress())?
        && gesture_setup::shortcuts_page(h,prefs,pen,progress())? {
        gesture_setup::special::ring::edit(h,prefs,pen,true,progress())?;
        gesture_setup::special::edit(h,prefs,pen,mode,nested,progress())?;
    }
    Ok(original!=(*profile,prefs.gamma) || *pen!=previous || prefs.keys!=old_keys)
}

/// Setup pages are modal. Show transfer progress in the existing title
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
        let mut prefs=self.work.prefs.clone();
        let mut pen=self.spaces.pen.clone();
        let mut profile=self.spaces.calibration;
        if let Some(t)=&self.tablet {t.active(false);}
        let result=run(h,&mut prefs,&mut pen,&mut profile,self.input_mode,false,
            ||self.updates.guide_progress(self.work.lang()));
        if let Some(t)=&self.tablet {t.active(true);}
        if result? { self.apply_setup(prefs,pen,profile)?; }
        if let Some(dir) = self.session.parent() {
            fs::write(marker(dir, is_rc()), b"1").map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}
