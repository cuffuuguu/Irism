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
    #[serde(default)]
    detached: bool,
    title: String,
    #[serde(default)]
    document: Option<String>,
    #[serde(default)]
    version: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    foreign: Option<Foreign>,
    source: Option<(PathBuf, u64, u32)>,
    manual: Option<u64>,
    zoom: f32,
    pan: (i32, i32),
    angle: f32,
    mirror: bool,
    page: usize,
    layer: usize,
}

// Only the workspace index carries this association. No source file is
// opened during recovery, and an IRSP opened via File > Open cannot set it.
#[derive(Serialize, Deserialize)]
struct Foreign {
    path: PathBuf,
    format: String,
    len: usize,
    crc: u32,
}

impl Foreign {
    fn capture(engine: &Engine) -> Option<Self> {
        let path = engine.source_path()?;
        let format = engine.source_format()?;
        let (len, crc) = engine.source_fingerprint()?;
        Self::valid_path(path, format).then(|| Self {
            path: path.to_owned(),
            format: format.to_owned(),
            len,
            crc,
        })
    }

    fn valid_path(path: &Path, format: &str) -> bool {
        matches!(format, "CLIP" | "PSD" | "PSB")
            && local_path(path)
            && path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case(format))
    }

    fn attach(&self, engine: &mut Engine) -> bool {
        Self::valid_path(&self.path, &self.format)
            // The engine applies the configured limit for each source format.
            && engine.restore_source_link(&self.path, self.len, self.crc, &self.format)
    }
}

fn load<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.file_type().is_symlink() {
        return None;
    }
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
    let name = name.strip_suffix(".bak")
        .or_else(|| name.strip_suffix(".pending"))
        .unwrap_or(&name);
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
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let f = fs::File::open(path)?;
    let len = f.metadata()?.len();
    // The native stream reader enforces the appropriate format limit and
    // can verify a future envelope without allocating its payload.
    Engine::read_native(io::BufReader::with_capacity(256*1024,f),len)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Recovered {
    Primary,
    Pending,
    PendingOverDamaged,
    Backup,
}

// Only complete native snapshots are candidates. An interrupted temporary
// *.part file is never followed. A valid slot with a different document ID
// always takes precedence over a stray pending file, whatever its version.
fn latest_slot(path: &Path) -> io::Result<(Engine, Recovered)> {
    latest_slot_with(path,read_slot)
}

fn latest_slot_with(path:&Path,read:impl Fn(&Path)->io::Result<Engine>)->io::Result<(Engine,Recovered)> {
    // A newer format or insufficient RAM is not evidence of damage. Never
    // substitute an older drawing or advance its checkpoint in either case.
    let keep = |e: &io::Error| e.kind() == io::ErrorKind::OutOfMemory || newer_irsp_version(e).is_some();
    let primary = match read(path) {
        Err(e) if keep(&e) => return Err(e),
        result=>result
    };
    let damaged = primary.as_ref().is_err_and(|e| e.kind()!=io::ErrorKind::NotFound);
    let previous = primary.map(|e| (e, Recovered::Primary))
        .or_else(|_| read(&backup(path)).map(|e| (e, Recovered::Backup)));
    if previous.as_ref().is_err_and(keep){return previous;}
    let pending = pending_checkpoint(path);
    if let Ok((old, _)) = &previous {
        let mut header = [0; 48];
        if !fs::symlink_metadata(&pending).is_ok_and(|m| m.is_file())
            || fs::File::open(&pending).and_then(|mut f| f.read_exact(&mut header)).is_err()
        {
            return previous;
        }
        if !native_header(&header) {
            // Only trust the version after checking the complete stream.
            // The extra decimal digits move the common document-ID field.
            if header.starts_with(b"IRSP") && let Err(e) = read(&pending) {
                if let Some(version) = newer_irsp_version(&e) {
                    let start = 23 + version.to_string().len();
                    if u128::from_le_bytes(header[start..start+16].try_into().unwrap()) == old.doc().id() {
                        return Err(e);
                    }
                } else if keep(&e) {
                    return Err(e);
                }
            }
            return previous;
        }
        if u128::from_le_bytes(header[24..40].try_into().unwrap()) != old.doc().id()
            || u64::from_le_bytes(header[40..48].try_into().unwrap()) <= old.doc().version()
        {
            return previous;
        }
    }
    if !fs::symlink_metadata(&pending).is_ok_and(|m| m.is_file()) {return previous;}
    let prior=previous.as_ref().ok().map(|(e,kind)|(e.doc().id(),e.doc().version(),*kind));
    // Both snapshots can be extremely large. Release the verified fallback
    // before trying a newer pending image, reopening it only on failure.
    drop(previous);
    match read(&pending) {
        Err(e) if keep(&e) => return Err(e),
        Ok(newer) if prior.is_none_or(|(id,version,_)|newer.doc().id()==id && newer.doc().version()>version) => {
            return Ok((newer,if damaged {Recovered::PendingOverDamaged} else {Recovered::Pending}));
        }
        _=>{}
    }
    let (id,version,kind)=prior.ok_or(io::ErrorKind::InvalidData)?;
    let fallback=if kind==Recovered::Primary {read(path)?} else {read(&backup(path))?};
    if fallback.doc().id()!=id || fallback.doc().version()!=version {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok((fallback,kind))
}

fn newer_notice(l: Lang, version: u16) -> String {
    let text = crate::migration::tr(l, [
        "已保留復原資料。請使用新版 Irism 開啟。", "已保留恢复数据。请使用新版 Irism 打开。",
        "復元用データは残っています。新しいバージョンの Irism で開いてください。",
        "Recovery data was kept. Open it with a newer version of Irism.",
        "복구 데이터를 보관했습니다. 최신 버전의 Irism에서 열어 주세요.",
    ]);
    format!("IRSP{version}  ·  {text}")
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

// Only protect the journal namespace in this installation's own workspace
// family. An artist's ordinary "session.irsp" elsewhere is a normal document.
fn workspace_root(dir: &Path) -> Option<&Path> {
    let brand = dir.parent()?;
    let owner = brand.file_name()?.to_str()?;
    let name = dir.file_name()?.to_str()?.to_ascii_lowercase();
    if owner.eq_ignore_ascii_case("Irispectrum") && name == "workspace" {
        return brand.parent();
    }
    if !owner.eq_ignore_ascii_case("Irism") {
        return None;
    }
    if matches!(name.as_str(), "workspace" | "workspace-m3" | "workspace-independent") {
        return brand.parent();
    }
    let channel = name.strip_prefix("workspace-rc-")?;
    let version = channel.strip_suffix("-independent").unwrap_or(channel);
    let (release, candidate) = version.split_once("-rc")?;
    let number = |s: &str| s.parse::<u16>().is_ok_and(|v| v.to_string() == s);
    if !number(candidate) || candidate == "0"
        || release.split('.').count() != 3 || !release.split('.').all(number)
    {
        return None;
    }
    brand.parent()
}

// Startup uses lexical comparisons only. Never touch a source from the tab
// index until the artist explicitly opens or saves it.
fn reserved_slot(path: &Path, workspace: &Path, equal: fn(&Path, &Path) -> bool) -> bool {
    let Some(dir) = path.parent().filter(|_| slot(path).is_some() || versions::reserved(path)) else {
        return false;
    };
    equal(dir, workspace)
        || matches!((workspace_root(dir), workspace_root(workspace)),
                    (Some(a), Some(b)) if equal(a, b))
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
        reserved_slot(path, workspace, same_file)
            || path.canonicalize().ok().is_some_and(|p| reserved_slot(&p, workspace, same_file))
    }

    pub(super) fn new_session(&self) -> PathBuf {
        let mut id = serial();
        loop {
            let p = self.session.with_file_name(slot_name(id));
            if p != self.session
                && !p.exists()
                && !backup(&p).exists()
                && !pending_checkpoint(&p).exists()
                && !self.documents.parked.iter().any(|t| t.session == p)
            {
                return p;
            }
            id = id.wrapping_add(1);
        }
    }

    pub(super) fn remove_slot(&self, path: &Path, document: &Snapshot) {
        // Reject paths outside this workspace even if metadata is damaged.
        if path.parent() != self.session.parent() || slot(path).is_none() {
            return;
        }
        for p in [path.to_owned(), backup(path), pending_checkpoint(path)] {
            if Revision::belongs_to(&p, document) {
                let _ = fs::remove_file(p);
            }
        }
    }

    pub(super) fn write_tabs(&self) -> io::Result<()> {
        let mut rows = Vec::with_capacity(self.tab_count());
        for i in 0..self.tab_count() {
            let (path, title, engine, origin, manual, checkpoint, zoom, pan, angle, mirror) =
                if let Some(t) = self.parked(i) {
                    (
                        &t.session,
                        &t.title,
                        &t.engine,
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
                        &self.work.e,
                        &self.origin,
                        self.manual,
                        &self.checkpoint,
                        self.zoom,
                        self.pan,
                        self.work.angle,
                        self.work.mirror_x,
                    )
                };
            let doc = engine.doc();
            let slot_path = checkpoint.previous_slot.as_deref()
                .filter(|_|checkpoint.saved.is_none()).unwrap_or(path);
            let slot = slot(slot_path).ok_or(io::ErrorKind::InvalidData)?;
            let source = origin
                .as_ref()
                .filter(|(p, _)| p.to_str().is_some() && manual <= checkpoint.saved)
                .map(|(p, rev)| (p.clone(), rev.len, rev.digest));
            rows.push(Row {
                slot,
                detached: checkpoint.detached,
                title: title.clone(),
                document: Some(format!("{:032x}", doc.id())),
                version: Some(doc.version()),
                foreign: Foreign::capture(engine),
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
            active: rows.get(self.documents.active).map_or(0, |row|row.slot),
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
            .filter(|p| local_path(p) && !reserved_slot(p, dir, same_name))
            .take(RECENT_LIMIT)
            .collect();
        let l = self.work.lang();
        let index = load::<Index>(&dir.join(INDEX))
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
        let mut budget_limited = false;
        let mut newer = None;
        let mut fallback = false;
        let mut interrupted = false;
        let mut seen = BTreeSet::new();
        for row in index.rows {
            if !seen.insert(row.slot) {
                continue;
            }
            let path = dir.join(slot_name(row.slot));
            let (mut engine, recovered) = match latest_slot(&path) {
                Ok(v)=>v,
                Err(e)=>{
                    newer = newer.max(newer_irsp_version(&e));
                    budget_limited|=e.kind()==io::ErrorKind::OutOfMemory;
                    incomplete=true;
                    continue
                }
            };
            let backup_used = recovered == Recovered::Backup;
            let version = engine.doc().version();
            let same_document = row.document.as_deref()
                .is_some_and(|s| s == format!("{:032x}", engine.doc().id()));
            let mismatched = row.document.is_some() && !same_document;
            let from_pending = matches!(recovered, Recovered::Pending | Recovered::PendingOverDamaged);
            if from_pending && mismatched {
                // A mismatched pending copy must never be promoted over a
                // damaged primary. Leave it for explicit manual recovery.
                incomplete = true;
                continue;
            }
            let titled = !row.title.is_empty()
                && !mismatched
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
            // The async snapshot may be newer than the tab index. In that
            // case use the active layer and page recorded in the snapshot.
            if !backup_used && titled && row.version.is_none_or(|v| v == version) {
                engine.switch_page(row.page);
                engine.select(row.layer);
            }
            let mut t = Canvas::new(engine, path, title);
            t.checkpoint.detached = row.detached || backup_used;
            t.checkpoint.protected = backup_used || recovered==Recovered::PendingOverDamaged
                || (!from_pending && fs::symlink_metadata(pending_checkpoint(&t.session)).is_ok());
            if from_pending {
                interrupted = true;
                // Re-attempt promotion on the next tick. The original
                // pending file remains readable until promotion succeeds.
                if !t.checkpoint.protected { t.checkpoint.saved = None; }
            }
            if backup_used {
                // The backup already holds this checkpoint. Leave both the
                // broken slot and its backup alone on idle timer ticks, and
                // never silently replace a newer native source with a backup.
                fallback = true;
            } else if mismatched {
                // A slot was replaced by another document. Never inherit its
                // predecessor's save target, even when the version matches.
                incomplete = true;
            } else if !row.detached {
                t.manual = row.manual.filter(|&v| v == version);
                if let Some(link) = row.foreign
                    && (!same_document || !link.attach(&mut t.engine))
                {
                    t.manual = None;
                    incomplete = true;
                }
                let had_source = row.source.is_some();
                t.origin = row
                    .source
                    .filter(|(p, _, _)| {
                        local_path(p)
                            && p.extension()
                                .is_some_and(|ext| ext.eq_ignore_ascii_case("irsp"))
                            && !reserved_slot(p, dir, same_name)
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
                .text("已恢復上次工作階段", "前回の作業を復元しました", "Session restored")
                .into();
        } else if self.session.exists() || backup(&self.session).exists()
            || pending_checkpoint(&self.session).exists() {
            self.session = self.new_session();
        }
        if let Some(version) = newer {
            self.status = newer_notice(l, version);
        } else if budget_limited {
            self.status=crate::migration::tr(l,[
                "記憶體不足，已保留復原檔。請調高記憶體預算後再從復原選單開啟。",
                "内存不足，已保留恢复文件。请调高内存预算后再从恢复菜单打开。",
                "メモリ不足のため復元用データを残しました。メモリの割り当てを増やし、復元メニューから開き直してください。",
                "Recovery files were kept. Increase the memory budget and reopen them from the recovery menu.",
                "메모리가 부족해 복구 파일을 보관했습니다. 메모리 할당량을 늘린 후 복구 메뉴에서 다시 열어 주세요."
            ]).into();
        } else if incomplete {
            self.status = l
                .text(
                    "部分畫布無法復原，原復原檔已保留。",
                    "一部のキャンバスを復元できませんでした。復元用データは残っています。",
                    "Some canvases could not be restored. Their recovery files are retained.",
                )
                .into();
        } else if fallback {
            self.status = l
                .text(
                    "已從備份恢復，請另存副本。",
                    "バックアップから復元しました。原稿を別名で保存してください。",
                    "Recovered from backup. Save a copy.",
                )
                .into();
        } else if interrupted {
            self.status = l.text(
                "已從中斷的自動保存復原，請另存副本。",
                "自動保存の中断時に残ったデータから復元しました。原稿を別名で保存してください。",
                "Recovered an interrupted autosave. Save a separate copy.",
            ).into();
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
                    "ファイルの履歴を記録できませんでした",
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
                    l.text("開啟復原副本", "復元用データを開く", "Open Recovery Copy"),
                );
                m.add("recovery.versions", &format!("{}…", versions::title(l)));
                m.add(
                    "recovery.latest",
                    l.text("最近的自動保存", "最新の自動保存", "Latest autosave"),
                )
                .enabled = self.session.is_file() || pending_checkpoint(&self.session).is_file();
                if pending_checkpoint(&self.session).is_file() {
                    m.add(
                        "recovery.pending",
                        l.text(
                            "中斷的自動保存副本",
                            "自動保存の中断時に残ったデータ",
                            "Interrupted autosave copy",
                        ),
                    );
                }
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
                "読み込める復元用データがありません。",
                "No readable recovery copy is available.",
            )
            .to_owned()
        };
        let engine = match key {
            "recovery.latest" => latest_slot(&self.session).map(|(e, _)| e),
            "recovery.pending" => read_slot(&pending_checkpoint(&self.session)),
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
                latest_slot(&path).map(|(e, _)| e)
            }
        }
        .map_err(|e| if let Some(version) = newer_irsp_version(&e) {
            newer_notice(l, version)
        } else if e.kind()==io::ErrorKind::OutOfMemory {
            dialogs::file_message(l,"recovery",&e)
        } else {unavailable()})?;
        let title = format!(
            "{} · {}",
            l.text("復原副本", "復元した原稿", "Recovered"),
            self.title
        );
        self.add_document(engine, Some(title), None, false)
    }
}
