use super::*;
use publishing::{Form, Panel, caption, enable};
use windows_sys::Win32::UI::Controls::DRAWITEMSTRUCT;

const LIST: i32 = 601;
const IMAGE: i32 = 602;
pub(super) const PREVIEW: i32 = 603;
const INFO: i32 = 604;
const QUOTA: i32 = 605;
const REMOVE: i32 = 606;
const CLEAR: i32 = 607;
const STATUS: i32 = 608;
const USAGE: i32 = 609;
pub(super) const TIMER: usize = 38;

fn size(bytes: u64) -> String {
    if bytes == 0 {
        "0 MiB".into()
    } else if bytes < MIB {
        format!("{} KiB", bytes.div_ceil(1024))
    } else {
        format!("{:.1} MiB", bytes as f64 / MIB as f64)
    }
}

pub(super) struct History {
    lang: Lang,
    sender: SyncSender<Task>,
    pending: Option<Receiver<Reply>>,
    book: Catalog,
    image: Option<(usize, usize, Vec<u8>)>,
    session: PathBuf,
    screen_len: usize,
    pub(super) loaded: Option<Box<Prepared>>,
}

impl History {
    pub(super) fn new(
        lang: Lang,
        sender: SyncSender<Task>,
        session: PathBuf,
        screen_len: usize,
    ) -> Self {
        Self {
            lang,
            sender,
            pending: None,
            book: Catalog::default(),
            image: None,
            session,
            screen_len,
            loaded: None,
        }
    }
    pub(super) fn form(&self) -> Form {
        let l = self.lang;
        let mut f = Form::new(title(l), 456, 279);
        f.label(
            610,
            [12, 10, 432, 17],
            tr(
                l,
                [
                    "選擇時間點，另開副本。原稿不會改變。",
                    "选择时间点，另开副本。原稿不会改变。",
                    "時点を選んでコピーを開きます。原稿は変更されません。",
                    "Choose a version to open in a new tab. The original stays unchanged.",
                    "시점을 선택해 새 탭에서 사본을 여세요. 원본은 변경되지 않습니다.",
                ],
            ),
        );
        f.control(
            0x83,
            LIST,
            WS_BORDER | WS_VSCROLL | WS_TABSTOP | (LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32,
            [12, 29, 286, 141],
            "",
        );
        f.control(0x82, IMAGE, 0x0d, [306, 29, 138, 115], "");
        f.button(
            PREVIEW,
            [306, 149, 138, 21],
            tr(
                l,
                [
                    "預覽縮圖",
                    "预览缩略图",
                    "サムネイルを表示",
                    "Show thumbnail",
                    "미리 보기",
                ],
            ),
        );
        f.label(INFO, [12, 175, 432, 18], "");
        f.label(
            611,
            [12, 200, 50, 15],
            tr(
                l,
                ["容量上限", "容量上限", "容量上限", "Storage", "저장 한도"],
            ),
        );
        f.control(
            0x85,
            QUOTA,
            WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
            [63, 197, 72, 95],
            "",
        );
        f.label(USAGE, [143, 200, 113, 16], "");
        f.button(
            REMOVE,
            [260, 194, 90, 21],
            tr(
                l,
                [
                    "刪除此版本",
                    "删除此版本",
                    "この版を削除",
                    "Delete version",
                    "이 버전 삭제",
                ],
            ),
        );
        f.button(
            CLEAR,
            [354, 194, 90, 21],
            tr(
                l,
                [
                    "清除全部版本",
                    "清除所有版本",
                    "全履歴を削除",
                    "Clear all versions",
                    "모든 버전 삭제",
                ],
            ),
        );
        f.label(STATUS, [12, 220, 432, 23], "");
        f.button(
            IDCANCEL,
            [250, 247, 80, 21],
            tr(l, ["關閉", "关闭", "閉じる", "Close", "닫기"]),
        );
        f.button(
            IDOK,
            [335, 247, 109, 21],
            tr(
                l,
                [
                    "開啟復原副本",
                    "打开恢复副本",
                    "コピーを開く",
                    "Open as copy",
                    "사본 열기",
                ],
            ),
        );
        f
    }
    unsafe fn selected(&self, h: HWND) -> Option<&Entry> {
        let n = SendDlgItemMessageW(h, LIST, LB_GETCURSEL, 0, 0);
        self.book.items.get(n as usize)
    }
    unsafe fn controls(&self, h: HWND) {
        let idle = self.pending.is_none();
        let selected = idle && self.selected(h).is_some();
        for id in [REMOVE, PREVIEW, IDOK] {
            enable(h, id, selected);
        }
        enable(h, CLEAR, idle && !self.book.items.is_empty());
        enable(h, LIST, idle);
        enable(h, QUOTA, idle);
        let i = LIMITS
            .iter()
            .position(|&n| n == self.book.limit)
            .unwrap_or(0);
        SendDlgItemMessageW(h, QUOTA, CB_SETCURSEL, i, 0);
    }
    unsafe fn select(&mut self, h: HWND) {
        self.image = None;
        InvalidateRect(GetDlgItem(h, IMAGE), null_mut(), 0);
        let info = self
            .selected(h)
            .map(|v| {
                format!(
                    "{} × {}   ·   {} dpi   ·   {}    ·    {}",
                    v.width,
                    v.height,
                    v.dpi,
                    size(v.bytes),
                    v.title
                )
            })
            .unwrap_or_default();
        caption(h, INFO, &info);
        self.controls(h);
    }
    unsafe fn refresh(&mut self, h: HWND) {
        let l = self.lang;
        SendDlgItemMessageW(h, LIST, LB_RESETCONTENT, 0, 0);
        for v in &self.book.items {
            let kind = if v.opened {
                tr(l, ["開啟時", "打开时", "開いた時点", "Opened", "열었을 때"])
            } else {
                tr(
                    l,
                    ["手動儲存", "手动保存", "手動保存", "Saved", "수동 저장"],
                )
            };
            let flag = if v.retained { "! " } else { "" };
            let text = format!(
                "{flag}{}    ·    {kind}  #{}    ·    {}",
                v.stamp, v.id, v.title
            );
            SendDlgItemMessageW(h, LIST, LB_ADDSTRING, 0, wide(&text).as_ptr() as isize);
        }
        if !self.book.items.is_empty() {
            SendDlgItemMessageW(h, LIST, LB_SETCURSEL, 0, 0);
        }
        let hint = if let Some(issue) = self.book.warning {
            issue.text(l)
        } else if self.book.items.iter().any(|v| v.retained) {
            tr(
                l,
                [
                    "標示 ! 的版本尚無法讀取，已保留，不會自動淘汰。",
                    "标有 ! 的版本暂时无法读取，已保留，不会自动移除。",
                    "「!」の版は読み込めなかったため、自動削除せずに残しています。",
                    "Versions marked ! could not be opened and are protected from automatic removal.",
                    "! 표시된 버전은 열리지 않아 자동으로 삭제되지 않도록 보관됩니다.",
                ],
            )
        } else if self.book.limit == 0 {
            tr(
                l,
                [
                    "已停用，既有版本會保留。",
                    "已停用，现有版本会保留。",
                    "停止中。既存の履歴は残ります。",
                    "History is off. Existing versions are kept.",
                    "기록이 꺼져 있습니다. 기존 버전은 유지됩니다.",
                ],
            )
        } else if self.book.items.is_empty() {
            tr(
                l,
                [
                    "尚無版本。開啟或手動儲存後會在這裡保留副本。",
                    "暂无版本。打开或手动保存后会在这里保留副本。",
                    "履歴はまだありません。開いた時点と手動保存時にコピーを作成します。",
                    "No versions yet. Copies are kept on open and manual save.",
                    "아직 버전이 없습니다. 파일을 열거나 수동 저장할 때 사본이 생성됩니다.",
                ],
            )
        } else {
            tr(
                l,
                [
                    "本機最多 64 份，每稿最多 8 份。超過容量時先替換同稿較舊的版本。",
                    "本机最多 64 份，每稿最多 8 份。超出容量时先替换同稿较早的版本。",
                    "端末に最大64件、作品ごとに最大8件。容量が不足すると同じ作品の古い版から入れ替えます。",
                    "Up to 64 local copies, 8 per drawing. Older versions of the same drawing rotate out first.",
                    "기기에 최대 64개, 작품당 최대 8개까지 보관하며 같은 작품의 이전 버전부터 교체합니다.",
                ],
            )
        };
        caption(h, STATUS, hint);
        caption(
            h,
            USAGE,
            &format!(
                "{}  ·  {} / 64",
                size(self.book.bytes()),
                self.book.items.len()
            ),
        );
        self.select(h);
    }
    unsafe fn request(&mut self, h: HWND, op: Request) {
        if self.pending.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        if SetTimer(h, TIMER, 60, None) == 0 || self.sender.try_send(Task::Query(op, tx)).is_err() {
            KillTimer(h, TIMER);
            caption(h, STATUS, Issue::Busy.text(self.lang));
            return;
        }
        self.pending = Some(rx);
        caption(
            h,
            STATUS,
            tr(
                self.lang,
                [
                    "正在讀取或更新版本…",
                    "正在读取或更新版本…",
                    "履歴を処理中…",
                    "Updating version history…",
                    "버전 기록 처리 중…",
                ],
            ),
        );
        self.controls(h);
    }
    unsafe fn poll(&mut self, h: HWND) {
        let Some(rx) = &self.pending else { return };
        let answer = match rx.try_recv() {
            Ok(reply) => reply,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => Err(Issue::Unavailable),
        };
        self.pending = None;
        KillTimer(h, TIMER);
        match answer {
            Ok(Answer::List(book)) => {
                self.book = book;
                self.refresh(h);
            }
            Ok(Answer::Preview((w, b, mut pixels))) => {
                for p in pixels.chunks_exact_mut(4) {
                    p.swap(0, 2);
                    let a = p[3] as u32;
                    for v in &mut p[..3] {
                        *v = ((*v as u32 * a + 255 * (255 - a) + 127) / 255) as u8;
                    }
                    p[3] = 255;
                }
                self.image = Some((w, b, pixels));
                caption(
                    h,
                    STATUS,
                    tr(
                        self.lang,
                        [
                            "預覽不會改動畫稿。按「開啟復原副本」在新分頁繼續。",
                            "预览不会改动画稿。按“打开恢复副本”在新标签页继续。",
                            "プレビューでは原稿を変更しません。コピーを開くと新しいタブで編集できます。",
                            "The original is unchanged. Choose Open as copy to continue in a new tab.",
                            "미리 보기는 원본을 변경하지 않습니다. 사본 열기를 눌러 새 탭에서 편집하세요.",
                        ],
                    ),
                );
                InvalidateRect(GetDlgItem(h, IMAGE), null_mut(), 0);
                self.controls(h);
            }
            Ok(Answer::Open(ready)) => {
                self.loaded = Some(ready);
                EndDialog(h, 1);
            }
            Err(err) => {
                self.controls(h);
                caption(h, STATUS, err.text(self.lang));
            }
        }
    }
    unsafe fn draw(&self, item: &DRAWITEMSTRUCT) {
        let r = item.rcItem;
        let (w, b) = (r.right - r.left, r.bottom - r.top);
        paint::fill(item.hDC, r, 0x242627);
        if let Some((iw, ih, bytes)) = &self.image {
            let scale = ((w - 12) as f32 / *iw as f32).min((b - 12) as f32 / *ih as f32);
            let (u, v) = (
                (*iw as f32 * scale).max(1.) as i32,
                (*ih as f32 * scale).max(1.) as i32,
            );
            paint::dib(
                item.hDC,
                rect(r.left + (w - u) / 2, r.top + (b - v) / 2, u, v),
                *iw as i32,
                *ih as i32,
                bytes.as_ptr().cast(),
                true,
            );
        } else {
            SetBkMode(item.hDC, TRANSPARENT as i32);
            paint::label(
                item.hDC,
                r,
                tr(
                    self.lang,
                    ["縮圖", "缩略图", "サムネイル", "Thumbnail", "미리 보기"],
                ),
                0xa2a8a9,
                (b / 14).max(12),
                false,
                true,
            );
        }
    }
}

impl Panel for History {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, p: LPARAM) -> isize {
        let l = self.lang;
        match m {
            WM_INITDIALOG => {
                let off = tr(l, ["停用", "停用", "オフ", "Off", "끄기"]);
                for label in [off, "256 MiB", "1 GiB", "2 GiB", "4 GiB"] {
                    SendDlgItemMessageW(h, QUOTA, CB_ADDSTRING, 0, wide(label).as_ptr() as isize);
                }
                self.request(h, Request::List);
            }
            WM_TIMER if w == TIMER => self.poll(h),
            WM_DRAWITEM if w == IMAGE as usize && p != 0 => {
                self.draw(&*(p as *const DRAWITEMSTRUCT))
            }
            WM_CLOSE => {
                EndDialog(h, 0);
            }
            WM_COMMAND => {
                let id = w as u16 as i32;
                let code = (w >> 16) as u32;
                if id == IDCANCEL {
                    EndDialog(h, 0);
                    return 1;
                }
                if self.pending.is_some() {
                    return 1;
                }
                let selected = self.selected(h).map(|v| v.id);
                match id {
                    LIST if code == LBN_SELCHANGE => self.select(h),
                    QUOTA if code == CBN_SELCHANGE => {
                        let n = SendDlgItemMessageW(h, QUOTA, CB_GETCURSEL, 0, 0) as usize;
                        if let Some(&cap) = LIMITS.get(n) {
                            self.request(h, Request::Change(Change::Limit(cap)));
                        }
                    }
                    CLEAR | REMOVE if code == 0 && selected.is_some() => {
                        let prompt = if id == CLEAR {
                            tr(
                                l,
                                [
                                    "清除所有作品的版本記錄？此操作無法復原。",
                                    "清除所有作品的版本记录？此操作无法撤销。",
                                    "全作品の履歴を削除しますか？取り消せません。",
                                    "Clear version history for all drawings? This cannot be undone.",
                                    "모든 작품의 버전 기록을 삭제할까요? 되돌릴 수 없습니다.",
                                ],
                            )
                        } else {
                            tr(
                                l,
                                [
                                    "刪除選取的副本？此操作無法復原。",
                                    "删除所选副本？此操作无法撤销。",
                                    "選択したコピーを削除しますか？取り消せません。",
                                    "Delete the selected copy? This cannot be undone.",
                                    "선택한 사본을 삭제할까요? 되돌릴 수 없습니다.",
                                ],
                            )
                        };
                        if msg(h, prompt, MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING) == IDYES {
                            self.request(
                                h,
                                Request::Change(Change::Remove(if id == CLEAR {
                                    None
                                } else {
                                    selected
                                })),
                            );
                        }
                    }
                    IDOK | PREVIEW if code == 0 => {
                        if let Some(key) = selected {
                            self.request(
                                h,
                                if id == IDOK {
                                    Request::Open(key, self.session.clone(), self.screen_len)
                                } else {
                                    Request::Preview(key)
                                },
                            );
                        }
                    }
                    _ => return 0,
                }
            }
            _ => return 0,
        }
        1
    }
}
