use super::*;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

const RANGE: i32 = 140;
const ALL: i32 = 141;
const CURRENT: i32 = 142;
const SELECTION: i32 = 143;
const FORMAT: i32 = 144;
const FIRST: i32 = 145;
const DIGITS: i32 = 146;
const WIDTH: i32 = 147;
const HEIGHT: i32 = 148;
const BLEED: i32 = 149;
const MARGIN: i32 = 150;
const SUMMARY: i32 = 151;
const PROGRESS: i32 = 152;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Job {
    Book,
    Images,
    Strip,
}
impl Job {
    fn title(self, l: Lang) -> &'static str {
        match self {
            Job::Book => l.text("多頁 PDF", "複数ページ PDF", "Multipage PDF"),
            Job::Images => l.text(
                "批次匯出分頁圖片",
                "ページ一括書き出し",
                "Batch page images",
            ),
            Job::Strip => l.text("條漫切圖", "縦スクロールを分割書き出し", "Slice webtoon"),
        }
    }
    fn modes(self, l: Lang) -> Vec<(&'static str, DeliveryMode)> {
        use DeliveryMode::*;
        match self {
            Job::Book => vec![
                ("PDF  ·  RGB", Pdf { cmyk: false }),
                ("PDF  ·  CMYK", Pdf { cmyk: true }),
            ],
            Job::Images => vec![
                (
                    l.text("PNG  ·  白底", "PNG  ·  白背景", "PNG  ·  white"),
                    Images {
                        format: Raster::Png,
                        transparent: false,
                    },
                ),
                (
                    l.text("PNG  ·  透明", "PNG  ·  透明", "PNG  ·  transparency"),
                    Images {
                        format: Raster::Png,
                        transparent: true,
                    },
                ),
                (
                    "JPEG  ·  RGB",
                    Images {
                        format: Raster::Jpeg,
                        transparent: false,
                    },
                ),
                (
                    "WebP  ·  RGBA",
                    Images {
                        format: Raster::WebP,
                        transparent: true,
                    },
                ),
                (
                    "TIFF  ·  RGBA",
                    Images {
                        format: Raster::Tiff,
                        transparent: true,
                    },
                ),
                (
                    "TIFF  ·  CMYK",
                    Images {
                        format: Raster::CmykTiff,
                        transparent: false,
                    },
                ),
                (
                    "JPEG  ·  CMYK",
                    Images {
                        format: Raster::CmykJpeg,
                        transparent: false,
                    },
                ),
            ],
            Job::Strip => [
                ("PNG", Raster::Png),
                ("JPEG", Raster::Jpeg),
                ("WebP", Raster::WebP),
            ]
            .into_iter()
            .map(|(title, format)| {
                (
                    title,
                    Webtoon {
                        format,
                        width: 800,
                        height: 1280,
                    },
                )
            })
            .collect(),
        }
    }
}

pub(super) fn issue(l: Lang, error: DeliveryIssue) -> &'static str {
    match error {
        DeliveryIssue::PageRange => l.text(
            "請輸入有效且不重複的頁碼。",
            "ページ番号の重複や範囲を確認してください。",
            "Use valid page numbers without duplicates.",
        ),
        DeliveryIssue::Selection => l.text(
            "選區只適用於目前頁面。",
            "選択範囲は現在のページのみ有効です。",
            "Selection applies to the current page only.",
        ),
        DeliveryIssue::Insets => l.text(
            "每邊 0–100 mm，出血不可超過紙張的一半。",
            "各辺 0–100 mm。裁ち落としは用紙の半分未満です。",
            "Use 0–100 mm per side. Bleed must be less than half the shorter side.",
        ),
        DeliveryIssue::Dimensions => l.text(
            "請檢查尺寸、長寬比或格式上限。",
            "寸法、縦横比、形式の上限を確認してください。",
            "Check the dimensions, aspect ratio and format limits.",
        ),
        DeliveryIssue::Format => l.text(
            "請選擇輸出格式。",
            "書き出し形式を選んでください。",
            "Choose an output format.",
        ),
        DeliveryIssue::Numbering => l.text(
            "編號與位數最多 9 碼。",
            "連番と桁数は最大 9 桁です。",
            "Use up to nine digits for file numbers.",
        ),
        DeliveryIssue::TooManyFiles => l.text(
            "每次最多一萬個檔案，請調高切片或減少頁數。",
            "上限は 1 万枚です。分割の高さを増やすか、ページを減らしてください。",
            "Limit of 10,000 files. Increase the slice height or reduce the page range.",
        ),
    }
}
fn conflict_message(l: Lang, name: &str) -> String {
    format!(
        "{}\n\n{name}",
        l.text(
            "同名檔案已存在，請使用新名稱。",
            "同名のファイルがあります。別の名前を指定してください。",
            "A file already exists. Choose a different name."
        )
    )
}

fn export_form(
    job: Job,
    l: Lang,
    current: usize,
    bleed: f64,
    (width, height): (usize, usize),
) -> Form {
    let book = job == Job::Book;
    let strip = job == Job::Strip;
    let mut f = Form::new(job.title(l), 355, if book { 248 } else { 274 });
    f.label(
        -1,
        [10, 11, 74, 13],
        l.text("輸出頁碼", "ページ範囲", "Page range"),
    );
    let pages = if strip {
        (current + 1).to_string()
    } else {
        "*".to_string()
    };
    f.edit(RANGE, [84, 9, 131, 17], &pages);
    f.button(ALL, [220, 8, 48, 19], l.text("全部", "すべて", "All"));
    f.button(
        CURRENT,
        [273, 8, 72, 19],
        l.text("目前頁", "現在のページ", "Current"),
    );
    f.label(-1, [84, 30, 124, 14], "*    ·    1-5, 8    ·    6-1");
    f.control(
        0x80,
        SELECTION,
        WS_TABSTOP | BS_AUTOCHECKBOX as u32,
        [195, 29, 150, 15],
        l.text(
            "僅限目前頁的選區",
            "現在の選択範囲のみ",
            "Current selection only",
        ),
    );
    f.label(-1, [10, 52, 72, 14], l.text("格式", "形式", "Format"));
    f.control(
        0x85,
        FORMAT,
        WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
        [84, 49, 261, 120],
        "",
    );
    if strip {
        f.label(
            -1,
            [10, 76, 74, 14],
            l.text("寬度 (px)", "幅 (px)", "Width (px)"),
        );
        f.edit(WIDTH, [84, 73, 65, 17], &width.to_string());
        f.label(
            -1,
            [159, 76, 115, 14],
            l.text(
                "切片最大高度 (px)",
                "分割の最大高さ (px)",
                "Max slice height (px)",
            ),
        );
        f.edit(HEIGHT, [280, 73, 65, 17], &height.to_string());
        f.label(-1,[10,95,335,24],l.text(
            "每頁按寬度等比例縮放後由上往下切圖，末張保留實際高度。白底，跨頁連續編號。",
            "各ページを指定幅に合わせて上から分割します。最後の画像は余白なし。白背景、ページをまたぐ連番です。",
            "Fit each page to width on white. Cut from the top, leaving the last slice unpadded. Number continuously across pages."));
    } else {
        f.label(
            -1,
            [10, 76, 74, 14],
            l.text("出血 (mm)", "裁ち落とし (mm)", "Bleed (mm)"),
        );
        f.edit(BLEED, [84, 73, 65, 17], &bleed.to_string());
        f.label(
            -1,
            [159, 76, 115, 14],
            l.text("外加留白 (mm)", "外側の余白 (mm)", "Extra margin (mm)"),
        );
        f.edit(MARGIN, [280, 73, 65, 17], "0");
        let note = if book {
            l.text(
            "出血從畫布各邊向內計算。保留完整圖像並標記裁切框，外側另加白邊。",
            "裁ち落としは各辺の内側です。画像を保持して仕上がり領域を設定し、外側に白い余白を加えます。",
            "Bleed is already inside each canvas edge. Keep the image, mark the trim box and add white paper outside.")
        } else {
            l.text(
            "先從各邊裁去出血，再加外邊距。透明格式的外邊距也會透明。",
            "各辺の裁ち落としを除き、外側に余白を追加します。透過形式では余白も透明です。",
            "Crop existing bleed from each edge, then add the margin. It stays clear in transparent formats.")
        };
        f.label(-1, [10, 95, 335, 24], note);
    }
    let y = if book {
        122
    } else {
        f.label(
            -1,
            [10, 125, 74, 14],
            l.text("起始編號", "開始番号", "Start number"),
        );
        f.edit(FIRST, [84, 122, 65, 17], "1");
        f.label(
            -1,
            [159, 125, 115, 14],
            l.text("最少位數", "最小桁数", "Minimum digits"),
        );
        f.edit(DIGITS, [280, 122, 65, 17], "3");
        148
    };
    f.label(SUMMARY, [10, y, 335, 38], "");
    f.label(-1,[10,y+41,335,43],l.text(
        "輸出會合併可見作品圖層，排除 3D、參考、輔助線及練習標記。遮罩與效果將轉為像素。請保留 .irsp 原稿。已存在的檔案不會被覆寫。",
        "表示中の作品レイヤーを統合し、3D、参照、ガイド、練習は除外します。マスクと効果はラスタライズされます。.irsp を保管してください。既存のファイルは上書きしません。",
        "Flatten visible artwork and rasterize masks and effects. Omit 3D, references, guides and practice marks. Keep the .irsp master. Existing files are preserved."));
    f.button(
        IDOK,
        [164, y + 96, 111, 20],
        l.text("選擇輸出位置…", "保存先を選択…", "Choose destination…"),
    );
    f.button(
        IDCANCEL,
        [280, y + 96, 65, 20],
        l.text("取消", "キャンセル", "Cancel"),
    );
    f
}

struct Setup<'a> {
    studio: &'a Studio,
    job: Job,
    stem: String,
    ready: Option<(DeliveryPlan, PathBuf)>,
}
impl Setup<'_> {
    unsafe fn read(&self, h: HWND) -> Result<DeliveryPlan, DeliveryIssue> {
        let d = self.studio.doc();
        let index = SendDlgItemMessageW(h, FORMAT, CB_GETCURSEL, 0, 0) as usize;
        let mut mode = self
            .job
            .modes(self.studio.lang())
            .get(index)
            .ok_or(DeliveryIssue::Format)?
            .1;
        if let DeliveryMode::Webtoon { width, height, .. } = &mut mode {
            *width = value(h, WIDTH)
                .parse()
                .map_err(|_| DeliveryIssue::Dimensions)?;
            *height = value(h, HEIGHT)
                .parse()
                .map_err(|_| DeliveryIssue::Dimensions)?;
        }
        let selected = SendDlgItemMessageW(h, SELECTION, BM_GETCHECK, 0, 0) != 0;
        let pages = if selected {
            vec![d.page_index()]
        } else {
            delivery_pages(&value(h, RANGE), d.page_count())?
        };
        let mut options = DeliveryOptions::new(mode, pages);
        if selected {
            options.selection = Some(
                self.studio
                    .e
                    .selection()
                    .ok_or(DeliveryIssue::Selection)?
                    .clone(),
            );
        }
        if self.job != Job::Strip {
            let mm = |id| {
                value(h, id)
                    .replace(',', ".")
                    .parse::<f64>()
                    .map_err(|_| DeliveryIssue::Insets)
            };
            options.bleed_mm = mm(BLEED)?;
            options.margin_mm = mm(MARGIN)?;
        }
        if self.job != Job::Book {
            options.first = value(h, FIRST)
                .parse()
                .map_err(|_| DeliveryIssue::Numbering)?;
            options.digits = value(h, DIGITS)
                .parse()
                .map_err(|_| DeliveryIssue::Numbering)?;
        }
        d.plan_delivery(options)
    }
    fn summary(&self, plan: &DeliveryPlan) -> String {
        let d = self.studio.doc();
        let l = self.studio.lang();
        let profile = if plan.options().mode.cmyk() {
            d.proof_name()
        } else {
            &d.settings().profile_name
        };
        let first = plan.sheets()[0];
        let size = match plan.options().mode {
            DeliveryMode::Pdf { .. } => {
                let mm = 25.4 / d.settings().dpi as f64;
                let extra = 2. * plan.options().margin_mm;
                format!(
                    "{:.2} × {:.2} mm",
                    first.width as f64 * mm + extra,
                    first.height as f64 * mm + extra
                )
            }
            DeliveryMode::Images { .. } => format!("{} × {} px", first.width, first.height),
            DeliveryMode::Webtoon { height, .. } => format!(
                "{} × {} px    ·    {} {} px",
                first.width,
                height.min(first.height),
                l.text("末張高度", "最終分割", "Last slice"),
                (first.height - 1) % height + 1
            ),
        };
        format!(
            "{} {}    ·    {} {}    ·    {} dpi    ·    ICC  {}\r\n{}    {}",
            l.text("頁數", "ページ数", "Pages"),
            plan.sheets().len(),
            l.text("檔案數", "ファイル数", "Files"),
            plan.file_count(),
            d.settings().dpi,
            profile,
            l.text("第一個輸出頁面", "出力の先頭ページ", "First output page"),
            size
        )
    }
    unsafe fn refresh(&self, h: HWND) {
        let selected = SendDlgItemMessageW(h, SELECTION, BM_GETCHECK, 0, 0) != 0;
        for id in [ALL, CURRENT, RANGE] {
            enable(h, id, !selected);
        }
        let result = self.read(h);
        enable(h, IDOK, result.is_ok());
        let summary = match result {
            Ok(plan) => self.summary(&plan),
            Err(err) => issue(self.studio.lang(), err).to_owned(),
        };
        caption(h, SUMMARY, &summary);
    }
    unsafe fn choose(&mut self, h: HWND) {
        let l = self.studio.lang();
        let plan = match self.read(h) {
            Ok(plan) => plan,
            Err(err) => {
                msg(h, issue(l, err), MB_ICONWARNING);
                return;
            }
        };
        let ext = plan.options().mode.extension();
        let filter = format!("{}\0*.{}\0", ext.to_uppercase(), ext);
        let default = match self.job {
            Job::Book => format!("{}.{ext}", self.stem),
            Job::Images => format!("{}-{}.{ext}", self.stem, l.text("頁", "ページ", "page")),
            Job::Strip => format!("{}-{}.{ext}", self.stem, l.text("條漫", "縦長", "strip")),
        };
        let Some(base) = dialogs::pick_file(h, false, &filter, ext, &default, false) else {
            return;
        };
        let Ok(paths) = plan.output_paths(&base) else {
            return;
        };
        if let Some(conflict) = paths.iter().find(|p| p.exists()) {
            msg(
                h,
                &conflict_message(l, &conflict.display().to_string()),
                MB_ICONWARNING,
            );
            return;
        }
        let mut note = format!("{}\n\n{}", self.summary(&plan), paths[0].display());
        if paths.len() > 1 {
            note.push_str(&format!("\n…\n{}", paths[paths.len() - 1].display()));
        }
        note.push_str(l.text(
            "\n\n開始匯出？",
            "\n\n書き出しますか？",
            "\n\nStart export?",
        ));
        if msg(h, &note, MB_ICONINFORMATION | MB_OKCANCEL) == IDOK {
            self.ready = Some((plan, base));
            EndDialog(h, 1);
        }
    }
}

impl Panel for Setup<'_> {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, _: LPARAM) -> isize {
        match m {
            WM_INITDIALOG => {
                for (label, _) in self.job.modes(self.studio.lang()) {
                    SendDlgItemMessageW(h, FORMAT, CB_ADDSTRING, 0, wide(label).as_ptr() as isize);
                }
                SendDlgItemMessageW(h, FORMAT, CB_SETCURSEL, 0, 0);
                enable(h, SELECTION, self.studio.e.selection().is_some());
                self.refresh(h);
            }
            WM_CLOSE => {
                EndDialog(h, 0);
            }
            WM_COMMAND => {
                let id = w as u16 as i32;
                let notify = (w >> 16) as u32;
                match id {
                    IDCANCEL => {
                        EndDialog(h, 0);
                    }
                    IDOK => self.choose(h),
                    ALL | CURRENT => {
                        let n = (self.studio.doc().page_index() + 1).to_string();
                        caption(h, RANGE, if id == ALL { "*" } else { &n });
                        self.refresh(h);
                    }
                    SELECTION => self.refresh(h),
                    FORMAT if notify == CBN_SELCHANGE => self.refresh(h),
                    RANGE | WIDTH | HEIGHT | BLEED | MARGIN | FIRST | DIGITS
                        if notify == EN_CHANGE =>
                    {
                        self.refresh(h)
                    }
                    _ => return 0,
                }
            }
            _ => return 0,
        }
        1
    }
}

struct Progress<'a> {
    lang: Lang,
    done: &'a AtomicUsize,
    cancel: &'a AtomicBool,
    steps: usize,
    task: &'a thread::JoinHandle<io::Result<Vec<PathBuf>>>,
}
impl Panel for Progress<'_> {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, _: LPARAM) -> isize {
        let l = self.lang;
        if m == WM_CLOSE || (m == WM_COMMAND && w as u16 as i32 == IDCANCEL) {
            // Once staged outputs are being published, the worker can no
            // longer abort without exposing an incomplete batch.
            if self.done.load(Ordering::Relaxed) >= self.steps {
                return 1;
            }
            self.cancel.store(true, Ordering::Relaxed);
            enable(h, IDCANCEL, false);
            caption(
                h,
                PROGRESS,
                l.text("正在取消…", "キャンセル中…", "Cancelling…"),
            );
            return 1;
        }
        if m == WM_INITDIALOG && SetTimer(h, 1, 100, None) == 0 {
            EndDialog(h, 0);
            return 1;
        }
        if m == WM_TIMER || m == WM_INITDIALOG {
            if self.task.is_finished() {
                EndDialog(h, 1);
            } else if !self.cancel.load(Ordering::Relaxed) {
                let done = self.done.load(Ordering::Relaxed);
                let label = if done >= self.steps {
                    enable(h, IDCANCEL, false);
                    l.text("正在儲存…", "保存中…", "Saving…")
                } else {
                    l.text("正在匯出…", "書き出し中…", "Exporting…")
                };
                caption(h, PROGRESS, &format!("{label}     {done} / {}", self.steps));
            }
            return 1;
        }
        0
    }
}
impl App {
    pub(crate) unsafe fn publish(&mut self, h: HWND, id: &str) -> Result<(), String> {
        if id == "publish.comps" {
            return self.manage_comps(h);
        }
        let job = match id {
            "publish.pdf" => Job::Book,
            "publish.pages" => Job::Images,
            "publish.webtoon" => Job::Strip,
            _ => return Ok(()),
        };
        let l = self.work.lang();
        let mut setup = Setup {
            studio: &self.work,
            job,
            stem: self.stem(),
            ready: None,
        };
        let form = export_form(
            job,
            l,
            self.work.doc().page_index(),
            self.delivery_bleed_mm(),
            self.delivery_webtoon_size(),
        );
        form.show(h, self.painter(), &mut setup)?;
        let Some((plan, base)) = setup.ready else {
            return Ok(());
        };
        self.run_delivery(h, job.title(l), plan, base)
    }

    pub(super) unsafe fn run_delivery(
        &mut self, h: HWND, title: &str, plan: DeliveryPlan, base: PathBuf,
    ) -> Result<(), String> {
        let l = self.work.lang();
        let steps = plan.steps();
        let cancel = Arc::new(AtomicBool::new(false));
        let done = Arc::new(AtomicUsize::new(0));
        let (stop, count) = (cancel.clone(), done.clone());
        let task = thread::Builder::new()
            .name("publish".into())
            .spawn(move || {
                plan.publish(&base, |n, _| {
                    count.store(n, Ordering::Relaxed);
                    !stop.load(Ordering::Relaxed)
                })
            })
            .map_err(|e| e.to_string())?;
        let mut form = Form::new(title, 234, 49);
        form.label(PROGRESS, [12, 16, 144, 21], "");
        form.button(
            IDCANCEL,
            [159, 14, 65, 19],
            l.text("取消", "キャンセル", "Cancel"),
        );
        let mut progress = Progress {
            lang: l,
            done: &done,
            cancel: &cancel,
            steps,
            task: &task,
        };
        let shown = form.show(h, self.painter(), &mut progress);
        if shown.is_err() {
            cancel.store(true, Ordering::Relaxed);
        }
        let result = task.join().map_err(|_| {
            l.text("無法完成匯出", "書き出し失敗", "Export failed")
                .to_owned()
        })?;
        shown?;
        match result {
            Ok(paths) => {
                self.status = format!(
                    "{}  {}    ·    {}",
                    l.text("已匯出", "書き出し完了", "Exported"),
                    paths.len(),
                    paths[0].display()
                );
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {
                self.status = l
                    .text(
                        "已取消匯出",
                        "書き出しをキャンセルしました",
                        "Export cancelled",
                    )
                    .into();
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                return Err(conflict_message(l, &e.to_string()));
            }
            Err(e) => {
                return Err(format!(
                    "{}\n{}",
                    l.text(
                        "請檢查檔案位置及可用容量。",
                        "保存先と空き容量を確認してください。",
                        "Check the destination and available disk space."
                    ),
                    e
                ));
            }
        }
        Ok(())
    }
}

#[test]
fn hidden_delivery_forms_validate_preview_and_selection_in_all_languages() {
    for l in [Lang::Zh, Lang::Ja, Lang::En] {
        let mut studio = Studio::new(Engine::new(800, 12800, 1).unwrap());
        studio.prefs.lang = l;
        assert!(studio.e.add_page(false));
        assert!(
            studio
                .e
                .select_rect([0, 0, 400, 400], false, Combine::Replace)
        );
        for job in [Job::Book, Job::Images, Job::Strip] {
            let mut setup = Setup {
                studio: &studio,
                job,
                stem: "test".into(),
                ready: None,
            };
            unsafe {
                test_form(
                    export_form(job, l, 1, 0.0, (800, 1280)),
                    &mut setup,
                    l != Lang::En,
                    |h, ctx| {
                        assert_ne!(IsWindowEnabled(GetDlgItem(h, IDOK)), 0);
                        assert!(value(h, SUMMARY).contains("300 dpi"));
                        let read = || ctx.panel.borrow().read(h).unwrap();
                        assert_eq!(
                            read().file_count(),
                            match job {
                                Job::Book => 1,
                                Job::Images => 2,
                                Job::Strip => 10,
                            }
                        );
                        caption(h, RANGE, "1,1");
                        assert_eq!(IsWindowEnabled(GetDlgItem(h, IDOK)), 0);
                        SendDlgItemMessageW(h, CURRENT, BM_CLICK, 0, 0);
                        assert_eq!(read().sheets()[0].index, 1);
                        SendDlgItemMessageW(h, SELECTION, BM_CLICK, 0, 0);
                        assert!(read().options().selection.is_some());
                        assert_eq!(IsWindowEnabled(GetDlgItem(h, RANGE)), 0);
                        assert_eq!(read().file_count(), 1);
                        if job == Job::Strip {
                            caption(h, HEIGHT, "0");
                            assert_eq!(IsWindowEnabled(GetDlgItem(h, IDOK)), 0);
                            caption(h, HEIGHT, "300");
                            assert_eq!(read().file_count(), 3);
                        }
                        if job == Job::Book {
                            SendDlgItemMessageW(h, FORMAT, CB_SETCURSEL, 1, 0);
                            assert!(read().options().mode.cmyk());
                        }
                    },
                );
            }
        }
    }
}
