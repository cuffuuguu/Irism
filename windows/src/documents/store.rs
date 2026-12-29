//! Only explicitly opened/saved local files enter history. Restoring a session
//! reads bounded metadata and the workspace's own numbered IRSP slots. Neither
//! the recent list nor the old source path is followed to recreate artwork.
use super::*;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::BTreeSet,
    io::{Read, Write},
    path::{Component, Prefix},
    time::{SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;

const INDEX: &str = "tabs-v1.json";
const RECENT: &str = "recent-files-v1.json";
const JSON_LIMIT: u64 = 2 * 1024 * 1024;
const RECENT_LIMIT: usize = 12;

#[derive(Serialize, Deserialize, Default)]
struct Index {
    active: u64,
    rows: Vec<Row>,
}

#[derive(Serialize, Deserialize, Default)]
struct Row {
    slot: u64,
    title: String,
    source: Option<(PathBuf, u64, u32)>,
    manual: Option<u64>,
    zoom: f32,
    pan: (i32, i32),
    angle: f32,
    mirror: bool,
    page: usize,
    layer: usize,
}

fn load<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let f = fs::File::open(path).ok()?;
    let mut bytes = vec![];
    f.take(JSON_LIMIT + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > JSON_LIMIT {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

fn write_json(path: &Path, data: &impl Serialize) -> io::Result<()> {
    let bytes = serde_json::to_vec(data).map_err(io::Error::other)?;
    if bytes.len() as u64 > JSON_LIMIT {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    let temp = path.with_extension(format!("{}.{}.part", std::process::id(), serial()));
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    let result = (|| {
        f.write_all(&bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

fn serial() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros() as u64
}

fn slot_name(id: u64) -> String {
    if id == 0 {
        "session.irsp".into()
    } else {
        format!("session-{id}.irsp")
    }
}

fn slot(path: &Path) -> Option<u64> {
    let name = path.file_name()?.to_str()?.to_ascii_lowercase();
    let name = name.strip_suffix(".bak").unwrap_or(&name);
    if name == "session.irsp" {
        return Some(0);
    }
    let id = name
        .strip_prefix("session-")?
        .strip_suffix(".irsp")?
        .parse()
        .ok()?;
    (name == slot_name(id)).then_some(id)
}

fn existing_slots(dir: &Path) -> BTreeSet<u64> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| slot(&entry.path()))
        .collect()
}

fn read_slot(path: &Path) -> io::Result<Engine> {
    if fs::symlink_metadata(path)?.file_type().is_symlink() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let f = fs::File::open(path)?;
    if f.metadata()?.len() > LIMIT as u64 {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    let mut bytes = vec![];
    f.take(LIMIT as u64 + 1).read_to_end(&mut bytes)?;
    Engine::decode(&bytes)
}

pub(super) fn name_of(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn same_name(a: &Path, b: &Path) -> bool {
    a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
        || a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

pub(super) fn same_file(a: &Path, b: &Path) -> bool {
    same_name(a, b)
        || matches!((a.canonicalize(), b.canonicalize()), (Ok(x), Ok(y)) if same_name(&x, &y))
}

pub(super) fn local_path(path: &Path) -> bool {
    let mut components = path.components();
    let Some(Component::Prefix(prefix)) = components.next() else {
        return false;
    };
    let Prefix::Disk(drive) = prefix.kind() else {
        return false;
    };
    if !drive.is_ascii_alphabetic() || !matches!(components.next(), Some(Component::RootDir))
        || path.file_name().is_none() || path.to_str().is_none()
        || components.any(|c| !matches!(c, Component::Normal(n) if !n.to_string_lossy().contains(|c: char| c == ':' || c.is_control())))
    {
        return false;
    }
    // Only removable, fixed or RAM disks. Reject device namespaces, UNC
    // shares and mapped network drives. No artwork is probed during startup.
    let root = [drive as u16, b':' as u16, b'\\' as u16, 0];
    matches!(unsafe { GetDriveTypeW(root.as_ptr()) }, 2 | 3 | 6)
}

impl App {
    pub(crate) fn is_recovery_path(&self, path: &Path) -> bool {
        let workspace = self.session.parent().unwrap_or(Path::new(""));
        (slot(path).is_some() && path.parent().is_some_and(|p| same_file(p, workspace)))
            || path.canonicalize().ok().is_some_and(|p| {
                slot(&p).is_some() && p.parent().is_some_and(|dir| same_file(dir, workspace))
            })
    }

    pub(super) fn new_session(&self) -> PathBuf {
        let mut id = serial();
        loop {
            let p = self.session.with_file_name(slot_name(id));
            if p != self.session
                && !p.exists()
                && !backup(&p).exists()
                && !self.documents.parked.iter().any(|t| t.session == p)
            {
                return p;
            }
            id = id.wrapping_add(1);
        }
    }

    pub(super) fn remove_slot(&self, path: &Path) {
        // Reject paths outside this workspace even if metadata is damaged.
        if path.parent() != self.session.parent() || slot(path).is_none() {
            return;
        }
        for p in [path.to_owned(), backup(path)] {
            if Revision::read(&p).ok().flatten().is_some() {
                let _ = fs::remove_file(p);
            }
        }
    }

    pub(super) fn write_tabs(&self) -> io::Result<()> {
        let mut rows = Vec::with_capacity(self.tab_count());
        for i in 0..self.tab_count() {
            let (path, title, doc, origin, manual, checkpoint, zoom, pan, angle, mirror) =
                if let Some(t) = self.parked(i) {
                    (
                        &t.session,
                        &t.title,
                        t.engine.doc(),
                        &t.origin,
                        t.manual,
                        &t.checkpoint,
                        t.zoom,
                        t.pan,
                        t.angle,
                        t.mirror,
                    )
                } else {
                    (
                        &self.session,
                        &self.title,
                        self.work.doc(),
                        &self.origin,
                        self.manual,
                        &self.checkpoint,
                        self.zoom,
                        self.pan,
                        self.work.angle,
                        self.work.mirror_x,
                    )
                };
            let slot = slot(path).ok_or(io::ErrorKind::InvalidData)?;
            let source = origin
                .as_ref()
                .filter(|(p, _)| p.to_str().is_some() && manual <= checkpoint.saved)
                .map(|(p, rev)| (p.clone(), rev.len, rev.digest));
            rows.push(Row {
                slot,
                title: title.clone(),
                source,
                manual,
                zoom,
                pan,
                angle,
                mirror,
                page: doc.page_index(),
                layer: doc.active(),
            });
        }
        let index = Index {
            active: rows[self.documents.active].slot,
            rows,
        };
        write_json(&self.session.with_file_name(INDEX), &index)
    }

    pub(super) fn record_tabs(&mut self) {
        if let Err(err) = self.write_tabs() {
            self.status = self.recovery_error(err);
        }
    }

    pub(crate) fn restore_documents(&mut self, dir: &Path) {
        self.documents.recent = load::<Vec<PathBuf>>(&dir.join(RECENT))
            .unwrap_or_default()
            .into_iter()
            .filter(|p| {
                local_path(p)
                    && !(slot(p).is_some() && p.parent().is_some_and(|v| same_name(v, dir)))
            })
            .take(RECENT_LIMIT)
            .collect();
        let l = self.work.lang();
        let index = load::<Index>(&dir.join(INDEX))
            .filter(|v| !v.rows.is_empty())
            .unwrap_or_else(|| Index {
                active: 0,
                rows: existing_slots(dir)
                    .into_iter()
                    .map(|slot| Row {
                        slot,
                        zoom: 0.,
                        ..Default::default()
                    })
                    .collect(),
            });
        let mut incomplete = false;
        let mut fallback = false;
        let mut seen = BTreeSet::new();
        for row in index.rows {
            if !seen.insert(row.slot) {
                continue;
            }
            let path = dir.join(slot_name(row.slot));
            let (mut engine, backup_used) = match read_slot(&path) {
                Ok(e) => (e, false),
                Err(_) => match read_slot(&backup(&path)) {
                    Ok(e) => (e, true),
                    Err(_) => {
                        incomplete = true;
                        continue;
                    }
                },
            };
            let version = engine.doc().version();
            let titled = !row.title.is_empty()
                && row.title.len() <= 2048
                && !row.title.contains(char::is_control);
            let title = if titled {
                row.title
            } else {
                format!(
                    "{} {}",
                    l.text("已復原", "復元済み", "Recovered"),
                    self.documents.parked.len() + 1
                )
            };
            if !backup_used && titled {
                engine.switch_page(row.page);
                engine.select(row.layer);
            }
            let mut t = Canvas::new(engine, path, title);
            if backup_used {
                // Never silently replace a newer native source with a backup.
                fallback = true;
                t.checkpoint.saved = None;
            } else {
                t.manual = row.manual.filter(|&v| v == version);
                let had_source = row.source.is_some();
                t.origin = row
                    .source
                    .filter(|(p, _, _)| {
                        local_path(p)
                            && p.extension()
                                .is_some_and(|ext| ext.eq_ignore_ascii_case("irsp"))
                            && !(slot(p).is_some() && p.parent().is_some_and(|v| same_name(v, dir)))
                            && !self.documents.parked.iter().any(|other| {
                                other.origin.as_ref().is_some_and(|(s, _)| same_name(s, p))
                            })
                    })
                    .map(|(p, len, digest)| (p, Revision { len, digest }));
                if had_source && t.origin.is_none() {
                    t.manual = None;
                }
            }
            t.zoom = if row.zoom == 0. {
                0.
            } else {
                row.zoom.clamp(0.001, 64.)
            };
            t.pan = (
                row.pan.0.clamp(-50_000_000, 50_000_000),
                row.pan.1.clamp(-50_000_000, 50_000_000),
            );
            t.angle = row.angle % 360.;
            t.mirror = row.mirror;
            if row.slot == index.active {
                self.documents.active = self.documents.parked.len();
            }
            self.documents.parked.push(t);
        }
        if !self.documents.parked.is_empty() {
            let mut tab = self.documents.parked.remove(self.documents.active);
            self.exchange_document(&mut tab);
            self.status = l
                .text("已恢復上次工作階段", "前回の作業を復元", "Session restored")
                .into();
        } else if self.session.exists() || backup(&self.session).exists() {
            self.session = self.new_session();
        }
        if incomplete {
            self.status = l
                .text(
                    "部分畫布無法復原，原復原檔已保留。",
                    "復元できないキャンバスがあります。元の復元ファイルは保持されています。",
                    "Some canvases could not be restored. Their recovery files are retained.",
                )
                .into();
        } else if fallback {
            self.status = l
                .text(
                    "已從備份恢復，請另存副本。",
                    "バックアップから復元しました。別名で保存してください。",
                    "Recovered from backup. Save a copy.",
                )
                .into();
        }
    }

    pub(crate) fn note_recent(&mut self, path: &Path) {
        let Ok(path) = std::path::absolute(path) else {
            return;
        };
        if !local_path(&path) || self.is_recovery_path(&path) {
            return;
        }
        let recent = &mut self.documents.recent;
        recent.retain(|p| !same_name(p, &path));
        recent.insert(0, path);
        recent.truncate(RECENT_LIMIT);
        if write_json(&self.session.with_file_name(RECENT), recent).is_err() {
            self.status = self
                .work
                .lang()
                .text(
                    "無法記住最近使用的檔案",
                    "最近使ったファイルを記録できません",
                    "Could not record recent files",
                )
                .into();
        }
    }

    pub(super) fn clear_recent(&mut self) -> Result<(), String> {
        write_json(&self.session.with_file_name(RECENT), &Vec::<PathBuf>::new())
            .map_err(|e| e.to_string())?;
        self.documents.recent.clear();
        self.status = self
            .work
            .lang()
            .text(
                "已清除最近使用的檔案清單",
                "履歴を消去しました",
                "Recent files cleared",
            )
            .into();
        Ok(())
    }

    pub(crate) fn document_menu(&self, key: &str) -> Option<Menu> {
        let l = self.work.lang();
        match key {
            "recent" => {
                let mut m = Menu::new(
                    key,
                    l.text("最近使用的檔案", "最近使ったファイル", "Open Recent"),
                );
                for (index, path) in self.documents.recent.iter().enumerate() {
                    let parent = path.parent().unwrap_or(Path::new(""));
                    let title = format!("{}    ·    {}", name_of(path), parent.display());
                    m.add(&format!("recent.open.{index}"), &title);
                }
                if self.documents.recent.is_empty() {
                    m.add(
                        "",
                        l.text("沒有最近使用的檔案", "履歴はありません", "No recent files"),
                    )
                    .enabled = false;
                }
                let clear = m.add(
                    "recent.clear",
                    l.text("清除歷史記錄", "履歴を消去", "Clear Recent Files"),
                );
                clear.divider = true;
                clear.enabled = !self.documents.recent.is_empty();
                Some(m)
            }
            "documents" => {
                let mut m = Menu::new(
                    key,
                    l.text("開啟的畫布", "開いているキャンバス", "Open Canvases"),
                );
                for i in 0..self.tab_count() {
                    let (title, dirty) = self.tab_info(i);
                    m.mark(
                        &format!("tab.select.{i}"),
                        &format!("{}{}", title, if dirty { " *" } else { "" }),
                        i == self.documents.active,
                    );
                }
                Some(m)
            }
            "recovery" => {
                let mut m = Menu::new(
                    key,
                    l.text("開啟復原副本", "復元用のコピーを開く", "Open Recovery Copy"),
                );
                m.add(
                    "recovery.latest",
                    l.text("最近的自動保存", "最新の自動保存", "Latest autosave"),
                )
                .enabled = self.session.is_file();
                m.add(
                    "recovery.previous",
                    l.text("前一次自動保存", "前回の自動保存", "Previous autosave"),
                )
                .enabled = backup(&self.session).is_file();
                m.add(
                    "recovery.saved",
                    l.text(
                        "前一次儲存的備份",
                        "前回保存時のバックアップ",
                        "Previous saved version",
                    ),
                )
                .enabled = self.origin.is_some();
                if let Some(dir) = self.session.parent() {
                    for id in existing_slots(dir) {
                        let p = dir.join(slot_name(id));
                        if p != self.session
                            && !self.documents.parked.iter().any(|t| t.session == p)
                        {
                            m.add(&format!("recovery.slot.{id}"), &slot_name(id));
                        }
                    }
                }
                Some(m)
            }
            _ => None,
        }
    }

    pub(super) fn open_recovery(&mut self, key: &str) -> Result<(), String> {
        let l = self.work.lang();
        self.checkpoint.poll(true);
        let unavailable = || {
            l.text(
                "沒有可用的復原副本。",
                "復元用のコピーがありません。",
                "No readable recovery copy is available.",
            )
            .to_owned()
        };
        let engine = match key {
            "recovery.latest" => read_slot(&self.session),
            "recovery.previous" => read_slot(&backup(&self.session)),
            "recovery.saved" => {
                let (path, _) = self.origin.as_ref().ok_or_else(unavailable)?;
                read_slot(&backup(path))
            }
            _ => {
                let id = key
                    .strip_prefix("recovery.slot.")
                    .and_then(|v| v.parse().ok())
                    .ok_or_else(unavailable)?;
                let path = self.session.with_file_name(slot_name(id));
                read_slot(&path).or_else(|_| read_slot(&backup(&path)))
            }
        }
        .map_err(|_| unavailable())?;
        let title = format!(
            "{} · {}",
            l.text("復原副本", "復元コピー", "Recovered"),
            self.title
        );
        self.add_document(engine, Some(title), None, false)
    }
}
