//! One reader/writer per dedicated cache. No network, URLs or external metadata
//! are accepted here. The host supplies a platform SHA-256 implementation.
use serde::Deserialize;
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::{
    ffi::{CStr, c_char, c_void},
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

type HashFn = unsafe extern "C" fn(*mut c_void, *const u8, usize, *mut u8) -> bool;
const TOTAL: u64 = 8_432_880_846;
const CHUNK: u64 = 16 * 1024 * 1024;
const INDEX: &str = include_str!("../../../../../windows/src/updates/atlas-data1.json");

#[derive(Deserialize)]
struct Index {
    volumes: Vec<Volume>,
    files: Vec<Item>,
}
#[derive(Deserialize)]
struct Volume {
    size: u64,
}
#[derive(Deserialize)]
struct Item {
    name: String,
    start: u64,
    size: u64,
    chunks: Vec<String>,
}

fn index() -> Option<Index> {
    let idx: Index = serde_json::from_str(INDEX).ok()?;
    if idx.volumes.len() != 5 || idx.files.len() != 26 {
        return None;
    }
    let mut bytes = 0u64;
    for (i, item) in idx.files.iter().enumerate() {
        let name = if i < 13 {
            format!("pose-{i:02}.irsa")
        } else {
            format!("light-{:02}.irsl", i - 13)
        };
        if item.start != bytes
            || item.name != name
            || item.size == 0
            || item.chunks.len() as u64 != item.size.div_ceil(CHUNK)
            || item
                .chunks
                .iter()
                .any(|s| s.len() != 64 || !s.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return None;
        }
        bytes = bytes.checked_add(item.size)?;
    }
    if bytes != TOTAL {
        return None;
    }
    for v in &idx.volumes {
        if v.size == 0 || v.size > 1_700_000_000 {
            return None;
        }
        bytes = bytes.checked_sub(v.size)?;
    }
    (bytes == 0).then_some(idx)
}

struct Destination {
    f: File,
    partial: Option<PathBuf>,
}
fn safe_file(p: &Path) -> io::Result<bool> {
    match p.symlink_metadata() {
        Ok(m) => {
            if !m.is_file() {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            #[cfg(unix)]
            if m.nlink() != 1 {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            Ok(true)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}
fn destination(dir: &Path, item: &Item) -> io::Result<Destination> {
    let path = dir.join(&item.name);
    let done = safe_file(&path)?;
    let path = if done {
        path
    } else {
        dir.join(format!("{}.part", item.name))
    };
    let existing = done || safe_file(&path)?;
    let mut options = OpenOptions::new();
    options.read(true).write(!done).create_new(!existing);
    #[cfg(unix)]
    options.mode(0o600);
    #[cfg(target_vendor = "apple")]
    options.custom_flags(0x100); // O_NOFOLLOW
    #[cfg(any(target_os = "linux", target_os = "android"))]
    options.custom_flags(0x20000); // O_NOFOLLOW
    let f = options.open(&path)?;
    let metadata = f.metadata()?;
    if !metadata.is_file() || metadata.len() > item.size || (done && metadata.len() != item.size) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    #[cfg(unix)]
    if metadata.nlink() != 1 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(Destination {
        f,
        partial: (!done).then_some(path),
    })
}
struct Job {
    dir: PathBuf,
    _lock: File,
    idx: Index,
    at: usize,
    file: Option<Destination>,
    offset: u64,
    chunk: Vec<u8>,
    pending: usize,
    failed: bool,
    hash: Option<HashFn>,
    context: *mut c_void,
}
impl Job {
    fn open(dir: &Path) -> Option<Self> {
        if !dir.is_absolute() {
            return None;
        }
        let mut build = fs::DirBuilder::new();
        #[cfg(unix)]
        build.mode(0o700);
        if let Err(e) = build.create(dir)
            && e.kind() != io::ErrorKind::AlreadyExists
        {
            return None;
        }
        let meta = dir.symlink_metadata().ok()?;
        if !meta.is_dir() {
            return None;
        }
        #[cfg(unix)]
        if meta.mode() & 0o022 != 0 {
            return None;
        }
        let lock = File::open(dir).ok()?;
        lock.try_lock().ok()?;
        let mut chunk = Vec::new();
        chunk.try_reserve_exact(CHUNK as usize).ok()?;
        Some(Self {
            dir: dir.to_owned(),
            _lock: lock,
            idx: index()?,
            at: 0,
            file: None,
            offset: 0,
            chunk,
            pending: 0,
            failed: false,
            hash: None,
            context: std::ptr::null_mut(),
        })
    }
    fn valid(&self) -> Option<bool> {
        let mut result = [0u8; 32];
        let hash = self.hash?;
        // SAFETY: set_sha256 installs the host callback and its stable context.
        if !unsafe {
            hash(
                self.context,
                self.chunk.as_ptr(),
                self.chunk.len(),
                result.as_mut_ptr(),
            )
        } {
            return None;
        }
        let text = &self.idx.files.get(self.at)?.chunks[(self.offset / CHUNK) as usize];
        Some(
            result
                .iter()
                .enumerate()
                .all(|(i, &b)| u8::from_str_radix(&text[2 * i..2 * i + 2], 16) == Ok(b)),
        )
    }
    fn next(&mut self, out: &mut [u64; 4]) -> Option<i32> {
        if self.failed || self.hash.is_none() {
            return None;
        }
        *out = [0; 4];
        if self.at == self.idx.files.len() {
            out[3] = TOTAL;
            return Some(0);
        }
        let item = &self.idx.files[self.at];
        out[3] = item.start + self.offset;
        if self.file.is_none() {
            self.file = Some(destination(&self.dir, item).ok()?);
        }
        if self.offset == item.size {
            let target = self.file.take()?;
            if let Some(src) = target.partial {
                target.f.sync_all().ok()?;
                let dest = self.dir.join(&item.name);
                fs::hard_link(&src, &dest).ok()?;
                fs::remove_file(src).ok()?;
            }
            self.at += 1;
            self.offset = 0;
            return Some(2);
        }
        let count = (item.size - self.offset).min(CHUNK);
        if self.chunk.is_empty() {
            let f = &mut self.file.as_mut()?.f;
            if f.metadata().ok()?.len() >= self.offset + count {
                f.seek(SeekFrom::Start(self.offset)).ok()?;
                self.chunk.resize(count as usize, 0);
                f.read_exact(&mut self.chunk).ok()?;
                let good = self.valid()?;
                self.chunk.clear();
                if good {
                    self.offset += count;
                    out[3] += count;
                    return Some(2);
                }
            }
        }
        // Never overwrite a published file. Only write a partial after hashing
        // an entire replacement chunk, including bytes from the next volume.
        self.file.as_ref()?.partial.as_ref()?;
        let mut start = out[3] + self.chunk.len() as u64;
        for (i, v) in self.idx.volumes.iter().enumerate() {
            if start < v.size {
                let n = (v.size - start).min(count - self.chunk.len() as u64);
                self.pending = n as usize;
                out[0] = i as u64 + 1;
                out[1] = start;
                out[2] = n;
                return Some(1);
            }
            start -= v.size;
        }
        None
    }
    fn write(&mut self, data: &[u8]) -> Option<()> {
        if self.failed || self.pending == 0 || self.pending != data.len() {
            return None;
        }
        self.pending = 0;
        self.chunk.extend_from_slice(data);
        let item = self.idx.files.get(self.at)?;
        let n = (item.size - self.offset).min(CHUNK);
        if self.chunk.len() < n as usize {
            return Some(());
        }
        if self.chunk.len() != n as usize || !self.valid()? {
            return None;
        }
        let dst = self.file.as_ref()?;
        dst.partial.as_ref()?;
        let mut f = &dst.f;
        f.seek(SeekFrom::Start(self.offset)).ok()?;
        f.write_all(&self.chunk).ok()?;
        self.offset += n;
        self.chunk.clear();
        Some(())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_atlas_open(directory: *const c_char) -> *mut Job {
    if directory.is_null() {
        return std::ptr::null_mut();
    }
    let Ok(path) = unsafe { CStr::from_ptr(directory) }.to_str() else {
        return std::ptr::null_mut();
    };
    Job::open(Path::new(path)).map_or(std::ptr::null_mut(), |v| Box::into_raw(Box::new(v)))
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_atlas_set_sha256(
    job: *mut Job,
    cb: Option<HashFn>,
    context: *mut c_void,
) -> bool {
    let Some(j) = (unsafe { job.as_mut() }) else {
        return false;
    };
    if j.hash.is_some() || cb.is_none() {
        return false;
    }
    j.hash = cb;
    j.context = context;
    true
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_atlas_next(job: *mut Job, out: *mut [u64; 4]) -> i32 {
    let (Some(j), Some(out)) = (unsafe { job.as_mut() }, unsafe { out.as_mut() }) else {
        return -1;
    };
    if let Some(code) = j.next(out) {
        code
    } else {
        j.failed = true;
        -1
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_atlas_write(job: *mut Job, bytes: *const u8, len: usize) -> bool {
    let Some(j) = (unsafe { job.as_mut() }) else {
        return false;
    };
    if len == 0 || len > CHUNK as usize || bytes.is_null() || j.pending != len {
        return false;
    }
    let ok = j
        .write(unsafe { std::slice::from_raw_parts(bytes, len) })
        .is_some();
    if !ok {
        j.failed = true;
    }
    ok
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_atlas_close(job: *mut Job) {
    if !job.is_null() {
        drop(unsafe { Box::from_raw(job) });
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    // This callback accepts the test fixture only, using the published SHA-256
    // test vector for "abc"; production jobs always use the platform hash.
    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    unsafe extern "C" fn fixture(_: *mut c_void, bytes: *const u8, n: usize, out: *mut u8) -> bool {
        let valid = unsafe { std::slice::from_raw_parts(bytes, n) } == b"abc";
        for i in 0..32 {
            unsafe {
                *out.add(i) = if valid {
                    u8::from_str_radix(&ABC[i * 2..i * 2 + 2], 16).unwrap()
                } else {
                    0
                };
            }
        }
        true
    }
    fn job(p: &Path) -> Job {
        let mut j = Job::open(p).unwrap();
        j.hash = Some(fixture);
        j.idx = Index {
            volumes: vec![Volume { size: 2 }, Volume { size: 1 }],
            files: vec![Item {
                name: "one".to_owned(),
                start: 0,
                size: 3,
                chunks: vec![ABC.into()],
            }],
        };
        j
    }

}
