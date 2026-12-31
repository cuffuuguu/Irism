//! Wheel and keyboard signals share the existing bindings and practice pad.
//! Never infer the brand, change a driver profile, or save a raw input stream.
use super::*;
use pen_keys::{ROTATE_WHEEL, SPEEDS};

pub(crate) const SPEED: i32 = 601;
const ZOOM_MODE: i32 = 602;
const ROTATE_MODE: i32 = 603;
const RECEIVED: i32 = 604;
const READOUT: i32 = 605;
const REVERSE: i32 = 608;
const VERTICAL_ZOOM: i32 = 609;

pub(crate) fn title(l: Lang) -> &'static str {
    tr(
        l,
        [
            "滑動圈設定",
            "触控环设置",
            "タッチホイールの設定",
            "Touch ring and dial",
            "터치 링 설정",
        ],
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DialMode {
    Zoom,
    Rotate,
}

struct Ring {
    mode: DialMode,
    mapping: Special,
    preview: Preview,
    guided: bool,
}

impl Ring {
    fn new(prefs: &Preferences, pen: &Bindings, guided: bool) -> Self {
        let vertical = Chord {
            key: Key::Wheel,
            mods: Mods::Plain,
        };
        Self {
            mode: if pen.scroll(vertical) == ROTATE_WHEEL {
                DialMode::Rotate
            } else {
                DialMode::Zoom
            },
            mapping: Special::new(prefs, pen, Mode::Auto),
            preview: Preview::default(),
            guided,
        }
    }

    fn form(&self) -> Form {
        let l = self.mapping.l;
        let mut f = Form::new(title(l), 434, 302);
        let skip = if self.guided {
            tr(l, ["略過", "跳过", "スキップ", "Skip", "건너뛰기"])
        } else {
            tr(l, ["取消", "取消", "キャンセル", "Cancel", "취소"])
        };
        style::button(&mut f, IDCANCEL, [344, 12, 74, 18], skip);
        f.label(
            606,
            [247, 43, 171, 22],
            tr(
                l,
                [
                    "你現在的滑動圈模式是？",
                    "你现在的触控环模式是？",
                    "今のタッチホイールのモードは？",
                    "Which dial mode are you using?",
                    "현재 터치 링 모드는 무엇인가요?",
                ],
            ),
        );
        style::button(
            &mut f,
            ZOOM_MODE,
            [247, 66, 83, 24],
            tr(l, ["縮放", "缩放", "ズーム", "Zoom", "확대/축소"]),
        );
        style::button(
            &mut f,
            ROTATE_MODE,
            [335, 66, 83, 24],
            tr(l, ["旋轉", "旋转", "回転", "Rotate", "회전"]),
        );
        f.label(
            607,
            [247, 99, 82, 14],
            tr(l, ["方向", "方向", "方向", "Direction", "방향"]),
        );
        f.label(
            610,
            [335, 99, 83, 14],
            tr(l, ["速度", "速度", "速度", "Speed", "속도"]),
        );
        style::button(&mut f, REVERSE, [247, 114, 83, 22], "");
        combo(&mut f, SPEED, 335, 117, 83);
        f.label(
            611,
            [247, 149, 171, 15],
            tr(
                l,
                [
                    "檔位訊號與動作",
                    "档位信号和操作",
                    "モード別の入力と操作",
                    "Input and action",
                    "입력 및 동작",
                ],
            ),
        );
        combo(&mut f, SIGNALS, 247, 165, 171);
        combo(&mut f, CHOICE, 247, 187, 171);
        f.label(NOTE, [247, 211, 171, 48], "");
        f.label(
            HINT,
            [16, 43, 219, 21],
            tr(
                l,
                [
                    "在圖上往兩個方向試轉。",
                    "在图上向两个方向试转。",
                    "絵の上で左右に回してみましょう。",
                    "Turn the dial both ways over the preview.",
                    "그림 위에서 링을 양방향으로 돌려 보세요.",
                ],
            ),
        );
        f.control(
            0x82,
            PAD,
            WS_TABSTOP | 0x010d,
            [16, 66, 219, 144],
            tr(
                l,
                ["試轉區", "测试区", "プレビュー", "Preview", "미리 보기"],
            ),
        );
        f.label(READOUT, [16, 216, 93, 15], "");
        f.label(RECEIVED, [109, 216, 127, 15], "");
        style::button(&mut f, VERTICAL_ZOOM, [16, 235, 219, 21], "");
        style::button(
            &mut f,
            RESET_PAD,
            [16, 268, 100, 22],
            tr(
                l,
                [
                    "重設預覽",
                    "重置预览",
                    "プレビューをリセット",
                    "Reset preview",
                    "미리 보기 초기화",
                ],
            ),
        );
        style::button(
            &mut f,
            IDOK,
            [318, 268, 100, 22],
            if self.guided {
                tr(
                    l,
                    [
                        "儲存並繼續",
                        "保存并继续",
                        "保存して次へ",
                        "Save and continue",
                        "저장 후 계속",
                    ],
                )
            } else {
                tr(l, ["確定", "确定", "OK", "OK", "확인"])
            },
        );
        f
    }

    fn choices(&self, t: &Trigger) -> Vec<Assignment> {
        use Assignment::*;
        match t {
            Trigger::Keyboard(_) => vec![
                Keep,
                Command("view.in"),
                Command("view.out"),
                Command("view.left"),
                Command("view.right"),
                Command("brush.less"),
                Command("brush.more"),
                Command("undo"),
                Command("redo"),
            ],
            _ => self.mapping.choices(t),
        }
    }

    fn result(&self) -> Option<Draft> {
        let mut draft = self.mapping.result()?;
        // A keyboard shortcut used outside this page keeps its usual increments.
        for row in &self.mapping.rows {
            if let (Trigger::Keyboard(key), Assignment::Command(cmd)) = (&row.signal, row.choice) {
                if draft.pen.dial_step(cmd).is_some() {
                    draft.pen.ring_keys.insert(key.clone(), cmd.into());
                } else {
                    draft.pen.ring_keys.remove(key);
                }
            }
        }
        draft
            .pen
            .ring_keys
            .retain(|k, v| draft.prefs.keys.get(k) == Some(v));
        Some(draft)
    }

    fn selected(&self) -> &Entry {
        &self.mapping.rows[self.mapping.selected.unwrap()]
    }

    fn action_label(&self, assignment: Assignment) -> String {
        let pen = &self.mapping.original.pen;
        if let Assignment::Command(cmd @ ("view.left" | "view.right")) = assignment {
            let step = pen.ring_rotation(if cmd == "view.left" { -15. } else { 15. });
            return format!("{} {}°", if step < 0. { "↶" } else { "↷" }, step.abs());
        }
        if let Assignment::Command(cmd @ ("view.in" | "view.out")) = assignment
            && pen.reverse_zoom
        {
            return assignment_name(
                self.mapping.l,
                Assignment::Command(if cmd == "view.in" {
                    "view.out"
                } else {
                    "view.in"
                }),
            )
            .to_owned();
        }
        assignment_name(self.mapping.l, assignment).to_owned()
    }

    fn current_label(&self, signal: &Trigger) -> String {
        if let Trigger::Keyboard(k) = signal
            && let Some(cmd) = self.mapping.original.pen.ring_keys.get(k)
            && self.mapping.original.prefs.keys.get(k) == Some(cmd)
            && let Some(entry) = COMMANDS.iter().find(|e| e.0 == cmd)
        {
            return self.action_label(Assignment::Command(entry.0));
        }
        self.mapping.current(signal)
    }

    unsafe fn signals(&self, h: HWND) {
        let lang = self.mapping.l;
        list(
            h,
            SIGNALS,
            self.mapping.rows.iter().map(|row| {
                let name = row.signal.name(lang);
                let action = if row.choice == Assignment::Keep {
                    self.current_label(&row.signal)
                } else {
                    self.action_label(row.choice)
                };
                format!("{name}  →  {action}")
            }),
            self.mapping.selected.unwrap(),
        );
    }

    unsafe fn refresh(&self, h: HWND) {
        self.signals(h);
        let l = self.mapping.l;
        let pen = &self.mapping.original.pen;
        let row = self.selected();
        let t = &row.signal;
        let options = self.choices(t);
        let current = self.current_label(t);
        let index = options.iter().position(|v| *v == row.choice).unwrap_or(0);
        list(
            h,
            CHOICE,
            options.iter().map(|&a| {
                if a == Assignment::Keep {
                    format!("{} · {current}", assignment_name(l, a))
                } else {
                    self.action_label(a)
                }
            }),
            index,
        );
        enable(h, CHOICE, options.len() > 1);
        // Reading the mode never writes a preference or assigns a signal.
        let (reversed, speed) = match self.mode {
            DialMode::Zoom => (pen.reverse_zoom, pen.zoom_percent()),
            DialMode::Rotate => (pen.reverse_rotation, pen.rotation_percent()),
        };
        let speed_index = SPEEDS.iter().position(|v| *v == speed).unwrap();
        SendDlgItemMessageW(h, SPEED, CB_SETCURSEL, speed_index, 0);
        caption(
            h,
            REVERSE,
            if reversed {
                tr(
                    l,
                    [
                        "反向 · 開",
                        "反向 · 开",
                        "反転・オン",
                        "Reverse · On",
                        "반전 · 켜짐",
                    ],
                )
            } else {
                tr(
                    l,
                    [
                        "反向 · 關",
                        "反向 · 关",
                        "反転・オフ",
                        "Reverse · Off",
                        "반전 · 꺼짐",
                    ],
                )
            },
        );
        let note = if self.mapping.blocked(t) {
            tr(
                l,
                [
                    "已啟用「全部平移」，請先在筆鍵設定中關閉。",
                    "已启用“全部平移”，请先在笔键设置中关闭。",
                    "ペンの設定で「すべて移動」を解除してください。",
                    "Turn off Pan all wheels in Pen settings first.",
                    "펜 설정에서 모든 휠 이동을 먼저 끄세요.",
                ],
            )
        } else if matches!(t, Trigger::Keyboard(_)) {
            tr(
                l,
                [
                    "此檔位送出快捷鍵。往兩個方向各轉一次，分別選擇動作。",
                    "此模式发送快捷键。向两个方向各转一次，分别选择操作。",
                    "キー入力です。左右に回して各キーの操作を選べます。",
                    "This mode sends keys. Turn each way and assign its action.",
                    "키 입력입니다. 양방향으로 돌려 각각 동작을 지정하세요.",
                ],
            )
        } else {
            tr(
                l,
                [
                    "換檔後再試轉。相同訊號會共用動作。",
                    "换档后再试转。相同信号共用操作。",
                    "モードを変えて試せます。同じ入力には同じ操作が割り当てられます。",
                    "Try each mode. Identical signals share one action.",
                    "모드를 바꿔 보세요. 같은 신호는 동작을 공유합니다.",
                ],
            )
        };
        caption(h, NOTE, note);
        let axis = if pen.vertical_zoom {
            tr(
                l,
                [
                    "純垂直捲動縮放 · 雙軸平移",
                    "纯垂直滚动缩放 · 双轴平移",
                    "縦スクロールでズーム・2軸で移動",
                    "Vertical scroll zooms · Two axes pan",
                    "세로 스크롤로 확대/축소 · 두 축으로 이동",
                ],
            )
        } else {
            tr(
                l,
                [
                    "有筆時 · 筆側鍵優先",
                    "有笔时 · 笔侧键优先",
                    "ペン検出時・サイドボタン優先",
                    "Pen nearby · Prefer pen button",
                    "펜 감지 시 · 펜 버튼 우선",
                ],
            )
        };
        caption(h, VERTICAL_ZOOM, axis);
        enable(
            h,
            VERTICAL_ZOOM,
            !pen.pan_wheels
                && !pen.uses_driver_buttons()
                && pen.scroll(Chord {
                    key: Key::Wheel,
                    mods: Mods::Plain,
                }) == 0,
        );
        for id in [ZOOM_MODE, ROTATE_MODE, REVERSE, VERTICAL_ZOOM] {
            InvalidateRect(GetDlgItem(h, id), null_mut(), 0);
        }
    }

    unsafe fn show_preview(&self, h: HWND) {
        caption(h, READOUT, &self.preview.dial_readout());
        InvalidateRect(GetDlgItem(h, PAD), null_mut(), 0);
    }

    fn sample(&mut self, delta: i32) {
        let row = self.selected();
        let pen = &self.mapping.original.pen;
        let prefs = &self.mapping.original.prefs;
        match &row.signal {
            Trigger::Pointer(c) => {
                let code = if self.mapping.blocked(&row.signal) {
                    1
                } else if let Assignment::Wheel(v) = row.choice {
                    v
                } else {
                    pen.scroll(*c)
                };
                let horizontal = c.key == Key::Horizontal;
                let (action, x) = match code {
                    ROTATE_WHEEL => (Action::Rotate, false),
                    1 => (Action::Pan, false),
                    2 => (Action::Pan, true),
                    0 if horizontal => (Action::Pan, true),
                    3 => return,
                    _ => (Action::Zoom, false),
                };
                self.preview.wheel(action, delta, x, pen);
            }
            Trigger::Keyboard(k) => {
                let cmd = if let Assignment::Command(id) = row.choice {
                    Some(id.to_owned())
                } else {
                    prefs.shortcut(k)
                };
                let dial = matches!(row.choice, Assignment::Command(_))
                    || pen
                        .ring_keys
                        .get(k)
                        .is_some_and(|id| Some(id) == cmd.as_ref());
                if dial
                    && let Some((factor, degrees)) = cmd.as_deref().and_then(|id| pen.dial_step(id))
                {
                    self.preview.dial_step(factor, degrees);
                    return;
                }
                let (scale, angle) = match cmd.as_deref() {
                    Some("view.in") => (1.25, 0.),
                    Some("view.out") => (0.8, 0.),
                    Some("view.left") => (1., -15.),
                    Some("view.right") => (1., 15.),
                    None if !prefs.keys.contains_key(k) && k == "ALT+F13" => {
                        (1., pen.ring_rotation(-5.))
                    }
                    None if !prefs.keys.contains_key(k) && k == "ALT+F14" => {
                        (1., pen.ring_rotation(5.))
                    }
                    _ => return,
                };
                self.preview.dial_step(scale, angle);
            }
            _ => {}
        }
    }

    unsafe fn receive(&mut self, h: HWND, t: Trigger, delta: i32) {
        let i = match self.mapping.rows.iter().position(|r| r.signal == t) {
            Some(i) => i,
            None if self.mapping.rows.len() < 32 => {
                self.mapping.rows.push(Entry {
                    signal: t,
                    choice: Assignment::Keep,
                });
                self.mapping.rows.len() - 1
            }
            None => return,
        };
        if self.mapping.selected != Some(i) {
            self.mapping.selected = Some(i);
            self.refresh(h);
        }
        let signal = &self.selected().signal;
        let arrow = match signal {
            Trigger::Pointer(c) if c.key == Key::Horizontal => {
                if delta > 0 {
                    " →"
                } else {
                    " ←"
                }
            }
            Trigger::Pointer(_) => {
                if delta > 0 {
                    " ↑"
                } else {
                    " ↓"
                }
            }
            _ => "",
        };
        caption(
            h,
            RECEIVED,
            &format!("{}{arrow}", signal.name(self.mapping.l)),
        );
        self.sample(delta);
        self.show_preview(h);
    }

    unsafe fn input(&mut self, h: HWND, m: u32, w: usize, l: isize) {
        let pad = GetDlgItem(h, PAD);
        if GetFocus() != pad {
            return;
        }
        if matches!(m, WM_KEYDOWN | WM_SYSKEYDOWN) {
            let k = w as u16;
            if matches!(
                k,
                VK_SHIFT
                    | VK_CONTROL
                    | VK_MENU
                    | VK_SPACE
                    | VK_LWIN
                    | VK_RWIN
                    | VK_ESCAPE
                    | VK_TAB
                    | VK_RETURN
            ) {
                return;
            }
            let Some(mods) = Mods::current(0) else { return };
            let alt = mods == Mods::Alt || (m == WM_SYSKEYDOWN && l & (1 << 29) != 0);
            if alt && !(VK_F13..=VK_F24).contains(&k) {
                return;
            }
            if let Some(key) = input::key_name(
                k,
                matches!(mods, Mods::Ctrl | Mods::CtrlShift),
                matches!(mods, Mods::Shift | Mods::CtrlShift),
                alt,
            ) {
                self.receive(h, Trigger::Keyboard(key), 0);
            }
        } else if matches!(
            m,
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL | WM_POINTERWHEEL | WM_POINTERHWHEEL
        ) {
            let mut area = RECT::default();
            let delta = (w >> 16) as i16 as i32;
            if delta == 0
                || GetWindowRect(pad, &mut area) == 0
                || !hit(area, l as i16 as i32, (l >> 16) as i16 as i32)
            {
                return;
            }
            let flags = if matches!(m, WM_MOUSEWHEEL | WM_MOUSEHWHEEL) {
                w
            } else {
                0
            };
            let Some(mods) = Mods::current(flags) else {
                return;
            };
            let key = if matches!(m, WM_MOUSEHWHEEL | WM_POINTERHWHEEL) {
                Key::Horizontal
            } else {
                Key::Wheel
            };
            self.receive(h, Trigger::Pointer(Chord { key, mods }), delta);
        }
    }
}

impl Panel for Ring {
    unsafe fn event(&mut self, h: HWND, m: u32, w: usize, l: isize) -> isize {
        let lang = self.mapping.l;
        let pad = GetDlgItem(h, PAD);
        match m {
            WM_INITDIALOG => {
                self.mapping.progress.attach(h);
                if SetWindowSubclass(pad, Some(procedure), 1, 0) == 0 {
                    EndDialog(h, 0);
                    return 1;
                }
                list(h, SPEED, SPEEDS.iter().map(|v| format!("{v}%")), 0);
                self.mapping.rows.push(Entry {
                    signal: Trigger::Pointer(Chord {
                        key: Key::Wheel,
                        mods: Mods::Plain,
                    }),
                    choice: Assignment::Keep,
                });
                self.mapping.selected = Some(0);
                self.refresh(h);
                caption(h, RECEIVED, &self.selected().signal.name(lang));
                self.show_preview(h);
                SetFocus(pad);
                return 0;
            }
            WM_TIMER if w == onboarding::LIBRARY_TIMER => self.mapping.progress.update(h),
            WM_CLOSE => {
                EndDialog(h, 0);
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut ps);
                if self.guided {
                    style::heading(h, dc, title(lang), 3);
                } else {
                    let saved = SaveDC(dc);
                    SetBkMode(dc, TRANSPARENT as _);
                    paint::label(
                        dc,
                        style::area(h, [16, 10, 300, 24]),
                        title(lang),
                        style::TEXT,
                        style::px(h, 13),
                        true,
                        false,
                    );
                    RestoreDC(dc, saved);
                }
                EndPaint(h, &ps);
            }
            WM_DRAWITEM if l != 0 => {
                let id = w as i32;
                if id == PAD {
                    let action = match self.mode {
                        DialMode::Zoom => Action::Zoom,
                        DialMode::Rotate => Action::Rotate,
                    };
                    self.preview
                        .draw(h, &*(l as *const DRAWITEMSTRUCT), lang, action, false);
                } else {
                    let pen = &self.mapping.original.pen;
                    let selected = match id {
                        ZOOM_MODE => self.mode == DialMode::Zoom,
                        ROTATE_MODE => self.mode == DialMode::Rotate,
                        REVERSE => match self.mode {
                            DialMode::Zoom => pen.reverse_zoom,
                            DialMode::Rotate => pen.reverse_rotation,
                        },
                        VERTICAL_ZOOM => pen.vertical_zoom,
                        _ => false,
                    };
                    style::draw_button(h, l, id == IDOK, selected);
                }
            }
            WM_COMMAND if w >> 16 == CBN_SELCHANGE as usize => {
                let id = w as u16 as i32;
                let idx = SendDlgItemMessageW(h, id, CB_GETCURSEL, 0, 0) as usize;
                if id == SIGNALS && idx < self.mapping.rows.len() {
                    self.mapping.selected = Some(idx);
                    self.refresh(h);
                    caption(h, RECEIVED, &self.selected().signal.name(lang));
                } else if id == SPEED
                    && let Some(speed) = SPEEDS.get(idx)
                {
                    let pen = &mut self.mapping.original.pen;
                    match self.mode {
                        DialMode::Zoom => pen.zoom_percent = *speed,
                        DialMode::Rotate => pen.rotation_percent = *speed,
                    }
                    self.refresh(h);
                } else if id == CHOICE
                    && let Some(i) = self.mapping.selected
                    && let Some(&a) = self.choices(&self.selected().signal).get(idx)
                {
                    self.mapping.rows[i].choice = a;
                    self.signals(h);
                }
                SetFocus(pad);
            }
            WM_COMMAND if w >> 16 == 0 => {
                let pen = &mut self.mapping.original.pen;
                match w as i32 {
                    IDCANCEL => {
                        EndDialog(h, 0);
                        return 1;
                    }
                    IDOK => {
                        if self.result().is_some() {
                            EndDialog(h, 1);
                        } else {
                            caption(h, NOTE, &words::issue(lang, Issue::Full));
                        }
                        return 1;
                    }
                    RESET_PAD => self.preview = Preview::default(),
                    ZOOM_MODE => self.mode = DialMode::Zoom,
                    ROTATE_MODE => self.mode = DialMode::Rotate,
                    REVERSE => match self.mode {
                        DialMode::Zoom => pen.reverse_zoom = !pen.reverse_zoom,
                        DialMode::Rotate => pen.reverse_rotation = !pen.reverse_rotation,
                    },
                    VERTICAL_ZOOM => pen.vertical_zoom = !pen.vertical_zoom,
                    _ => return 0,
                }
                self.refresh(h);
                self.show_preview(h);
                SetFocus(pad);
            }
            _ if (BASE..=BASE + WM_POINTERHWHEEL).contains(&m) => self.input(h, m - BASE, w, l),
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL | WM_POINTERWHEEL | WM_POINTERHWHEEL
                if GetForegroundWindow() == h =>
            {
                self.input(h, m, w, l)
            }
            _ => return 0,
        }
        1
    }
}

pub(crate) unsafe fn edit(
    h: HWND,
    prefs: &mut Preferences,
    pen: &mut Bindings,
    guided: bool,
    progress: onboarding::LibraryTitle,
) -> Result<bool, String> {
    let mut page = Ring::new(prefs, pen, guided);
    page.mapping.progress = progress;
    if onboarding::present(h, page.form(), &mut page)? != 1 {
        return Ok(false);
    }
    let Some(d) = page.result() else {
        return Ok(false);
    };
    let changed = prefs.keys != d.prefs.keys || *pen != d.pen;
    prefs.keys = d.prefs.keys;
    *pen = d.pen;
    Ok(changed)
}
