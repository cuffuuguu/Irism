//! Printing is entered only through an explicit native Print dialog.
//! The RGB artwork is converted to sRGB before passing it to the print driver.
use super::publishing::{Form, Panel, caption, enable};
use super::*;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use windows_sys::Win32::Storage::Xps::{AbortDoc, DOCINFOW, EndDoc, EndPage, StartDocW, StartPage};

pub struct PrintSettings {
    mode: HGLOBAL,
    names: HGLOBAL,
    margin: RECT,
    pub actual: bool,
}
impl Default for PrintSettings {
    fn default() -> Self {
        Self {
            mode: null_mut(),
            names: null_mut(),
            margin: RECT {
                left: 1000,
                right: 1000,
                top: 1000,
                bottom: 1000,
            },
            actual: false,
        }
    }
}
impl Drop for PrintSettings {
    fn drop(&mut self) {
        unsafe {
            if !self.mode.is_null() {
                GlobalFree(self.mode);
            }
            if !self.names.is_null() {
                GlobalFree(self.names);
            }
        }
    }
}
#[derive(Clone, Copy)]
struct Paper {
    pixels: [i32; 2],
    printable: [i32; 2],
    offset: [i32; 2],
    dpi: [i32; 2],
    margin: RECT,
}
impl Paper {
    fn target(&self, art: [usize; 2], dpi: u16, actual: bool) -> Option<RECT> {
        if art.contains(&0) || dpi == 0 || self.dpi.iter().any(|&x| x <= 0) {
            return None;
        }
        let mm = |v: i32, axis: usize| ((v as f64 / 2540.) * self.dpi[axis] as f64).round() as i32;
        let l = (mm(self.margin.left, 0) - self.offset[0]).max(0);
        let t = (mm(self.margin.top, 1) - self.offset[1]).max(0);
        let right =
            (self.pixels[0] - mm(self.margin.right, 0) - self.offset[0]).min(self.printable[0]);
        let bottom =
            (self.pixels[1] - mm(self.margin.bottom, 1) - self.offset[1]).min(self.printable[1]);
        let (w, h) = (right - l, bottom - t);
        if w <= 0 || h <= 0 {
            return None;
        }
        let sw = art[0] as f64 / dpi as f64 * self.dpi[0] as f64;
        let sh = art[1] as f64 / dpi as f64 * self.dpi[1] as f64;
        let scale = if actual {
            1.
        } else {
            (w as f64 / sw).min(h as f64 / sh)
        };
        let (iw, ih) = (
            (sw * scale).round().max(1.) as i32,
            (sh * scale).round().max(1.) as i32,
        );
        if iw > w || ih > h {
            return None;
        }
        Some(rect(l + (w - iw) / 2, t + (h - ih) / 2, iw, ih))
    }
}
impl App {
    pub(super) unsafe fn page_setup(&mut self, h: HWND) {
        let p = &mut self.printer;
        let mut options = PAGESETUPDLGW {
            lStructSize: size_of::<PAGESETUPDLGW>() as u32,
            hwndOwner: h,
            hDevMode: p.mode,
            hDevNames: p.names,
            Flags: PSD_MARGINS | PSD_INHUNDREDTHSOFMILLIMETERS,
            rtMargin: p.margin,
            ..Default::default()
        };
        if PageSetupDlgW(&mut options) != 0 {
            p.margin = options.rtMargin;
        }
        p.mode = options.hDevMode;
        p.names = options.hDevNames;
    }
    pub(super) unsafe fn print_page(&mut self, h: HWND, custom: bool) -> Result<(), String> {
        let l = self.work.lang();
        let doc = self.work.doc();
        let total = doc.page_count();
        let current = (doc.page_index() + 1) as u16;
        let ordered = if custom {
            let hint = match l {
                Lang::Zh => "頁序（下一步選「選取範圍」）",
                Lang::ZhHans => "页序（下一步选“选定范围”）",
                Lang::Ja => "ページ順（次に「選択した部分」を指定）",
                Lang::Ko => "페이지 순서 (다음 창에서 선택 영역 지정)",
                Lang::En => "Page order (keep Selection in Print)",
            };
            let label = format!("{hint}   1–{total}    *    2-4    3-1,5");
            let mut input = current.to_string();
            loop {
                let Some(value) = dialogs::prompt(h, l, &label, &input) else {
                    return Ok(());
                };
                match delivery_pages(&value, total) {
                    Ok(indices) => break Some(indices),
                    Err(_) => {
                        input = value;
                        msg(h, range_error(l), MB_ICONWARNING);
                    }
                }
            }
        } else {
            None
        };
        let p = &mut self.printer;
        let mut options = PRINTDLGW {
            lStructSize: size_of::<PRINTDLGW>() as u32,
            hwndOwner: h,
            hDevMode: p.mode,
            hDevNames: p.names,
            Flags: PD_USEDEVMODECOPIESANDCOLLATE
                | PD_RETURNDC
                | PD_DISABLEPRINTTOFILE
                | if custom {
                    PD_SELECTION
                } else {
                    PD_PAGENUMS | PD_NOSELECTION
                },
            nCopies: 1,
            nMinPage: 1,
            nMaxPage: total as u16,
            nFromPage: current,
            nToPage: current,
            ..Default::default()
        };
        let accepted = PrintDlgW(&mut options) != 0;
        p.mode = options.hDevMode;
        p.names = options.hDevNames;
        if !accepted {
            return if CommDlgExtendedError() == 0 {
                Ok(())
            } else {
                Err(failure(l).into())
            };
        }
        let dc = options.hDC;
        if dc.is_null() {
            return Err(failure(l).into());
        }
        // Own the DC even if validation or thread creation fails. After the
        // capability queries, only the worker uses it until the job is over.
        let queue = GdiQueue {
            handle: dc as usize,
            title: wide(&format!("Irism · {}", self.title)),
            active: false,
        };
        let pages = selected_pages(
            options.Flags,
            options.nFromPage,
            options.nToPage,
            total,
            ordered,
        )
        .ok_or_else(|| range_error(l).to_owned())?;
        let caps = |index: u32| GetDeviceCaps(dc, index as i32);
        let paper = Paper {
            pixels: [caps(PHYSICALWIDTH), caps(PHYSICALHEIGHT)],
            offset: [caps(PHYSICALOFFSETX), caps(PHYSICALOFFSETY)],
            printable: [caps(HORZRES), caps(VERTRES)],
            dpi: [caps(LOGPIXELSX), caps(LOGPIXELSY)],
            margin: p.margin,
        };
        let sheets = layout(doc, &pages, paper, p.actual).map_err(|index| {
            format!(
                "{}  {}",
                index + 1,
                l.text(
                    "內容超出可列印範圍。請調整邊距或使用符合紙張。",
                    "印刷可能範囲を超えました。余白か用紙に合わせる設定を確認してください。",
                    "Image does not fit. Adjust margins or use Fit to page.",
                )
            )
        })?;
        let total = sheets.len();
        let done = Arc::new(AtomicUsize::new(0));
        let worker_done = done.clone();
        let snapshot = doc.clone();
        let task = thread::Builder::new()
            .name("print".into())
            .spawn(move || {
                let mut queue = queue;
                submit(&mut queue, &snapshot, &sheets, &worker_done)
            })
            .map_err(|e| e.to_string())?;
        let mut form = Form::new(print_title(l), 234, 49);
        form.label(PROGRESS, [12, 16, 144, 21], "");
        form.button(
            IDCANCEL,
            [159, 14, 65, 19],
            l.text("取消", "キャンセル", "Cancel"),
        );
        let mut progress = Progress {
            l,
            done: &done,
            total,
            task: &task,
        };
        let shown = form.show(h, self.painter(), &mut progress);
        if !matches!(shown, Ok(1)) {
            cancel(&done, total);
        }
        let result = task.join().map_err(|_| failure(l).to_owned())?;
        shown?;
        self.status = match result {
            Outcome::Sent => format!(
                "{}  {total}",
                l.text(
                    "已傳送至列印佇列",
                    "印刷キューに送りました",
                    "Sent to print queue"
                )
            ),
            Outcome::Cancelled => match l {
                Lang::Zh => "已取消列印",
                Lang::ZhHans => "已取消打印",
                Lang::Ja => "印刷をキャンセルしました",
                Lang::Ko => "인쇄가 취소되었습니다",
                Lang::En => "Print job cancelled",
            }
            .into(),
            Outcome::Failed => return Err(failure(l).into()),
        };
        Ok(())
    }
}

pub(super) fn print_title(l: Lang) -> &'static str {
    match l {
        Lang::Zh => "列印…",
        Lang::ZhHans => "打印…",
        Lang::Ja => "印刷…",
        Lang::Ko => "인쇄…",
        Lang::En => "Print…",
    }
}
pub(super) fn order_title(l: Lang) -> &'static str {
    match l {
        Lang::Zh => "依自訂頁序列印…",
        Lang::ZhHans => "按自定义页序打印…",
        Lang::Ja => "ページ順を指定して印刷…",
        Lang::Ko => "페이지 순서 지정 인쇄…",
        Lang::En => "Print in custom page order…",
    }
}
fn range_error(l: Lang) -> &'static str {
    l.text(
        "請輸入有效且不重複的頁碼。",
        "ページ番号の重複や範囲を確認してください。",
        "Use valid page numbers without duplicates.",
    )
}
fn failure(l: Lang) -> &'static str {
    l.text(
        "未完成列印，請檢查印表機設定。",
        "印刷できませんでした。設定を確認してください。",
        "Print job failed. Check the printer settings.",
    )
}

// In the custom-order command the native Selection radio refers to the
// validated page list. The user can still switch to All or a numeric range.
fn selected_pages(
    flags: u32,
    from: u16,
    to: u16,
    total: usize,
    ordered: Option<Vec<usize>>,
) -> Option<Vec<usize>> {
    if flags & PD_SELECTION != 0 {
        ordered
    } else if flags & PD_PAGENUMS != 0 {
        delivery_pages(&format!("{from}-{to}"), total).ok()
    } else {
        delivery_pages("*", total).ok()
    }
}

struct Sheet {
    index: usize,
    size: [usize; 2],
    target: RECT,
}
fn layout(
    doc: &Snapshot,
    pages: &[usize],
    paper: Paper,
    actual: bool,
) -> Result<Vec<Sheet>, usize> {
    pages
        .iter()
        .map(|&index| {
            let page = doc.sheet(index).ok_or(index)?;
            let size = [page.width(), page.height()];
            let target = paper
                .target(size, doc.settings().dpi, actual)
                .ok_or(index)?;
            Ok(Sheet {
                index,
                size,
                target,
            })
        })
        .collect()
}

trait Queue {
    fn start(&mut self) -> bool;
    fn page(&mut self, sheet: &Sheet, pixels: &[u8]) -> bool;
    fn finish(&mut self) -> bool;
    fn abort(&mut self) -> bool;
}
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Sent,
    Cancelled,
    Failed,
}
const CANCELLED: usize = usize::MAX;
const PROGRESS: i32 = 38180;

// Accept cancellation until the final sheet has been committed. A concurrent
// EndPage must never overwrite the cancel request with a progress count.
fn cancel(done: &AtomicUsize, total: usize) {
    let _ = done.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
        (n < total).then_some(CANCELLED)
    });
}
fn submit(queue: &mut impl Queue, doc: &Snapshot, sheets: &[Sheet], done: &AtomicUsize) -> Outcome {
    let stopped = || done.load(Ordering::Relaxed) == CANCELLED;
    if stopped() {
        return Outcome::Cancelled;
    }
    let Ok(transform) = doc.display_transform(false) else {
        return Outcome::Failed;
    };
    if sheets.is_empty() || !queue.start() {
        return Outcome::Failed;
    }
    for (i, sheet) in sheets.iter().enumerate() {
        if stopped() {
            break;
        }
        let Some(page) = doc.sheet(sheet.index) else {
            break;
        };
        let mut pixels = page.rgba(true);
        if stopped() {
            break;
        }
        if let Some(f) = doc.folio(sheet.index) {
            f.draw_rgba(&mut pixels, sheet.size[0], sheet.size[1]);
        }
        if let Some(t) = &transform
            && t.paint(&mut pixels).is_err()
        {
            break;
        }
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        if stopped() || !queue.page(sheet, &pixels) {
            break;
        }
        if done
            .compare_exchange(i, i + 1, Ordering::Relaxed, Ordering::Relaxed)
            .is_err()
        {
            break;
        }
    }
    if done.load(Ordering::Relaxed) == sheets.len() && queue.finish() {
        Outcome::Sent
    } else if queue.abort() && stopped() {
        Outcome::Cancelled
    } else {
        Outcome::Failed
    }
}

struct GdiQueue {
    handle: usize,
    title: Vec<u16>,
    active: bool,
}
impl Drop for GdiQueue {
    fn drop(&mut self) {
        if self.active {
            self.abort();
        }
        unsafe {
            DeleteDC(self.handle as HDC);
        }
    }
}
impl Queue for GdiQueue {
    fn start(&mut self) -> bool {
        let info = DOCINFOW {
            cbSize: size_of::<DOCINFOW>() as i32,
            lpszDocName: self.title.as_ptr(),
            ..Default::default()
        };
        self.active = unsafe { StartDocW(self.handle as HDC, &info) > 0 };
        self.active
    }
    fn page(&mut self, sheet: &Sheet, pixels: &[u8]) -> bool {
        let [w, ht] = sheet.size;
        let r = sheet.target;
        let dc = self.handle as HDC;
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biWidth = w as i32;
        bmi.bmiHeader.biHeight = -(ht as i32);
        unsafe {
            if StartPage(dc) <= 0 {
                return false;
            }
            SetStretchBltMode(dc, HALFTONE);
            SetBrushOrgEx(dc, 0, 0, null_mut());
            let n = StretchDIBits(
                dc,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                0,
                0,
                w as i32,
                ht as i32,
                pixels.as_ptr().cast(),
                &bmi,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
            n != 0 && n != -1 && EndPage(dc) > 0
        }
    }
    fn finish(&mut self) -> bool {
        self.active = unsafe { EndDoc(self.handle as HDC) <= 0 };
        !self.active
    }
    fn abort(&mut self) -> bool {
        self.active = false;
        unsafe { AbortDoc(self.handle as HDC) > 0 }
    }
}

struct Progress<'a> {
    l: Lang,
    done: &'a AtomicUsize,
    total: usize,
    task: &'a thread::JoinHandle<Outcome>,
}
impl Panel for Progress<'_> {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, _: LPARAM) -> isize {
        if m == WM_CLOSE || (m == WM_COMMAND && w as u16 as i32 == IDCANCEL) {
            cancel(self.done, self.total);
        } else if m == WM_INITDIALOG {
            if SetTimer(h, 1, 100, None) == 0 {
                cancel(self.done, self.total);
                EndDialog(h, 0);
                return 1;
            }
        } else if m != WM_TIMER {
            return 0;
        }
        if self.task.is_finished() {
            EndDialog(h, 1);
        } else {
            let n = self.done.load(Ordering::Relaxed);
            if n >= self.total {
                enable(h, IDCANCEL, false);
            }
            if n == CANCELLED {
                caption(
                    h,
                    PROGRESS,
                    self.l.text("正在取消…", "キャンセル中…", "Cancelling…"),
                );
            } else {
                caption(
                    h,
                    PROGRESS,
                    &format!("{}   {n} / {}", print_title(self.l), self.total),
                );
            }
        }
        1
    }
}
