//! The host fetches the public releases list over HTTPS. Only return a URL
//! reconstructed from the pinned repository and expected architecture.
use serde_json::{Value, json};
use std::ffi::{CStr, c_char};
type Version = [u16; 3];
fn version(s: &str) -> Option<Version> {
    let mut fields = s.split('.');
    let mut out = [0; 3];
    for f in &mut out {
        let v = fields.next()?;
        *f = v.parse().ok()?;
        if v != f.to_string() {
            return None;
        }
    }
    fields.next().is_none().then_some(out)
}
fn check(bytes: &[u8], platform: u32, current: &str) -> Option<Value> {
    let current = version(current)?;
    let suffix = match platform {
        1 => "macOS-experiment-arm64.zip",
        2 => "macOS-experiment-x86_64.zip",
        3 => "Linux-x86_64.tar.gz",
        _ => return None,
    };
    let releases: Vec<Value> = serde_json::from_slice(bytes).ok()?;
    let mut latest = current;
    let mut result = json!({});
    let mut invalid = false;
    for r in releases {
        let Some(tag) = r["tag_name"].as_str() else {
            continue;
        };
        let Some(label) = tag
            .strip_prefix('v')
            .and_then(|v| v.strip_suffix("-experiment"))
        else {
            continue;
        };
        let Some(v) = version(label) else { continue };
        if v <= latest {
            continue;
        }
        let repo = "https://github.com/cuffuuguu/Irism/releases";
        if r["draft"] != false
            || r["prerelease"] != true
            || r["immutable"] != true
            || r["author"]["login"] != "cuffuuguu"
            || r["author"]["id"] != 119902881u64
            || r["html_url"] != format!("{repo}/tag/{tag}")
        {
            invalid = true;
            continue;
        }
        let name = format!("Irism-{label}-{suffix}");
        let url = format!("{repo}/download/{tag}/{name}");
        let Some(assets) = r["assets"].as_array() else {
            invalid = true;
            continue;
        };
        let mut matched = assets.iter().filter(|a| a["name"] == name);
        let Some(a) = matched.next() else {
            continue;
        };
        let size = a["size"].as_u64().unwrap_or(0);
        let hash = a["digest"]
            .as_str()
            .and_then(|s| s.strip_prefix("sha256:"))
            .unwrap_or("");
        if matched.next().is_some()
            || a["state"] != "uploaded"
            || a["browser_download_url"] != url
            || !(1..=2_147_483_647).contains(&size)
            || hash.len() != 64
            || !hash.bytes().all(|c| c.is_ascii_hexdigit())
        {
            invalid = true;
            continue;
        }
        latest = v;
        result = json!({"url":url,"sha256":hash.to_ascii_lowercase(),"name":name,"size":size,"version":label});
    }
    if invalid && latest == current {
        None
    } else {
        Some(result)
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_release_check(
    input: *const u8,
    len: usize,
    platform: u32,
    current: *const c_char,
    out: *mut u8,
    cap: usize,
) -> usize {
    if input.is_null() || current.is_null() || !(2..=8 * 1024 * 1024).contains(&len) {
        return 0;
    }
    let Ok(v) = unsafe { CStr::from_ptr(current) }.to_str() else {
        return 0;
    };
    let Some(result) = check(
        unsafe { std::slice::from_raw_parts(input, len) },
        platform,
        v,
    ) else {
        return 0;
    };
    unsafe { super::export_bytes(result.to_string().as_bytes(), out, cap) }
}
