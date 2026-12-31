//! A scratch pad with no document handle. Coordinates stay in physical pixels
//! until the per-monitor correction has been applied.
use super::*;
use paint::{fill, label, line};
use publishing::{Form, Panel, caption};
mod intro;
pub(crate) mod intro_style;
mod model;
mod packet;
mod replay;
use self::replay::{LOAD, PLAY, RECORD, SAVE, STOP, TIMER, Tape};
use irism_core::pen_input::{PenEvent, PenPhase, PenSource};
pub(super) use model::Profile;
const AUTO: i32 = 201;
const LINEAR: i32 = 202;
const ALIGN: i32 = 203;
const CLEAR: i32 = 204;
const BUTTONS: i32 = 205;
const MODE: i32 = 206;
const RESET: i32 = 207;
const STATUS: i32 = 208;
const METER: i32 = 209;
const INFO: i32 = 210;
const ISSUE: i32 = 216;

unsafe fn monitor(p: POINT) -> [i32; 4] {
    let mut info = MONITORINFO::default();
    info.cbSize = size_of::<MONITORINFO>() as u32;
    let mon = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
    if !mon.is_null() && GetMonitorInfoW(mon, &mut info) != 0 {
        let r = info.rcMonitor;
        [r.left, r.top, r.right, r.bottom]
    } else {
        [0; 4]
    }
}
#[derive(Clone, Copy)]
struct Dot {
    p: POINT,
    force: f32,
    start: bool,
    eraser: bool,
}
struct Pad {
    first_page: bool,
    expanded: bool,
    selected: Option<usize>,
    finished_tip: bool,
    peak: f32,
    lang: Lang,
    profile: Profile,
    bindings: pen_keys::Bindings,
    shortcut_prefs: Preferences,
    gamma: f32,
    trace: pen_keys::State,
    mode: Mode,
    tablet: Option<tablet::Tablet>,
    active: Option<Source>,
    pointer: Option<u32>,
    pressure_source: Option<Source>,
    raw: Vec<f32>,
    dots: Vec<Dot>,
    alignment: Option<Vec<(i32, i32)>>,
    screen: Option<([i32; 4], Source)>,
    moving: Option<usize>,
    tape: Tape,
    wintab_down: bool,
    streams: pen::Streams,
    live:brush_studio::input_report::Live,
}
unsafe fn region(h: HWND, graph: bool) -> RECT {
    let mut r = if graph {
        rect(295, 37, 128, 93)
    } else {
        rect(10, 37, 274, 172)
    };
    MapDialogRect(h, &mut r);
    r
}
fn target(r: RECT, i: usize) -> POINT {
    let x = (r.right - r.left) / 9;
    let y = (r.bottom - r.top) / 7;
    POINT {
        x: if i == 1 || i == 2 {
            r.right - x
        } else {
            r.left + x
        },
        y: if i >= 2 { r.bottom - y } else { r.top + y },
    }
}
impl Pad {
    fn new(a: &App) -> Self {
        Self::from_settings(&a.work.prefs,&a.spaces.pen,a.spaces.calibration,a.input_mode)
    }
    fn from_settings(prefs:&Preferences,bindings:&pen_keys::Bindings,profile:Profile,mode:Mode) -> Self {
        Self {
            first_page: false,
            expanded: true,
            selected: None,
            finished_tip: false,
            peak: 0.,
            lang: prefs.lang,
            profile,
            bindings: bindings.clone(),
            shortcut_prefs: prefs.clone(),
            gamma: prefs.gamma,
            trace: Default::default(),
            mode,
            tablet: None,
            active: None,
            pointer: None,
            pressure_source: None,
            raw: vec![],
            dots: vec![],
            alignment: None,
            screen: None,
            moving: None,
            tape: Default::default(),
            wintab_down: false,
            streams: Default::default(),
            live:Default::default(),
        }
    }
    unsafe fn area(&self, h: HWND) -> RECT {
        if self.first_page {
            intro_style::area(h, [16, 42, 260, 176])
        } else {
            region(h, false)
        }
    }
    unsafe fn graph(&self, h: HWND) -> RECT {
        if self.first_page {
            intro_style::area(h, [293, 61, 118, 89])
        } else {
            region(h, true)
        }
    }
    fn form(&self, first: bool) -> Form {
        let l = self.lang;
        let mut f = Form::new(
            l.text("試筆與校正", "試し描きと筆圧調整", "Test and calibrate pen"),
            434,
            308,
        );
        f.label(231, [10, 7, 412, 26], migration::tr(l, [
            "由輕到重再放輕，畫幾筆後按「自動設定」。可試筆尾橡皮擦和側鍵。試筆不影響畫稿。",
            "由轻到重再放轻，画几笔后点“自动设置”。可试用笔尾橡皮擦和侧键。试笔不影响画稿。",
            "筆圧に強弱をつけて数本描き、［自動調整］を押してください。\r\nペンのテールスイッチやサイドボタンも試せます。試し描きは作品に残りません。",
            "Draw a few light–heavy–light strokes, then choose Auto. Test the eraser and side buttons here without affecting your work.",
            "약하게, 강하게, 다시 약하게 몇 획을 그린 뒤 ‘자동 설정’을 누르세요. 지우개와 측면 버튼도 시험할 수 있습니다. 작품에는 영향이 없습니다.",
        ]));
        f.label(METER, [10, 214, 274, 16], "");
        f.label(STATUS, [10, 257, 414, 19], "");
        f.label(
            INFO,
            [295, 134, 128, 14],
            l.text(
                "橫軸輸入　縱軸輸出",
                "横軸は入力、縦軸は出力",
                "Input → Response",
            ),
        );
        f.button(
            AUTO,
            [295, 151, 62, 20],
            migration::tr(l, ["自動設定", "自动设置", "自動調整", "Auto", "자동 설정"]),
        );
        f.button(
            LINEAR,
            [361, 151, 62, 20],
            l.text("標準曲線", "直線に戻す", "Linear"),
        );
        f.button(
            ALIGN,
            [295, 175, 128, 20],
            l.text("四角對位", "ペン先の位置を補正", "Align four points"),
        );
        f.button(
            BUTTONS,
            [295, 199, 128, 20],
            l.text("筆鍵與畫布操作…", "ペンボタンの設定…", "Pen buttons…"),
        );
        // Keep initial keyboard focus on Auto, never on recording.
        replay::controls(&mut f, l);
        f.button(MODE, [10, 280, 83, 20], "");
        f.button(
            CLEAR,
            [97, 280, 50, 20],
            l.text("清空試筆", "クリア", "Clear"),
        );
        f.button(
            RESET,
            [151, 280, 55, 20],
            l.text("重設校正", "リセット", "Reset"),
        );
        f.button(ISSUE,[210,280,75,20],migration::tr(l,["相容性回報…","兼容性反馈…","不具合の報告…","Issue report…","호환성 보고…"]));
        f.button(
            IDCANCEL,
            [289, 280, 64, 20],
            if first {
                l.text("稍後再說", "あとで設定", "Later")
            } else {
                l.text("取消", "キャンセル", "Cancel")
            },
        );
        f.button(IDOK, [357, 280, 66, 20], l.text("套用", "適用", "Apply"));
        f
    }
    unsafe fn clear(&mut self, h: HWND) {
        self.live=Default::default();
        self.active = None;
        self.pointer = None;
        self.raw.clear();
        self.dots.clear();
        self.pressure_source = None;
        self.streams = Default::default();
        self.alignment = None;
        self.screen = None;
        self.moving = None;
        self.finished_tip = false;
        self.peak = 0.;
        if self.first_page {
            InvalidateRect(h, null_mut(), 0);
            return;
        }
        caption(
            h,
            METER,
            self.lang
                .text("等待落筆", "入力待ち", "Waiting for a stroke"),
        );
        self.tape.buttons(h);
        self.tape.status(h, self.lang);
        InvalidateRect(h, null_mut(), 0);
    }
    unsafe fn input_mode(&mut self, h: HWND) {
        self.tablet = None;
        self.wintab_down = false;
        if self.mode != Mode::Ink {
            self.tablet = tablet::Tablet::new(h).filter(|t| t.active(true));
        }
        self.clear(h);
        if self.first_page {
            return;
        }
        caption(h, MODE, self.mode.label_for(self.tablet.is_some(), self.lang));
        if self.mode == Mode::WinTab && self.tablet.is_none() {
            caption(
                h,
                STATUS,
                self.lang.text(
                    "WinTab 無法啟動，請改選 Ink 或自動。",
                    "WinTab を使用できません。入力方式を Windows Ink または自動に切り替えてください。",
                    "WinTab unavailable. Select Ink or Auto.",
                ),
            );
        }
    }
    fn response(&self, p: f32) -> f32 {
        Self::response_for(&self.profile, self.gamma, p)
    }
    fn response_for(profile: &Profile, gamma: f32, p: f32) -> f32 {
        let gamma = if gamma.is_finite() && gamma > 0. { gamma } else { 1. };
        profile.pressure(p).powf(gamma).clamp(0., 1.)
    }
    unsafe fn note(&mut self, h: HWND, text: String) {
        if !self.first_page && !self.tape.busy() {
            caption(h, STATUS, &text);
            self.trace.note(text);
        }
    }
    // Preserve gaps in the recording. During preview hold the previous
    // measured force rather than drawing a sudden full-width blot.
    fn preview_force(&self, event: PenEvent) -> f32 {
        event
            .pressure
            .or_else(|| {
                if event.phase == PenPhase::Move {
                    self.dots.last().map(|d| d.force)
                } else {
                    None
                }
            })
            .unwrap_or(1.)
            .clamp(0., 1.)
    }
    unsafe fn accept(
        &mut self,
        h: HWND,
        source: Source,
        pt: POINT,
        p: f32,
        eraser: bool,
        begin: bool,
    ) {
        self.contact(
            h,
            source,
            pt,
            PenEvent {
                source: match source {
                    Source::Ink | Source::InkUnreported => PenSource::Ink,
                    Source::WinTab => PenSource::WinTab,
                    _ => PenSource::Mouse,
                },
                ms: GetMessageTime() as u32,
                phase: if begin {
                    PenPhase::Down
                } else {
                    PenPhase::Move
                },
                eraser,
                pressure: source.pressure_capable().then_some(p),
                ..Default::default()
            },
        );
    }
    unsafe fn contact(&mut self, h: HWND, source: Source, mut pt: POINT, mut event: PenEvent) {
        let begin = event.phase == PenPhase::Down;
        let eraser = event.eraser;
        let p = self.preview_force(event);
        if self.tape.playing()
            || self.active.is_some_and(|owner| owner != source)
            || self.moving.is_some()
        {
            return;
        }
        let area = self.area(h);
        let direct = matches!(source, Source::Ink | Source::WinTab);
        let mut desktop = pt;
        ClientToScreen(h, &mut desktop);
        let screen = monitor(desktop);
        // Both the uncorrected and corrected locations must be in the pad.
        if self.tape.recording() && !hit(area, pt.x, pt.y) {
            if self.active == Some(source) {
                self.lift(h, PenPhase::Cancel, event.ms);
            }
            return;
        }
        if self.alignment.is_none() && direct {
            pt = self.profile.corrected(pt, source, screen);
        }
        if !hit(area, pt.x, pt.y) {
            if self.active == Some(source) {
                self.lift(h, PenPhase::Cancel, event.ms);
            }
            return;
        }
        if self.active.is_none() && !begin {
            return;
        }
        let start = self.active.is_none();
        self.active = Some(source);
        let l = self.lang;
        if let Some(list) = self.alignment.as_mut() {
            if !start {
                return;
            }
            if !direct || eraser || screen == [0; 4] {
                self.note(
                    h,
                    l.text(
                        "請用感壓筆的筆尖點十字。",
                        "ペン先で赤い十字をタップしてください。",
                        "Tap the cross with the pen tip.",
                    )
                    .into(),
                );
                return;
            }
            if self.screen != Some((screen, source)) {
                list.clear();
                self.screen = Some((screen, source));
            }
            let goal = target(area, list.len());
            list.push((goal.x - pt.x, goal.y - pt.y));
            if list.len() == 4 {
                let v = self.profile.align(screen, source, list);
                self.alignment = None;
                if let Some((x, y)) = v {
                    self.note(
                        h,
                        format!(
                            "{}  X {x:+}   Y {y:+} px",
                            l.text("對位預覽", "位置補正", "Alignment preview")
                        ),
                    );
                } else {
                    self.note(
                        h,
                        l.text(
                            "四點偏移不一致，保留原設定。請檢查驅動的螢幕映射。",
                            "位置のずれが一定でないため、設定を変更しませんでした。タブレットのマッピングを確認してください。",
                            "Inconsistent offsets. Check display mapping. Previous settings kept.",
                        )
                        .into(),
                    );
                }
            }
        } else {
            self.live.observe(event,start);
            if self.tape.recording() {
                event.x = (pt.x - area.left) as f32;
                event.y = (pt.y - area.top) as f32;
                event.phase = if start {
                    PenPhase::Down
                } else {
                    PenPhase::Move
                };
                self.push_contact(h, event);
            }
            if start {
                self.peak = 0.;
            }
            if direct && !eraser && p > 0. {
                self.peak = self.peak.max(p);
                if self.pressure_source != Some(source) {
                    self.pressure_source = Some(source);
                    self.raw.clear();
                }
                if self.first_page && self.raw.len() == 8192 {
                    self.raw.drain(..4096);
                }
                if self.raw.len() < 8192 {
                    self.raw.push(p);
                }
            }
            // Keep drawing during long practice sessions. The dropped prefix
            // exceeds a full Ink history batch, so the preview detects a reset.
            if self.first_page && self.dots.len() == 12000 {
                let keep = self.dots[6000..].iter().position(|d| d.start).unwrap_or(0);
                self.dots.drain(..6000 + keep);
                self.dots[0].start = true;
            }
            if self.dots.len() < 12000 {
                self.dots.push(Dot {
                    p: pt,
                    force: p,
                    start,
                    eraser,
                });
            }
            if self.first_page {
                InvalidateRect(h, &area, 0);
                return;
            }
            let id = pen_keys::tip_name(l, eraser);
            let info = if direct {
                format!(
                    "{} · {id}    {:.0}%  →  {:.0}%    ·   {} {}",
                    source.name_for(l),
                    p * 100.,
                    self.response(p) * 100.,
                    self.raw.len(), if l == Lang::Ja { "点" } else { "pts" }
                )
            } else {
                l.text(
                    "沒有筆壓資料，請檢查輸入模式或驅動。",
                    "筆圧を検出できません。入力方式やドライバーを確認してください。",
                    "No pressure data. Check the input mode or driver.",
                )
                .to_owned()
            };
            caption(h, METER, &info);
        }
        InvalidateRect(h, &area, 0);
    }
    fn set_curve(&mut self, knots: Option<[f32; 3]>) {
        self.profile.set_curve(knots);
        self.gamma = 1.;
        self.selected = None;
        self.moving = None;
    }
    fn knot(&self, r: RECT, [x, _]: [f32; 2]) -> (i32, i32) {
        (
            r.left + ((r.right - r.left) as f32 * x).round() as i32,
            r.bottom - ((r.bottom - r.top) as f32 * self.response(x)).round() as i32,
        )
    }
    fn nearest(&self, r: RECT, pt: POINT) -> Option<usize> {
        let radius = ((r.right - r.left) / 24).max(7) as i64;
        self.profile.points().enumerate().filter_map(|(i, point)| {
            let (x, y) = self.knot(r, point);
            let d = i64::from(pt.x - x).pow(2) + i64::from(pt.y - y).pow(2);
            (d <= radius * radius).then_some((d, i))
        }).min().map(|(_, i)| i)
    }
    fn graph_value(&self, r: RECT, pt: POINT) -> [f32; 2] {
        let x = (pt.x - r.left) as f32 / (r.right - r.left).max(1) as f32;
        let y = (r.bottom - pt.y) as f32 / (r.bottom - r.top).max(1) as f32;
        let gamma = if self.gamma.is_finite() && self.gamma > 0. { self.gamma } else { 1. };
        [x, y.clamp(0., 1.).powf(gamma.recip())]
    }
    unsafe fn draw(&self, h: HWND, dc: HDC) {
        let pad = region(h, false);
        let r = region(h, true);
        let saved = SaveDC(dc);
        IntersectClipRect(dc, pad.left, pad.top, pad.right, pad.bottom);
        fill(dc, pad, 0xf6f5f2);
        if let Some(list) = &self.alignment {
            for i in 0..4 {
                let p = target(pad, i);
                let k = if i == list.len() { 15 } else { 8 };
                let c = if i == list.len() {
                    0xb93e32
                } else if i < list.len() {
                    0x207967
                } else {
                    0xbabdc1
                };
                line(dc, p.x - k, p.y, p.x + k, p.y, c, 2);
                line(dc, p.x, p.y - k, p.x, p.y + k, c, 2);
                paint::ring(dc, rect(p.x - k, p.y - k, 2 * k, 2 * k), c, 2);
            }
        } else if self.dots.is_empty() {
            SetBkMode(dc, TRANSPARENT as i32);
            label(
                dc,
                pad,
                self.lang.text("在這裡試筆", "ここで試し描き", "Draw here"),
                0x636772,
                18,
                false,
                true,
            );
        } else {
            self.draw_strokes(dc, 0, &self.profile, self.gamma);
        }
        RestoreDC(dc, saved);
        self.draw_graph(dc, r);
    }
    unsafe fn draw_strokes(&self, dc: HDC, start: usize, profile: &Profile, gamma: f32) {
        let mut pens: [HPEN; 64] = [null_mut(); 64];
        let initial = GetCurrentObject(dc, OBJ_PEN as u32);
        for (i, d) in self.dots.iter().enumerate().skip(start) {
            let width = (1. + Self::response_for(profile, gamma, d.force) * 27.).round() as i32;
            let idx = width as usize + if d.eraser { 32 } else { 0 };
            if pens[idx].is_null() {
                pens[idx] = CreatePen(
                    PS_SOLID,
                    width,
                    paint::cr(if d.eraser { 0xf6f5f2 } else { 0x253344 }),
                );
            }
            SelectObject(dc, pens[idx]);
            if d.start || i == 0 {
                MoveToEx(dc, d.p.x - 1, d.p.y, null_mut());
            } else {
                let prev = self.dots[i - 1].p;
                MoveToEx(dc, prev.x, prev.y, null_mut());
            }
            LineTo(dc, d.p.x, d.p.y);
        }
        SelectObject(dc, initial);
        for pen in pens {
            if !pen.is_null() {
                DeleteObject(pen);
            }
        }
    }
    unsafe fn draw_graph(&self, dc: HDC, r: RECT) {
        let (w, b) = (r.right - r.left, r.bottom - r.top);
        let k = (w / 52).max(4);
        let mut border = r;
        InflateRect(&mut border, k + 3, k + 3);
        fill(dc, border, intro_style::BG);
        fill(dc, r, 0x24262b);
        for n in 1..4 {
            line(
                dc,
                r.left + w * n / 4,
                r.top,
                r.left + w * n / 4,
                r.bottom,
                0x41474c,
                1,
            );
            line(
                dc,
                r.left,
                r.top + b * n / 4,
                r.right,
                r.top + b * n / 4,
                0x41474c,
                1,
            );
        }
        line(dc, r.left, r.bottom, r.right, r.top, 0x687179, 1);
        let mut prev = (r.left, r.bottom);
        let mut connect = |q: (i32, i32)| {
            line(dc, prev.0, prev.1, q.0, q.1, intro_style::ACCENT, 2);
            prev = q;
        };
        if self.gamma == 1. {
            for point in self.profile.points() {
                connect(self.knot(r, point));
            }
            connect((r.right, r.top));
        } else {
            for i in 1..=80 {
                connect(self.knot(r, [i as f32 / 80., 0.]));
            }
        }
        for (i, point) in self.profile.points().enumerate() {
            let (x, y) = self.knot(r, point);
            let selected = self.selected == Some(i);
            let c = if selected { intro_style::ACCENT } else { 0xffffff };
            if selected {
                paint::ring(dc, rect(x - k - 3, y - k - 3, k * 2 + 7, k * 2 + 7), c, 1);
            }
            paint::boxy(dc, rect(x - k, y - k, k * 2 + 1, k * 2 + 1), c, k * 2);
        }
    }
}

impl Panel for Pad {
    unsafe fn event(&mut self, h: HWND, m: u32, w: usize, l: isize) -> isize {
        let pt = POINT {
            x: l as i16 as i32,
            y: (l >> 16) as i16 as i32,
        };
        let lang = self.lang;
        match m {
            WM_INITDIALOG => {
                self.input_mode(h);
                return 1;
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut ps);
                self.draw(h, dc);
                EndPaint(h, &ps);
            }
            WM_TIMER if w == TIMER => self.tick(h),
            WM_COMMAND if w >> 16 == 0 => match w as i32 {
                RECORD | STOP | PLAY | SAVE | LOAD => self.transport(h, w as i32),
                id if self.tape.busy() && id != IDCANCEL => return 1,
                ISSUE=>{
                    let tablet=self.tablet.as_ref().map(|t|(t.low,t.max,t.tilt_range.is_some()));
                    let mut counts=self.live.summary();
                    counts.push_str(&format!("\r\nPressure curve: {} | gamma {:.2} | alignment saved: {}",
                        if self.profile.curve.is_some(){"custom"}else{"linear"},self.gamma,self.profile.correction.is_some()));
                    let result=issue::show(h,lang,self.mode,tablet,"Calibration pad (live only)",counts);
                    match result{
                        Ok(Some(true))=>caption(h,STATUS,lang.text("已複製，可貼到 GitHub Issue。","コピーしました。GitHub の Issue に貼り付けてください。","Copied. Paste into a GitHub issue.")),
                        Err(e)=>caption(h,STATUS,&e),
                        _=>{}
                    }
                }
                IDOK => {
                    if self.mode == Mode::WinTab && self.tablet.is_none() {
                        return 1;
                    }
                    EndDialog(h, 1);
                }
                IDCANCEL => {
                    self.stop_tape(h);
                    EndDialog(h, 0);
                }
                AUTO => {
                    if let Some(knots) = Profile::estimate(&self.raw) {
                        self.set_curve(Some(knots));
                        caption(h, STATUS, migration::tr(lang, [
                            "筆壓已調整。拖曳白點微調，按「套用」儲存。",
                            "笔压已调整。拖动白点微调，点“应用”保存。",
                            "筆圧を調整しました。白い制御点をドラッグして微調整し、［適用］で保存します。",
                            "Pressure adjusted. Drag the white points to fine-tune. Choose Apply to save.",
                            "필압을 조정했습니다. 흰 점을 끌어 미세 조정하고 ‘적용’을 눌러 저장하세요.",
                        ]));
                        self.raw.clear();
                        InvalidateRect(h, null_mut(), 0);
                    } else {
                        caption(h, STATUS, migration::tr(lang, [
                            "再畫幾筆，改變力道。若筆壓不變，切換輸入模式再試。",
                            "再画几笔，改变力度。若笔压不变，切换输入模式再试。",
                            "強弱をつけてもう数本描いてください。筆圧が変わらない場合は入力方式を切り替えてください。",
                            "Vary the pressure over a few more strokes. If readings stay flat, switch input modes.",
                            "힘을 달리해 몇 획 더 그리세요. 필압이 그대로면 입력 모드를 바꿔 보세요.",
                        ]));
                    }
                }
                CLEAR => self.clear(h),
                LINEAR => {
                    self.set_curve(None);
                    InvalidateRect(h, null_mut(), 0);
                }
                RESET => {
                    self.profile = Profile::default();
                    self.selected = None;
                    self.gamma = 1.;
                    self.clear(h);
                }
                ALIGN => {
                    self.clear(h);
                    self.alignment = Some(vec![]);
                    caption(h, STATUS, migration::tr(lang, [
                        "用筆尖依序點四個紅十字。只校正此螢幕的一致偏移。",
                        "用笔尖依次点四个红十字。只校正此屏幕的一致偏移。",
                        "4か所の赤い十字を順にペン先でタップしてください。ずれが一定の場合に限り、この画面での位置を補正します。",
                        "Tap the four red crosses in order with the pen tip. Only uniform offsets on this screen are corrected.",
                        "펜촉으로 빨간 십자 네 개를 차례로 누르세요. 이 화면에서 오차가 일정할 때만 보정합니다.",
                    ]));
                }
                BUTTONS => {
                    if let Some(t) = &self.tablet {
                        t.active(false);
                    }
                    let history = self.trace.trace.join("\r\n");
                    self.shortcut_prefs.gamma=self.gamma;
                    let res = pen_keys::edit_in_mode(h, &mut self.shortcut_prefs, &mut self.bindings,
                        &mut self.profile,history, self.mode);
                    self.gamma=self.shortcut_prefs.gamma;
                    self.selected=None;
                    InvalidateRect(h,null_mut(),0);
                    if let Some(t) = &self.tablet {
                        t.active(true);
                    }
                    if let Err(e) = res {
                        caption(h, STATUS, &e);
                    } else {
                        caption(
                            h,
                            STATUS,
                            migration::tr(lang, [
                                "按「套用」儲存全部設定。",
                                "点“应用”保存全部设置。",
                                "［適用］を押すと、ペンボタンの変更も含めて保存されます。",
                                "Choose Apply to save all settings.",
                                "‘적용’을 눌러 모든 설정을 저장하세요.",
                            ]),
                        );
                    }
                }
                MODE => {
                    self.mode = match self.mode {
                        Mode::Auto => Mode::Ink,
                        Mode::Ink => Mode::WinTab,
                        Mode::WinTab => Mode::Auto,
                    };
                    self.input_mode(h);
                }
                _ => return 0,
            },
            WM_CLOSE => {
                self.stop_tape(h);
                EndDialog(h, 0);
            }
            WM_LBUTTONDOWN | WM_MOUSEMOVE | WM_LBUTTONUP => {
                let r = self.graph(h);
                if self.tape.playing() {
                    return 1;
                }
                if self.expanded && !self.tape.busy() && self.active.is_none()
                    && m == WM_LBUTTONDOWN && hit(r, pt.x, pt.y)
                {
                    let [x, y] = self.graph_value(r, pt);
                    self.selected = self.nearest(r, pt).or_else(|| self.profile.insert(x, y));
                    self.moving = self.selected;
                    if self.moving.is_some() {
                        SetCapture(h);
                    }
                    InvalidateRect(h, null_mut(), 0);
                    return 1;
                }
                if let Some(i) = self.moving {
                    if m == WM_MOUSEMOVE {
                        let [x, y] = self.graph_value(r, pt);
                        self.profile.drag(i, x, y);
                        InvalidateRect(h, null_mut(), 0);
                    }
                    if m == WM_LBUTTONUP {
                        self.moving = None;
                        ReleaseCapture();
                    }
                } else if !pen::promoted_mouse(GetMessageExtraInfo() as usize) {
                    if m == WM_LBUTTONUP {
                        if self.active == Some(Source::Mouse) {
                            self.lift(h, PenPhase::Up, GetMessageTime() as u32);
                        }
                        if GetCapture() == h {
                            ReleaseCapture();
                        }
                    } else if m == WM_LBUTTONDOWN || self.active == Some(Source::Mouse) {
                        if m == WM_LBUTTONDOWN && hit(self.area(h), pt.x, pt.y) {
                            SetCapture(h);
                        }
                        self.accept(h, Source::Mouse, pt, 1., false, m == WM_LBUTTONDOWN);
                    }
                }
            }
            WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN | WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                if self.tape.playing() {
                    return 1;
                }
                if m == WM_RBUTTONDOWN && self.expanded && !self.tape.busy()
                    && self.active.is_none() && self.moving.is_none()
                    && let Some(i) = self.nearest(self.graph(h), pt)
                {
                    self.profile.remove(i);
                    self.selected = None;
                    InvalidateRect(h, null_mut(), 0);
                    return 1;
                }
                let mut point=pt;
                if matches!(m,WM_MOUSEWHEEL|WM_MOUSEHWHEEL) && ScreenToClient(h,&mut point)==0{return 0;}
                if !hit(self.area(h),point.x,point.y){return 0;}
                let ctrl = w & 8 != 0 || pressed(VK_CONTROL);
                let name = match m {
                    WM_RBUTTONDOWN if ctrl => "Ctrl + Right",
                    WM_RBUTTONDOWN => "Right",
                    WM_MBUTTONDOWN => "Middle",
                    WM_XBUTTONDOWN if w >> 16 == 1 => "X1",
                    WM_XBUTTONDOWN => "X2",
                    WM_MOUSEHWHEEL => "H Wheel",
                    _ if ctrl => "Ctrl + Wheel",
                    _ => "Wheel",
                };
                self.live.button(match name{"Right"=>0,"Ctrl + Right"=>1,"Middle"=>2,"X1"=>3,"X2"=>4,"Wheel"=>5,"Ctrl + Wheel"=>6,_=>7});
                let name = if lang == Lang::Ja {
                    match name {
                        "Right" => "右クリック",
                        "Ctrl + Right" => "Ctrl＋右クリック",
                        "Middle" => "中ボタン",
                        "Wheel" => "ホイール",
                        "Ctrl + Wheel" => "Ctrl＋ホイール",
                        "H Wheel" => "横スクロール",
                        _ => name,
                    }
                } else { name };
                let note=self.trace.alias_note(&self.bindings,lang,m,w,point.x,point.y)
                    .unwrap_or_else(||format!("{}  ·  {name}", lang.text("收到", "入力を検出", "Received")));
                self.note(h,note);
            }
            WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERUP => return self.ink(h, m, w),
            tablet::PACKET => return self.wintab(h, w, l),
            WM_POINTERCAPTURECHANGED if self.pointer != Some(w as u32 & 65535) => return 0,
            WM_CAPTURECHANGED if self.active != Some(Source::Mouse) && self.moving.is_none() => {
                return 0;
            }
            WM_ACTIVATE if (w & 65535) == WA_INACTIVE as usize => {
                self.live.finish(self.active.is_some());
                self.stop_tape(h);
                self.wintab_down = false;
                self.streams = Default::default();
                self.active = None;
                self.pointer = None;
                self.moving = None;
                return 0;
            }
            WM_POINTERCAPTURECHANGED | WM_CANCELMODE | WM_CAPTURECHANGED => {
                self.lift(h, PenPhase::Cancel, GetMessageTime() as u32);
                self.pointer = None;
                self.moving = None;
            }
            _ => return 0,
        }
        1
    }
}
pub(super) unsafe fn pressure_page(h:HWND,prefs:&mut Preferences,pen:&pen_keys::Bindings,
    profile:&mut Profile,mode:Mode,progress:onboarding::LibraryTitle)->Result<bool,String>{
    let pad=Pad::from_settings(prefs,pen,*profile,mode);
    let mut page=intro::Intro::from_pad(pad,progress);
    let result=onboarding::present(h,page.form(),&mut page)?;
    page.pad.tablet=None;
    Ok(page.finish(profile,&mut prefs.gamma,result).is_some())
}
impl App {
    pub(super) unsafe fn pen_client(&self, h: HWND, p: POINT, src: Source) -> (f32, f32) {
        let profile = &self.spaces.calibration;
        let point = if profile.correction.is_some() {
            profile.corrected(p, src, monitor(p))
        } else {
            p
        };
        client(h, self.dpi, point)
    }
    pub(super) unsafe fn calibrate(&mut self, h: HWND, first: bool) -> Result<(), String> {
        if self.drag != Drag::Idle || self.work.busy() {
            return Ok(());
        }
        let mut pad = Pad::new(self);
        if let Some(t) = &self.tablet {
            t.active(false);
        }
        let result = pad.form(first).show(h, true, &mut pad);
        pad.tablet = None;
        if let Some(t) = &self.tablet {
            t.active(true);
        }
        let apply = result? == 1;
        if apply {
            self.spaces.calibration = pad.profile;
            self.spaces.pen = pad.bindings;
            self.work.prefs.keys = pad.shortcut_prefs.keys;
            self.work.prefs.gamma = pad.gamma;
            if self.input_mode != pad.mode {
                self.set_pen(h, pad.mode, true);
            }
            self.save_due = true;
            self.remember();
        }
        if first || apply {
            std::fs::write(self.session.with_file_name("pen-intro-v1.done"), b"1")
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}
