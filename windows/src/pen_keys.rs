//! Bind delivered events rather than hard-coding a tablet model or changing its driver.
use super::*;
use publishing::{Form, Panel, caption};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
pub(super) mod chord;
mod learn;
mod navigation;
pub(crate) mod guide;
const ZOOM_SPEED: i32 = 228;
const ZOOM_REVERSE: i32 = 229;
const SHORTCUTS: i32 = 230;
pub(super) const SPEEDS: [u16; 8] = [50, 75, 100, 125, 150, 200, 300, 400];
pub(super) const WHEEL_TIMER: usize = 0x6b51;
use chord::{Chord, Key, Mods};
pub(super) const OPEN_QUICK: u32 = WM_APP + 234;
// Code 4 already means zoom on a horizontal wheel.
pub(super) const ROTATE_WHEEL: u8 = 5;

pub(super) fn tip_name(l: Lang, eraser: bool) -> &'static str {
    match (l, eraser) {
        (Lang::Ja, true) => "テールスイッチ",
        (Lang::Ja, false) => "ペン先",
        (_, true) => "Eraser",
        (_, false) => "Tip",
    }
}

#[derive(Copy, Clone, PartialEq, Default, Serialize, Deserialize, Debug)]
pub(super) enum Binding {
    #[default]
    Native,
    Pick,
    Pan,
    Erase,
    Undo,
    Redo,
    Ignore,
    Quick,
    Zoom,
    Rotate,
}
use Binding::*;
impl Binding {
    fn label(self, l: Lang) -> &'static str {
        match self {
            Native => l.text("沿用原操作", "標準の操作", "Default"),
            Pick => l.text("吸色", "スポイト", "Eyedropper"),
            Pan => l.text("平移", "手のひら", "Pan"),
            Erase => l.text("暫用橡皮擦", "消しゴム", "Eraser"),
            Undo => l.text("復原", "取り消し", "Undo"),
            Redo => l.text("重做", "やり直し", "Redo"),
            Ignore => l.text("忽略", "無効", "Ignore"),
            Quick => l.text("快速存取", "クイックアクセス", "Quick access"),
            Zoom => migration::tr(l, ["左右拖曳縮放", "左右拖动缩放", "左右ドラッグでズーム", "Drag to zoom", "좌우로 드래그해 확대/축소"]),
            Rotate => migration::tr(l, ["旋轉畫布", "旋转画布", "キャンバスを回転", "Rotate canvas", "캔버스 회전"]),
        }
    }
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub(super) struct Bindings {
    keys: [Binding; 8],
    wheel: u8,
    ctrl_wheel: u8,
    driver_buttons: bool,
    pub(super) pan_wheels: bool,
    pub(super) zoom_percent: u16,
    pub(super) reverse_zoom: bool,
    pub(super) reverse_rotation: bool,
    pub(super) rotation_percent: u16,
    // The legacy axis_zoom was false even for untouched profiles.
    pub(super) vertical_zoom: bool,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) ring_keys: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    modified: BTreeMap<u16, Binding>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    wheels: BTreeMap<u16, u8>,
}
impl Default for Bindings {
    fn default() -> Self {
        Self {
            // Only the pen slots get canvas defaults. Existing serialized
            // arrays, including an explicit Native, still replace all slots.
            keys: [Native, Native, Native, Native, Native, Pick, Pick, Pan],
            wheel: 0,
            ctrl_wheel: 0,
            driver_buttons: false,
            pan_wheels: false,
            zoom_percent: 100,
            reverse_zoom: false,
            reverse_rotation: false,
            rotation_percent: 100,
            vertical_zoom: true,
            ring_keys: BTreeMap::new(),
            modified: BTreeMap::new(),
            wheels: BTreeMap::new(),
        }
    }
}
impl Bindings {
    pub(super) fn zoom_percent(&self) -> u16 {
        if SPEEDS.contains(&self.zoom_percent) { self.zoom_percent } else { 100 }
    }
    pub(super) fn rotation_percent(&self) -> u16 {
        if SPEEDS.contains(&self.rotation_percent) { self.rotation_percent } else { 100 }
    }
    pub(crate) fn ring_rotation(&self, degrees: f32) -> f32 {
        let step = degrees * (self.rotation_percent() as f32 / 100.);
        if self.reverse_rotation { -step } else { step }
    }
    pub(super) fn dial_step(&self, command: &str) -> Option<(f32, f32)> {
        match command {
            "view.left" => Some((1., self.ring_rotation(-15.))),
            "view.right" => Some((1., self.ring_rotation(15.))),
            "view.in" | "view.out" => {
                let inward = (command == "view.in") ^ self.reverse_zoom;
                let step = self.zoom_percent() as f32 / 100.;
                Some((1.25_f32.powf(if inward { step } else { -step }), 0.))
            }
            _ => None,
        }
    }
    pub(crate) fn wheel_zoom(&self, delta: i32) -> f32 {
        let sign = if self.reverse_zoom { -1. } else { 1. };
        let steps = (delta as f32 / 120.) * (self.zoom_percent() as f32 / 100.) * sign;
        1.15_f32.powf(steps.clamp(-100., 100.))
    }
}
#[derive(Default)]
pub(super) struct State {
    pub hover_source: Option<Source>,
    departure: Option<(Source, Instant)>,
    pub buttons: u32,
    pub ink_barrel: bool,
    pub mouse_up: Option<u32>,
    mouse_x: usize,
    once: [Option<Key>; 2],
    recent: Option<(Instant, Source, f32, f32)>,
    navigation: navigation::Hover,
    wheel_start: Option<(u128, i32, i32, i32)>,
    last_zoom: Option<Instant>,
    pen_pan: Option<Source>,
    pan_motion: bool,
    wheel_remainder: i32,
    horizontal_remainder: i32,
    pub trace: Vec<String>,
}
impl State {
    fn horizontal_pulse(&mut self, x: i32, y: i32) {
        self.navigation.horizontal(x, y);
        self.last_zoom = None;
    }
    pub(super) fn restart(&mut self) {
        let trace = std::mem::take(&mut self.trace);
        *self = Self { trace, ..Default::default() };
    }
    pub(super) fn device_departure(&mut self, now: Instant) {
        self.departure = self.hover_source.map(|source| (source, now));
    }
    pub(super) fn end_binding(&mut self) {
        self.mouse_up = None;
        self.hover_source = None;
        self.departure = None;
    }
    pub(super) fn side_note(
        &self,
        cfg: &Bindings,
        l: Lang,
        src: Source,
        buttons: u32,
    ) -> Option<String> {
        let key = Key::pen(src, buttons, true)?;
        if cfg.driver_buttons {
            return Some(format!(
                "{} → {}",
                key.name(l),
                l.text("驅動程式", "ドライバー", "Driver")
            ));
        }
        let chord = Chord {
            key,
            mods: Mods::current(0)?,
        };
        Some(format!(
            "{}  →  {}",
            chord.name(l),
            cfg.side_action(chord).label(l)
        ))
    }
    pub(super) fn alias_note(
        &mut self,
        cfg: &Bindings,
        l: Lang,
        m: u32,
        w: usize,
        x: i32,
        y: i32,
    ) -> Option<String> {
        let key = Key::mouse(m, w)?;
        let mods = Mods::current(w)?;
        let c = Chord { key, mods };
        if !matches!(mods, Mods::Plain | Mods::Ctrl) {
            return None;
        }
        if key == Key::Wheel && cfg.pan_wheels {
            return Some(format!("{} → {}", c.name(l), Pan.label(l)));
        }
        if cfg.driver_buttons {
            return None;
        }
        let src = if key == Key::Wheel && cfg.vertical_zoom {
            self.navigation.wheel_origin(x, y)?
        } else if key == Key::Wheel || (key == Key::Right && mods == Mods::Ctrl) {
            self.navigation.origin(x, y, mods == Mods::Ctrl)?
        } else {
            self.pen_origin(x, y)?
        };
        let second = match key {
            Key::Right if cfg.button(c) == Native => mods == Mods::Ctrl,
            Key::Wheel if cfg.scroll(c) == 0 => true,
            _ => return None,
        };
        let action = cfg.side_fallback(src, second);
        if action == Native || (key == Key::Wheel && !matches!(action, Pan | Ignore)) {
            return None;
        }
        Some(format!(
            "{} · {} → {}",
            src.name_for(l),
            c.name(l),
            action.label(l)
        ))
    }
    pub(super) fn observe(&mut self, source: Source, x: f32, y: f32, eraser: bool) {
        if self.departure.is_some_and(|(s, _)| s == source) {
            self.departure = None;
        }
        self.recent = (!eraser).then(|| (Instant::now(), source, x, y));
        self.navigation.observe(source, x, y, eraser);
    }
    pub(super) fn left(&mut self, source: Source) {
        if self.pen_pan == Some(source) {
            self.pen_pan = None;
        }
        self.navigation.left(source);
        self.once[usize::from(source == Source::WinTab)] = None;
        if self.recent.is_some_and(|(_, s, _, _)| s == source) {
            self.recent = None;
        }
    }
    fn pen_origin(&self, x: i32, y: i32) -> Option<Source> {
        let nearby = self.recent.and_then(|(time, src, px, py)| {
            (time.elapsed().as_millis() <= 120 && (px - x as f32).hypot(py - y as f32) <= 8.)
                .then_some(src)
        });
        match pen::mouse_origin() {
            Some(Source::Ink) => nearby.or(Some(Source::Ink)),
            Some(_) => None,
            None => nearby,
        }
    }
    pub fn note(&mut self, s: String) {
        if self.trace.last() == Some(&s) {
            return;
        }
        if self.trace.len() >= 5 {
            self.trace.remove(0);
        }
        self.trace.push(s)
    }
}
struct Settings {
    cfg: Bindings,
    prefs: Preferences,
    profile: calibration::Profile,
    l: Lang,
    history: String,
    mode: Mode,
}
pub(super) unsafe fn edit_in_mode(
    h: HWND,
    prefs: &mut Preferences,
    cfg: &mut Bindings,
    profile: &mut calibration::Profile,
    history: String,
    mode: Mode,
) -> Result<(), String> {
    let mut ui = Settings {
        l:prefs.lang,
        prefs:prefs.clone(),
        profile:*profile,
        cfg: cfg.clone(),
        history,
        mode,
    };
    if ui.form().show(h, true, &mut ui)? == 1 {
        *cfg = ui.cfg;
        *prefs=ui.prefs;
        *profile=ui.profile;
    }
    Ok(())
}
fn wheel_name(i: u8, l: Lang) -> &'static str {
    match i {
        ROTATE_WHEEL => Rotate.label(l),
        1 => l.text("上下平移", "上下移動", "Pan vertically"),
        2 => l.text("左右平移", "左右移動", "Pan horizontally"),
        3 => l.text("忽略", "無効", "Ignore"),
        _ => l.text("縮放", "ズーム", "Zoom"),
    }
}
impl Settings {
    fn form(&self) -> Form {
        let l = self.l;
        let mut f = Form::new(
            l.text(
                "筆鍵與畫布操作",
                "ペンボタンとキャンバス操作",
                "Pen and canvas controls",
            ),
            337,
            350,
        );
        f.label(
            69,
            [10, 8, 193, 20],
            migration::tr(l, [
                "點選動作即可切換。", "点击动作即可切换。", "操作名をクリックして変更します。",
                "Click an action to change it.", "동작을 클릭해 변경하세요.",
            ]),
        );
        f.button(SHORTCUTS, [205, 6, 120, 19], guide::title(l));
        let keys = [
            l.text("右鍵", "右クリック", "Right click"),
            l.text("Ctrl ＋ 右鍵", "Ctrl＋右クリック", "Ctrl + Right"),
            l.text("中鍵", "中ボタン", "Middle click"),
            "X1",
            "X2",
            l.text("Ink 筆側鍵", "Ink サイドボタン", "Ink barrel"),
            l.text("WinTab 側鍵 1", "WinTab ボタン1", "WinTab side 1"),
            l.text("WinTab 側鍵 2", "WinTab ボタン2", "WinTab side 2"),
            l.text("滾輪", "ホイール", "Wheel"),
            l.text("Ctrl ＋ 滾輪", "Ctrl＋ホイール", "Ctrl + Wheel"),
        ];
        for (i, name) in keys.iter().enumerate() {
            let x = 10 + i as u16 / 5 * 163;
            let y = 32 + i as u16 % 5 * 23;
            f.label(300 + i as i32, [x, y + 3, 70, 15], name);
            f.button(100 + i as i32, [x + 70, y, 85, 19], "");
        }
        f.label(231,[10,227,88,15],migration::tr(l,[
            "滾輪縮放速度","滚轮缩放速度","ホイールのズーム速度","Wheel zoom speed","휠 확대/축소 속도"
        ]));
        f.control(0x85, ZOOM_SPEED, WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
            [99,224,62,132], "");
        f.button(ZOOM_REVERSE, [173,223,152,20], "");
        f.label(
            200,
            [10, 250, 310, 14],
            l.text(
                "最近的畫布輸入（由舊至新）",
                "キャンバスでの入力履歴（古い順）",
                "Recent canvas events · oldest first",
            ),
        );
        f.label(201, [10, 265, 315, 51], &self.history);
        f.button(224, [10, 175, 151, 20], "");
        f.button(225, [173, 175, 152, 20], "");
        f.button(227, [10, 199, 315, 19], gesture_setup::special::ring::title(l));
        f.button(
            222,
            [10, 150, 151, 20],
            migration::tr(l, ["開始學習…", "开始学习…", "初期設定をやり直す…", "Start learning…", "초기 설정 다시 실행…"]),
        );
        f.button(
            223,
            [173, 150, 152, 20],
            l.text(
                "管理組合與清除…",
                "割り当ての編集・解除…",
                "Edit or clear bindings…",
            ),
        );
        f.button(
            220,
            [10, 319, 86, 20],
            l.text("恢復預設", "初期値に戻す", "Reset"),
        );
        f.button(
            221,
            [101, 319, 91, 20],
            l.text("吸色＋平移", "スポイト＋手のひら", "Pick + pan"),
        );
        f.button(
            IDCANCEL,
            [198, 319, 60, 20],
            l.text("取消", "キャンセル", "Cancel"),
        );
        f.button(IDOK, [265, 319, 60, 20], l.text("套用", "適用", "Apply"));
        f
    }
    unsafe fn refresh(&self, h: HWND) {
        let l = self.l;
        caption(
            h,
            224,
            if self.cfg.driver_buttons {
                migration::tr(l, [
                    "筆側鍵：交給驅動",
                    "笔侧键：交给驱动",
                    "サイドボタン：ドライバーに任せる",
                    "Pen buttons · Driver",
                    "펜 버튼 · 드라이버",
                ])
            } else {
                migration::tr(l, ["筆側鍵：Irism", "笔侧键：Irism", "サイドボタン：Irism で設定", "Pen buttons · Irism", "펜 버튼 · Irism"])
            },
        );
        caption(
            h,
            225,
            if self.cfg.pan_wheels {
                migration::tr(l, ["滾輪：全部平移", "滚轮：全部平移", "ホイール：移動のみ", "Wheel · Pan all", "휠 · 모두 이동"])
            } else {
                migration::tr(l, ["滾輪：自動辨識", "滚轮：自动识别", "ホイール：自動判別", "Wheel · Auto", "휠 · 자동"])
            },
        );
        caption(h, ZOOM_REVERSE, migration::tr(l, if self.cfg.reverse_zoom {
            ["縮放方向 · 反轉","缩放方向 · 反转","ズーム方向・反転","Zoom direction · Reversed","확대/축소 방향 · 반대로"]
        } else {
            ["縮放方向 · 標準","缩放方向 · 标准","ズーム方向・標準","Zoom direction · Normal","확대/축소 방향 · 기본"]
        }));
        let index = SPEEDS.iter().position(|&s|s == self.cfg.zoom_percent()).unwrap();
        SendDlgItemMessageW(h,ZOOM_SPEED,CB_SETCURSEL,index,0);
        for i in 105..=107 {
            publishing::enable(h, i, !self.cfg.driver_buttons);
        }
        for (i, b) in self.cfg.keys.iter().enumerate() {
            let action = if i == 0 && *b == Native { Pick } else { *b };
            caption(h, 100 + i as i32, action.label(self.l));
        }
        for (i, option) in [(108, self.cfg.wheel), (109, self.cfg.ctrl_wheel)] {
            publishing::enable(h, i, !self.cfg.pan_wheels);
            caption(
                h,
                i,
                wheel_name(if self.cfg.pan_wheels { 1 } else { option }, l),
            );
        }
    }
}
impl Panel for Settings {
    unsafe fn event(&mut self, h: HWND, m: u32, w: usize, _: isize) -> isize {
        match m {
            WM_INITDIALOG => {
                for speed in SPEEDS {
                    SendDlgItemMessageW(h, ZOOM_SPEED, CB_ADDSTRING, 0, wide(&format!("{speed}%")).as_ptr() as _);
                }
                self.refresh(h);
            }
            WM_COMMAND if w as u16 as i32 == ZOOM_SPEED && w >> 16 == CBN_SELCHANGE as usize => {
                let i = SendDlgItemMessageW(h, ZOOM_SPEED, CB_GETCURSEL, 0, 0) as usize;
                if let Some(&speed) = SPEEDS.get(i) { self.cfg.zoom_percent = speed; }
            }
            WM_CLOSE => {
                EndDialog(h, 0);
            }
            WM_COMMAND if w >> 16 == 0 => {
                match w as i32 {
                    IDOK => {
                        EndDialog(h, 1);
                        return 1;
                    }
                    IDCANCEL => {
                        EndDialog(h, 0);
                        return 1;
                    }
                    220 => {
                        self.cfg = Default::default();
                        caption(
                            h,
                            200,
                            self.l.text(
                                "已重設全部組合，按「套用」儲存。",
                                "初期値に戻しました。［適用］で保存します。",
                                "All bindings reset. Apply to save.",
                            ),
                        );
                    }
                    222 => match onboarding::run(h,&mut self.prefs,&mut self.cfg,&mut self.profile,self.mode,true,Default::default) {
                        Ok(true)=>caption(h,200,migration::tr(self.l,[
                            "已帶回設定，按「套用」儲存。","设置已带回，按“应用”保存。",
                            "［適用］で割り当てを保存します。","Press Apply to save the assignments.","적용을 눌러 설정을 저장하세요."
                        ])),
                        Ok(false)=>{},
                        Err(e)=>caption(h,200,&e),
                    },
                    223 => match learn::run(h, self.l, &mut self.cfg, false, self.mode) {
                        Ok(Some(note)) => caption(h, 200, &note),
                        Ok(None) => {}
                        Err(e) => caption(h, 200, &e),
                    },
                    224 => self.cfg.driver_buttons = !self.cfg.driver_buttons,
                    225 => self.cfg.pan_wheels = !self.cfg.pan_wheels,
                    227 => match gesture_setup::special::ring::edit(h, &mut self.prefs, &mut self.cfg, false, Default::default()) {
                        Ok(true) => caption(h,200,migration::tr(self.l,[
                            "按「套用」儲存滑動圈設定。","点击“应用”保存触控环设置。",
                            "［適用］で設定を保存します。","Press Apply to save dial settings.","적용을 눌러 링 설정을 저장하세요."
                        ])),
                        Ok(false) => {},
                        Err(e) => caption(h,200,&e),
                    },
                    ZOOM_REVERSE => self.cfg.reverse_zoom = !self.cfg.reverse_zoom,
                    SHORTCUTS => {
                        if let Err(message) = guide::show(h, self.l) { msg(h,&message,MB_ICONERROR); }
                    }
                    221 => {
                        self.cfg.driver_buttons = false;
                        self.cfg.keys[0] = Pick;
                        self.cfg.keys[1] = Pan;
                        self.cfg.keys[2] = Pan;
                        self.cfg.keys[5] = Pick;
                        self.cfg.keys[6] = Pick;
                        self.cfg.keys[7] = Pan;
                        self.cfg.wheel = 1;
                    }
                    100..=107 => {
                        let key = &mut self.cfg.keys[w - 100];
                        *key = match *key {
                            Native if w == 100 => Pan,
                            Native => Pick,
                            Pick => Pan,
                            Pan => Erase,
                            Erase => Undo,
                            Undo => Redo,
                            Redo => Ignore,
                            Ignore => Quick,
                            Quick => Zoom,
                            Zoom => Rotate,
                            Rotate => Native,
                        };
                    }
                    108 | 109 => {
                        let value = if w==108 { &mut self.cfg.wheel } else { &mut self.cfg.ctrl_wheel };
                        *value = match *value { 0..=2 => *value+1, 3 => ROTATE_WHEEL, _ => 0 };
                    }
                    _ => return 0,
                }
                self.refresh(h);
            }
            _ => return 0,
        }
        1
    }
}
impl App {
    pub(super) unsafe fn invoke_shortcut(&mut self, h: HWND, key: &str, cmd: &str) {
        let pen = &self.spaces.pen;
        if pen.ring_keys.get(key).is_some_and(|v| v == cmd)
            && let Some((factor, degrees)) = pen.dial_step(cmd)
        {
            if self.home.active || self.drag != Drag::Idle || self.coach.is_some()
                || self.transform_ui.is_some() || self.liquify.is_some() || self.shapes.reviewing()
            { return; }
            if degrees != 0. {
                self.rotate_view(degrees);
            } else {
                let (x,y) = self.center();
                self.zoom_to(x,y,factor);
            }
            if !h.is_null() { InvalidateRect(h, null_mut(), 0); }
        } else {
            self.invoke(h, cmd);
        }
    }
    // Only the first ambiguous vertical event needs to wait for a possible
    // horizontal companion. Never reset the timer on each incoming packet.
    pub(super) unsafe fn defer_axis_zoom(&mut self, h: HWND, w: usize, x: i32, y: i32, delta: i32) -> bool {
        let cfg = &self.spaces.pen;
        if !cfg.vertical_zoom || cfg.driver_buttons || cfg.pan_wheels || cfg.wheel != 0
            || Mods::current(w) != Some(Mods::Plain) || self.drag != Drag::Idle
            || self.coach.is_some() || self.transform_ui.is_some() || self.liquify.is_some()
            || self.shapes.reviewing() || self.home.active || !self.in_view(x,y)
            || pen::mouse_origin() == Some(Source::None)
        { return false; }
        let id = self.work.doc().id();
        if let Some((owner, px, py, units)) = &mut self.pen_keys.wheel_start {
            if *owner == id && px.abs_diff(x) <= 8 && py.abs_diff(y) <= 8 {
                *units = units.saturating_add(delta);
                return true;
            }
            self.flush_wheel(h, false);
        }
        if self.pen_keys.last_zoom.is_some_and(|t| t.elapsed().as_millis() <= 160) {
            self.pen_keys.last_zoom = Some(Instant::now());
            return false;
        }
        if !self.pen_keys.recent.is_some_and(|(t,src,px,py)| t.elapsed() < navigation::HOVER_GRACE
            && (px-x as f32).hypot(py-y as f32) <= 10. && self.spaces.pen.side_fallback(src,true)==Pan)
            || h.is_null() || SetTimer(h,WHEEL_TIMER,32,None) == 0
        { return false; }
        self.pen_keys.wheel_start = Some((id,x,y,delta));
        true
    }
    pub(super) unsafe fn cancel_wheel(&mut self, h: HWND) {
        KillTimer(h,WHEEL_TIMER);
        self.pen_keys.wheel_start = None;
        self.pen_keys.last_zoom = None;
    }
    pub(super) unsafe fn flush_wheel(&mut self, h: HWND, pan: bool) {
        KillTimer(h,WHEEL_TIMER);
        let Some((id,x,y,delta)) = self.pen_keys.wheel_start.take() else {return;};
        if self.home.active || self.drag != Drag::Idle || id != self.work.doc().id()
            || !self.in_view(x,y) || self.coach.is_some() || delta == 0 { return; }
        if pan {
            self.pan_wheel_units(delta);
        } else {
            self.pen_keys.last_zoom = Some(Instant::now());
            self.zoom_to(x,y,self.spaces.pen.wheel_zoom(delta));
            InvalidateRect(h,null_mut(),0);
        }
    }
    pub(super) unsafe fn pan_companion(&mut self, h: HWND, x: i32, y: i32) {
        if self.spaces.pen.driver_buttons || self.spaces.pen.pan_wheels { return; }
        self.pen_keys.horizontal_pulse(x,y);
        if let Some((_,px,py,_)) = self.pen_keys.wheel_start {
            self.flush_wheel(h,px.abs_diff(x)<=8 && py.abs_diff(y)<=8);
        }
    }
    fn pan_wheel_units(&mut self, delta: i32) {
        let units = delta.saturating_mul(2).saturating_add(self.pen_keys.wheel_remainder);
        self.pen_keys.wheel_remainder = units % 5;
        self.pan.1 = self.pan.1.saturating_add(units / 5);
    }
    // An unplug can lose the release for a hover gesture with no captured
    // pointer. Require both a removal notification and silence from its owner.
    // Mouse capture, a contacting tip and driver Ctrl+right pan are excluded.
    pub(super) unsafe fn expire_orphaned_button(&mut self, h: HWND, now: Instant) {
        let Some((source, since)) = self.pen_keys.departure else {return;};
        if now.saturating_duration_since(since).as_millis() < 1500 {return;}
        self.pen_keys.departure = None;
        if self.pen_keys.hover_source != Some(source)
            || self.pointer.is_some() || self.tablet_down || self.pen_keys.mouse_up.is_some()
            || self.work.busy() || !matches!(self.drag,
                Drag::Pan(..)|Drag::Rotate(..)|Drag::Zoom(..)|Drag::Sample|Drag::Consumed)
        {
            return;
        }
        self.finish(false);
        self.pen_keys.left(source);
        self.hide_tip(h);
        if !h.is_null() {InvalidateRect(h, null_mut(), 0);}
    }
    // A driver may supply barrel buttons before the tip touches down.
    // Only explicit bindings may consume hover. A held button owns one
    // gesture until it is released, even across pen-down and pen-up.
    pub(super) unsafe fn barrel_hover(
        &mut self,
        h: HWND,
        source: Source,
        x: f32,
        y: f32,
        pressure: f32,
        eraser: bool,
    ) -> bool {
        self.pen_keys.observe(source, x, y, eraser);
        if self.pen_keys.pen_pan == Some(source)
            && self.pen_keys.mouse_up == Some(WM_RBUTTONUP)
            && matches!(self.drag, Drag::Pan(..))
            && !eraser
        {
            self.pen_keys.pan_motion = true;
            self.motion(x, y, pressure);
            return true;
        }
        if self.spaces.pen.driver_buttons {
            return false;
        }
        let button = Key::pen(source, self.pen_keys.buttons, self.pen_keys.ink_barrel);
        let index = usize::from(source == Source::WinTab);
        if button.is_none() {
            self.pen_keys.once[index] = None;
        }
        if self.pointer.is_some() || self.tablet_down || self.pen_keys.mouse_up.is_some() {
            return false;
        }
        if self.pen_keys.hover_source.is_some() {
            if self.pen_keys.hover_source != Some(source) {
                return true;
            }
            if button.is_none() || eraser {
                self.finish(false);
                if pressure > 0. && !eraser {
                    self.tablet_down = source == Source::WinTab;
                    self.drag = if self.tablet_down {
                        Drag::Consumed
                    } else {
                        Drag::Idle
                    };
                }
            } else {
                self.motion(x, y, pressure);
            }
            return true;
        }
        if self.home.active || self.drag != Drag::Idle || eraser || pressure > 0. {
            return false;
        }
        if let Some(key) = button
            && let Some(mods) = Mods::current(0)
        {
            let chord = Chord { key, mods };
            let b = self.spaces.pen.side_action(chord);
            if self.pen_keys.once[index] == Some(key) {
                return true;
            }
            if self.start_binding(h, b, x, y) {
                if matches!(b, Undo | Redo | Quick) {
                    self.pen_keys.once[index] = Some(key);
                }
                self.pen_keys.note(format!(
                    "{}  ·  {}",
                    chord.name(self.work.lang()),
                    b.label(self.work.lang())
                ));
                self.pen_keys.hover_source = Some(source);
                return true;
            }
        }
        false
    }
    pub(super) unsafe fn pen_settings(&mut self, h: HWND) -> Result<(), String> {
        let l = self.work.lang();
        let history = if self.pen_keys.trace.is_empty() {
            l.text(
                "在畫布試按側鍵或用筆尾畫一筆，再開啟此處。",
                "キャンバスでサイドボタンを押すか、ペンの後端で消してから、この画面を開き直してください。",
                "Try the pen on the canvas, then reopen this panel.",
            )
            .into()
        } else {
            let pressure = if self.meter.count > 0 {
                format!(
                    "{}   {:.0}–{:.0}%   ·   {} {}",
                    self.meter.source.name_for(l),
                    self.meter.low * 100.,
                    self.meter.high * 100.,
                    self.meter.count, if l == Lang::Ja { "点" } else { "pts" }
                )
            } else {
                self.input_mode.label_for(self.tablet.is_some(), l).into()
            };
            format!(
                "{pressure}\r\n{}",
                self.pen_keys.trace[self.pen_keys.trace.len().saturating_sub(3)..].join("\r\n")
            )
        };
        let mut profile=self.spaces.calibration;
        let mut prefs=self.work.prefs.clone();
        let mut pen=self.spaces.pen.clone();
        if let Some(t) = &self.tablet {
            t.active(false);
        }
        let result = edit_in_mode(h,&mut prefs,&mut pen,&mut profile,history,self.input_mode);
        if let Some(t) = &self.tablet {
            t.active(true);
        }
        result?;
        self.apply_setup(prefs,pen,profile)
    }
    pub(super) fn sample_pen(&mut self, x: f32, y: f32) {
        if !self.in_view(x as i32, y as i32) {
            return;
        }
        let p = self.point(x, y, 1.);
        if p.x >= 0.
            && p.y >= 0.
            && p.x < self.work.doc().width() as f32
            && p.y < self.work.doc().height() as f32
        {
            self.work.pick(p.x as usize, p.y as usize);
            if self.work.status == self.work.sampling_warning() {
                self.status = self.work.status.clone();
                return;
            }
            self.transparent = false;
            self.sync_color();
        }
    }
    pub(super) unsafe fn start_binding(&mut self, h: HWND, b: Binding, x: f32, y: f32) -> bool {
        if b == Native
            || self.drag != Drag::Idle
            || self.work.busy()
            || !self.in_view(x as i32, y as i32)
            || self.transform_ui.is_some()
            || self.coach.is_some()
            || self.liquify.is_some()
            || self.shapes.reviewing()
        {
            return false;
        }
        match b {
            Pick => {
                self.drag = Drag::Sample;
                self.sample_pen(x, y);
            }
            Pan => self.drag = Drag::Pan(x as i32, y as i32),
            Zoom => self.drag = Drag::Zoom(x as i32, y as i32, x as i32),
            Rotate => self.drag = Drag::Rotate(x as i32, y as i32),
            Quick => {
                self.drag = Drag::Consumed;
                if !h.is_null() {
                    PostMessageW(h, OPEN_QUICK, 0, 0);
                }
            }
            Undo | Redo => {
                self.invoke(h, if b == Undo { "undo" } else { "redo" });
                self.drag = Drag::Consumed;
            }
            Ignore => self.drag = Drag::Consumed,
            Erase => return false,
            Native => return false,
        }
        true
    }
    pub(super) fn pen_binding(&mut self, source: Source, eraser: bool) -> Binding {
        let ja = self.work.lang() == Lang::Ja;
        let event = match source {
            Source::WinTab if ja => format!("WinTab  ボタン 0x{:X}", self.pen_keys.buttons),
            Source::Ink | Source::InkUnreported if ja => format!(
                "Windows Ink  サイドボタン {}",
                if self.pen_keys.ink_barrel { "オン" } else { "オフ" }
            ),
            Source::WinTab => format!("WinTab  buttons 0x{:X}", self.pen_keys.buttons),
            Source::Ink | Source::InkUnreported => {
                format!("Windows Ink  barrel {}", self.pen_keys.ink_barrel)
            }
            _ => return Native,
        };
        self.pen_keys.note(format!(
            "{event}  ·  {}",
            tip_name(self.work.lang(), eraser)
        ));
        if eraser {
            return Erase;
        }
        if self.home.active || self.spaces.pen.driver_buttons {
            return Native;
        }
        let Some(key) = Key::pen(source, self.pen_keys.buttons, self.pen_keys.ink_barrel) else {
            return Native;
        };
        let Some(mods) = Mods::current(0) else {
            return Native;
        };
        let action = self.spaces.pen.side_action(Chord { key, mods });
        self.pen_keys.note(format!(
            "{}  →  {}",
            Chord { key, mods }.name(self.work.lang()),
            action.label(self.work.lang())
        ));
        if matches!(action, Undo | Redo | Quick) {
            let once = &mut self.pen_keys.once[usize::from(source == Source::WinTab)];
            if *once == Some(key) {
                return Ignore;
            }
            *once = Some(key);
        }
        action
    }
    pub(super) unsafe fn mouse_binding(&mut self, h: HWND, m: u32, w: usize, l: isize) -> bool {
        match m {
            WM_KILLFOCUS | WM_CANCELMODE | WM_ACTIVATE if m != WM_ACTIVATE || w & 65535 == 0 => {
                self.pen_keys.once = [None; 2];
                self.pen_keys.recent = None;
                self.pen_keys.navigation = Default::default();
                self.pen_keys.pen_pan = None;
                self.pen_keys.wheel_remainder = 0;
                self.pen_keys.horizontal_remainder = 0;
            }
            WM_POINTERLEAVE => self.pen_keys.left(Source::Ink),
            tablet::PROXIMITY if l & 65535 == 0 => self.pen_keys.left(Source::WinTab),
            _ => {}
        }
        if let Some(up) = self.pen_keys.mouse_up {
            if m == up {
                if m == WM_XBUTTONUP && w >> 16 != self.pen_keys.mouse_x {
                    return true;
                }
                self.pen_keys.mouse_up = None;
                self.finish(false);
                if !h.is_null() && GetCapture() == h {
                    ReleaseCapture();
                }
                return true;
            }
            if m == WM_MOUSEMOVE {
                // Do not move the canvas back to the driver's parked cursor.
                if self.pen_keys.pan_motion
                    && self.pen_keys.pen_pan.is_some()
                    && self.pen_keys.recent.is_some_and(|(t, s, _, _)| {
                        Some(s) == self.pen_keys.pen_pan && t.elapsed().as_millis() < 60
                    })
                {
                    return true;
                }
                let (x, y) = self.xy(l);
                self.motion(x as f32, y as f32, 1.);
                return true;
            }
            if matches!(
                m,
                WM_LBUTTONDOWN
                    | WM_LBUTTONUP
                    | WM_RBUTTONDOWN
                    | WM_MBUTTONDOWN
                    | WM_XBUTTONDOWN
                    | WM_MBUTTONUP
                    | WM_RBUTTONUP
                    | WM_XBUTTONUP
            ) {
                return true;
            }
        }
        let up = match m {
            WM_RBUTTONDOWN => WM_RBUTTONUP,
            WM_MBUTTONDOWN => WM_MBUTTONUP,
            WM_XBUTTONDOWN => WM_XBUTTONUP,
            _ => return false,
        };
        let (x, y) = self.xy(l);
        if self.home.active || !self.in_view(x, y) {
            return false;
        }
        let Some(key) = Key::mouse(m, w) else {
            return false;
        };
        let Some(mods) = Mods::current(w) else {
            return false;
        };
        let chord = Chord { key, mods };
        let mut binding = self.spaces.pen.button(chord);
        let mut pan_source = None;
        if binding == Native
            && key == Key::Right
            && matches!(mods, Mods::Plain | Mods::Ctrl)
            && !self.spaces.pen.driver_buttons
            && let Some(src) = (if mods == Mods::Ctrl {
                self.pen_keys.navigation.origin(x, y, true)
            } else {
                self.pen_keys.pen_origin(x, y)
            })
        {
            binding = self.spaces.pen.side_fallback(src, mods == Mods::Ctrl);
            if binding == Pan {
                pan_source = Some(src);
            }
        } else if binding == Native && key == Key::Right && mods == Mods::Plain
            && !(self.spaces.pen.driver_buttons && self.pen_keys.pen_origin(x, y).is_some())
        {
            binding = Pick;
        }
        self.pen_keys.note(format!(
            "{}  →  {}",
            chord.name(self.work.lang()),
            binding.label(self.work.lang())
        ));
        if binding == Native {
            return false;
        }
        if self.drag != Drag::Idle {
            return true;
        }
        if self.work.busy()
            || self.coach.is_some()
            || self.transform_ui.is_some()
            || self.liquify.is_some()
            || self.shapes.reviewing()
        {
            return false;
        }
        if binding == Erase {
            self.down(h, x as f32, y as f32, 1., true, Source::Mouse);
        } else if !self.start_binding(h, binding, x as f32, y as f32) {
            return false;
        }
        if self.drag != Drag::Idle {
            self.pen_keys.mouse_up = Some(up);
            self.pen_keys.pen_pan = pan_source;
            self.pen_keys.pan_motion = false;
            self.pen_keys.mouse_x = w >> 16;
            if !h.is_null() {
                SetCapture(h);
            }
        }
        true
    }
    pub(super) fn bound_wheel(
        &mut self,
        delta: i32,
        horizontal: bool,
        w: usize,
        x: i32,
        y: i32,
    ) -> bool {
        if self.home.active
            || self.drag != Drag::Idle
            || !self.in_view(x, y)
            || self.coach.is_some()
            || self.transform_ui.is_some()
            || self.liquify.is_some()
            || self.shapes.reviewing()
        {
            return false;
        }
        let Some(mods) = Mods::current(w) else {
            return false;
        };
        if matches!(mods, Mods::Plain | Mods::Ctrl) {
            if !horizontal
                && (self.spaces.pen.pan_wheels
                    || self.spaces.pen.scroll(Chord {
                        key: Key::Wheel,
                        mods,
                    }) == 0)
            {
                let src = if self.spaces.pen.pan_wheels {
                    Some(Source::Mouse)
                } else if self.spaces.pen.driver_buttons {
                    None
                } else if !self.spaces.pen.vertical_zoom {
                    self.pen_keys.navigation.origin(x, y, mods == Mods::Ctrl)
                } else {
                    self.pen_keys.navigation.wheel_origin(x, y)
                };
                let fallback = match src {
                    Some(Source::Mouse) => Pan,
                    Some(source) => self.spaces.pen.side_fallback(source, true),
                    None => Native,
                };
                match fallback {
                    Pan => {
                        self.pan_wheel_units(delta);
                        self.pen_keys.note(format!(
                            "{} {}  →  {}",
                            src.unwrap_or_default().name_for(self.work.lang()),
                            if self.work.lang() == Lang::Ja { "ホイール" } else { "Wheel" },
                            Pan.label(self.work.lang())
                        ));
                        return true;
                    }
                    Ignore => return true,
                    _ => {
                        self.pen_keys.note(format!(
                            "{} → {}",
                            Chord {
                                key: Key::Wheel,
                                mods
                            }
                            .name(self.work.lang()),
                            wheel_name(0, self.work.lang())
                        ));
                        return false;
                    }
                }
            }
            return self.wheel_input(delta, horizontal, mods == Mods::Ctrl)
                || self.horizontal_zoom(delta, horizontal, mods, x, y);
        }
        self.apply_scroll(delta, horizontal, mods)
            || self.horizontal_zoom(delta, horizontal, mods, x, y)
    }
    fn horizontal_zoom(
        &mut self,
        delta: i32,
        horizontal: bool,
        mods: Mods,
        x: i32,
        y: i32,
    ) -> bool {
        if horizontal
            && self.spaces.pen.scroll(Chord {
                key: Key::Horizontal,
                mods,
            }) == 4
        {
            self.zoom_to(x, y, self.spaces.pen.wheel_zoom(delta));
            return true;
        }
        false
    }
    pub(super) fn wheel_input(&mut self, delta: i32, horizontal: bool, ctrl: bool) -> bool {
        self.apply_scroll(
            delta,
            horizontal,
            if ctrl { Mods::Ctrl } else { Mods::Plain },
        )
    }
    fn apply_scroll(&mut self, delta: i32, horizontal: bool, mods: Mods) -> bool {
        let key = if horizontal {
            Key::Horizontal
        } else {
            Key::Wheel
        };
        let chord = Chord { key, mods };
        let option = self.spaces.pen.scroll(chord);
        self.pen_keys
            .note(format!("{}  {delta}", chord.name(self.work.lang())));
        let n = (delta as f32 * 0.4).round() as i32;
        match (option, horizontal) {
            (ROTATE_WHEEL, _) => self.rotate_view(self.spaces.pen.ring_rotation(delta as f32 / 8.)),
            (3, _) => (),
            (1, _) => self.pan.1 = self.pan.1.saturating_add(n),
            (2, false) => self.pan.0 = self.pan.0.saturating_add(n),
            (4, true) => return false,
            (_, true) => {
                // Match rc4.4's vertical gain. A single horizontal line
                // pulse is smaller than one pixel, so carry its fraction.
                let units = delta.saturating_mul(2)
                    .saturating_add(self.pen_keys.horizontal_remainder);
                self.pen_keys.horizontal_remainder = units % 5;
                self.pan.0 = self.pan.0.saturating_sub(units / 5);
            }
            _ => return false,
        }
        true
    }
}
