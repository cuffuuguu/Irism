//! The running editor never replaces a mapped image. A short-lived copy
//! checks the release again after a clean exit. No script or elevation.
use super::{Error, Result, Version, github, wide};
use std::{
    fs,
    io::{Read, Write},
    os::windows::{ffi::OsStrExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    ptr::{null, null_mut},
    time::Duration,
};
use windows_sys::Win32::{Security::Cryptography::*, Storage::FileSystem::*};
const ARG: &str = "--irism-apply-release";
const HELPER: &str = "Irism-update-worker.exe";

pub(super) fn digest(data: &[u8]) -> Result<String> {
    let mut hash = [0u8; 32];
    let mut algorithm = null_mut();
    let size = u32::try_from(data.len()).map_err(|_| Error::Untrusted)?;
    unsafe {
        if BCryptOpenAlgorithmProvider(&mut algorithm, BCRYPT_SHA256_ALGORITHM, null(), 0) < 0 {
            return Err(Error::Untrusted);
        }
        let result = BCryptHash(
            algorithm,
            null(),
            0,
            data.as_ptr(),
            size,
            hash.as_mut_ptr(),
            32,
        );
        BCryptCloseAlgorithmProvider(algorithm, 0);
        if result < 0 {
            return Err(Error::Untrusted);
        }
    }
    Ok(hash.iter().map(|v| format!("{v:02x}")).collect())
}
fn path(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().chain([0]).collect()
}

fn version(file: &Path) -> Result<Version> {
    let p = path(file);
    unsafe {
        let size = GetFileVersionInfoSizeW(p.as_ptr(), null_mut());
        if size == 0 || size > 1024 * 1024 {
            return Err(Error::Untrusted);
        }
        let mut data = vec![0u32; (size as usize).div_ceil(4)];
        let mut info = null_mut();
        let mut len = 0;
        if GetFileVersionInfoW(p.as_ptr(), 0, size, data.as_mut_ptr().cast()) == 0
            || VerQueryValueW(
                data.as_ptr().cast(),
                wide("\\").as_ptr(),
                &mut info,
                &mut len,
            ) == 0
            || info.is_null()
            || (len as usize) < size_of::<VS_FIXEDFILEINFO>()
        {
            return Err(Error::Untrusted);
        }
        let v = std::ptr::read_unaligned(info.cast::<VS_FIXEDFILEINFO>());
        if v.dwSignature != 0xfeef04bd
            || v.dwFileVersionLS & 65535 != 0
            || v.dwFileVersionMS != v.dwProductVersionMS
            || v.dwFileVersionLS != v.dwProductVersionLS
        {
            return Err(Error::Untrusted);
        }
        Ok(Version([
            (v.dwFileVersionMS >> 16) as u16,
            v.dwFileVersionMS as u16,
            (v.dwFileVersionLS >> 16) as u16,
        ]))
    }
}
fn payload(bytes: &[u8], expected: &str) -> Result<()> {
    if digest(bytes)? != expected || !bytes.starts_with(b"MZ") || bytes.len() < 64 {
        return Err(Error::Untrusted);
    }
    let pe = u32::from_le_bytes(bytes[60..64].try_into().unwrap()) as usize;
    if bytes.get(pe..pe + 6) != Some(&b"PE\0\0\x64\x86"[..]) {
        return Err(Error::Untrusted);
    }
    Ok(())
}
fn write_new(file: &Path, data: &[u8]) -> Result<()> {
    let mut f = fs::File::create_new(file).map_err(|_| Error::Disk)?;
    if f.write_all(data).and_then(|_| f.sync_all()).is_err() {
        drop(f);
        let _ = fs::remove_file(file);
        return Err(Error::Disk);
    }
    Ok(())
}
fn plain(file: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    file.symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0)
}
fn replace(live: &Path, next: &Path, backup: &Path) -> Result<()> {
    if !plain(live) || !plain(next) || backup.symlink_metadata().is_ok() {
        return Err(Error::Disk);
    }
    let (a, b, c) = (path(live), path(next), path(backup));
    let done = unsafe { ReplaceFileW(a.as_ptr(), b.as_ptr(), c.as_ptr(), 0, null(), null()) };
    if done == 0 {
        if !live.exists() && plain(backup) {
            let _ = fs::rename(backup, live);
        }
        return Err(Error::Disk);
    }
    Ok(())
}
fn install(live: &Path, from: Version, to: Version, hash: &str, bytes: &[u8]) -> Result<()> {
    if to <= from || !plain(live) || version(live)? != from {
        return Err(Error::Untrusted);
    }
    payload(bytes, hash)?;
    let next = live.with_file_name(format!(".irism-{}-{}.pending", to, std::process::id()));
    let backup = live.with_file_name(format!("Irism-{from}.backup.exe"));
    write_new(&next, bytes)?;
    let result = (|| {
        if version(&next)? != to || digest(&fs::read(&next).map_err(|_| Error::Disk)?)? != hash {
            return Err(Error::Untrusted);
        }
        replace(live, &next, &backup)
    })();
    if result.is_err() && plain(&next) {
        let _ = fs::remove_file(next);
    }
    result
}
fn location() -> Result<PathBuf> {
    std::env::current_exe().map_err(|_| Error::Disk)
}
pub(super) fn supported() -> bool {
    location().is_ok_and(|p| {
        p.file_name()
            .is_some_and(|s| s.eq_ignore_ascii_case("Irism.exe"))
    })
}
fn receipt() -> Option<PathBuf> {
    Some(
        PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
            .join(crate::STABLE_FOLDER).join("update-result.txt"),
    )
}
pub(super) fn outcome() -> Option<bool> {
    let name = receipt()?;
    let raw = fs::read_to_string(&name).ok()?;
    let _ = fs::remove_file(name);
    Some(raw == "ok")
}
pub(super) fn report(ok: bool) {
    if let Some(file) = receipt() {
        let _ = fs::write(file, if ok { "ok" } else { "failed" });
    }
}
pub(super) fn launch(requested: Version) -> Result<()> {
    let live = location()?;
    if !supported() || version(&live)? != Version::current() {
        return Err(Error::Disk);
    }
    let bytes = fs::read(&live).map_err(|_| Error::Disk)?;
    let helper = live.with_file_name(HELPER);
    if helper.symlink_metadata().is_ok() {
        if !plain(&helper) || fs::read(&helper).map_err(|_| Error::Disk)? != bytes {
            return Err(Error::Disk);
        }
    } else {
        write_new(&helper, &bytes)?;
    }
    let mut child = Command::new(helper)
        .arg(ARG)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(0x08000000)
        .spawn()
        .map_err(|_| Error::Disk)?;
    let mut stream = child.stdin.take().ok_or(Error::Disk)?;
    writeln!(stream, "{requested}").map_err(|_| Error::Disk)
}
pub(super) fn cleanup() {
    let Ok(live) = location() else { return };
    let helper = live.with_file_name(HELPER);
    if !plain(&helper) {
        return;
    }
    // Remove only the exact helper created by this program or its backup.
    let Ok(ver) = version(&helper) else { return };
    let reference = if ver == Version::current() {
        live
    } else {
        live.with_file_name(format!("Irism-{ver}.backup.exe"))
    };
    if plain(&reference)
        && let Ok(old) = fs::read(reference)
        && fs::read(&helper).is_ok_and(|f| f == old)
    {
        let _ = fs::remove_file(helper);
    }
}
fn cache_name(live: &Path, c: &github::Candidate) -> PathBuf {
    live.with_file_name(format!(".Irism-{}-{}.download", c.version, c.hash))
}
fn read_cache(file: &Path, c: &github::Candidate) -> Result<Vec<u8>> {
    if !plain(file) || fs::metadata(file).map_err(|_| Error::Disk)?.len() != c.size as u64 {
        return Err(Error::Disk);
    }
    let data = fs::read(file).map_err(|_| Error::Disk)?;
    payload(&data, &c.hash)?;
    Ok(data)
}
// The editor may prepare a verified cache file, but only the helper can install it.
pub(super) fn prepare(c: &github::Candidate, stop: &std::sync::atomic::AtomicBool) -> Result<()> {
    let file = cache_name(&location()?, c);
    if read_cache(&file, c).is_ok() {
        return Ok(());
    }
    let bytes = github::download(c, stop)?;
    payload(&bytes, &c.hash)?;
    if stop.load(std::sync::atomic::Ordering::Acquire) {
        return Err(Error::Network);
    }
    let part = file.with_extension(format!("download.{}.tmp", std::process::id()));
    write_new(&part, &bytes)?;
    if !plain(&part)
        || file.symlink_metadata().is_ok() && !plain(&file)
        || fs::rename(&part, &file).is_err()
    {
        let _ = fs::remove_file(&part);
        return Err(Error::Disk);
    }
    Ok(())
}
fn run(helper: &Path) -> Result<()> {
    let mut tag = String::new();
    std::io::stdin()
        .take(64)
        .read_to_string(&mut tag)
        .map_err(|_| Error::Disk)?;
    let expected = Version::parse(tag.trim()).ok_or(Error::Untrusted)?;
    let from = Version::current();
    let live = helper.with_file_name("Irism.exe");
    if !plain(&live) || version(&live)? != from || expected <= from {
        return Err(Error::Untrusted);
    }
    // No URLs, file paths or verification keys are accepted from the caller.
    let candidate = github::latest(from)?.ok_or(Error::Missing)?;
    if candidate.version != expected {
        return Err(Error::Untrusted);
    }
    let cache = cache_name(&live, &candidate);
    let data = read_cache(&cache, &candidate)?;
    for _ in 0..60 {
        match fs::OpenOptions::new().write(true).open(&live) {
            Ok(f) => {
                drop(f);
                install(&live, from, expected, &candidate.hash, &data)?;
                if plain(&cache) {
                    let _ = fs::remove_file(cache);
                }
                return Ok(());
            }
            Err(_) => std::thread::sleep(Duration::from_millis(250)),
        }
    }
    Err(Error::Disk)
}
pub(super) fn entry() -> bool {
    let Ok(helper) = location() else { return false };
    if helper
        .file_name()
        .is_none_or(|n| !n.eq_ignore_ascii_case(HELPER))
    {
        return false;
    }
    if std::env::args_os().nth(1).is_some_and(|arg| arg == ARG) {
        report(run(&helper).is_ok());
    }
    true
}
