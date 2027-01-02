//! Migration handbook and the native folder picker.
use super::*;
use crate::publishing::{Form, Panel};
use windows_sys::Win32::{System::Com::*, UI::Shell::*};
mod assets;
pub(crate) mod handbook;

pub(crate) fn tr(l: Lang, words: [&'static str; 5]) -> &'static str {
    words[match l {
        Lang::Zh => 0,
        Lang::ZhHans => 1,
        Lang::Ja => 2,
        Lang::En => 3,
        Lang::Ko => 4,
    }]
}

pub(crate) unsafe fn choose_folder(h:HWND,label:&str)->Option<PathBuf>{
    let init = CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED as u32);
    let title=wide(label);
    let mut display = [0u16; 260];
    let opts = BROWSEINFOW {
        hwndOwner: h,
        pszDisplayName: display.as_mut_ptr(),
        lpszTitle: title.as_ptr(),
        ulFlags: BIF_RETURNONLYFSDIRS
            | if init >= 0 {
                BIF_NEWDIALOGSTYLE | BIF_EDITBOX
            } else {
                0
            },
        ..Default::default()
    };
    let pidl = SHBrowseForFolderW(&opts);
    let mut buf = [0u16; 260];
    let mut result = None;
    if !pidl.is_null() {
        if SHGetPathFromIDListW(pidl, buf.as_mut_ptr()) != 0 {
            let n = buf.iter().position(|&v| v == 0).unwrap_or(buf.len());
            result = Some(PathBuf::from(std::ffi::OsString::from_wide(&buf[..n])));
        }
        CoTaskMemFree(pidl.cast());
    }
    if init >= 0 {
        CoUninitialize()
    }
    result
}
