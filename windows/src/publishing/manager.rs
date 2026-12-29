use super::*;
mod book;
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_SELECTED};

const LIST: i32 = 120;
const POSITION: i32 = 121;
const JUMP: i32 = 122;
const MOVE: i32 = 123;
const UP: i32 = 124;
const DOWN: i32 = 125;
const RENAME: i32 = 126;
const ADD: i32 = 127;
const LONG: i32 = 128;
const COPY: i32 = 129;
const REMOVE: i32 = 130;
const COUNT: i32 = 131;
const BEFORE: i32 = 132;
const SETTINGS: i32 = 133;
const BROWSE: i32 = 134;
const CHECK: i32 = 135;

fn manager_form(l: Lang) -> Form {
    let mut f = Form::new(l.text("頁面管理", "ページ管理", "Manage pages"), 371, 282);
    f.control(0x82, COUNT, 0x4080, [10, 9, 239, 13], ""); // SS_ENDELLIPSIS | SS_NOPREFIX
    f.control(
        0x83,
        LIST,
        WS_BORDER
            | WS_TABSTOP
            | WS_VSCROLL
            | (LBS_OWNERDRAWFIXED | LBS_HASSTRINGS | LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32,
        [10, 24, 234, 197],
        "",
    );
    f.label(
        -1,
        [253, 9, 108, 13],
        l.text("書頁編號", "通し番号", "Book page number"),
    );
    f.edit(POSITION, [253, 24, 43, 16], "");
    f.button(JUMP, [299, 23, 62, 18], l.text("跳至", "ジャンプ", "Go to"));
    f.button(
        MOVE,
        [253, 44, 108, 18],
        l.text("移到此頁碼", "指定位置に移動", "Move to number"),
    );
    f.button(
        UP,
        [253, 65, 52, 18],
        l.text("↑ 前移", "↑ 前へ", "↑ Earlier"),
    );
    f.button(
        DOWN,
        [309, 65, 52, 18],
        l.text("↓ 後移", "↓ 後へ", "↓ Later"),
    );
    f.button(
        RENAME,
        [253, 87, 108, 18],
        l.text("重新命名…", "名前を変更…", "Rename…"),
    );
    f.button(
        BEFORE,
        [253, 108, 108, 18],
        l.text("前插空白頁", "前に空白を挿入", "Insert blank before"),
    );
    f.label(
        -1,
        [253, 129, 108, 13],
        l.text(
            "在所選頁面後插入",
            "選択ページの後に挿入",
            "Insert after selection",
        ),
    );
    f.button(
        ADD,
        [253, 142, 108, 18],
        l.text("空白頁", "空白ページ", "Blank page"),
    );
    f.button(
        COPY,
        [253, 162, 108, 18],
        l.text("複製此頁", "ページを複製", "Duplicate page"),
    );
    f.button(
        LONG,
        [253, 182, 108, 18],
        l.text("自訂尺寸／條漫…", "指定サイズ・縦長…", "Custom / webtoon…"),
    );
    f.button(
        REMOVE,
        [253, 202, 108, 18],
        l.text("刪除此頁…", "ページを削除…", "Delete page…"),
    );
    f.button(
        SETTINGS,
        [10, 228, 108, 18],
        l.text("書籍設定…", "作品設定…", "Book settings…"),
    );
    f.button(
        BROWSE,
        [123, 228, 121, 18],
        l.text("翻閱跨頁…", "見開きプレビュー…", "Preview spreads…"),
    );
    f.button(
        CHECK,
        [253, 228, 108, 18],
        l.text("整本出稿檢查…", "全ページを確認…", "Book preflight…"),
    );
    f.label(
        -1,
        [10, 255, 215, 23],
        l.text(
            "變更立即生效，關閉後可按 Ctrl+Z 復原。",
            "変更はすぐ反映されます。閉じた後 Ctrl+Z で戻せます。",
            "Changes apply immediately. Use Ctrl+Z after closing to undo.",
        ),
    );
    f.button(IDOK, [236, 254, 60, 18], l.text("開啟", "開く", "Open"));
    f.button(
        IDCANCEL,
        [301, 254, 60, 18],
        l.text("關閉", "閉じる", "Close"),
    );
    f
}

type PreviewJob = thread::JoinHandle<(u64, usize, io::Result<PageThumbnail>)>;
struct Manager<'a> {
    studio: &'a mut Studio,
    dark: bool,
    thumbnails: Vec<Option<io::Result<PageThumbnail>>>,
    worker: Option<PreviewJob>,
}
impl App {
    pub(crate) unsafe fn manage_pages(&mut self, h: HWND) -> Result<(), String> {
        let lang = self.work.lang();
        let dark = self.painter();
        let mut panel = Manager {
            studio: &mut self.work,
            dark,
            thumbnails: Vec::new(),
            worker: None,
        };
        manager_form(lang).show(h, dark, &mut panel)?;
        Ok(())
    }
}

impl Manager<'_> {
    unsafe fn update(&self, h: HWND, index: usize) {
        let count = self.studio.doc().page_count();
        let l = self.studio.lang();
        let d = self.studio.doc();
        caption(h, POSITION, &d.book_number(index).unwrap().to_string());
        caption(
            h,
            COUNT,
            &format!(
                "{}    {} / {}    ·    {} dpi   {}",
                l.text("頁序", "ページ順", "Position"),
                index + 1,
                count,
                d.settings().dpi,
                d.book().title
            ),
        );
        enable(h, UP, index > 0);
        enable(h, DOWN, index + 1 < count);
        enable(h, MOVE, count > 1);
        enable(h, REMOVE, count > 1);
        for id in [ADD, LONG, COPY, BEFORE] {
            enable(h, id, count < MAX_PAGES);
        }
    }
    unsafe fn reload(&mut self, h: HWND) {
        let list = GetDlgItem(h, LIST);
        let top = SendMessageW(list, LB_GETTOPINDEX, 0, 0).max(0) as usize;
        let d = self.studio.doc();
        let index = d.page_index();
        self.thumbnails.resize_with(d.page_count(), || None);
        SendMessageW(list, WM_SETREDRAW, 0, 0);
        SendMessageW(list, LB_RESETCONTENT, 0, 0);
        for (i, p) in d.sheets().enumerate() {
            // Native strings are also available to keyboard and accessibility tools.
            let name = wide(&format!(
                "{:03}    {}",
                d.book_number(i).unwrap(),
                p.label()
            ));
            SendMessageW(list, LB_ADDSTRING, 0, name.as_ptr() as isize);
        }
        SendMessageW(list, LB_SETTOPINDEX, top.min(d.page_count() - 1), 0);
        SendMessageW(list, LB_SETCURSEL, index, 0);
        SendMessageW(list, WM_SETREDRAW, 1, 0);
        InvalidateRect(list, null_mut(), 1);
        self.update(h, index);
    }

    unsafe fn thumbnails(&mut self, h: HWND) {
        let list = GetDlgItem(h, LIST);
        if let Some(job) = self.worker.take() {
            if !job.is_finished() {
                self.worker = Some(job);
                return;
            }
            if let Ok((version, i, result)) = job.join()
                && version == self.studio.doc().version()
                && let Some(slot) = self.thumbnails.get_mut(i)
            {
                *slot = Some(result);
                InvalidateRect(list, null_mut(), 0);
            }
        }
        let top = SendMessageW(list, LB_GETTOPINDEX, 0, 0).max(0) as usize;
        let height = SendMessageW(list, LB_GETITEMHEIGHT, 0, 0).max(1) as usize;
        let mut bounds = RECT::default();
        GetClientRect(list, &mut bounds);
        let end = (top + (bounds.bottom as usize).div_ceil(height)).min(self.thumbnails.len());
        let Some(i) = (top..end).find(|&i| self.thumbnails[i].is_none()) else {
            return;
        };
        let doc = self.studio.doc().clone();
        self.worker = thread::Builder::new()
            .name("page-preview".into())
            .spawn(move || {
                let preview = doc.page_thumbnail(i, 128).map(|mut thumb| {
                    for pixel in thumb.rgba.as_chunks_mut::<4>().0 {
                        pixel.swap(0, 2);
                    }
                    thumb
                });
                (doc.version(), i, preview)
            })
            .ok();
    }

    unsafe fn draw(&self, item: &DRAWITEMSTRUCT) {
        let i = item.itemID as usize;
        let Some(page) = self.studio.doc().sheet(i) else {
            return;
        };
        let dc = item.hDC;
        let r = item.rcItem;
        let selected = item.itemState & ODS_SELECTED != 0;
        let bg = match (self.dark, selected) {
            (true, true) => 0x70472a,
            (true, false) => 0x303030,
            (false, true) => 0xffe6d2,
            (false, false) => 0xffffff,
        };
        SetDCBrushColor(dc, bg);
        FillRect(dc, &r, GetStockObject(DC_BRUSH));
        let side = r.bottom - r.top;
        let pad = (side / 12).max(2);
        if let Some(Some(Ok(preview))) = self.thumbnails.get(i) {
            let scale = (side - 2 * pad) as f64 / preview.width.max(preview.height) as f64;
            let width = (preview.width as f64 * scale).round().max(1.) as i32;
            let height = (preview.height as f64 * scale).round().max(1.) as i32;
            let area = rect(
                r.left + (side - width) / 2,
                r.top + (side - height) / 2,
                width,
                height,
            );
            paint::dib(
                dc,
                area,
                preview.width as i32,
                preview.height as i32,
                preview.rgba.as_ptr().cast(),
                true,
            );
        }
        SetBkMode(dc, TRANSPARENT as i32);
        let line = |n: i32, color: u32, text: &str| {
            let mut area = RECT {
                left: r.left + side + pad,
                top: r.top + pad + n * (side - 2 * pad) / 3,
                right: r.right - pad,
                bottom: r.top + pad + (n + 1) * (side - 2 * pad) / 3,
            };
            SetTextColor(dc, color);
            DrawTextW(
                dc,
                wide(text).as_ptr(),
                -1,
                &mut area,
                DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
        };
        let main = if self.dark { 0xf8f8f8 } else { 0x282828 };
        let sub = if self.dark { 0xdddddd } else { 0x595959 };
        let l = self.studio.lang();
        let mm = 25.4 / self.studio.doc().settings().dpi as f64;
        let (w, h) = (page.width(), page.height());
        line(
            0,
            main,
            &format!(
                "{:03}    {}",
                self.studio.doc().book_number(i).unwrap(),
                page.label()
            ),
        );
        line(
            1,
            sub,
            &format!(
                "{} × {} px     ·     {} {}",
                w,
                h,
                page.layer_count(),
                l.text("圖層", "レイヤー", "layers")
            ),
        );
        line(
            2,
            sub,
            &format!("{:.1} × {:.1} mm", w as f64 * mm, h as f64 * mm),
        );
        SetDCBrushColor(dc, if self.dark { 0x242424 } else { 0xe0e0e0 });
        FillRect(
            dc,
            &rect(r.left, r.bottom - 1, r.right - r.left, 1),
            GetStockObject(DC_BRUSH),
        );
    }

    fn apply(&mut self, index: usize, id: &str, arg: &str) -> Result<bool, String> {
        if index >= self.studio.doc().page_count() {
            return Ok(false);
        }
        self.studio.e.switch_page(index);
        if id == "open" {
            return Ok(true);
        }
        if !self.studio.action(id, arg)? {
            return Ok(false);
        }
        match id {
            "page.move" => {
                let preview = self.thumbnails.remove(index);
                self.thumbnails
                    .insert(self.studio.doc().page_index(), preview);
            }
            "page.delete" => {
                self.thumbnails.remove(index);
            }
            "page.add" | "page.copy" | "page.long" => self.thumbnails.insert(index + 1, None),
            "page.before" => self.thumbnails.insert(index, None),
            _ => (),
        }
        Ok(true)
    }
    unsafe fn command(&mut self, h: HWND, id: i32, notify: u32) {
        let l = self.studio.lang();
        let list = GetDlgItem(h, LIST);
        if id == IDCANCEL {
            EndDialog(h, 0);
            return;
        }
        let selected = SendMessageW(list, LB_GETCURSEL, 0, 0);
        if selected < 0 {
            return;
        }
        let i = selected as usize;
        let d = self.studio.doc();
        let Some(page) = d.sheet(i) else {
            return;
        };
        let (key, arg) = match id {
            LIST if notify == LBN_SELCHANGE => {
                self.update(h, i);
                return;
            }
            LIST if notify != LBN_DBLCLK => return,
            IDOK | LIST => ("open", String::new()),
            SETTINGS | BROWSE | CHECK => {
                let result = match id {
                    SETTINGS => book::settings(h, self.dark, self.studio)
                        .map(|changed| changed.then_some(i)),
                    BROWSE => book::preview(h, self.dark, l, d, i),
                    _ => book::check(h, self.dark, l, d),
                };
                match result {
                    Ok(Some(to)) => {
                        if id == SETTINGS {
                            self.reload(h);
                        }
                        SendMessageW(list, LB_SETCURSEL, to, 0);
                        self.update(h, to);
                        SetFocus(list);
                    }
                    Err(error) => {
                        msg(h, &error, MB_ICONWARNING);
                    }
                    _ => {}
                }
                return;
            }
            JUMP | MOVE => {
                let Some(target) = value(h, POSITION)
                    .parse::<usize>()
                    .ok()
                    .and_then(|n| d.book_index(n))
                else {
                    msg(
                        h,
                        &format!(
                            "{}    {} – {}",
                            l.text("頁碼", "ページ番号", "Page number"),
                            d.book().first_number,
                            d.book_number(d.page_count() - 1).unwrap()
                        ),
                        MB_ICONWARNING,
                    );
                    return;
                };
                let n = target + 1;
                if id == JUMP {
                    SendMessageW(list, LB_SETCURSEL, n - 1, 0);
                    self.update(h, n - 1);
                    SetFocus(list);
                    return;
                }
                if n == i + 1 {
                    return;
                }
                ("page.move", n.to_string())
            }
            UP if i > 0 => ("page.move", i.to_string()),
            DOWN if i + 1 < d.page_count() => ("page.move", (i + 2).to_string()),
            ADD => ("page.add", String::new()),
            BEFORE => ("page.before", String::new()),
            COPY => ("page.copy", String::new()),
            LONG => {
                let Some(v) = dialogs::prompt(
                    h,
                    l,
                    l.text(
                        "自訂寬、高 (px)　最多 9,600 萬像素",
                        "幅、高さ (px)　上限 9600 万画素",
                        "Width, height (px) · max 96 million pixels",
                    ),
                    "800 12800",
                ) else {
                    return;
                };
                ("page.long", v)
            }
            RENAME => {
                let Some(v) = dialogs::prompt(
                    h,
                    l,
                    l.text("頁面名稱", "ページ名", "Page name"),
                    page.label(),
                ) else {
                    return;
                };
                if v.trim() == page.label() {
                    return;
                }
                ("page.name", v)
            }
            REMOVE if d.page_count() > 1 => {
                let question = format!(
                    "{}\n\n{}   ·   {}",
                    l.text(
                        "刪除此頁？",
                        "このページを削除しますか？",
                        "Delete this page?"
                    ),
                    d.book_number(i).unwrap(),
                    page.label()
                );
                if msg(h, &question, MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2) != IDYES {
                    return;
                }
                ("page.delete", String::new())
            }
            _ => return,
        };
        match self.apply(i, key, &arg) {
            Ok(true) if key == "open" => {
                EndDialog(h, 1);
                return;
            }
            Ok(true) => self.reload(h),
            Ok(false) => {
                msg(
                    h,
                    l.text(
                        "無法變更，請檢查頁面數量、名稱或畫布容量。",
                        "ページ数、名前、容量を確認してください。",
                        "Check the page count, name and document size.",
                    ),
                    MB_ICONWARNING,
                );
            }
            Err(err) => {
                msg(h, &err, MB_ICONWARNING);
            }
        }
        SetFocus(list);
    }
}

impl Panel for Manager<'_> {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, p: LPARAM) -> isize {
        match m {
            WM_INITDIALOG => {
                let list = GetDlgItem(h, LIST);
                let row = (GetDpiForWindow(h).max(96) * 84 / 96).min(255);
                SendMessageW(list, LB_SETITEMHEIGHT, 0, row as isize);
                self.reload(h);
                SetTimer(h, 1, 45, None);
                SetFocus(list);
                return 0;
            }
            WM_COMMAND => self.command(h, w as u16 as i32, (w >> 16) as u32),
            WM_DRAWITEM if w == LIST as usize && p != 0 => {
                let item = &*(p as *const DRAWITEMSTRUCT);
                let saved = SaveDC(item.hDC);
                self.draw(item);
                if saved != 0 {
                    RestoreDC(item.hDC, saved);
                }
            }
            WM_TIMER if w == 1 => self.thumbnails(h),
            WM_CLOSE => {
                EndDialog(h, 0);
            }
            _ => return 0,
        }
        1
    }
}

#[test]
fn hidden_page_manager_reorders_jumps_and_renders_thumbnail() {
    let mut studio = Studio::new(Engine::from_rgba(4, 5, &[201, 35, 99, 255].repeat(20)).unwrap());
    let mut manager = Manager {
        studio: &mut studio,
        dark: true,
        thumbnails: Vec::new(),
        worker: None,
    };
    unsafe {
        test_form(manager_form(Lang::Zh), &mut manager, true, |h, ctx| {
            let list = GetDlgItem(h, LIST);
            let command = |id: i32| SendMessageW(h, WM_COMMAND, id as usize, 0);
            assert_eq!(SendMessageW(list, LB_GETCOUNT, 0, 0), 1);
            assert_eq!(IsWindowEnabled(GetDlgItem(h, REMOVE)), 0);
            assert!(SendMessageW(list, LB_GETITEMHEIGHT, 0, 0) >= 84);
            SendMessageW(h, WM_TIMER, 1, 0);
            let job = ctx.panel.borrow_mut().worker.take().unwrap();
            let (_, _, image) = job.join().unwrap();
            assert_eq!(&image.unwrap().rgba[..4], &[99, 35, 201, 255]);
            command(ADD);
            command(COPY);
            assert_eq!(SendMessageW(list, LB_GETCOUNT, 0, 0), 3);
            assert_eq!(SendMessageW(list, LB_GETCURSEL, 0, 0), 2);
            command(UP);
            assert_eq!(value(h, POSITION), "2");
            command(DOWN);
            caption(h, POSITION, "1");
            command(MOVE);
            assert_eq!(ctx.panel.borrow().studio.doc().label(), "3");
            caption(h, POSITION, "2");
            command(JUMP);
            assert_eq!(SendMessageW(list, LB_GETCURSEL, 0, 0), 1);
            assert!(ctx.panel.borrow_mut().apply(1, "open", "").unwrap());
            assert_eq!(ctx.panel.borrow().studio.doc().label(), "1");
            assert!(ctx.panel.borrow_mut().studio.e.set_book(BookSettings {
                first_number: 110,
                ..Default::default()
            }));
            ctx.panel.borrow_mut().reload(h);
            assert_eq!(value(h, POSITION), "111");
            caption(h, POSITION, "110");
            command(JUMP);
            command(BEFORE);
            assert_eq!(value(h, POSITION), "110");
            assert_eq!(ctx.panel.borrow().studio.doc().page_count(), 4);
            caption(h, POSITION, "113");
            command(MOVE);
            assert_eq!(ctx.panel.borrow().studio.doc().page_index(), 3);
        });
    }
}
