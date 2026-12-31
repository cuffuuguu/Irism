use super::*;
use publishing::{Form, Panel, caption, enable};

const PICK: i32 = 101;
const MODE: i32 = 102;
const ADD: i32 = 103;
const RENAME: i32 = 104;
const DELETE: i32 = 105;
const DEVICE: i32 = 106;
const LINK: i32 = 107;
const CLEAR: i32 = 108;
const AUTO: i32 = 109;
const SUMMARY: i32 = 110;
const MODES: [Mode; 3] = [Mode::Auto, Mode::Ink, Mode::WinTab];

pub(super) fn busy(l: Lang) -> String {
    l.text(
        "請先抬筆並結束目前操作。",
        "ペンを離し、操作を終了してください。",
        "Lift the pen and finish the current action first.",
    )
    .into()
}

fn short(id: &str) -> String {
    let source = if id.starts_with("ink:") {
        "Ink"
    } else {
        "WinTab"
    };
    format!("{source} · {}", &id[id.len() - 4..])
}
fn mode_name(mode: Mode, l: Lang) -> &'static str {
    match mode {
        Mode::Auto => l.text("自動", "自動", "Auto"),
        Mode::Ink => "Windows Ink",
        Mode::WinTab => "WinTab",
    }
}

pub(super) struct Manager {
    pub(super) book: Book,
    l: Lang,
    current: Settings,
    last: Option<String>,
    header: String,
}

impl Manager {
    pub(super) fn new(app: &App) -> Self {
        let l = app.work.lang();
        let profiles = &app.pen_profiles;
        let current = Settings::snapshot(app);
        let mut book = profiles.book.clone();
        book.capture(current.clone(), profiles.deferred_for);
        let active = book
            .active()
            .map_or(l.text("未命名", "未登録", "Unsaved"), |p| &p.name);
        let tag = if profiles.automatic_selection {
            l.text("自動選取", "自動選択", "Auto-selected")
        } else {
            l.text("使用中", "使用中", "Active")
        };
        let header = format!("{tag}   {active}    ·    {}", mode_name(current.mode, l));
        Self {
            l,
            book,
            current,
            last: profiles.last.clone(),
            header,
        }
    }

    pub(super) fn form(&self) -> Form {
        let l = self.l;
        let mut f = Form::new(
            l.text(
                "筆與繪圖板設定檔",
                "ペンとタブレットの設定",
                "Pen and tablet profiles",
            ),
            378,
            258,
        );
        f.label(-1, [12, 9, 354, 17], &self.header);
        let combo = |f: &mut Form, id, x, y, w| {
            f.control(
                0x85,
                id,
                WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
                [x, y, w, 120],
                "",
            )
        };
        combo(&mut f, PICK, 12, 31, 187);
        f.button(ADD, [205, 30, 50, 19], l.text("新增…", "新規…", "New…"));
        f.button(
            RENAME,
            [259, 30, 54, 19],
            l.text("改名…", "名前変更…", "Rename…"),
        );
        f.button(
            DELETE,
            [317, 30, 49, 19],
            l.text("刪除…", "削除…", "Delete…"),
        );
        f.label(
            -1,
            [12, 60, 60, 16],
            l.text("輸入模式", "入力方式", "Input"),
        );
        combo(&mut f, MODE, 73, 57, 99);
        f.label(SUMMARY, [181, 59, 185, 19], "");
        f.label(-1,[12,82,354,29],l.text(
            "新增會複製目前使用中的校正、筆壓與按鍵。之後調整會記在啟用的設定檔。",
            "新規作成時に使用中の補正、筆圧、ボタンをコピーします。以後の変更は使用中の設定に保存されます。",
            "New copies the current calibration, pressure and buttons. Later edits are saved to the active profile."));
        f.label(DEVICE, [12, 114, 354, 27], "");
        f.button(
            LINK,
            [12, 143, 138, 20],
            l.text(
                "連結最近使用的裝置",
                "直前の端末と関連付ける",
                "Link last device",
            ),
        );
        f.button(
            CLEAR,
            [155, 143, 111, 20],
            l.text(
                "解除所選檔的連結",
                "選択中の関連付けを解除",
                "Clear profile links",
            ),
        );
        f.control(
            0x80,
            AUTO,
            WS_TABSTOP | BS_AUTOCHECKBOX as u32,
            [12, 170, 354, 14],
            l.text(
                "辨識到已連結的裝置時自動套用",
                "登録した端末を検出したら自動で切り替える",
                "Auto-select profiles on linked devices",
            ),
        );
        f.label(-1,[12,190,354,32],l.text(
            "自動套用時不切換驅動。按「套用」可切換輸入模式。相同型號若無法區分，請關閉自動套用並手動選擇。",
            "自動選択時は入力方式を維持します。変更するには「適用」を押してください。同型機を区別できない場合は手動で選びます。",
            "Auto-selection keeps the current driver. Choose Apply to change it. If two pens share a code, turn off auto-selection and choose manually."));
        f.button(
            IDCANCEL,
            [225, 227, 67, 20],
            l.text("取消", "キャンセル", "Cancel"),
        );
        f.button(IDOK, [298, 227, 68, 20], l.text("套用", "適用", "Apply"));
        f
    }

    unsafe fn refresh(&self, h: HWND) {
        let l = self.l;
        let entry = self.book.active();
        let active = entry.is_some();
        let settings = entry.map_or(&self.current, |e| &e.settings);
        SendDlgItemMessageW(h, PICK, CB_RESETCONTENT, 0, 0);
        let add = |name: &str| {
            SendDlgItemMessageW(h, PICK, CB_ADDSTRING, 0, wide(name).as_ptr() as isize)
        };
        if !active {
            add(l.text(
                "請先新增設定檔",
                "新規作成してください",
                "Create a profile first",
            ));
        }
        for e in &self.book.entries {
            add(&e.name);
        }
        SendDlgItemMessageW(h, PICK, CB_SETCURSEL, self.book.active, 0);
        SendDlgItemMessageW(
            h,
            MODE,
            CB_SETCURSEL,
            MODES.iter().position(|&m| m == settings.mode).unwrap_or(0),
            0,
        );
        let links = entry.map_or(0, |p| p.links.len());
        caption(
            h,
            SUMMARY,
            &format!(
                "{} {:.2}    ·    {} {links}",
                l.text("筆壓", "筆圧", "Gamma"),
                settings.gamma,
                l.text("連結", "関連付け", "Links")
            ),
        );
        let linked = self.last.as_ref().and_then(|id| self.book.linked(id));
        let device = if let Some(id) = &self.last {
            let name = linked.map_or(l.text("未連結", "未登録", "Unlinked"), |i| {
                self.book.entries[i].name.as_str()
            });
            format!(
                "{}   {}    →    {name}",
                l.text("最近裝置", "直前の端末", "Last device"),
                short(id)
            )
        } else {
            l.text(
                "請在畫布試畫一筆。若無法辨識裝置，請手動選擇。",
                "キャンバスに描いてください。認識できない場合は手動で選択します。",
                "Draw a stroke on the canvas. If the device cannot be identified, choose manually.",
            )
            .into()
        };
        caption(h, DEVICE, &device);
        for id in [PICK, MODE, RENAME, DELETE, AUTO] {
            enable(h, id, active);
        }
        enable(h, ADD, self.book.entries.len() < MAX_PROFILES);
        enable(
            h,
            LINK,
            active && self.last.is_some() && linked != Some(self.book.active) && links < MAX_LINKS,
        );
        enable(h, CLEAR, links != 0);
        SendDlgItemMessageW(h, AUTO, BM_SETCHECK, self.book.automatic as usize, 0);
    }

    unsafe fn name(&mut self, h: HWND, new: bool) {
        let l = self.l;
        let old = if new {
            ""
        } else if let Some(p) = self.book.active() {
            &p.name
        } else {
            return;
        };
        let Some(name) = dialogs::prompt(
            h,
            l,
            l.text(
                "設定檔名稱（最多 32 字元）",
                "設定名（32 文字以内）",
                "Profile name (up to 32 characters)",
            ),
            old,
        ) else {
            return;
        };
        let name = name.trim().to_owned();
        if !name_ok(&name)
            || self.book.entries.iter().enumerate().any(|(i, e)| {
                (new || i != self.book.active) && name.to_lowercase() == e.name.to_lowercase()
            })
        {
            msg(
                h,
                l.text(
                    "請輸入不重複的有效名稱。",
                    "重複しない有効な名前を入力してください。",
                    "Enter a valid, unique name.",
                ),
                MB_ICONWARNING,
            );
            return;
        }
        if new {
            if self.book.entries.len() >= MAX_PROFILES {
                return;
            }
            self.book.active = self.book.entries.len();
            self.book.entries.push(Entry {
                name,
                settings: self.current.clone(),
                links: Vec::new(),
            });
        } else {
            self.book.entries[self.book.active].name = name;
        }
    }
    unsafe fn confirm(&self, h: HWND, name: &str, question: &str) -> bool {
        msg(
            h,
            &format!("「{name}」\r\n{question}"),
            MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
        ) == IDYES
    }
}

impl Panel for Manager {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, _: LPARAM) -> isize {
        let l = self.l;
        match m {
            WM_INITDIALOG => {
                for mode in MODES {
                    SendDlgItemMessageW(
                        h,
                        MODE,
                        CB_ADDSTRING,
                        0,
                        wide(mode_name(mode, l)).as_ptr() as isize,
                    );
                }
            }
            WM_CLOSE => {
                EndDialog(h, 0);
                return 1;
            }
            WM_COMMAND if w >> 16 == CBN_SELCHANGE as usize => {
                let id = w as u16 as i32;
                let i = SendDlgItemMessageW(h, id, CB_GETCURSEL, 0, 0) as usize;
                match id {
                    PICK if i < self.book.entries.len() => self.book.active = i,
                    MODE if i < MODES.len() && self.book.active().is_some() => {
                        self.book.entries[self.book.active].settings.mode = MODES[i]
                    }
                    _ => return 0,
                }
            }
            WM_COMMAND if w >> 16 == 0 => match w as i32 {
                IDOK | IDCANCEL => {
                    EndDialog(h, (w == IDOK as usize) as isize);
                    return 1;
                }
                ADD | RENAME => self.name(h, w == ADD as usize),
                AUTO => self.book.automatic = SendDlgItemMessageW(h, AUTO, BM_GETCHECK, 0, 0) == 1,
                DELETE => {
                    if let Some(p) = self.book.active()
                        && self.confirm(
                            h,
                            &p.name,
                            l.text(
                                "刪除此設定檔和連結？",
                                "この設定と関連付けを削除しますか？",
                                "Delete this profile and its links?",
                            ),
                        )
                    {
                        self.book.remove();
                    }
                }
                LINK => {
                    if let Some(id) = &self.last {
                        if let Some(i) = self.book.linked(id)
                            && !self.confirm(
                                h,
                                &self.book.entries[i].name,
                                l.text(
                                    "將這台裝置改連結到所選設定檔？",
                                    "この端末を選択中の設定に移しますか？",
                                    "Move this device to the selected profile?",
                                ),
                            )
                        {
                            return 1;
                        }
                        self.book.attach(id);
                    }
                }
                CLEAR => {
                    if let Some(p) = self.book.active()
                        && self.confirm(
                            h,
                            &p.name,
                            l.text(
                                "解除這個設定檔的所有裝置連結？",
                                "この設定の関連付けをすべて解除しますか？",
                                "Clear all device links on this profile?",
                            ),
                        )
                    {
                        self.book.entries[self.book.active].links.clear();
                    }
                }
                _ => return 0,
            },
            _ => return 0,
        }
        self.refresh(h);
        1
    }
}
