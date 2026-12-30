//! Modal book tools return a sheet index for the manager to select.
use super::*;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use windows_sys::Win32::UI::Controls::EM_SETLIMITTEXT;

const TITLE: i32 = 201;
const START: i32 = 202;
const RTL: i32 = 203;
const COVER: i32 = 204;

struct SettingsPanel<'a>(&'a mut Studio);
fn settings_form(l: Lang, b: &BookSettings) -> Form {
    let mut f = Form::new(l.text("書籍設定", "作品設定", "Book settings"), 310, 226);
    f.label(-1, [10, 12, 96, 13], l.text("書名", "タイトル", "Title"));
    f.edit(TITLE, [106, 10, 194, 17], &b.title);
    f.label(
        -1,
        [10, 36, 96, 13],
        folio::management_label(l),
    );
    f.edit(START, [106, 34, 60, 17], &b.first_number.to_string());
    f.label(-1, [174, 36, 122, 13], "1 – 999999");
    f.control(
        0x80,
        RTL,
        WS_TABSTOP | BS_AUTOCHECKBOX as u32,
        [10, 58, 290, 15],
        l.text(
            "右側裝訂（由右往左讀）",
            "右綴じ（右から左に読む）",
            "Right binding · read right to left",
        ),
    );
    f.control(
        0x80,
        COVER,
        WS_TABSTOP | BS_AUTOCHECKBOX as u32,
        [10, 77, 290, 15],
        l.text(
            "首頁為單頁封面，從第二頁開始配對",
            "先頭を単独の表紙にして、2 ページ目から見開きにする",
            "Show first sheet alone as cover, then pair pages",
        ),
    );
    folio::controls(&mut f, l, b.folio);
    f.button(IDOK, [168, 197, 64, 18], l.text("套用", "適用", "Apply"));
    f.button(
        IDCANCEL,
        [236, 197, 64, 18],
        l.text("取消", "キャンセル", "Cancel"),
    );
    f
}
pub(super) unsafe fn settings(h: HWND, dark: bool, studio: &mut Studio) -> Result<bool, String> {
    settings_form(studio.lang(), studio.doc().book())
        .show(h, dark, &mut SettingsPanel(studio))
        .map(|r| r == 1)
}
impl Panel for SettingsPanel<'_> {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, _: LPARAM) -> isize {
        match m {
            WM_INITDIALOG => {
                let b = self.0.doc().book();
                SendDlgItemMessageW(h, TITLE, EM_SETLIMITTEXT, 256, 0);
                SendDlgItemMessageW(h, RTL, BM_SETCHECK, b.right_bound as usize, 0);
                SendDlgItemMessageW(h, COVER, BM_SETCHECK, b.single_cover as usize, 0);
                folio::init(h, b.folio, COVER);
            }
            WM_COMMAND if folio::changed(h, w as u16 as i32, COVER) => {}
            WM_COMMAND if w as u16 as i32 == IDOK => {
                let b = BookSettings {
                    title: value(h, TITLE),
                    first_number: value(h, START).parse().unwrap_or(0),
                    right_bound: SendDlgItemMessageW(h, RTL, BM_GETCHECK, 0, 0) != 0,
                    single_cover: SendDlgItemMessageW(h, COVER, BM_GETCHECK, 0, 0) != 0,
                    folio: folio::read(h),
                };
                if self.0.doc().book() == &b {
                    EndDialog(h, 0);
                } else if self.0.e.set_book(b) {
                    EndDialog(h, 1);
                } else {
                    msg(h,self.0.lang().text("請確認書名在 128 字內，起始頁碼為 1 至 999999。","タイトルは 128 文字以内、開始番号は 1～999999 にしてください。","Use up to 128 characters for the title and a first number from 1 to 999999."),MB_ICONWARNING);
                }
            }
            WM_CLOSE | WM_COMMAND if m == WM_CLOSE || w as u16 as i32 == IDCANCEL => {
                EndDialog(h, 0);
            }
            _ => return 0,
        }
        1
    }
}

const CANVAS: i32 = 210;
const BACK: i32 = 211;
const NEXT: i32 = 212;
const LEFT: i32 = 213;
const RIGHT: i32 = 214;
const STATUS: i32 = 215;
type Proof = io::Result<PageThumbnail>;
type Render = thread::JoinHandle<(usize, [Option<Proof>; 2])>;
struct Reader<'a> {
    l: Lang,
    doc: &'a Snapshot,
    spread: BookSpread,
    worker: Option<Render>,
    pages: [Option<Proof>; 2],
    failed: bool,
}
fn reader_form(l: Lang, rtl: bool) -> Form {
    let mut f = Form::new(
        l.text("翻閱跨頁", "見開きプレビュー", "Preview spreads"),
        428,
        292,
    );
    f.control(0x82, STATUS, 0x4080, [10, 9, 408, 14], ""); // SS_ENDELLIPSIS | SS_NOPREFIX
    f.control(0x80, CANVAS, BS_OWNERDRAW as u32, [10, 26, 408, 205], "");
    f.button(LEFT, [10, 234, 202, 18], "");
    f.button(RIGHT, [216, 234, 202, 18], "");
    let (a, b) = if rtl { (NEXT, BACK) } else { (BACK, NEXT) };
    f.button(
        a,
        [10, 263, 109, 19],
        if rtl {
            l.text("← 下一組", "← 次へ", "← Next")
        } else {
            l.text("← 上一組", "← 前へ", "← Previous")
        },
    );
    f.button(
        IDCANCEL,
        [174, 263, 80, 19],
        l.text("返回", "戻る", "Back to list"),
    );
    f.button(
        b,
        [309, 263, 109, 19],
        if rtl {
            l.text("上一組 →", "前へ →", "Previous →")
        } else {
            l.text("下一組 →", "次へ →", "Next →")
        },
    );
    f
}
fn selected(result: isize) -> Option<usize> {
    (result > 0).then(|| result as usize - 1)
}
pub(super) unsafe fn preview(
    h: HWND,
    dark: bool,
    l: Lang,
    doc: &Snapshot,
    index: usize,
) -> Result<Option<usize>, String> {
    let mut reader = Reader {
        l,
        doc,
        spread: doc.book_spread(index).unwrap(),
        worker: None,
        pages: [None, None],
        failed: false,
    };
    reader_form(l, doc.book().right_bound)
        .show(h, dark, &mut reader)
        .map(selected)
}
impl Reader<'_> {
    unsafe fn refresh(&mut self, h: HWND) {
        self.pages = [None, None];
        self.failed = false;
        let l = self.l;
        let b = self.doc.book();
        let direction = if b.right_bound {
            l.text("右裝訂 ←", "右綴じ ←", "Right binding ←")
        } else {
            l.text("左裝訂 →", "左綴じ →", "Left binding →")
        };
        let start = self.spread.first;
        let kind = if start == 0 && b.single_cover {
            l.text("封面", "表紙", "Cover")
        } else {
            l.text("內頁", "本文", "Interior")
        };
        caption(
            h,
            STATUS,
            &format!(
                "{direction}    ·    {kind}    ·    {} / {}     {}",
                start + 1,
                self.doc.page_count(),
                b.title
            ),
        );
        for (id, slot) in [LEFT, RIGHT].into_iter().zip(self.spread.slots) {
            let text = slot
                .map(|i| {
                    format!(
                        "{}  {:03}{}    {}",
                        l.text("選取", "選択", "Select"),
                        self.doc.book_number(i).unwrap(),
                        self.doc.folio(i).map(|f| format!("  ·  p. {}", f.number)).unwrap_or_default(),
                        self.doc.sheet(i).unwrap().label().replace('&', "&&")
                    )
                })
                .unwrap_or_default();
            caption(h, id, &text);
            enable(h, id, slot.is_some());
            ShowWindow(
                GetDlgItem(h, id),
                if slot.is_some() { SW_SHOWNA } else { SW_HIDE },
            );
        }
        enable(h, BACK, self.spread.previous.is_some());
        enable(h, NEXT, self.spread.next.is_some());
        InvalidateRect(GetDlgItem(h, CANVAS), null_mut(), 0);
        self.poll(h);
    }
    unsafe fn poll(&mut self, h: HWND) {
        if self.failed || self.pages.iter().any(Option::is_some) {
            return;
        }
        if let Some(job) = self.worker.take() {
            if !job.is_finished() {
                self.worker = Some(job);
                return;
            }
            match job.join() {
                Ok((i, pages)) if i == self.spread.first => {
                    self.pages = pages;
                    InvalidateRect(GetDlgItem(h, CANVAS), null_mut(), 0);
                    return;
                }
                Ok(_) => {}
                Err(_) => {
                    self.failed = true;
                    InvalidateRect(GetDlgItem(h, CANVAS), null_mut(), 0);
                    return;
                }
            }
        }
        let doc = self.doc.clone();
        let spread = self.spread;
        self.worker = thread::Builder::new()
            .name("irism-spread".into())
            .spawn(move || {
                (
                    spread.first,
                    spread.slots.map(|i| {
                        i.map(|n| {
                            doc.folio_preview(n, 512).map(|mut pic| {
                                for p in pic.rgba.as_chunks_mut::<4>().0 {
                                    p.swap(0, 2);
                                }
                                pic
                            })
                        })
                    }),
                )
            })
            .ok();
        if self.worker.is_none() {
            self.failed = true;
            InvalidateRect(GetDlgItem(h, CANVAS), null_mut(), 0);
        }
    }
    unsafe fn draw(&self, item: &DRAWITEMSTRUCT) {
        let dc = item.hDC;
        let r = item.rcItem;
        SetDCBrushColor(dc, 0x282622);
        FillRect(dc, &r, GetStockObject(DC_BRUSH));
        let single = self.spread.slots.contains(&None);
        let width = r.right - r.left;
        let height = r.bottom - r.top;
        let mid = r.left + width / 2;
        let pad = (height / 24).max(2);
        let mut scale = f64::MAX;
        for i in self.spread.slots.into_iter().flatten() {
            let p = self.doc.sheet(i).unwrap();
            let space = if single {
                width - 2 * pad
            } else {
                width / 2 - pad
            };
            scale = scale
                .min(space.max(1) as f64 / p.width() as f64)
                .min((height - 2 * pad).max(1) as f64 / p.height() as f64);
        }
        for (side, slot) in self.spread.slots.into_iter().enumerate() {
            let Some(index) = slot else { continue };
            let p = self.doc.sheet(index).unwrap();
            let w = (p.width() as f64 * scale).round().max(1.) as i32;
            let h = (p.height() as f64 * scale).round().max(1.) as i32;
            let x = if single {
                mid - w / 2
            } else if side == 0 {
                mid - w
            } else {
                mid
            };
            if let Some(Ok(pic)) = &self.pages[side] {
                paint::dib(
                    dc,
                    rect(x, r.top + (height - h) / 2, w, h),
                    pic.width as i32,
                    pic.height as i32,
                    pic.rgba.as_ptr().cast(),
                    true,
                );
            } else {
                let text = if self.failed || self.pages[side].is_some() {
                    self.l
                        .text("無法預覽", "プレビュー不可", "Preview unavailable")
                } else {
                    self.l.text("載入中…", "読み込み中…", "Loading…")
                };
                let mut area = if single {
                    r
                } else {
                    rect(r.left + side as i32 * width / 2, r.top, width / 2, height)
                };
                SetTextColor(dc, 0xeeeeee);
                SetBkMode(dc, TRANSPARENT as i32);
                DrawTextW(
                    dc,
                    wide(text).as_ptr(),
                    -1,
                    &mut area,
                    DT_SINGLELINE | DT_VCENTER | DT_CENTER,
                );
            }
        }
    }
}
impl Panel for Reader<'_> {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, p: LPARAM) -> isize {
        match m {
            WM_INITDIALOG => {
                self.refresh(h);
                SetTimer(h, 1, 50, None);
            }
            WM_TIMER => self.poll(h),
            WM_DRAWITEM if w == CANVAS as usize && p != 0 => {
                let item = &*(p as *const DRAWITEMSTRUCT);
                let saved = SaveDC(item.hDC);
                self.draw(item);
                if saved != 0 {
                    RestoreDC(item.hDC, saved);
                }
            }
            WM_CLOSE => {
                EndDialog(h, 0);
            }
            WM_COMMAND => match w as u16 as i32 {
                IDCANCEL => {
                    EndDialog(h, 0);
                }
                id @ (BACK | NEXT) => {
                    if let Some(i) = if id == NEXT {
                        self.spread.next
                    } else {
                        self.spread.previous
                    } {
                        self.spread = self.doc.book_spread(i).unwrap();
                        self.refresh(h);
                    }
                }
                id @ (LEFT | RIGHT) => {
                    if let Some(i) = self.spread.slots[(id - LEFT) as usize] {
                        EndDialog(h, i as isize + 1);
                    }
                }
                _ => return 0,
            },
            _ => return 0,
        }
        1
    }
}

const REPORT: i32 = 221;
type Report = Vec<(usize, BookIssue)>;
struct Audit<'a> {
    l: Lang,
    doc: &'a Snapshot,
    progress: Arc<AtomicUsize>,
    worker: Option<thread::JoinHandle<Option<Report>>>,
    results: Report,
}
impl Drop for Audit<'_> {
    fn drop(&mut self) {
        self.progress.store(usize::MAX, Ordering::Relaxed);
    }
}
fn audit_form(l: Lang) -> Form {
    let mut f = Form::new(
        l.text("整本出稿檢查", "全ページを確認", "Book preflight"),
        400,
        242,
    );
    f.label(STATUS, [10, 9, 380, 14], "");
    f.control(
        0x83,
        REPORT,
        WS_BORDER | WS_TABSTOP | WS_VSCROLL | (LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32,
        [10, 25, 380, 144],
        "",
    );
    f.label(-1,[10,175,380,30],l.text("核對白底空白頁、頁名、內頁尺寸與配對。刻意留白或單頁結尾可忽略。","白背景の白紙、ページ名、本文サイズ、見開きを確認します。意図した白紙や単独の最終ページは無視できます。","Checks white pages on white paper, labels, interior sizes and pairs. Deliberate blanks and single last pages may be ignored."));
    f.button(
        IDOK,
        [227, 213, 84, 19],
        l.text("定位頁面", "ページを選択", "Select page"),
    );
    f.button(
        IDCANCEL,
        [316, 213, 74, 19],
        l.text("關閉", "閉じる", "Close"),
    );
    f
}
pub(super) unsafe fn check(
    h: HWND,
    dark: bool,
    l: Lang,
    doc: &Snapshot,
) -> Result<Option<usize>, String> {
    let progress = Arc::new(AtomicUsize::new(0));
    let state = progress.clone();
    let snapshot = doc.clone();
    let worker = thread::Builder::new()
        .name("irism-preflight".into())
        .spawn(move || {
            snapshot.book_preflight(|i| {
                state
                    .try_update(Ordering::Relaxed, Ordering::Relaxed, |v| {
                        (v != usize::MAX).then_some(i)
                    })
                    .is_ok()
            })
        })
        .map_err(|e| e.to_string())?;
    let mut audit = Audit {
        l,
        doc,
        progress,
        worker: Some(worker),
        results: vec![],
    };
    audit_form(l).show(h, dark, &mut audit).map(selected)
}
fn warning(l: Lang, doc: &Snapshot, index: usize, issue: BookIssue) -> String {
    let n = |i| doc.book_number(i).unwrap();
    let p = doc.sheet(index).unwrap();
    let detail = match issue {
        BookIssue::White => l
            .text("白底輸出為空白", "白背景で白紙", "Blank on white paper")
            .to_string(),
        BookIssue::MissingLabel => l
            .text("頁名空白", "ページ名なし", "Missing page name")
            .to_string(),
        BookIssue::DuplicateLabel { original } => format!(
            "{}  {}",
            l.text(
                "頁名重複，另見頁",
                "同名ページあり",
                "Duplicate name with page"
            ),
            n(original)
        ),
        BookIssue::LabelSequence { previous, current } => format!(
            "{}  {previous} → {current}",
            l.text(
                "數字頁名不連續",
                "数字のページ名が不連続",
                "Nonconsecutive numeric page names"
            )
        ),
        BookIssue::Size { expected: (w, h) } => format!(
            "{} × {} px    ·    {}  {w} × {h} px",
            p.width(),
            p.height(),
            l.text("內頁常用尺寸", "本文の標準サイズ", "Common interior size")
        ),
        BookIssue::UnevenPair { partner } => format!(
            "{}  {} + {}",
            l.text("跨頁尺寸不同", "見開きサイズ不一致", "Spread size mismatch"),
            n(index),
            n(partner)
        ),
        BookIssue::Unpaired => l
            .text("末頁未配對", "最終ページが単独", "Unpaired last sheet")
            .to_string(),
    };
    format!("{:03}    ·    {detail}", n(index))
}
impl Audit<'_> {
    unsafe fn poll(&mut self, h: HWND) {
        let Some(job) = self.worker.take() else {
            return;
        };
        let l = self.l;
        let count = self.doc.page_count();
        if !job.is_finished() {
            self.worker = Some(job);
            let done = self.progress.load(Ordering::Relaxed) + 1;
            caption(
                h,
                STATUS,
                &format!(
                    "{}   {done} / {count}",
                    l.text("正在檢查", "確認中", "Checking")
                ),
            );
            return;
        }
        let Ok(Some(results)) = job.join() else {
            caption(
                h,
                STATUS,
                l.text("檢查失敗", "確認できません", "Check failed"),
            );
            return;
        };
        self.results = results;
        let list = GetDlgItem(h, REPORT);
        for &(i, issue) in &self.results {
            let text = wide(&warning(l, self.doc, i, issue));
            SendMessageW(list, LB_ADDSTRING, 0, text.as_ptr() as isize);
        }
        caption(
            h,
            STATUS,
            &format!(
                "{count} {}    ·    {} {}",
                l.text("頁已檢查", "ページ確認済み", "pages checked"),
                self.results.len(),
                l.text("項提醒", "件の注意点", "items to review")
            ),
        );
        if !self.results.is_empty() {
            SendMessageW(list, LB_SETCURSEL, 0, 0);
            enable(h, IDOK, true);
        }
    }
}
impl Panel for Audit<'_> {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, _: LPARAM) -> isize {
        match m {
            WM_INITDIALOG => {
                enable(h, IDOK, false);
                SetTimer(h, 1, 100, None);
                self.poll(h);
            }
            WM_TIMER => self.poll(h),
            WM_CLOSE => {
                EndDialog(h, 0);
            }
            WM_COMMAND => match w as u16 as i32 {
                IDCANCEL => {
                    EndDialog(h, 0);
                }
                REPORT if (w >> 16) as u32 != LBN_DBLCLK => return 0,
                IDOK | REPORT => {
                    let row = SendDlgItemMessageW(h, REPORT, LB_GETCURSEL, 0, 0) as usize;
                    if let Some(&(index, _)) = self.results.get(row) {
                        EndDialog(h, index as isize + 1);
                    }
                }
                _ => return 0,
            },
            _ => return 0,
        }
        1
    }
}

#[test]
fn hidden_book_forms_show_settings_spreads_and_warnings() {
    let mut studio = Studio::new(Engine::new(10, 10, 1).unwrap());
    for _ in 0..2 {
        assert!(studio.e.add_page(false));
    }
    assert!(studio.e.set_book(BookSettings {
        first_number: 51,
        title: "春".to_string(),
        right_bound: true,
        ..Default::default()
    }));
    unsafe {
        for l in [Lang::Zh, Lang::Ja, Lang::En] {
            test_form(
                settings_form(l, studio.doc().book()),
                &mut SettingsPanel(&mut studio),
                true,
                |h, _| {
                    assert_eq!(value(h, TITLE), "春");
                    assert_eq!(value(h, START), "51");
                    assert_ne!(SendDlgItemMessageW(h, RTL, BM_GETCHECK, 0, 0), 0);
                },
            );
            let doc = studio.doc();
            let mut reader = Reader {
                l,
                doc,
                spread: doc.book_spread(0).unwrap(),
                worker: None,
                pages: [None, None],
                failed: false,
            };
            test_form(reader_form(l, true), &mut reader, true, |h, ctx| {
                assert_eq!(IsWindowEnabled(GetDlgItem(h, BACK)), 0);
                SendMessageW(h, WM_COMMAND, NEXT as usize, 0);
                assert!(value(h, LEFT).contains("053"));
                assert!(value(h, RIGHT).contains("052"));
                assert_eq!(ctx.panel.borrow().spread.first, 1);
                assert_eq!(IsWindowEnabled(GetDlgItem(h, NEXT)), 0);
            });
            assert!(warning(l, doc, 1, BookIssue::White).starts_with("052"));
            let snapshot = doc.clone();
            let mut audit = Audit {
                l,
                doc,
                progress: Arc::new(AtomicUsize::new(0)),
                worker: Some(thread::spawn(move || snapshot.book_preflight(|_| true))),
                results: vec![],
            };
            test_form(audit_form(l), &mut audit, false, |h, ctx| {
                for _ in 0..100 {
                    if ctx.panel.borrow().worker.is_none() {
                        break;
                    }
                    thread::sleep(std::time::Duration::from_millis(5));
                    SendMessageW(h, WM_TIMER, 1, 0);
                }
                assert_eq!(SendDlgItemMessageW(h, REPORT, LB_GETCOUNT, 0, 0), 3);
                assert_ne!(IsWindowEnabled(GetDlgItem(h, IDOK)), 0);
            });
        }
    }
}
