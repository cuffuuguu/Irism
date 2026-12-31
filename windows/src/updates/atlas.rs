//! Only the 26 reference files are fetched. A 16 MiB file chunk may straddle
//! two release assets. No archive headers, server paths or executables are installed.
use super::{Error, Result, github, install::digest};
use irism_core::reference::atlas::Catalog;
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    os::windows::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::Path,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
};
use windows_sys::Win32::Storage::FileSystem::*;
pub(super) const TOTAL: u64 = 8_432_880_846;

const CHUNK: u64 = 16 * 1024 * 1024;
#[derive(serde::Deserialize)]
pub(super) struct Volume {
    pub size: u64,
    pub sha256: String,
}
#[derive(serde::Deserialize)]
struct Item {
    name: String,
    size: u64,
    start: u64,
    chunks: Vec<String>,
}
#[derive(serde::Deserialize)]
struct Index {
    volumes: Vec<Volume>,
    files: Vec<Item>,
}
fn index() -> Result<Index> {
    let idx: Index =
        serde_json::from_str(include_str!("atlas-data1.json")).map_err(|_| Error::Untrusted)?;
    if idx.volumes.len() != 5
        || idx.volumes.iter().any(|v| v.size == 0 || v.size >= 2 * 1024 * 1024 * 1024)
        || idx.volumes.iter().map(|v| v.size).sum::<u64>() != TOTAL
        || idx.files.len() != 26
        || idx.files.iter().map(|f| f.size).sum::<u64>() != TOTAL
    {
        return Err(Error::Untrusted);
    }
    let end = idx.volumes.iter().map(|v| v.size).sum::<u64>();
    let mut next=0u64;
    for (i, f) in idx.files.iter().enumerate() {
        let name = if i < 13 {
            format!("pose-{i:02}.irsa")
        } else {
            format!("light-{:02}.irsl", i - 13)
        };
        if f.name != name
            || f.size == 0
            || f.start != next
            || f.start.checked_add(f.size).is_none_or(|s| s > end)
            || f.chunks.len() as u64 != f.size.div_ceil(CHUNK)
            || f.chunks
                .iter()
                .any(|h| h.len() != 64 || !h.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return Err(Error::Untrusted);
        }
        next+=f.size;
    }
    Ok(idx)
}
#[derive(Default)]
pub(super) struct Progress {
    pub stop: AtomicBool,
    pub verified: AtomicU64,
}
impl Progress {
    fn check(&self) -> Result<()> {
        if self.stop.load(Ordering::Acquire) {
            Err(Error::Network)
        } else {
            Ok(())
        }
    }
}
fn disk<T>(_: T) -> Error {
    Error::Disk
}

fn exclusive(path: &Path) -> Result<File> {
    let f = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .share_mode(0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(disk)?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    if unsafe { GetFileInformationByHandle(f.as_raw_handle(), &mut info) } == 0
        || info.nNumberOfLinks != 1
        || info.dwFileAttributes & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_DIRECTORY) != 0
    {
        return Err(Error::Disk);
    }
    Ok(f)
}
fn room(folder: &Path, bytes: u64) -> Result<()> {
    let folder: Vec<_> = folder.as_os_str().encode_wide().chain([0]).collect();
    let mut free = 0;
    if unsafe {
        GetDiskFreeSpaceExW(
            folder.as_ptr(),
            &mut free,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    } == 0
        || free < bytes + 128 * 1024 * 1024
    {
        return Err(Error::Disk);
    }
    Ok(())
}

fn read_span(
    volumes: &[Volume],
    mut start: u64,
    len: usize,
    mut read: impl FnMut(usize, u64, usize, u64) -> Result<Vec<u8>>,
) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    for (i, v) in volumes.iter().enumerate() {
        if start >= v.size {
            start -= v.size;
            continue;
        }
        let n = (v.size - start).min((len - bytes.len()) as u64) as usize;
        let part = read(i, start, n, v.size)?;
        if part.len() != n {
            return Err(Error::Network);
        }
        if n == len {
            return Ok(part);
        }
        bytes.extend_from_slice(&part);
        if bytes.len() == len {
            return Ok(bytes);
        }
        start = 0;
    }
    Err(Error::Untrusted)
}

fn copy_item(
    folder: &Path,
    item: &Item,
    p: &Progress,
    mut get: impl FnMut(u64, usize) -> Result<Vec<u8>>,
) -> Result<()> {
    // The cache is invisible to the engine until every member verifies and
    // the catalog opens. Recheck each existing block, even after an abrupt exit.
    let mut f = exclusive(&folder.join(&item.name))?;
    let mut length = f.metadata().map_err(disk)?.len();
    let mut buf = Vec::new();
    for (i, hash) in item.chunks.iter().enumerate() {
        p.check()?;
        let offset = i as u64 * CHUNK;
        let n = (item.size - offset).min(CHUNK) as usize;
        let mut valid = false;
        if length >= offset + n as u64 {
            buf.resize(n, 0);
            f.read_exact(&mut buf).map_err(disk)?;
            valid = digest(&buf)? == *hash;
        }
        if !valid {
            let chunk = get(item.start + offset, n)?;
            p.check()?;
            if chunk.len() != n || digest(&chunk)? != *hash {
                return Err(Error::Untrusted);
            }
            f.seek(SeekFrom::Start(offset)).map_err(disk)?;
            f.write_all(&chunk).map_err(disk)?;
            f.sync_data().map_err(disk)?;
            length = length.max(offset + n as u64);
        }
        p.verified.fetch_add(n as u64, Ordering::Release);
    }
    if length != item.size {
        f.set_len(item.size).map_err(disk)?;
        f.sync_data().map_err(disk)?
    }
    Ok(())
}
// Fast invalidation for locally edited/replaced files. The actual integrity
// checks are per-chunk SHA-256 at download/resume and CRC on page access.
fn stamps(folder: &Path, idx: &Index) -> Option<Vec<u8>> {
    let mut data = Vec::with_capacity(idx.files.len() * 16);
    for f in &idx.files {
        let m = folder.join(&f.name).symlink_metadata().ok()?;
        if !m.is_file()
            || m.len() != f.size
            || m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        {
            return None;
        }
        data.extend_from_slice(&m.creation_time().to_le_bytes());
        data.extend_from_slice(&m.last_write_time().to_le_bytes());
    }
    Some(data)
}
pub(super) fn open(folder: &Path) -> Option<Catalog> {
    let marker = folder.join("verified-v1");
    let m = marker.symlink_metadata().ok()?;
    if !m.is_file() || m.len() != 26 * 16 || m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    {
        return None;
    }
    if fs::read(marker).ok()? != stamps(folder, &index().ok()?)? {
        return None;
    }
    Catalog::open(folder)
        .ok()
        .filter(|c| c.light_stats().is_some())
}
fn transfer(
    folder: &Path,
    idx: &Index,
    p: &Progress,
    mut get: impl FnMut(u64, usize) -> Result<Vec<u8>>,
) -> Result<Catalog> {
    fs::create_dir_all(folder).map_err(disk)?;
    let _guard = exclusive(&folder.join("write.lock"))?;
    if let Some(c) = open(folder) {
        return Ok(c);
    }
    let marker = folder.join("verified-v1");
    if marker.exists() {
        fs::remove_file(&marker).map_err(disk)?
    }
    let need = idx
        .files
        .iter()
        .map(|f| {
            f.size
                .saturating_sub(folder.join(&f.name).metadata().map_or(0, |m| m.len()))
        })
        .sum();
    room(folder, need)?;
    for item in &idx.files {
        copy_item(folder, item, p, &mut get)?;
    }
    p.check()?;
    let catalog = Catalog::open(folder).map_err(disk)?;
    if catalog.light_stats().is_none() {
        return Err(Error::Untrusted);
    }
    let bytes = stamps(folder, idx).ok_or(Error::Disk)?;
    let mut marked = File::create_new(marker).map_err(disk)?;
    marked
        .write_all(&bytes)
        .and_then(|_| marked.sync_data())
        .map_err(disk)?;
    Ok(catalog)
}
pub(super) fn fetch(folder: &Path, p: &Progress) -> Result<Catalog> {
    let idx = index()?;
    let mut checked = false;
    transfer(folder, &idx, p, |offset, n| {
        p.check()?;
        if !checked {
            github::verify_data(&idx.volumes)?;
            checked = true;
        }
        read_span(&idx.volumes, offset, n, |i, start, len, total| {
            for wait in [0, 1, 3] {
                for _ in 0..wait * 10 {
                    p.check()?;
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                p.check()?;
                match github::part(i, start, len, total, &p.stop) {
                    Err(Error::Network) => continue,
                    other => return other,
                }
            }
            Err(Error::Network)
        })
    })
}
