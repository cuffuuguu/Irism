use super::*;
use windows_sys::Win32::UI::Shell::{DragFinish, DragQueryFileW, HDROP};

pub(super) unsafe fn take(w: WPARAM) -> Vec<PathBuf> {
    let drop = w as HDROP;
    if drop.is_null() {
        return vec![];
    }
    let count = DragQueryFileW(drop, u32::MAX, null_mut(), 0);
    let mut paths = Vec::new();
    for i in 0..count {
        let n = DragQueryFileW(drop, i, null_mut(), 0);
        if n == 0 || n > 32767 {
            continue;
        }
        let mut buf = vec![0; n as usize + 1];
        if DragQueryFileW(drop, i, buf.as_mut_ptr(), n + 1) == n {
            paths.push(PathBuf::from(std::ffi::OsString::from_wide(
                &buf[..n as usize],
            )));
        }
    }
    DragFinish(drop);
    paths
}
impl App {
    pub(super) unsafe fn drop_images(&mut self, h: HWND, files: &[PathBuf]) {
        let lang = self.work.lang();
        if self.drag != Drag::Idle
            || self.work.busy()
            || self.coach.is_some()
            || self.transform_ui.is_some()
            || self.liquify.is_some()
            || self.work.e.quick_mask()
            || self.shapes.reviewing()
        {
            self.status = lang
                .text(
                    "請先結束手上的操作，再拖入圖片。",
                    "操作を完了してから画像をドロップしてください。",
                    "Finish editing before dropping images.",
                )
                .into();
            return;
        }
        let mut count = 0;
        let mut errors = Vec::new();
        for p in files {
            let ext = p
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_ascii_lowercase();
            if !matches!(
                ext.as_str(),
                "png"
                    | "jpg"
                    | "jpeg"
                    | "webp"
                    | "tif"
                    | "tiff"
                    | "psd"
                    | "psb"
                    | "clip"
                    | "procreate"
                    | "irsp"
            ) || !p.is_file()
            {
                errors.push(
                    p.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                );
                continue;
            }
            let d = self.work.doc();
            let before = (d.width(), d.height(), d.page_index());
            let version = d.version();
            let home = self.home.active;
            match self.open_or_create(
                h,
                if home { "file.open" } else { "file.drop" },
                Some(p.clone()),
            ) {
                Err(reason) => errors.push(format!(
                    "{} — {reason}",
                    p.file_name().unwrap_or_default().to_string_lossy()
                )),
                Ok(()) if home => {
                    if self.focus_open_file(p) {
                        self.home.active = false;
                        count += 1;
                    }
                }
                Ok(()) if self.work.doc().version() != version => {
                    self.reconcile(before, version);
                    count += 1;
                }
                _ => {}
            }
        }
        self.status = format!(
            "{}  {count}",
            lang.text("已匯入圖片", "読み込んだ画像", "Images imported")
        );
        if !errors.is_empty() {
            let message = format!(
                "{} ({})\n{}",
                lang.text("以下檔案未匯入", "未読込のファイル", "Files not imported"),
                errors.len(),
                errors
                    .iter()
                    .take(5)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("\n")
            );
            self.status = message.clone();
            if !h.is_null() {
                msg(h, &message, MB_ICONWARNING);
            }
        }
    }
}
