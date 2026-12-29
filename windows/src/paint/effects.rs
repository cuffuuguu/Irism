//! Modal raster filter controls. A cancellable worker produces both the
//! immutable edit and its composited preview. Only the UI thread touches GDI.
use super::*;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

const EDIT: i32 = 100;
const BAR_ID: i32 = 120;
const CHECK: i32 = 140;
const RESET: i32 = 141;
const NOTE: i32 = 142;

struct PreviewFrame {
    edit: Option<FilterResult>,
    pixels: Vec<u8>,
}

struct Worker {
    cancelled: Arc<AtomicBool>,
    handle: thread::JoinHandle<Result<PreviewFrame, String>>,
}

impl Worker {
    fn start(job: FilterJob, studio: &Studio, display: bool) -> Result<Self, String> {
        let cancelled = Arc::new(AtomicBool::new(false));
        let stop = cancelled.clone();
        let (mode, helpers, checkers) = (
            studio.preview,
            studio.helpers,
            studio.checkers || job.preview_transparency(),
        );
        let handle = thread::Builder::new()
            .name("irism-filter".into())
            .spawn(move || {
                let edit = job.run_cancellable(&stop);
                let mut pixels = Vec::new();
                if display
                    && !stop.load(Ordering::Relaxed)
                    && let Some(output) = &edit
                {
                    let mut view = Studio::new(output.preview());
                    view.preview = mode;
                    view.helpers = helpers;
                    view.checkers = checkers;
                    let len = view.doc().width() * view.doc().height() * 4;
                    pixels.try_reserve_exact(len).map_err(|e| e.to_string())?;
                    pixels.resize(len, 0);
                    view.render(&mut pixels, true).map_err(|e| e.to_string())?;
                }
                Ok(PreviewFrame { edit, pixels })
            })
            .map_err(|e| e.to_string())?;
        Ok(Self { cancelled, handle })
    }
}

struct Session<'a> {
    owner: HWND,
    app: &'a mut App,
    spec: FilterPanel,
    frame: Option<PreviewFrame>,
    worker: Option<Worker>,
    input: Option<String>,
    last_change: Instant,
    accept: bool,
    preview: bool,
    error: Option<String>,
}

impl Session<'_> {
    unsafe fn note(&self, h: HWND, text: &str) {
        SetDlgItemTextW(h, NOTE, wide(text).as_ptr());
    }

    unsafe fn refresh(&mut self) {
        // The owner is disabled by the dialog manager. Repaint only its
        // viewport without dispatching a nested owner message or changing
        // the live engine or its dirty set.
        if self.owner.is_null() {
            return;
        }
        let dc = GetDC(self.owner);
        if dc.is_null() {
            return;
        }
        let saved = SaveDC(dc);
        let a = &mut self.app;
        let display = self
            .frame
            .as_mut()
            .filter(|f| self.preview && !f.pixels.is_empty());
        let mut pixels = display
            .filter(|f| f.pixels.len() == a.screen.len())
            .map(|f| &mut f.pixels);
        if let Some(buf) = &mut pixels {
            std::mem::swap(&mut a.screen, buf)
        }
        SetMapMode(dc, MM_ANISOTROPIC);
        SetWindowExtEx(dc, 96, 96, null_mut());
        SetViewportExtEx(dc, a.dpi, a.dpi, null_mut());
        SetBkMode(dc, TRANSPARENT as i32);
        IntersectClipRect(dc, a.left(), a.top(), a.right(), a.bottom());
        let (x, y, w, h) = a.frame();
        let d = a.work.doc();
        if a.work.angle == 0. && !a.work.mirror_x {
            dib(
                dc,
                rect(x, y, w, h),
                d.width() as i32,
                d.height() as i32,
                a.screen.as_ptr().cast(),
                w < d.width() as i32,
            )
        } else {
            draw_rotated(a, dc)
        }
        overlay(a, dc);
        if let Some(buf) = pixels {
            std::mem::swap(&mut a.screen, buf)
        }
        RestoreDC(dc, saved);
        ReleaseDC(self.owner, dc);
    }

    unsafe fn changed(&mut self, h: HWND) {
        self.accept = false;
        self.last_change = Instant::now();
        self.frame = None;
        self.input = None;
        if let Some(w) = &self.worker {
            w.cancelled.store(true, Ordering::Relaxed)
        }
        let lang = self.app.work.lang();
        EnableWindow(GetDlgItem(h, IDOK), 0);
        let mut values = vec![];
        for (i, c) in self.spec.controls.iter().enumerate() {
            let mut buf = [0u16; 16];
            let n = GetDlgItemTextW(h, EDIT + i as i32, buf.as_mut_ptr(), 16);
            let v = String::from_utf16_lossy(&buf[..n as usize])
                .trim()
                .parse::<i32>()
                .ok();
            let Some(v) = v.filter(|v| (c.min..=c.max).contains(v)) else {
                self.note(h, &format!("{}  {} – {}", c.label, c.min, c.max));
                return;
            };
            SendDlgItemMessageW(h, BAR_ID + i as i32, SBM_SETPOS, (v - c.min) as usize, 1);
            values.push(v.to_string());
        }
        self.input = Some(values.join(" "));
        EnableWindow(GetDlgItem(h, IDOK), 1);
        self.note(
            h,
            if self.preview {
                lang.text("正在計算預覽…", "プレビューを計算中…", "Rendering preview…")
            } else {
                lang.text("原圖", "元画像", "Original")
            },
        );
    }

    unsafe fn scroll(&mut self, h: HWND, w: WPARAM, control: HWND) {
        let index = GetDlgCtrlID(control) - BAR_ID;
        let Some(c) = self.spec.controls.get(index as usize) else {
            return;
        };
        let max = c.max - c.min;
        let old = SendMessageW(control, SBM_GETPOS, 0, 0) as i32;
        let page = (max / 10).max(1);
        let pos = match w as u16 as i32 {
            SB_LINELEFT => old - 1,
            SB_LINERIGHT => old + 1,
            SB_PAGELEFT => old - page,
            SB_PAGERIGHT => old + page,
            SB_LEFT => 0,
            SB_RIGHT => max,
            SB_THUMBTRACK | SB_THUMBPOSITION => ((w >> 16) & 0xffff) as i32,
            _ => return,
        }
        .clamp(0, max);
        SetDlgItemTextW(h, EDIT + index, wide(&(c.min + pos).to_string()).as_ptr());
        self.changed(h);
    }

    unsafe fn tick(&mut self, h: HWND) -> Result<(), String> {
        let l = self.app.work.lang();
        if let Some(worker) = &self.worker {
            if !worker.handle.is_finished() {
                return Ok(());
            }
            let w = self.worker.take().unwrap();
            if !w.cancelled.load(Ordering::Relaxed) {
                let result = w.handle.join().map_err(|_| {
                    l.text(
                        "無法完成濾鏡。",
                        "フィルターを適用できません。",
                        "Filter failed.",
                    )
                    .to_owned()
                })??;
                self.frame = Some(result);
                self.refresh();
                self.show_status(h);
            }
        }
        if self.frame.is_some() {
            if self.accept {
                EndDialog(h, 1);
            }
            return Ok(());
        }
        if let Some(input) = &self.input
            && (self.accept || self.preview && self.last_change.elapsed().as_millis() >= 110)
            && let Some(job) = self.app.work.filter_job(self.spec.id, input)?
        {
            self.worker = Some(Worker::start(job, &self.app.work, !self.accept)?);
        }
        Ok(())
    }

    unsafe fn show_status(&self, h: HWND) {
        let l = self.app.work.lang();
        let label = if !self.preview {
            l.text("原圖", "元画像", "Original")
        } else if self.frame.as_ref().is_some_and(|v| v.edit.is_some()) {
            if self.spec.id == "fx.white_alpha" && self.app.work.preview != Preview::Proof {
                l.text(
                    "預覽效果・透明格線",
                    "適用後・透明部分を市松模様で表示",
                    "Preview · transparency grid",
                )
            } else {
                l.text("預覽效果", "適用後", "Preview")
            }
        } else if self.frame.is_some() {
            l.text("沒有變更", "変更なし", "No change")
        } else {
            l.text("正在計算預覽…", "プレビューを計算中…", "Rendering preview…")
        };
        self.note(h, label);
    }

    unsafe fn reset(&mut self, h: HWND) {
        for (i, c) in self.spec.controls.iter().enumerate() {
            SendDlgItemMessageW(
                h,
                EDIT + i as i32,
                windows_sys::Win32::UI::Controls::EM_LIMITTEXT,
                8,
                0,
            );
            SendDlgItemMessageW(
                h,
                BAR_ID + i as i32,
                SBM_SETRANGE,
                0,
                (c.max - c.min) as isize,
            );
            SetDlgItemTextW(h, EDIT + i as i32, wide(&c.initial.to_string()).as_ptr());
        }
        self.changed(h);
    }
}

unsafe extern "system" fn filter_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> isize {
    if msg == WM_INITDIALOG {
        SetWindowLongPtrW(h, GWLP_USERDATA, l);
    }
    let ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *const RefCell<Session<'_>>;
    // DialogBoxIndirectParamW is synchronous. Nested control notifications
    // from SetDlgItemTextW must not reborrow the same session mutably.
    if ptr.is_null() {
        return 0;
    }
    let Ok(mut s) = (*ptr).try_borrow_mut() else {
        return 0;
    };
    match msg {
        WM_INITDIALOG => {
            apply_frame_theme(h, s.app.painter());
            let mut window = RECT::default();
            let mut owner = RECT::default();
            GetWindowRect(h, &mut window);
            GetWindowRect(s.owner, &mut owner);
            let width = window.right - window.left;
            let height = window.bottom - window.top;
            let mut left = (owner.right - width - 20).max(owner.left + 8);
            let mut top = owner.top + 72;
            let mut monitor = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(
                MonitorFromWindow(s.owner, MONITOR_DEFAULTTONEAREST),
                &mut monitor,
            ) != 0
            {
                let r = monitor.rcWork;
                left = left.min(r.right - width).max(r.left);
                top = top.min(r.bottom - height).max(r.top);
            }
            SetWindowPos(
                h,
                null_mut(),
                left,
                top,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
            SendDlgItemMessageW(h, CHECK, BM_SETCHECK, 1, 0);
            s.reset(h);
            if SetTimer(h, 1, 40, None) == 0 {
                s.error = Some(std::io::Error::last_os_error().to_string());
                EndDialog(h, 0);
            }
        }
        WM_CTLCOLORDLG | WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT if s.app.painter() => {
            let dc = w as HDC;
            let background = if msg == WM_CTLCOLOREDIT {
                0x27282b
            } else {
                0x424346
            };
            SetTextColor(dc, cr(0xe9eaed));
            SetBkColor(dc, cr(background));
            SetDCBrushColor(dc, cr(background));
            return GetStockObject(DC_BRUSH) as isize;
        }
        WM_HSCROLL if l != 0 => s.scroll(h, w, l as HWND),
        WM_COMMAND => match w as u16 as i32 {
            IDCANCEL => {
                EndDialog(h, 0);
            }
            IDOK if s.input.is_some() => {
                s.accept = true;
                if s.frame.is_some() {
                    EndDialog(h, 1);
                } else {
                    s.note(
                        h,
                        s.app.work.lang().text("正在套用…", "適用中…", "Applying…"),
                    );
                }
            }
            RESET => s.reset(h),
            CHECK => {
                s.preview = SendDlgItemMessageW(h, CHECK, BM_GETCHECK, 0, 0) != 0;
                s.refresh();
                if s.input.is_some() {
                    s.show_status(h);
                }
            }
            id if (EDIT..EDIT + 4).contains(&id) && (w >> 16) as u32 == EN_CHANGE => s.changed(h),
            _ => return 0,
        },
        WM_TIMER if w == 1 => {
            if let Err(e) = s.tick(h) {
                s.error = Some(e);
                EndDialog(h, 0);
            }
        }
        WM_CLOSE => {
            EndDialog(h, 0);
        }
        _ => return 0,
    }
    1
}

fn template(spec: &FilterPanel, l: Lang) -> Vec<u32> {
    let style = WS_POPUP | WS_CAPTION | WS_SYSMENU | DS_SETFONT as u32 | DS_MODALFRAME as u32;
    let rows = spec.controls.len() as u16;
    let y = 9 + rows * 24;
    let mut data = vec![
        style as u16,
        (style >> 16) as u16,
        0,
        0,
        rows * 3 + 5,
        0,
        0,
        253,
        y + 49,
        0,
        0,
    ];
    data.extend(wide(spec.title));
    data.push(9);
    data.extend(wide("Microsoft JhengHei UI"));
    let mut add = |class: u16, id: i32, style: u32, rect: [u16; 4], text: &str| {
        if !data.len().is_multiple_of(2) {
            data.push(0)
        }
        let bits = style | WS_CHILD | WS_VISIBLE;
        data.extend([bits as u16, (bits >> 16) as u16, 0, 0]);
        data.extend(rect);
        data.extend([id as u16, 0xffff, class]);
        data.extend(wide(text));
        data.push(0);
    };
    for (i, c) in spec.controls.iter().enumerate() {
        let top = 9 + i as u16 * 24;
        add(0x82, 200 + i as i32, 0, [9, top + 2, 88, 14], c.label);
        add(
            0x84,
            BAR_ID + i as i32,
            WS_TABSTOP,
            [98, top + 2, 101, 11],
            "",
        );
        add(
            0x81,
            EDIT + i as i32,
            WS_TABSTOP | WS_BORDER | ES_RIGHT as u32,
            [205, top, 39, 16],
            "",
        );
    }
    add(0x82, NOTE, 0, [9, y, 235, 13], "");
    add(
        0x80,
        CHECK,
        WS_TABSTOP | BS_AUTOCHECKBOX as u32 | BS_PUSHLIKE as u32,
        [9, y + 20, 60, 19],
        l.text("預覽", "プレビュー", "Preview"),
    );
    add(
        0x80,
        RESET,
        WS_TABSTOP,
        [74, y + 20, 49, 19],
        l.text("重設", "リセット", "Reset"),
    );
    add(
        0x80,
        IDOK,
        WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
        [137, y + 20, 49, 19],
        l.text("確定", "OK", "OK"),
    );
    add(
        0x80,
        IDCANCEL,
        WS_TABSTOP,
        [191, y + 20, 53, 19],
        l.text("取消", "キャンセル", "Cancel"),
    );
    // Both the template and every DLGITEMTEMPLATE start on DWORD boundaries.
    data.chunks(2)
        .map(|v| u32::from(v[0]) | (u32::from(v.get(1).copied().unwrap_or(0)) << 16))
        .collect()
}

impl App {
    pub(crate) unsafe fn filter_dialog(&mut self, h: HWND, id: &str) -> Result<(), String> {
        let lang = self.work.lang();
        let Some(spec) = FilterPanel::lookup(id, lang) else {
            return Ok(());
        };
        if self.work.filter_job(id, "")?.is_none() {
            return Err(lang
                .text(
                    "請選擇含有繪圖內容、可編輯的點陣圖層。",
                    "描画のある編集可能なラスターレイヤーを選択してください。",
                    "Choose an editable raster layer with painted pixels.",
                )
                .to_owned());
        }
        self.work
            .render(&mut self.screen, true)
            .map_err(|e| e.to_string())?;
        let data = template(&spec, lang);
        let session = RefCell::new(Session {
            owner: h,
            app: self,
            spec,
            worker: None,
            frame: None,
            input: None,
            last_change: Instant::now(),
            accept: false,
            preview: true,
            error: None,
        });
        let answer = DialogBoxIndirectParamW(
            GetModuleHandleW(null_mut()),
            data.as_ptr().cast(),
            h,
            Some(filter_proc),
            (&raw const session) as isize,
        );
        let s = session.into_inner();
        if let Some(w) = s.worker {
            w.cancelled.store(true, Ordering::Relaxed);
        }
        if answer < 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        if let Some(error) = s.error {
            return Err(error);
        }
        if answer == 1
            && let Some(out) = s.frame.and_then(|frame| frame.edit)
            && !out.commit(&mut self.work.e)
        {
            return Err(lang
                .text(
                    "圖層或選區已變更，請再試一次。",
                    "レイヤーか選択範囲が変更されました。やり直してください。",
                    "The layer or selection changed. Please try again.",
                )
                .to_owned());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_preview_keeps_display_mode_and_history_separate() {
        let mut s = Studio::new(Engine::new(137, 93, 1).unwrap());
        s.e.fill([188, 160, 204, 135]);
        s.checkers = true;
        s.preview = Preview::Greyscale;
        let ver = s.doc().version();
        let job = s.filter_job("fx.grain", "").unwrap().unwrap();
        let w = Worker::start(job, &s, true).unwrap();
        let frame = w.handle.join().unwrap().unwrap();
        assert_eq!(s.doc().version(), ver);
        assert!(frame.edit.unwrap().commit(&mut s.e));
        let mut pixels = vec![0; 137 * 93 * 4];
        s.render(&mut pixels, true).unwrap();
        assert!(pixels == frame.pixels);
    }

    #[test]
    fn filter_controls_work_in_an_unshown_native_dialog() {
        let mut app =
            App::init(std::env::temp_dir().join(format!("irism-effects-{}", blank().doc().id())));
        app.work.install(Engine::new(66, 65, 1).unwrap());
        app.work.e.fill([191, 110, 17, 220]);
        app.screen = vec![0; 66 * 65 * 4];
        for lang in [Lang::Zh, Lang::Ja, Lang::En] {
            app.work.prefs.lang = lang;
            let spec = FilterPanel::lookup("fx.wave", lang).unwrap();
            let data = template(&spec, lang);
            let session = RefCell::new(Session {
                owner: null_mut(),
                app: &mut app,
                spec,
                frame: None,
                worker: None,
                input: None,
                last_change: Instant::now(),
                accept: false,
                preview: true,
                error: None,
            });
            unsafe {
                let h = CreateDialogIndirectParamW(
                    GetModuleHandleW(null_mut()),
                    data.as_ptr().cast(),
                    null_mut(),
                    Some(filter_proc),
                    (&raw const session) as isize,
                );
                assert!(!h.is_null(), "{}", std::io::Error::last_os_error());
                assert_eq!(IsWindowVisible(h), 0);
                assert_eq!(session.borrow().input.as_deref(), Some("8 96 0 100"));
                let angle = GetDlgItem(h, BAR_ID + 2);
                SendMessageW(
                    h,
                    WM_HSCROLL,
                    SB_THUMBTRACK as usize | (135 << 16),
                    angle as isize,
                );
                assert_eq!(session.borrow().input.as_deref(), Some("8 96 -45 100"));
                SetDlgItemTextW(h, EDIT, wide("0").as_ptr());
                assert!(session.borrow().input.is_none());
                assert_eq!(IsWindowEnabled(GetDlgItem(h, IDOK)), 0);
                SendMessageW(h, WM_COMMAND, RESET as usize, 0);
                assert_eq!(session.borrow().input.as_deref(), Some("8 96 0 100"));
                assert_ne!(IsWindowEnabled(GetDlgItem(h, IDOK)), 0);
                SendDlgItemMessageW(h, CHECK, BM_CLICK, 0, 0);
                assert!(!session.borrow().preview);
                DestroyWindow(h);
            }
        }
    }
}
