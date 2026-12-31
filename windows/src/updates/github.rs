//! Public GitHub Releases. No account, tokens, project data or ambient credentials.
use super::{Error, Result, Version, wide};
use serde::Deserialize;
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};
use windows_sys::Win32::Networking::WinHttp::*;

const OWNER: u64 = 119902881;
const REPO: &str = "cuffuuguu/Irism";
// Keep data1 pinned to its original standalone reference assets across
// later program releases. Only a data migration changes this tag.
const DATA_TAG: &str = "v0.0.2";
const MAX_EXE: usize = 160 * 1024 * 1024;
#[derive(Deserialize)]
struct User {
    id: u64,
    login: String,
}
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    author: User,
    draft: bool,
    prerelease: bool,
    #[serde(default)]
    immutable: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    size: usize,
    digest: Option<String>,
    browser_download_url: String,
    state: String,
}
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Candidate {
    pub version: Version,
    pub hash: String,
    pub size: usize,
    url: String,
}
fn parse(data: &[u8], current: Version) -> Result<Option<Candidate>> {
    parse_channel(data, current, false)
}
fn parse_channel(data: &[u8], current: Version, rc: bool) -> Result<Option<Candidate>> {
    let release: Release = serde_json::from_slice(data).map_err(|_| Error::Untrusted)?;
    let tag = &release.tag_name;
    let version =
        Version::parse(tag.strip_prefix('v').ok_or(Error::Untrusted)?).ok_or(Error::Untrusted)?;
    if release.draft
        || release.prerelease
        || release.html_url != format!("https://github.com/{REPO}/releases/tag/{tag}")
        || release.author.id != OWNER
        || !release.author.login.eq_ignore_ascii_case("cuffuuguu")
    {
        return Err(Error::Untrusted);
    }
    if version < current || (!rc && version == current) {
        return Ok(None);
    }
    if !release.immutable {
        return Err(Error::Untrusted);
    }
    // A different data generation needs a full install, never an exe-only swap.
    let name = format!("Irism-{version}-win-x64-data1.exe");
    let mut found = release.assets.into_iter().filter(|a| a.name == name);
    let a = found.next().ok_or(Error::Full)?;
    if found.next().is_some()
        || a.state != "uploaded"
        || !(65536..=MAX_EXE).contains(&a.size)
        || a.browser_download_url
            != format!("https://github.com/{REPO}/releases/download/{tag}/{name}")
    {
        return Err(Error::Untrusted);
    }
    let hash = a
        .digest
        .as_deref()
        .and_then(|v| v.strip_prefix("sha256:"))
        .filter(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()))
        .ok_or(Error::Untrusted)?;
    Ok(Some(Candidate {
        version,
        hash: hash.to_ascii_lowercase(),
        size: a.size,
        url: a.browser_download_url,
    }))
}

struct Handle(*mut c_void);

impl Handle {
    fn take(h: *mut c_void) -> Result<Self> {
        if h.is_null() {
            Err(Error::Network)
        } else {
            Ok(Self(h))
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
fn ok(value: i32) -> Result<()> {
    if value == 0 {
        Err(Error::Network)
    } else {
        Ok(())
    }
}
fn split(url: &str, hop: usize) -> Result<(&str, &str)> {
    let (host, path) = url
        .strip_prefix("https://")
        .and_then(|s| s.split_once('/'))
        .ok_or(Error::Untrusted)?;
    let allowed = if hop == 0 {
        matches!(host, "api.github.com" | "github.com")
    } else {
        matches!(
            host,
            "release-assets.githubusercontent.com" | "objects.githubusercontent.com"
        )
    };
    if !allowed
        || path.is_empty()
        || !path
            .bytes()
            .all(|c| c.is_ascii_graphic() && c != b'\\' && c != b'#')
    {
        return Err(Error::Untrusted);
    }
    Ok((host, path))
}
fn get(url: &str, limit: usize) -> Result<Vec<u8>> {
    request(url, limit, None, None)
}
fn request(
    url: &str,
    limit: usize,
    range: Option<(u64, u64)>,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<u8>> {
    let bounds = range
        .map(|(start, size)| {
            let end = start
                .checked_add(limit as u64)
                .filter(|&v| v <= size && v > start)
                .ok_or(Error::Untrusted)?
                - 1;
            Ok((
                wide(&format!("Range: bytes={start}-{end}\r\n")),
                format!("bytes {start}-{end}/{size}"),
            ))
        })
        .transpose()?;
    let check = || {
        if cancel.is_some_and(|c| c.load(Ordering::Acquire)) {
            Err(Error::Network)
        } else {
            Ok(())
        }
    };
    check()?;
    let mut url = url.to_owned();
    let start = Instant::now();
    unsafe {
        let agent = wide("Irism-Windows-Release-Checker");
        let session = Handle::take(WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        ok(WinHttpSetTimeouts(session.0, 6000, 8000, 10000, 25000))?;
        for hop in 0..=3 {
            check()?;
            let (host, path) = split(&url, hop)?;
            let conn = Handle::take(WinHttpConnect(session.0, wide(host).as_ptr(), 443, 0))?;
            let req = Handle::take(WinHttpOpenRequest(
                conn.0,
                wide("GET").as_ptr(),
                wide(&format!("/{path}")).as_ptr(),
                null(),
                null(),
                null(),
                WINHTTP_FLAG_SECURE,
            ))?;
            for (option, value) in [
                (
                    WINHTTP_OPTION_REDIRECT_POLICY,
                    WINHTTP_OPTION_REDIRECT_POLICY_NEVER,
                ),
                (
                    WINHTTP_OPTION_DISABLE_FEATURE,
                    WINHTTP_DISABLE_AUTHENTICATION | WINHTTP_DISABLE_COOKIES,
                ),
            ] {
                ok(WinHttpSetOption(
                    req.0,
                    option,
                    (&value as *const u32).cast(),
                    4,
                ))?;
            }
            let (header, len) = bounds
                .as_ref()
                .map(|(v, _)| (v.as_ptr(), (v.len() - 1) as u32))
                .unwrap_or((null(), 0));
            ok(WinHttpSendRequest(req.0, header, len, null(), 0, 0, 0))?;
            ok(WinHttpReceiveResponse(req.0, null_mut()))?;
            let mut status = 0u32;
            ok(WinHttpQueryHeaders(
                req.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&mut status as *mut u32).cast(),
                &mut 4,
                null_mut(),
            ))?;
            if [301, 302, 303, 307, 308].contains(&status) && host != "api.github.com" {
                let mut data = vec![0u16; 8192];
                let mut len = (data.len() * 2) as u32;
                ok(WinHttpQueryHeaders(
                    req.0,
                    WINHTTP_QUERY_LOCATION,
                    null(),
                    data.as_mut_ptr().cast(),
                    &mut len,
                    null_mut(),
                ))?;
                url =
                    String::from_utf16(&data[..len as usize / 2]).map_err(|_| Error::Untrusted)?;
                continue;
            }
            match status {
                200 if bounds.is_none() => {}
                206 if bounds.is_some() => {
                    let mut buf = [0u16; 128];
                    let mut len = (buf.len() * 2) as u32;
                    ok(WinHttpQueryHeaders(
                        req.0,
                        WINHTTP_QUERY_CONTENT_RANGE,
                        null(),
                        buf.as_mut_ptr().cast(),
                        &mut len,
                        null_mut(),
                    ))?;
                    if !buf[..len as usize / 2].iter().copied().eq(bounds
                        .as_ref()
                        .unwrap()
                        .1
                        .encode_utf16())
                    {
                        return Err(Error::Untrusted);
                    }
                }
                200 | 206 => return Err(Error::Untrusted),
                404 if host == "api.github.com" => return Err(Error::Missing),
                _ => return Err(Error::Network),
            }
            let mut bytes = Vec::with_capacity(limit.min(16 * 1024 * 1024));
            let mut block = vec![0u8; 64 * 1024];
            loop {
                check()?;
                if start.elapsed().as_secs() > 180 {
                    return Err(Error::Network);
                }
                let mut n = 0;
                ok(WinHttpReadData(
                    req.0,
                    block.as_mut_ptr().cast(),
                    block.len() as u32,
                    &mut n,
                ))?;
                if n == 0 {
                    if bounds.is_some() && bytes.len() != limit {
                        return Err(Error::Network);
                    }
                    return Ok(bytes);
                }
                if bytes.len() + n as usize > limit {
                    return Err(Error::Untrusted);
                }
                bytes.extend_from_slice(&block[..n as usize]);
            }
        }
    }
    Err(Error::Untrusted)
}
pub(super) fn latest(current: Version) -> Result<Option<Candidate>> {
    let api = format!("https://api.github.com/repos/{REPO}/releases/latest");
    parse(&get(&api, 2 * 1024 * 1024)?, current)
}
pub(super) fn latest_for_rc(current: Version) -> Result<Option<Candidate>> {
    let api = format!("https://api.github.com/repos/{REPO}/releases/latest");
    parse_channel(&get(&api, 2 * 1024 * 1024)?, current, true)
}
pub(super) fn verify_data(volumes: &[super::atlas::Volume]) -> Result<()> {
    let api = format!("https://api.github.com/repos/{REPO}/releases/tags/{DATA_TAG}");
    check_data(&get(&api, 2 * 1024 * 1024)?, volumes)
}
fn volume(i: usize) -> String {
    format!(
        "https://github.com/{REPO}/releases/download/{DATA_TAG}/Irism-reference-data1-{:02}.bin",
        i + 1
    )
}
fn check_data(data: &[u8], volumes: &[super::atlas::Volume]) -> Result<()> {
    let release: Release = serde_json::from_slice(data).map_err(|_| Error::Untrusted)?;
    if release.tag_name != DATA_TAG
        || !release.immutable
        || release.draft
        || release.prerelease
        || release.html_url != format!("https://github.com/{REPO}/releases/tag/{DATA_TAG}")
        || release.author.id != OWNER
        || !release.author.login.eq_ignore_ascii_case("cuffuuguu")
    {
        return Err(Error::Untrusted);
    }
    for (i, v) in volumes.iter().enumerate() {
        let url = volume(i);
        let mut items = release
            .assets
            .iter()
            .filter(|a| a.browser_download_url == url);
        let a = items.next().ok_or(Error::Missing)?;
        if items.next().is_some()
            || a.name != format!("Irism-reference-data1-{:02}.bin",i+1)
            || a.state != "uploaded"
            || a.size as u64 != v.size
            || a.digest.as_ref() != Some(&format!("sha256:{}", v.sha256))
        {
            return Err(Error::Untrusted);
        }
    }
    Ok(())
}
pub(super) fn part(
    i: usize,
    start: u64,
    len: usize,
    size: u64,
    cancel: &AtomicBool,
) -> Result<Vec<u8>> {
    request(&volume(i), len, Some((start, size)), Some(cancel))
}
pub(super) fn download(c: &Candidate, cancel: &AtomicBool) -> Result<Vec<u8>> {
    let data = request(&c.url, c.size, None, Some(cancel))?;
    if data.len() != c.size || super::install::digest(&data)? != c.hash {
        return Err(Error::Untrusted);
    }
    Ok(data)
}
