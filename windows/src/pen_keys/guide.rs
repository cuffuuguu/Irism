//! The same five offline references ship in the ZIP and in the standalone update.
use super::*;
use windows_sys::Win32::UI::Controls::EM_SETTABSTOPS;

pub(crate) const COMMAND: &str = "device.shortcut_guide";
const BODY: i32 = 710;
fn source(l: Lang) -> &'static str {
    match l {
        Lang::Zh => include_str!("../../../guides/SHORTCUTS.md"),
        Lang::ZhHans => include_str!("../../../guides/SHORTCUTS.zh-CN.md"),
        Lang::Ja => include_str!("../../../guides/SHORTCUTS.ja.md"),
        Lang::Ko => include_str!("../../../guides/SHORTCUTS.ko.md"),
        Lang::En => include_str!("../../../guides/SHORTCUTS.en.md"),
    }
}
pub(crate) fn title(l: Lang) -> &'static str {
    source(l)
        .lines()
        .find_map(|line| line.strip_prefix("# "))
        .unwrap_or("Irism")
}
fn content(l: Lang) -> String {
    let mut lines = Vec::new();
    for line in source(l).lines() {
        if line.is_empty()
            || line.starts_with('[')
            || line.starts_with("**")
            || line.starts_with("# ")
            || line.starts_with("|---")
        {
            continue;
        }
        if let Some(heading) = line.strip_prefix("## ") {
            lines.push(format!("—  {heading}"));
        } else if let Some((action, keys)) = line.trim_matches('|').split_once('|') {
            lines.push(format!(
                "{}\t{}",
                action.trim(),
                keys.trim().replace('\u{60}', "")
            ));
        } else {
            if !lines.is_empty() && !lines.last().is_some_and(String::is_empty) {
                lines.push(String::new());
            }
            lines.push(line.to_owned());
            lines.push(String::new());
        }
    }
    lines.join("\r\n")
}

struct Guide(Lang);
impl Guide {
    fn form(&self) -> Form {
        let mut f = Form::new(title(self.0), 402, 300);
        f.control(
            0x81,
            BODY,
            WS_TABSTOP
                | WS_VSCROLL
                | WS_BORDER
                | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32,
            [9, 9, 384, 254],
            "",
        );
        f.button(
            IDOK,
            [319, 270, 74, 21],
            migration::tr(self.0, ["關閉", "关闭", "閉じる", "Close", "닫기"]),
        );
        f
    }
}
impl Panel for Guide {
    unsafe fn event(&mut self, h: HWND, m: u32, w: usize, _: isize) -> isize {
        match m {
            WM_INITDIALOG => {
                let stops = [162i32, 340];
                SendDlgItemMessageW(h, BODY, EM_SETTABSTOPS, stops.len(), stops.as_ptr() as _);
                caption(h, BODY, &content(self.0));
                SetFocus(GetDlgItem(h, IDOK));
                return 0;
            }
            WM_CLOSE => {
                EndDialog(h, 0);
            }
            WM_COMMAND if matches!(w as i32, IDOK | IDCANCEL) => {
                EndDialog(h, 0);
            }
            _ => return 0,
        }
        1
    }
}
pub(crate) unsafe fn show(h: HWND, l: Lang) -> Result<(), String> {
    let mut g = Guide(l);
    g.form().show(h, true, &mut g).map(|_| ())
}
