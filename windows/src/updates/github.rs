//! Public GitHub Releases. No account, tokens, project data or ambient credentials.
use super::{Error, Result, Version, wide};
use serde::Deserialize;
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    time::Instant,
};
use windows_sys::Win32::Networking::WinHttp::*;

const OWNER: u64 = 119902881;
const REPO: &str = "cuffuuguu/Irism";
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
    if version <= current {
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
            ok(WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0))?;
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
                200 => {}
                404 if host == "api.github.com" => return Err(Error::Missing),
                _ => return Err(Error::Network),
            }
            let mut bytes = Vec::new();
            let mut block = vec![0u8; 64 * 1024];
            loop {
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
pub(super) fn download(c: &Candidate) -> Result<Vec<u8>> {
    let data = get(&c.url, c.size)?;
    if data.len() != c.size || super::install::digest(&data)? != c.hash {
        return Err(Error::Untrusted);
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> serde_json::Value {
        serde_json::json!({"tag_name":"v0.0.2","draft":false,"prerelease":false,"immutable":true,
          "html_url":"https://github.com/cuffuuguu/Irism/releases/tag/v0.0.2",
          "author":{"login":"cuffuuguu","id":OWNER},
          "assets":[{"name":"Irism-0.0.2-win-x64-data1.exe","state":"uploaded","size":100000,
           "digest":format!("sha256:{}","3".repeat(64)),
           "browser_download_url":"https://github.com/cuffuuguu/Irism/releases/download/v0.0.2/Irism-0.0.2-win-x64-data1.exe"}]})
    }
    fn check(v: &serde_json::Value) -> Result<Option<Candidate>> {
        parse(v.to_string().as_bytes(), Version([0, 0, 1]))
    }
    #[test]
    fn stable_and_matching_only() {
        let mut v = fixture();
        let c = check(&v).unwrap().unwrap();
        assert_eq!(c.version, Version([0, 0, 2]));
        for version in [Version([0, 0, 2]), Version([0, 1, 0]), Version([1, 0, 0])] {
            assert_eq!(parse(v.to_string().as_bytes(), version), Ok(None));
        }
        v["assets"][0]["name"] = "Irism-0.0.2-win-x64-data2.exe".into();
        assert_eq!(check(&v), Err(Error::Full));
    }
    #[test]
    fn fail_closed() {
        for (field, val) in [("immutable", false), ("draft", true), ("prerelease", true)] {
            let mut v = fixture();
            v[field] = val.into();
            assert_eq!(check(&v), Err(Error::Untrusted));
        }
        let mut v = fixture();
        v["author"]["id"] = 2.into();
        assert!(check(&v).is_err());
        for field in ["digest", "browser_download_url", "state"] {
            let mut v = fixture();
            v["assets"][0][field] = "invalid".into();
            assert!(check(&v).is_err());
        }
        let mut v = fixture();
        v["assets"][0]["size"] = (MAX_EXE + 1).into();
        assert!(check(&v).is_err());
        assert!(
            split(
                "https://release-assets.githubusercontent.com/a?path=a%2Fb",
                1
            )
            .is_ok()
        );
        for u in [
            "http://github.com/x",
            "https://example.com/y",
            "https://github.com/x",
            "https://objects.githubusercontent.com@other.org/f",
        ] {
            assert!(split(u, 1).is_err());
        }
    }
    #[test]
    fn optional_public_probe() {
        if std::env::var_os("IRISM_TEST_PUBLIC_RELEASE").is_some() {
            let got = latest(Version([0, 0, 1]));
            println!("GitHub release check {got:?}");
            assert!(matches!(
                got,
                Ok(_) | Err(Error::Missing | Error::Full | Error::Untrusted)
            ));
        }
    }
}
