//! Per-user .irsp shell integration. Registration is explicit, never performed
//! by startup, the updater, a preview build, or merely opening a document.
use super::*;
use std::{collections::VecDeque, io, os::windows::ffi::OsStrExt};
use windows_sys::Win32::{
    System::{DataExchange::COPYDATASTRUCT, Registry::*},
    UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify},
};
const CLSID: &str = "{7424411F-B03D-451D-83DA-F45EA8FAC89A}";
const SLOT: &str = "{E357FCCD-A995-4576-B01F-234630154E96}";
const PROG: &str = "Irism.Drawing";
const ROOT: &str = r"Software\Classes";
const OPEN: usize = u32::from_le_bytes(*b"IRSP") as usize;

fn read(key: &str, name: &str) -> io::Result<Option<String>> {
    let mut data = vec![0u16; 32768];
    let mut length = (data.len() * 2) as u32;
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            data.as_mut_ptr().cast(),
            &mut length,
        )
    };
    match rc {
        ERROR_SUCCESS => Ok(Some(String::from_utf16_lossy(
            &data[..(length as usize / 2).saturating_sub(1)],
        ))),
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(None),
        other => Err(io::Error::from_raw_os_error(other as _)),
    }
}
fn write(key: &str, name: &str, value: Option<&str>) -> io::Result<()> {
    let k = wide(key);
    let n = wide(name);
    let rc = unsafe {
        if let Some(s) = value {
            let v = wide(s);
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                k.as_ptr(),
                n.as_ptr(),
                REG_SZ,
                v.as_ptr().cast(),
                (2 * v.len()) as u32,
            )
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), n.as_ptr())
        }
    };
    if rc == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(rc as _))
    }
}
fn entries(path: &Path) -> io::Result<Vec<(String, String, String)>> {
    let exe = path.to_str().ok_or(io::ErrorKind::InvalidInput)?;
    if exe.contains('"')
        || !path.is_absolute()
        || !path
            .file_name()
            .is_some_and(|s| s.eq_ignore_ascii_case("Irism.exe"))
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let dll = path.with_file_name("irism_thumbnail.dll");
    let mut items = Vec::new();
    let mut add =
        |k: String, n: &str, v: String| items.push((format!(r"{ROOT}\{k}"), n.to_owned(), v));
    add(
        format!(r"CLSID\{CLSID}"),
        "",
        "Irism drawing thumbnail".into(),
    );
    let server = format!(r"CLSID\{CLSID}\InprocServer32");
    add(server.clone(), "", dll.to_string_lossy().into_owned());
    add(server, "ThreadingModel", "Apartment".into());
    add(PROG.into(), "", "Irism Drawing".into());
    add(format!(r"{PROG}\DefaultIcon"), "", format!("\"{exe}\",-2"));
    add(
        format!(r"{PROG}\shell\open\command"),
        "",
        format!("\"{exe}\" \"%1\""),
    );
    for typ in [PROG, ".irsp"] {
        add(format!(r"{typ}\ShellEx\{SLOT}"), "", CLSID.into());
    }
    add(r".irsp\OpenWithProgids".into(), PROG, String::new());
    add(".irsp".into(), "", PROG.into());
    Ok(items)
}
fn registry(path: &Path, install: bool) -> io::Result<()> {
    let items = entries(path)?;
    if install && !path.with_file_name("irism_thumbnail.dll").is_file() {
        return Err(io::ErrorKind::NotFound.into());
    }
    let existing = items
        .iter()
        .map(|(k, n, _)| read(k, n))
        .collect::<io::Result<Vec<_>>>()?;
    // Never change a protected Windows UserChoice, third-party association
    // or different application's thumbnail handler.
    if install {
        for ((k, _, v), old) in items.iter().zip(&existing) {
            if let Some(old) = old
                && old != v
                && !old.is_empty()
            {
                let owned_path = (k.ends_with(r"\DefaultIcon")
                    || k.ends_with(r"\shell\open\command"))
                    && existing[3].as_deref() == Some("Irism Drawing");
                let owned_server = k.ends_with(r"\InprocServer32")
                    && existing[0].as_deref() == Some("Irism drawing thumbnail")
                    && old.to_ascii_lowercase().ends_with(r"\irism_thumbnail.dll");
                if !owned_path && !owned_server {
                    return Err(io::ErrorKind::AlreadyExists.into());
                }
            }
        }
        for (i, (k, n, v)) in items.iter().enumerate() {
            if let Err(e) = write(k, n, Some(v)) {
                for j in (0..i).rev() {
                    let _ = write(&items[j].0, &items[j].1, existing[j].as_deref());
                }
                return Err(e);
            }
        }
    } else {
        // An older ZIP cannot unregister a newer installation.
        if existing[5]
            .as_deref()
            .is_some_and(|s| !s.eq_ignore_ascii_case(&items[5].2))
        {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        for ((k, n, v), old) in items.iter().zip(existing).rev() {
            if old.as_deref().is_some_and(|s| s.eq_ignore_ascii_case(v)) {
                write(k, n, None)?;
            }
        }
        // Delete only empty keys. Do not recursively remove any user settings.
        let mut keys = std::collections::BTreeSet::new();
        for (k, _, _) in &items {
            let mut key = k.as_str();
            while key != ROOT && key != r"Software\Classes\CLSID" {
                keys.insert(key);
                let Some((parent, _)) = key.rsplit_once('\\') else {
                    break;
                };
                key = parent;
            }
        }
        for k in keys.into_iter().rev() {
            let mut handle = null_mut();
            unsafe {
                if RegOpenKeyExW(
                    HKEY_CURRENT_USER,
                    wide(k).as_ptr(),
                    0,
                    KEY_READ,
                    &mut handle,
                ) == ERROR_SUCCESS
                {
                    let mut values = 0;
                    let mut children = 0;
                    let rc = RegQueryInfoKeyW(
                        handle,
                        null_mut(),
                        null_mut(),
                        null_mut(),
                        &mut children,
                        null_mut(),
                        null_mut(),
                        &mut values,
                        null_mut(),
                        null_mut(),
                        null_mut(),
                        null_mut(),
                    );
                    RegCloseKey(handle);
                    if rc == 0 && values == 0 && children == 0 {
                        RegDeleteKeyW(HKEY_CURRENT_USER, wide(k).as_ptr());
                    }
                }
            }
        }
    }
    unsafe {
        SHChangeNotify(
            SHCNE_ASSOCCHANGED as _,
            SHCNF_IDLIST,
            null_mut(),
            null_mut(),
        );
    }
    Ok(())
}
pub(super) fn registration() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    let install = match args.next()?.to_str()? {
        "--register-irsp" => true,
        "--unregister-irsp" => false,
        _ => return None,
    };
    if args.next().is_some() {
        return Some(2);
    }
    Some(
        match std::env::current_exe().and_then(|p| registry(&p, install)) {
            Ok(()) => 0,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => 3,
            Err(_) => 1,
        },
    )
}

thread_local! {
    static PENDING:RefCell<VecDeque<PathBuf>>=RefCell::default();
}
pub(super) fn native(p: &Path) -> bool {
    p.is_absolute()
        && p.extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("irsp"))
}
pub(super) unsafe fn forward(hwnd: HWND, p: &Path) -> bool {
    let mut s: Vec<_> = p.as_os_str().encode_wide().collect();
    if !native(p) || s.len() > 32767 {
        return false;
    }
    let data = COPYDATASTRUCT {
        dwData: OPEN,
        cbData: (s.len() * 2) as u32,
        lpData: s.as_mut_ptr().cast(),
    };
    let mut result = 0usize;
    SendMessageTimeoutW(
        hwnd,
        WM_COPYDATA,
        0,
        (&raw const data) as isize,
        SMTO_ABORTIFHUNG | SMTO_BLOCK,
        5000,
        &mut result,
    ) != 0
        && result == 1
}
pub(super) unsafe fn receive(l: LPARAM) -> LRESULT {
    if l == 0 {
        return 0;
    }
    let data = &*(l as *const COPYDATASTRUCT);
    if data.dwData != OPEN
        || data.lpData.is_null()
        || !(2..=65534).contains(&data.cbData)
        || data.cbData % 2 != 0
    {
        return 0;
    }
    let bytes = std::slice::from_raw_parts(data.lpData.cast::<u8>(), data.cbData as usize);
    let units: Vec<_> = bytes
        .chunks_exact(2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .collect();
    if units.contains(&0) {
        return 0;
    }
    let path = PathBuf::from(std::ffi::OsString::from_wide(&units));
    if !native(&path) {
        return 0;
    }
    PENDING.with(|pending| {
        let mut q = pending.borrow_mut();
        if q.contains(&path) {
            return 1;
        }
        if q.len() >= 32 {
            return 0;
        }
        q.push_back(path);
        1
    })
}
pub(super) unsafe fn deliver(a: &mut App, h: HWND) {
    if a.drag != Drag::Idle
        || a.work.busy()
        || a.coach.is_some()
        || a.liquify.is_some()
        || a.transform_ui.is_some()
        || a.shapes.reviewing()
        || a.work.e.quick_mask()
        || IsWindowEnabled(h) == 0
    {
        return;
    }
    let Some(path) = PENDING.with(|q| q.borrow_mut().pop_front()) else {
        return;
    };
    if let Err(err) = a.open_or_create(h, "file.open", Some(path)) {
        msg(h, &err, MB_ICONERROR);
    }
    InvalidateRect(h, null_mut(), 0);
}
