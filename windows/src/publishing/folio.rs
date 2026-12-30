//! Print numbering belongs to the book settings transaction. Cancel leaves
//! the editor alone, and the entire form commits as one undoable operation.
use super::*;
use irism_core::FolioSettings;

const PRINT: i32 = 38160;
const SKIP: i32 = 38161;
const START: i32 = 38162;

pub(super) fn management_label(l: Lang) -> &'static str {
    match l {
        Lang::Zh => "管理起號",
        Lang::ZhHans => "管理起号",
        Lang::Ja => "管理開始番号",
        Lang::Ko => "관리 시작 번호",
        Lang::En => "First sheet number",
    }
}

pub(super) fn controls(f: &mut Form, l: Lang, settings: FolioSettings) {
    let (print, skip, start, note) = match l {
        Lang::Zh => (
            "在外側下角加印頁碼",
            "單頁封面不編頁碼",
            "印刷起號",
            "印刷頁碼顯示於跨頁預覽、PDF 與列印。上方的管理編號與印刷起號各自獨立，選頁範圍仍從第 1 頁算起。",
        ),
        Lang::ZhHans => (
            "在外侧下角加印页码",
            "单页封面不编页码",
            "印刷起号",
            "印刷页码显示于跨页预览、PDF 和打印。上方的管理编号与印刷起号相互独立，选页范围仍从第 1 页算起。",
        ),
        Lang::Ja => (
            "下部の小口側にノンブルを印刷",
            "単独の表紙はノンブル対象外",
            "ノンブル開始番号",
            "ノンブルは見開きプレビュー、PDF、印刷に反映されます。上の管理番号とは別です。出力範囲は先頭から 1 と数えます。",
        ),
        Lang::Ko => (
            "바깥쪽 하단에 쪽 번호 인쇄",
            "단독 표지는 쪽 번호에서 제외",
            "인쇄 시작 번호",
            "쪽 번호는 펼침면 미리 보기, PDF 및 인쇄에 표시됩니다. 위의 관리 번호와 별개이며 출력 범위는 첫 페이지를 1로 계산합니다.",
        ),
        Lang::En => (
            "Print page numbers",
            "Skip single cover",
            "First printed number",
            "Folios appear in spread previews, PDFs and print. The management number above is separate. Page ranges always start at 1.",
        ),
    };
    for (id, x, w, text) in [(PRINT, 10, 139, print), (SKIP, 151, 149, skip)] {
        f.control(
            0x80,
            id,
            WS_TABSTOP | BS_AUTOCHECKBOX as u32,
            [x, 103, w, 16],
            text,
        );
    }
    f.label(-1, [10, 128, 96, 14], start);
    f.edit(START, [106, 126, 60, 17], &settings.start.to_string());
    f.label(-1, [174, 128, 122, 13], "1 – 999999");
    f.label(-1, [10, 152, 290, 40], note);
}

unsafe fn checked(h: HWND, id: i32) -> bool {
    SendDlgItemMessageW(h, id, BM_GETCHECK, 0, 0) != 0
}

pub(super) unsafe fn init(h: HWND, s: FolioSettings, cover: i32) {
    SendDlgItemMessageW(h, PRINT, BM_SETCHECK, s.enabled as usize, 0);
    SendDlgItemMessageW(h, SKIP, BM_SETCHECK, s.skip_cover as usize, 0);
    changed(h, PRINT, cover);
}

pub(super) unsafe fn changed(h: HWND, id: i32, cover: i32) -> bool {
    if id != PRINT && id != cover {
        return false;
    }
    let on = checked(h, PRINT);
    enable(h, SKIP, on && checked(h, cover));
    enable(h, START, on);
    true
}

pub(super) unsafe fn read(h: HWND) -> FolioSettings {
    let enabled = checked(h, PRINT);
    let start = value(h, START).parse().unwrap_or(0);
    FolioSettings {
        enabled,
        skip_cover: checked(h, SKIP),
        start: if !enabled && !(1..=999999).contains(&start) {
            1
        } else {
            start
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct TestPanel;
    const COVER: i32 = 38163;
    impl Panel for TestPanel {
        unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, _: LPARAM) -> isize {
            if m == WM_INITDIALOG {
                SendDlgItemMessageW(h, COVER, BM_SETCHECK, 1, 0);
                init(h, FolioSettings::default(), COVER);
                return 1;
            }
            (m == WM_COMMAND && changed(h, w as u16 as i32, COVER)) as isize
        }
    }
    #[test]
    fn folio_controls_respect_cover_and_print_switches() {
        for l in [Lang::Zh, Lang::ZhHans, Lang::Ja, Lang::En, Lang::Ko] {
            let mut form = Form::new("Book", 310, 226);
            form.control(
                0x80,
                COVER,
                BS_AUTOCHECKBOX as u32,
                [10, 77, 200, 15],
                "Cover",
            );
            controls(&mut form, l, FolioSettings::default());
            unsafe {
                test_form(form, &mut TestPanel, false, |h, _| {
                    assert_eq!(read(h), FolioSettings::default());
                    assert_eq!(IsWindowEnabled(GetDlgItem(h, START)), 0);
                    SendDlgItemMessageW(h, PRINT, BM_CLICK, 0, 0);
                    assert_ne!(IsWindowEnabled(GetDlgItem(h, SKIP)), 0);
                    caption(h, START, "7");
                    assert_eq!(
                        read(h),
                        FolioSettings {
                            enabled: true,
                            skip_cover: true,
                            start: 7
                        }
                    );
                    SendDlgItemMessageW(h, COVER, BM_CLICK, 0, 0);
                    assert_eq!(IsWindowEnabled(GetDlgItem(h, SKIP)), 0);
                    assert_eq!(read(h).start, 7);
                });
            }
        }
    }
}
