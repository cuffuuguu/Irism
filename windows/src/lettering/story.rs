//! One modal editor per book. Browsing never switches the canvas. Apply and
//! Locate resolve a revision-checked row and use the normal lettering pipeline.
use super::*;
use crate::publishing::{Form, Panel, caption, enable};
use windows_sys::Win32::UI::Controls::EM_SETLIMITTEXT;

const LIST: i32 = 38100;
const BODY: i32 = 38101;
const INFO: i32 = 38102;
const APPLY: i32 = 38103;
const RESET: i32 = 38104;
const QUERY: i32 = 38105;
const FIND: i32 = 38106;

fn form(l: Lang) -> Form {
    let mut f = Form::new(
        l.text("情節編輯器", "ストーリーエディター", "Story editor"),
        422,
        250,
    );
    f.edit(QUERY, [10, 10, 110, 16], "");
    f.button(
        FIND,
        [124, 9, 69, 18],
        l.text("找下一筆", "次を検索", "Find next"),
    );
    f.control(
        0x83,
        LIST,
        WS_TABSTOP | WS_BORDER | WS_VSCROLL | (LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32,
        [10, 32, 183, 183],
        "",
    );
    f.control(0x82, INFO, 0x4080, [201, 10, 211, 17], "");
    f.control(
        0x81,
        BODY,
        WS_TABSTOP
            | WS_BORDER
            | WS_VSCROLL
            | (ES_MULTILINE | ES_WANTRETURN | ES_AUTOVSCROLL) as u32,
        [201, 32, 211, 149],
        "",
    );
    f.label(
        -1,
        [201, 187, 211, 30],
        l.text(
            "先套用或還原輸入，再切換台詞。關閉後可用 Ctrl+Z 復原。",
            "変更を適用するか入力を戻してから移動します。閉じた後 Ctrl+Z で元に戻せます。",
            "Apply or reset before changing rows. Use Ctrl+Z after closing to undo an edit.",
        ),
    );
    f.button(
        IDOK,
        [10, 222, 105, 18],
        l.text("定位到圖層", "レイヤーへ移動", "Locate layer"),
    );
    f.button(
        RESET,
        [201, 222, 69, 18],
        l.text("還原輸入", "入力を戻す", "Reset input"),
    );
    f.button(APPLY, [274, 222, 67, 18], l.text("套用", "適用", "Apply"));
    f.button(
        IDCANCEL,
        [345, 222, 67, 18],
        l.text("關閉", "閉じる", "Close"),
    );
    f
}

struct Story<'a> {
    app: &'a mut App,
    rows: Vec<StoryEntry>,
    index: usize,
}

impl App {
    pub(super) unsafe fn story_editor(&mut self, h: HWND) -> Result<(), String> {
        let l = self.work.lang();
        if self.work.e.quick_mask() {
            return Err(l
                .text(
                    "請先離開快速蒙版。",
                    "クイックマスクを終了してください。",
                    "Exit Quick Mask first.",
                )
                .into());
        }
        let d = self.work.doc();
        let rows: Vec<_> = d.story_entries().collect();
        if rows.is_empty() {
            return Err(l
                .text(
                    "請先用文字工具加入台詞。",
                    "テキストツールで台詞を追加してください。",
                    "Add dialogue with the Text tool first.",
                )
                .into());
        }
        let index = rows
            .iter()
            .position(|r| r.page() == d.page_index() && r.layer() == d.active())
            .or_else(|| rows.iter().position(|r| r.page() >= d.page_index()))
            .unwrap_or(0);
        let dark = self.painter();
        form(l).show(
            h,
            dark,
            &mut Story {
                app: self,
                rows,
                index,
            },
        )?;
        Ok(())
    }
}

unsafe fn read(h: HWND, id: i32) -> Option<String> {
    let field = GetDlgItem(h, id);
    let n = GetWindowTextLengthW(field);
    if !(0..=(TEXT_UNITS * 2) as i32).contains(&n) {
        return None;
    }
    let mut buf = vec![0u16; n as usize + 1];
    let used = GetWindowTextW(field, buf.as_mut_ptr(), n + 1);
    Some(
        String::from_utf16(&buf[..used as usize])
            .ok()?
            .replace("\r\n", "\n"),
    )
}

impl Story<'_> {
    unsafe fn reload(&mut self, h: HWND) {
        let d = self.app.work.doc();
        let list = GetDlgItem(h, LIST);
        SendMessageW(list, WM_SETREDRAW, 0, 0);
        SendMessageW(list, LB_RESETCONTENT, 0, 0);
        for row in &self.rows {
            let Some(t) = row.text(d) else { break };
            let sample: String = t.content.trim().chars().take(52).collect();
            let name = format!(
                "{:03} · L{}    {}",
                d.book_number(row.page()).unwrap(),
                row.layer() + 1,
                sample.replace(['\n', '\r', '\t'], " ")
            );
            if SendMessageW(list, LB_ADDSTRING, 0, wide(&name).as_ptr() as isize) < 0 {
                break;
            }
        }
        SendMessageW(list, WM_SETREDRAW, 1, 0);
        InvalidateRect(list, null_mut(), 1);
        self.load(h, self.index);
    }

    unsafe fn load(&mut self, h: HWND, index: usize) {
        let d = self.app.work.doc();
        let Some(&row) = self.rows.get(index) else {
            return;
        };
        let Some(t) = row.text(d) else { return };
        let l = self.app.work.lang();
        self.index = index;
        SendDlgItemMessageW(h, LIST, LB_SETCURSEL, index, 0);
        let p = d.sheet(row.page()).unwrap();
        let editable = p.editable(row.layer()) && !p.info(row.layer()).unwrap().alpha_lock;
        let mode = if !editable {
            l.text("唯讀", "読み取り専用", "Read only")
        } else if t.vertical {
            l.text("直排", "縦書き", "Vertical")
        } else {
            l.text("橫排", "横書き", "Horizontal")
        };
        caption(
            h,
            INFO,
            &format!(
                "{} / {}   ·   {mode}   ·   {}  {} px",
                index + 1,
                self.rows.len(),
                t.family,
                t.size
            ),
        );
        caption(
            h,
            BODY,
            &t.content.replace("\r\n", "\n").replace('\n', "\r\n"),
        );
        enable(h, BODY, editable);
        self.controls(h, false);
    }

    unsafe fn dirty(&self, h: HWND) -> bool {
        let Some(t) = self.rows[self.index].text(self.app.work.doc()) else {
            return true;
        };
        read(h, BODY).is_none_or(|s| s != t.content.replace("\r\n", "\n"))
    }

    unsafe fn controls(&self, h: HWND, dirty: bool) {
        for id in [LIST, IDOK, QUERY, FIND] {
            enable(h, id, !dirty);
        }
        enable(h, APPLY, dirty);
        enable(h, RESET, dirty);
    }

    unsafe fn apply(&mut self, h: HWND) -> Result<(), String> {
        let row = self.rows[self.index];
        let mut text = row
            .text(self.app.work.doc())
            .ok_or_else(|| self.app.object_error())?
            .clone();
        text.content = read(h, BODY).unwrap_or_default();
        if !text.valid() {
            return Err(self
                .app
                .work
                .lang()
                .text(
                    "請輸入文字，長度上限為 8192 個 UTF-16 單位。",
                    "空欄は使えません。8192 UTF-16 単位以内で入力してください。",
                    "Enter a nonempty block of at most 8192 UTF-16 units.",
                )
                .into());
        }
        if !self.app.work.e.focus_story(row) {
            return Err(self.app.object_error());
        }
        self.app.save_object(ComicObject::Text(text), false)?;
        self.rows = self.app.work.doc().story_entries().collect();
        self.reload(h);
        SetFocus(GetDlgItem(h, LIST));
        Ok(())
    }

    unsafe fn close(&self, h: HWND) {
        if !self.dirty(h)
            || msg(
                h,
                self.app.work.lang().text(
                    "捨棄這一筆尚未套用的修改？",
                    "未適用の変更を破棄しますか？",
                    "Discard this unapplied edit?",
                ),
                MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
            ) == IDYES
        {
            EndDialog(h, 0);
        }
    }

    unsafe fn command(&mut self, h: HWND, id: i32, notify: u32) {
        match id {
            IDCANCEL => self.close(h),
            BODY if notify == EN_CHANGE => self.controls(h, self.dirty(h)),
            RESET => self.load(h, self.index),
            APPLY if self.dirty(h) => {
                if let Err(error) = self.apply(h) {
                    msg(h, &error, MB_ICONWARNING);
                }
            }
            LIST if notify == LBN_SELCHANGE && !self.dirty(h) => {
                let i = SendDlgItemMessageW(h, LIST, LB_GETCURSEL, 0, 0);
                self.load(h, i as usize);
            }
            FIND if !self.dirty(h) => {
                let q = read(h, QUERY).unwrap_or_default().to_lowercase();
                let d = self.app.work.doc();
                let n = self.rows.len();
                if let Some(i) = (1..=n).map(|k| (self.index + k) % n).find(|&i| {
                    self.rows[i]
                        .text(d)
                        .is_some_and(|t| t.content.to_lowercase().contains(&q))
                }) {
                    self.load(h, i);
                } else {
                    msg(
                        h,
                        self.app.work.lang().text(
                            "查無台詞。",
                            "該当なし。",
                            "No matching dialogue.",
                        ),
                        MB_ICONINFORMATION,
                    );
                }
            }
            IDOK | LIST if (id == IDOK || notify == LBN_DBLCLK) && !self.dirty(h) => {
                if self.app.work.e.focus_story(self.rows[self.index]) {
                    self.app.work.choose(Tool::Text);
                    EndDialog(h, 1);
                }
            }
            _ => {}
        }
    }
}

impl Panel for Story<'_> {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, _: LPARAM) -> isize {
        match m {
            WM_INITDIALOG => {
                SendDlgItemMessageW(h, BODY, EM_SETLIMITTEXT, TEXT_UNITS * 2, 0);
                self.reload(h);
                SetFocus(GetDlgItem(h, LIST));
                return 0;
            }
            WM_COMMAND => self.command(h, w as u16 as i32, (w >> 16) as u32),
            WM_CLOSE => self.close(h),
            _ => return 0,
        }
        1
    }
}

#[test]
fn hidden_story_editor_search_reset_commit_and_undo() {
    let mut app =
        App::init(std::env::temp_dir().join(format!("irism-story-ui-{}", blank().doc().id())));
    app.work.install(Engine::new(480, 480, 1).unwrap());
    app.work.choose(Tool::Text);
    let text = TextBlock {
        family: "Segoe UI".into(),
        content: "Hello".into(),
        at: [40., 50.],
        size: 24,
        ..TextBlock::default()
    };
    app.save_object(ComicObject::Text(text.clone()), true)
        .unwrap();
    assert!(app.work.e.add_page(true));
    assert!(
        app.all_menus()
            .iter()
            .any(|m| m.key == "comic" && m.items.iter().any(|i| i.key == "comic.story"))
    );
    let rows = app.work.doc().story_entries().collect();
    let mut panel = Story {
        app: &mut app,
        rows,
        index: 1,
    };
    unsafe {
        crate::publishing::test_form(form(Lang::Zh), &mut panel, true, |h, _| {
            let command = |id: i32| SendMessageW(h, WM_COMMAND, id as usize, 0);
            assert_eq!(SendDlgItemMessageW(h, LIST, LB_GETCOUNT, 0, 0), 2);
            caption(h, QUERY, "HELLO");
            command(FIND);
            assert_eq!(SendDlgItemMessageW(h, LIST, LB_GETCURSEL, 0, 0), 0);
            caption(h, BODY, "Discard");
            SendMessageW(
                h,
                WM_COMMAND,
                BODY as usize | ((EN_CHANGE as usize) << 16),
                0,
            );
            assert_eq!(IsWindowEnabled(GetDlgItem(h, LIST)), 0);
            command(RESET);
            assert_eq!(read(h, BODY).unwrap(), "Hello");
            caption(h, BODY, "New\r\nline");
            command(APPLY);
            assert_ne!(IsWindowEnabled(GetDlgItem(h, LIST)), 0);
        });
    }
    let doc = panel.app.work.doc();
    assert_eq!(doc.page_index(), 0);
    assert_eq!(panel.rows[0].text(doc).unwrap().content, "New\nline");
    assert_eq!(panel.rows[1].text(doc), Some(&text));
    assert!(app.work.e.undo());
    let d = app.work.doc();
    assert!(d.story_entries().all(|r| r.text(d) == Some(&text)));
}
