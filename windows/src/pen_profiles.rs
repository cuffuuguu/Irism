//! Pen profile changes never read or write the driver in the contact path.
use super::*;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
};
mod panel;

const FILE: &str = "pen-profiles-v1.json";
const MAX_BYTES: u64 = 128 * 1024;
const MAX_PROFILES: usize = 32;
const MAX_LINKS: usize = 8;

#[derive(Serialize, Deserialize)]
#[serde(remote = "Mode", rename_all = "lowercase")]
enum StoredMode {
    Auto,
    WinTab,
    Ink,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    calibration: calibration::Profile,
    bindings: pen_keys::Bindings,
    gamma: f32,
    #[serde(with = "StoredMode")]
    mode: Mode,
}
impl Settings {
    fn snapshot(a: &App) -> Self {
        Self {
            calibration: a.spaces.calibration,
            bindings: a.spaces.pen.clone(),
            gamma: a.work.prefs.gamma,
            mode: a.input_mode,
        }
    }
    fn apply(&self, a: &mut App) {
        a.spaces.calibration = self.calibration;
        a.spaces.pen = self.bindings.clone();
        a.work.prefs.gamma = self.gamma;
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    name: String,
    settings: Settings,
    links: Vec<String>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Book {
    version: u8,
    automatic: bool,
    active: usize,
    entries: Vec<Entry>,
}
impl Default for Book {
    fn default() -> Self {
        Self {
            version: 1,
            automatic: true,
            active: 0,
            entries: Vec::new(),
        }
    }
}
fn code_ok(code: &str) -> bool {
    code.len() == 16 && code.bytes().all(|x| x.is_ascii_hexdigit()) && code != "0000000000000000"
}
fn name_ok(name: &str) -> bool {
    !name.is_empty()
        && name.trim() == name
        && name.encode_utf16().count() <= 32
        && !name.chars().any(char::is_control)
}
impl Book {
    fn active(&self) -> Option<&Entry> {
        self.entries.get(self.active)
    }
    fn valid(&self) -> bool {
        let mut names = std::collections::HashSet::new();
        let mut links = std::collections::HashSet::new();
        self.version == 1
            && self.entries.len() <= MAX_PROFILES
            && self.active < self.entries.len().max(1)
            && self.entries.iter().all(|e| {
                name_ok(&e.name)
                    && names.insert(e.name.to_lowercase())
                    && (0.25..=4.).contains(&e.settings.gamma)
                    && e.links.len() <= MAX_LINKS
                    && e.links.iter().all(|id| {
                        id.split_once(':').is_some_and(|(source, code)| {
                            matches!(source, "ink" | "wintab")
                                && code_ok(code)
                                && code == code.to_ascii_lowercase()
                        }) && links.insert(id.as_str())
                    })
            })
    }
    fn linked(&self, id: &str) -> Option<usize> {
        self.entries
            .iter()
            .position(|p| p.links.iter().any(|x| x == id))
    }
    fn attach(&mut self, id: &str) {
        if self.active().is_none_or(|p| p.links.len() >= MAX_LINKS) {
            return;
        }
        if let Some(i) = self.linked(id) {
            self.entries[i].links.retain(|x| x != id);
        }
        self.entries[self.active].links.push(id.to_owned());
    }
    fn remove(&mut self) {
        if self.active().is_some() {
            self.entries.remove(self.active);
            self.active = self.active.min(self.entries.len().saturating_sub(1));
        }
    }
    fn capture(&mut self, mut s: Settings, deferred_for: Option<Mode>) {
        if let Some(p) = self.entries.get_mut(self.active) {
            if deferred_for == Some(s.mode) {
                s.mode = p.settings.mode
            }
            p.settings = s;
        }
    }
}

fn read_bytes(path: &Path) -> io::Result<Option<Vec<u8>>> {
    let file = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(Some(bytes))
}
fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SERIAL: AtomicU64 = AtomicU64::new(0);
    let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let stage = path.with_file_name(format!("{FILE}.{pid}.{serial}.part"));
    let mut file = File::create_new(&stage)?;
    let wrote = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    let result = wrote.and_then(|_| fs::rename(&stage, path));
    if result.is_err() {
        let _ = fs::remove_file(stage);
    }
    result
}

#[derive(Default)]
pub(super) struct Profiles {
    book: Book,
    saved: Option<Vec<u8>>,
    blocked: bool,
    last: Option<String>,
    automatic_selection: bool,
    // Preserve a manually requested mode while the current pen stream stays open.
    deferred_for: Option<Mode>,
}
impl Profiles {
    fn read(path: &Path) -> io::Result<Self> {
        let Some(bytes) = read_bytes(path)? else {
            return Ok(Self::default());
        };
        let book: Book = serde_json::from_slice(&bytes)?;
        if !book.valid() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(Self {
            book,
            saved: Some(bytes),
            ..Self::default()
        })
    }
    fn write(&mut self, path: &Path, book: &Book) -> io::Result<()> {
        if self.blocked || !book.valid() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        if self.saved.is_none() && book.entries.is_empty() {
            return Ok(());
        }
        let bytes = serde_json::to_vec_pretty(book)?;
        if self.saved.as_ref() == Some(&bytes) {
            return Ok(());
        }
        if bytes.len() as u64 > MAX_BYTES || read_bytes(path)? != self.saved {
            return Err(io::ErrorKind::InvalidData.into());
        }
        replace(path, &bytes)?;
        self.saved = Some(bytes);
        Ok(())
    }
}
fn write_error(l: Lang) -> String {
    l.text(
        "無法儲存筆設定檔。請檢查檔案是否有變更或無法寫入。",
        "ペン設定を保存できません。ファイルの変更や書き込み権限を確認してください。",
        "Could not save pen profiles. Check for external changes and write access.",
    )
    .into()
}
fn read_error(l: Lang) -> String {
    l.text(
        "無法讀取 pen-profiles-v1.json。已保留原檔，請檢查後重新啟動。",
        "pen-profiles-v1.json を読み込めません。元のファイルを確認後、再起動してください。",
        "Could not read pen-profiles-v1.json. The original is intact. Check the file and restart.",
    )
    .into()
}

impl App {
    fn profile_idle(&self, entering_wintab: bool) -> bool {
        self.drag == Drag::Idle
            && (!self.tablet_down || entering_wintab)
            && self.pointer.is_none()
            && self.pen_keys.hover_source.is_none()
            && self.pen_keys.mouse_up.is_none()
            && !self.work.busy()
    }
    pub(super) fn load_pen_profiles(&mut self, fallback: Mode) -> Mode {
        match Profiles::read(&self.session.with_file_name(FILE)) {
            Ok(profiles) => {
                let mode = profiles.book.active().map(|p| {
                    p.settings.apply(self);
                    p.settings.mode
                });
                self.pen_profiles = profiles;
                mode.unwrap_or(fallback)
            }
            Err(_) => {
                self.pen_profiles = Profiles {
                    blocked: true,
                    ..Profiles::default()
                };
                self.status = read_error(self.work.lang());
                fallback
            }
        }
    }
    fn capture_profile(&mut self) {
        let current = Settings::snapshot(self);
        let profiles = &mut self.pen_profiles;
        if profiles.deferred_for != Some(current.mode) {
            profiles.deferred_for = None;
        }
        profiles.book.capture(current, profiles.deferred_for);
    }
    pub(super) fn save_pen_profiles(&mut self) -> Result<(), String> {
        if self.pen_profiles.book.entries.is_empty() {
            return Ok(());
        }
        self.capture_profile();
        let book = self.pen_profiles.book.clone();
        self.pen_profiles
            .write(&self.session.with_file_name(FILE), &book)
            .map_err(|_| write_error(self.work.lang()))
    }
    pub(super) fn observe_pen_device(&mut self, _h: HWND, source: Source, key: Option<String>) {
        // WinTab marks the tablet down just before dispatching the initial down.
        if !self.profile_idle(source == Source::WinTab) {
            return;
        }
        let source = match source {
            Source::Ink | Source::InkUnreported => "ink",
            Source::WinTab => "wintab",
            _ => return,
        };
        let id = key
            .filter(|code| code_ok(code))
            .map(|code| format!("{source}:{}", code.to_ascii_lowercase()));
        self.pen_profiles.last = id;
        let profiles = &self.pen_profiles;
        if !profiles.book.automatic {
            return;
        }
        let Some(i) = profiles
            .last
            .as_deref()
            .and_then(|id| profiles.book.linked(id))
        else {
            return;
        };
        if i == profiles.book.active {
            return;
        }
        self.capture_profile();
        let entry = self.pen_profiles.book.entries[i].clone();
        self.pen_profiles.book.active = i;
        self.pen_profiles.automatic_selection = true;
        self.pen_profiles.deferred_for =
            (entry.settings.mode != self.input_mode).then_some(self.input_mode);
        entry.settings.apply(self);
        self.status = format!(
            "{} · {}",
            self.work.lang().text("筆設定檔", "ペン設定", "Pen profile"),
            entry.name
        );
        self.save_due = true;
    }
    fn commit_pen_profiles(&mut self, book: Book) -> Result<Mode, String> {
        let l = self.work.lang();
        if !self.profile_idle(false) {
            return Err(panel::busy(l));
        }
        self.pen_profiles
            .write(&self.session.with_file_name(FILE), &book)
            .map_err(|_| write_error(l))?;
        let mode = if let Some(p) = book.active() {
            p.settings.apply(self);
            p.settings.mode
        } else {
            self.input_mode
        };
        self.pen_profiles.book = book;
        self.pen_profiles.automatic_selection = false;
        self.pen_profiles.deferred_for = None;
        self.save_due = true;
        Ok(mode)
    }
    pub(super) unsafe fn manage_pen_profiles(&mut self, h: HWND) -> Result<(), String> {
        let l = self.work.lang();
        if !self.profile_idle(false) {
            return Err(panel::busy(l));
        }
        if self.pen_profiles.blocked {
            return Err(read_error(l));
        }
        let mut ui = panel::Manager::new(self);
        if ui.form().show(h, true, &mut ui)? == 1 {
            let mode = self.commit_pen_profiles(ui.book)?;
            if mode != self.input_mode {
                self.set_pen(h, mode, true);
            }
        }
        Ok(())
    }
}
