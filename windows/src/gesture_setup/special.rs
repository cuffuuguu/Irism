//! A focused, local practice pad. One row per signal, regardless of device.
//! Only explicitly assigned shortcuts are saved. No raw input log.
use super::*;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
pub(crate) mod ring;

const SIGNALS: i32 = 581;
const QUESTION_TEXT: i32 = 582;
const NOTE: i32 = 583;
const BASE: u32 = WM_APP + 0x3100;
pub(crate) fn title(l: Lang) -> &'static str {
    tr(
        l,
        [
            "試按特殊鍵",
            "试按特殊键",
            "特殊ボタンの設定",
            "Set up device buttons",
            "특수 버튼 설정",
        ],
    )
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Assignment {
    Keep,
    Button(Binding),
    Wheel(u8),
    Command(&'static str),
}
const COMMANDS: &[(&str, &[&str], [&str; 5])] = &[
    (
        "undo",
        &["CTRL+Z"],
        ["復原", "撤销", "取り消し", "Undo", "실행 취소"],
    ),
    (
        "redo",
        &["CTRL+Y", "CTRL+SHIFT+Z"],
        ["重做", "重做", "やり直し", "Redo", "다시 실행"],
    ),
    (
        "view.in",
        &["+", "CTRL++", "CTRL+NUM+"],
        ["放大", "放大", "拡大", "Zoom in", "확대"],
    ),
    (
        "view.out",
        &["-", "CTRL+-", "CTRL+NUM-"],
        ["縮小", "缩小", "縮小", "Zoom out", "축소"],
    ),
    (
        "view.left",
        &[],
        [
            "向左旋轉 15°",
            "向左旋转 15°",
            "左に 15° 回転",
            "Rotate left 15°",
            "왼쪽으로 15°",
        ],
    ),
    (
        "view.right",
        &[],
        [
            "向右旋轉 15°",
            "向右旋转 15°",
            "右に 15° 回転",
            "Rotate right 15°",
            "오른쪽으로 15°",
        ],
    ),
    (
        "view.fit",
        &["CTRL+0"],
        [
            "適合視窗",
            "适合窗口",
            "全体表示",
            "Fit canvas",
            "화면에 맞춤",
        ],
    ),
    (
        "view.actual",
        &["CTRL+1", "CTRL+ALT+0"],
        ["原寸", "原始大小", "等倍", "Actual size", "실제 크기"],
    ),
    (
        "view.flip",
        &["F"],
        [
            "翻轉檢視",
            "翻转视图",
            "左右反転表示",
            "Flip view",
            "좌우 반전",
        ],
    ),
    (
        "brush.less",
        &["["],
        [
            "縮小筆刷",
            "减小画笔",
            "ブラシを小さく",
            "Smaller brush",
            "브러시 축소",
        ],
    ),
    (
        "brush.more",
        &["]"],
        [
            "放大筆刷",
            "增大画笔",
            "ブラシを大きく",
            "Larger brush",
            "브러시 확대",
        ],
    ),
    (
        "tool.pan",
        &["H"],
        [
            "切換手形工具",
            "切换抓手",
            "手のひらツール",
            "Hand tool",
            "손바닥 도구",
        ],
    ),
    (
        "tool.rotate",
        &["R"],
        [
            "切換旋轉工具",
            "切换旋转工具",
            "回転ツール",
            "Rotate tool",
            "회전 도구",
        ],
    ),
    (
        "tool.pick",
        &["I"],
        [
            "切換滴管",
            "切换吸管",
            "スポイトツール",
            "Eyedropper",
            "스포이트",
        ],
    ),
    (
        "tool.erase",
        &["E"],
        ["橡皮擦", "橡皮擦", "消しゴム", "Eraser", "지우개"],
    ),
    (
        "color.swap",
        &["X"],
        [
            "交換顏色",
            "交换颜色",
            "描画色を入れ替え",
            "Swap colors",
            "색 바꾸기",
        ],
    ),
    (
        "menu.quick",
        &["F3"],
        [
            "快速存取",
            "快速访问",
            "クイックアクセス",
            "Quick access",
            "빠른 액세스",
        ],
    ),
];
fn assignment_name(l: Lang, a: Assignment) -> &'static str {
    use Assignment::*;
    match a {
        Keep => tr(
            l,
            [
                "沿用原設定",
                "沿用原设置",
                "現在の設定を維持",
                "Keep current",
                "현재 설정 유지",
            ],
        ),
        Command(id) => COMMANDS
            .iter()
            .find(|r| r.0 == id)
            .map_or("—", |r| tr(l, r.2)),
        Button(b) => match b {
            Binding::Native => tr(l, ["預設", "默认", "標準", "Default", "기본"]),
            Binding::Pan => tr(
                l,
                [
                    "按住平移",
                    "按住平移",
                    "押しながら移動",
                    "Hold to pan",
                    "누른 채 이동",
                ],
            ),
            Binding::Pick => tr(
                l,
                [
                    "按住取色",
                    "按住取色",
                    "押しながら色を取得",
                    "Hold to sample",
                    "누른 채 색 추출",
                ],
            ),
            Binding::Zoom => tr(
                l,
                [
                    "拖曳縮放",
                    "拖动缩放",
                    "ドラッグでズーム",
                    "Drag to zoom",
                    "드래그로 확대/축소",
                ],
            ),
            Binding::Rotate => tr(
                l,
                [
                    "拖曳旋轉",
                    "拖动旋转",
                    "ドラッグで回転",
                    "Drag to rotate",
                    "드래그로 회전",
                ],
            ),
            Binding::Ignore => tr(l, ["忽略", "忽略", "無効", "Ignore", "무시"]),
            Binding::Undo => assignment_name(l, Command("undo")),
            Binding::Redo => assignment_name(l, Command("redo")),
            Binding::Erase => assignment_name(l, Command("tool.erase")),
            Binding::Quick => assignment_name(l, Command("menu.quick")),
        },
        Wheel(code) => match code {
            1 => tr(
                l,
                [
                    "垂直平移",
                    "垂直平移",
                    "上下に移動",
                    "Pan vertically",
                    "세로 이동",
                ],
            ),
            2 => tr(
                l,
                [
                    "水平平移",
                    "水平平移",
                    "左右に移動",
                    "Pan horizontally",
                    "가로 이동",
                ],
            ),
            3 => assignment_name(l, Button(Binding::Ignore)),
            pen_keys::ROTATE_WHEEL => tr(
                l,
                [
                    "旋轉畫布",
                    "旋转画布",
                    "キャンバスを回転",
                    "Rotate canvas",
                    "캔버스 회전",
                ],
            ),
            _ => tr(l, ["縮放", "缩放", "ズーム", "Zoom", "확대/축소"]),
        },
    }
}

struct Entry {
    signal: Trigger,
    choice: Assignment,
}
struct Special {
    l: Lang,
    review: bool,
    nested: bool,
    live: Option<String>,
    original: Draft,
    rows: Vec<Entry>,
    selected: Option<usize>,
    mode: Mode,
    tablet: Option<tablet::Tablet>,
    progress: crate::onboarding::LibraryTitle,
}
impl Special {
    fn new(prefs: &Preferences, pen: &Bindings, mode: Mode) -> Self {
        Self {
            l: prefs.lang,
            review: false,
            nested: false,
            live: None,
            original: Draft::new(prefs, pen),
            rows: vec![],
            selected: None,
            mode,
            tablet: None,
            progress: Default::default(),
        }
    }
    fn blocked(&self, signal: &Trigger) -> bool {
        let cfg = &self.original.pen;
        match signal {
            Trigger::Pointer(c) if c.key.wheel() => {
                cfg.pan_wheels && c.key == Key::Wheel && matches!(c.mods, Mods::Plain | Mods::Ctrl)
            }
            Trigger::Pointer(c) if matches!(c.key, Key::Ink | Key::Win(_)) => {
                cfg.uses_driver_buttons()
            }
            _ => false,
        }
    }
    fn choices(&self, signal: &Trigger) -> Vec<Assignment> {
        use Assignment::*;
        let mut out = vec![Keep];
        if self.blocked(signal) {
            return out;
        }
        match signal {
            Trigger::Pointer(c) if c.key.wheel() => {
                let zoom = if c.key == Key::Horizontal { 4 } else { 0 };
                out.extend([zoom, 1, 2, pen_keys::ROTATE_WHEEL, 3].map(Wheel));
            }
            Trigger::Pointer(c) if c.key == Key::Space => {
                out.extend([Binding::Pan, Binding::Zoom, Binding::Rotate].map(Button))
            }
            Trigger::Pointer(_) => out.extend(
                [
                    Binding::Pick,
                    Binding::Pan,
                    Binding::Zoom,
                    Binding::Rotate,
                    Binding::Undo,
                    Binding::Redo,
                    Binding::Erase,
                    Binding::Quick,
                    Binding::Ignore,
                ]
                .map(Button),
            ),
            Trigger::Keyboard(_) => out.extend(COMMANDS.iter().map(|r| Command(r.0))),
            _ => {}
        }
        out
    }
    fn current(&self, t: &Trigger) -> String {
        let p = &self.original.pen;
        let a = match t {
            Trigger::Pointer(c) if c.key.wheel() => {
                let code = p.scroll(*c);
                if code == 0 && c.key == Key::Horizontal {
                    return tr(
                        self.l,
                        [
                            "水平平移",
                            "水平平移",
                            "左右に移動",
                            "Pan horizontally",
                            "가로 이동",
                        ],
                    )
                    .into();
                }
                Assignment::Wheel(code)
            }
            Trigger::Pointer(c) => Assignment::Button(match p.side_action(*c) {
                Binding::Native if c.key == Key::Right && c.mods == Mods::Plain => Binding::Pick,
                Binding::Native if matches!(c.key, Key::Middle | Key::Space) => Binding::Pan,
                other => other,
            }),
            Trigger::Keyboard(k) => {
                if let Some(cmd) = self.original.prefs.shortcut(k) {
                    return COMMANDS
                        .iter()
                        .find(|r| r.0 == cmd)
                        .map(|r| tr(self.l, r.2).to_owned())
                        .unwrap_or(cmd);
                }
                if !self.original.prefs.keys.contains_key(k) {
                    match k.as_str() {
                        "ALT+F13" | "ALT+F14" => {
                            let degrees = p.ring_rotation(if k == "ALT+F13" { -5. } else { 5. });
                            return format!("{} {}°", if degrees < 0. { "↶" } else { "↷" }, degrees.abs());
                        }
                        _ => {}
                    }
                }
                return tr(
                    self.l,
                    ["未指派", "未分配", "未割り当て", "Unassigned", "지정 안 됨"],
                )
                .into();
            }
            _ => Assignment::Keep,
        };
        assignment_name(self.l, a).into()
    }
    fn result(&self) -> Option<Draft> {
        let mut d = Draft::new(&self.original.prefs, &self.original.pen);
        for row in &self.rows {
            match (&row.signal, row.choice) {
                (_, Assignment::Keep) => {}
                (Trigger::Pointer(c), Assignment::Button(b)) => d.pen.set_button(*c, b),
                (Trigger::Pointer(c), Assignment::Wheel(code)) => {
                    d.pen.set_scroll(*c, code);
                }
                (Trigger::Keyboard(k), Assignment::Command(cmd)) => {
                    // Preserve existing keyboard aliases, including both redo shortcuts.
                    let aliases = COMMANDS.iter().find(|r| r.0 == cmd)?.1;
                    for &alias in aliases {
                        if self.original.prefs.shortcut(alias).as_deref() == Some(cmd) {
                            d.prefs
                                .keys
                                .entry(alias.to_owned())
                                .or_insert_with(|| cmd.to_owned());
                        }
                    }
                    d.prefs.keys.insert(k.clone(), cmd.to_owned());
                }
                _ => return None,
            }
        }
        (d.prefs.keys.len() <= 256).then_some(d)
    }
    fn form(&self) -> Form {
        let l = self.l;
        let mut f = Form::new(title(l), 434, 302);
        style::button(
            &mut f,
            IDCANCEL,
            [344, 12, 74, 18],
            tr(l, ["略過", "跳过", "スキップ", "Skip", "건너뛰기"]),
        );
        f.label(580,[16,42,402,25],tr(l,[
            "點一下試按區，依序按筆側鍵、板上快捷鍵或轉動觸控圈。可先全部試完，再逐一設定。",
            "单击测试区，依次按笔侧键、数位板按键或转动触控环。可以先全部试完，再逐个设置。",
            "テスト欄をクリックし、ペンやタブレットのボタン、ホイールを順に操作してください。後から一つずつ設定できます。",
            "Click the pad, then try each pen button, tablet key or dial. You can assign them afterwards.",
            "테스트 영역을 클릭하고 펜 버튼, 태블릿 키, 터치 링을 차례로 사용하세요. 나중에 하나씩 지정할 수 있습니다."
        ]));
        f.control(
            0x82,
            PAD,
            WS_TABSTOP | 0x010d,
            [16, 69, 402, 58],
            tr(
                l,
                ["試按區", "测试区", "テスト欄", "Test pad", "테스트 영역"],
            ),
        );
        f.label(
            584,
            [16, 137, 194, 14],
            tr(
                l,
                [
                    "收到的訊號",
                    "收到的信号",
                    "検出した入力",
                    "Detected inputs",
                    "감지된 입력",
                ],
            ),
        );
        f.control(
            0x83,
            SIGNALS,
            WS_TABSTOP | WS_BORDER | WS_VSCROLL | LBS_NOTIFY as u32 | LBS_NOINTEGRALHEIGHT as u32,
            [16, 153, 192, 99],
            "",
        );
        f.label(
            QUESTION_TEXT,
            [222, 137, 196, 14],
            tr(
                l,
                [
                    "你希望它做什麼？",
                    "你希望它做什么？",
                    "どの操作に使いますか？",
                    "What should it do?",
                    "어떤 동작을 할까요?",
                ],
            ),
        );
        combo(&mut f, CHOICE, 222, 153, 196);
        f.label(HINT, [222, 178, 196, 28], "");
        f.label(
            NOTE,
            [222, 206, 196, 47],
            tr(
                l,
                [
                    "相同訊號會共用設定。",
                    "相同信号会共用设置。",
                    "同じ入力には同じ設定が適用されます。",
                    "Identical inputs share one mapping.",
                    "같은 입력에는 동일한 설정이 적용됩니다.",
                ],
            ),
        );
        style::button(
            &mut f,
            RESET,
            [16, 268, 91, 22],
            tr(
                l,
                [
                    "清空本頁",
                    "清空本页",
                    "やり直す",
                    "Start over",
                    "다시 시작",
                ],
            ),
        );
        style::button(
            &mut f,
            ARM,
            [116, 268, 92, 22],
            tr(
                l,
                [
                    "繼續試按",
                    "继续测试",
                    "続けてテスト",
                    "Test more",
                    "계속 테스트",
                ],
            ),
        );
        style::button(
            &mut f,
            IDOK,
            [322, 268, 96, 22],
            tr(
                l,
                [
                    "儲存並完成",
                    "保存并完成",
                    "保存して完了",
                    "Save and finish",
                    "저장 후 완료",
                ],
            ),
        );
        style::button(
            &mut f,
            SKIP,
            [222, 268, 90, 22],
            tr(l, ["上一個", "上一个", "前の入力", "Previous", "이전 입력"]),
        );
        f
    }

    unsafe fn redraw(&self, h: HWND) {
        let l = self.l;
        SendDlgItemMessageW(h, SIGNALS, LB_RESETCONTENT, 0, 0);
        for row in &self.rows {
            let name = format!(
                "{}   →   {}",
                row.signal.name(l),
                if row.choice == Assignment::Keep {
                    self.current(&row.signal)
                } else {
                    assignment_name(l, row.choice).to_string()
                }
            );
            SendDlgItemMessageW(h, SIGNALS, LB_ADDSTRING, 0, wide(&name).as_ptr() as _);
        }
        enable(h, RESET, !self.rows.is_empty());
        let count = self.rows.len();
        let i = self.selected.unwrap_or(0);
        enable(h, SKIP, self.review && i > 0);
        enable(h, ARM, self.review);
        caption(
            h,
            IDOK,
            if count == 0 {
                tr(
                    l,
                    [
                        "開始試按",
                        "开始测试",
                        "テスト開始",
                        "Start test",
                        "테스트 시작",
                    ],
                )
            } else if !self.review {
                tr(
                    l,
                    [
                        "逐一設定",
                        "逐个设置",
                        "順番に設定",
                        "Assign actions",
                        "동작 지정",
                    ],
                )
            } else if i + 1 < count {
                tr(
                    l,
                    ["下一個", "下一个", "次の入力", "Next input", "다음 입력"],
                )
            } else if self.nested {
                tr(
                    l,
                    [
                        "帶回設定",
                        "返回设置",
                        "設定に戻る",
                        "Back to settings",
                        "설정에 반영",
                    ],
                )
            } else {
                tr(
                    l,
                    [
                        "儲存並完成",
                        "保存并完成",
                        "保存して完了",
                        "Save and finish",
                        "저장 후 완료",
                    ],
                )
            },
        );
        if self.review {
            caption(
                h,
                580,
                tr(
                    l,
                    [
                        "為每個訊號選擇動作。要保留原設定，直接前往下一個。",
                        "为每个信号选择操作。要保留原设置，直接前往下一个。",
                        "入力ごとに操作を選んでください。変更しない場合はそのまま次へ進みます。",
                        "Choose an action for each input. Move on to keep its current assignment.",
                        "입력마다 동작을 선택하세요. 그대로 두려면 다음으로 이동하세요.",
                    ],
                ),
            );
        }
        caption(
            h,
            QUESTION_TEXT,
            if self.review {
                tr(
                    l,
                    [
                        "你希望它做什麼？",
                        "你希望它做什么？",
                        "どの操作に使いますか？",
                        "What should it do?",
                        "어떤 동작을 할까요?",
                    ],
                )
            } else {
                tr(
                    l,
                    [
                        "試按完成後",
                        "测试完成后",
                        "テストが終わったら",
                        "When you finish testing",
                        "테스트를 마치면",
                    ],
                )
            },
        );
        ShowWindow(
            GetDlgItem(h, CHOICE),
            if self.review { SW_SHOWNA } else { SW_HIDE },
        );
        if !self.review {
            caption(
                h,
                HINT,
                tr(
                    l,
                    [
                        "按「逐一設定」選擇動作。",
                        "点击“逐个设置”选择操作。",
                        "「順番に設定」で操作を選びます。",
                        "Select Assign actions to continue.",
                        "동작 지정을 선택하세요.",
                    ],
                ),
            );
            caption(
                h,
                NOTE,
                tr(
                    l,
                    [
                        "同一個訊號只會列出一次。",
                        "同一信号只列出一次。",
                        "同じ入力は一つにまとめます。",
                        "Repeated signals share one row.",
                        "같은 입력은 한 번만 표시됩니다.",
                    ],
                ),
            );
            if count > 0 {
                SendDlgItemMessageW(h, SIGNALS, LB_SETCURSEL, i, 0);
            }
            InvalidateRect(GetDlgItem(h, PAD), null_mut(), 0);
            return;
        }
        if let Some(i) = self.selected {
            SendDlgItemMessageW(h, SIGNALS, LB_SETCURSEL, i, 0);
            let row = &self.rows[i];
            let choices = self.choices(&row.signal);
            let index = choices.iter().position(|a| *a == row.choice).unwrap_or(0);
            list(
                h,
                CHOICE,
                choices.iter().map(|a| assignment_name(l, *a).to_string()),
                index,
            );
            enable(h, CHOICE, choices.len() > 1);
            caption(
                h,
                HINT,
                &format!(
                    "{}   ·   {}",
                    tr(
                        l,
                        ["原設定", "原设置", "現在の設定", "Current", "현재 설정"]
                    ),
                    self.current(&row.signal)
                ),
            );
            caption(
                h,
                NOTE,
                if self.blocked(&row.signal) {
                    tr(
                        l,
                        [
                            "請先在「筆鍵與畫布操作」關閉「交給驅動」或「全部平移」。",
                            "请先关闭“交给驱动”或“全部平移”。",
                            "「ドライバーに任せる」または「移動のみ」を解除してください。",
                            "Switch off Driver or Pan all in Pen and canvas controls first.",
                            "먼저 드라이버 또는 모두 이동 설정을 해제하세요.",
                        ],
                    )
                } else if matches!(row.signal,Trigger::Pointer(c) if c.key.wheel()) {
                    tr(
                        l,
                        [
                            "滑鼠和觸控圈可能送出同一訊號。若需分開，請在驅動中改用不同快捷鍵。",
                            "鼠标和触控环可能发送同一信号。需要分开时，请在驱动中使用不同快捷键。",
                            "同じ入力のマウスとホイールは区別できません。別々に使う場合はドライバーで異なるキーを割り当ててください。",
                            "A mouse and dial can share this signal. To separate them, assign different keys in the driver.",
                            "마우스와 터치 링의 신호가 같다면 드라이버에서 서로 다른 키를 지정하세요.",
                        ],
                    )
                } else {
                    tr(
                        l,
                        [
                            "所有送出相同訊號的按鍵會一起變更。",
                            "所有发送相同信号的按键将一起更改。",
                            "同じ入力を送るすべてのボタンに適用されます。",
                            "All buttons that send this signal will change together.",
                            "같은 입력을 보내는 모든 버튼에 적용됩니다.",
                        ],
                    )
                },
            );
        } else {
            SendDlgItemMessageW(h, CHOICE, CB_RESETCONTENT, 0, 0);
            enable(h, CHOICE, false);
            caption(h, HINT, "");
            caption(h, NOTE, "");
        }
        InvalidateRect(GetDlgItem(h, PAD), null_mut(), 0);
    }
    unsafe fn detect(&mut self, h: HWND, t: Trigger) {
        if self.live.take().is_some() {
            InvalidateRect(GetDlgItem(h, PAD), null_mut(), 0);
        }
        if self.selected.is_some_and(|i| self.rows[i].signal == t) {
            return;
        }
        let i = if let Some(i) = self.rows.iter().position(|r| r.signal == t) {
            i
        } else {
            self.rows.push(Entry {
                signal: t,
                choice: Assignment::Keep,
            });
            self.rows.len() - 1
        };
        self.selected = Some(i);
        self.redraw(h);
    }
    unsafe fn input(&mut self, h: HWND, m: u32, w: usize, l: isize) {
        if self.review || GetFocus() != GetDlgItem(h, PAD) {
            return;
        }
        if matches!(m, WM_KEYDOWN | WM_SYSKEYDOWN) {
            let k = w as u16;
            if l & (1 << 30) != 0 || matches!(k, VK_LWIN | VK_RWIN) {
                return;
            }
            if matches!(k, VK_SHIFT | VK_CONTROL | VK_MENU) {
                let key = match k {
                    VK_SHIFT => "Shift",
                    VK_CONTROL => "Ctrl",
                    _ => "Alt",
                };
                self.live = Some(format!(
                    "{}   ·   {}",
                    key,
                    tr(
                        self.l,
                        ["修飾鍵", "修饰键", "修飾キー", "Modifier", "보조 키"]
                    )
                ));
                InvalidateRect(GetDlgItem(h, PAD), null_mut(), 0);
                return;
            }
            let Some(mods) = Mods::current(0) else {
                return;
            };
            if k == VK_SPACE && mods != Mods::Alt {
                self.detect(
                    h,
                    Trigger::Pointer(Chord {
                        key: Key::Space,
                        mods,
                    }),
                );
                return;
            }
            let alt = mods == Mods::Alt || m == WM_SYSKEYDOWN && l & (1 << 29) != 0;
            if alt && !(VK_F13..=VK_F24).contains(&k) {
                return;
            }
            if let Some(chord) = input::key_name(
                k,
                matches!(mods, Mods::Ctrl | Mods::CtrlShift),
                matches!(mods, Mods::Shift | Mods::CtrlShift),
                alt,
            ) {
                self.detect(h, Trigger::Keyboard(chord));
            }
            return;
        }
        let pad = GetDlgItem(h, PAD);
        let mut pos = POINT {
            x: l as i16 as i32,
            y: (l >> 16) as i16 as i32,
        };
        let (key, flags) = match m {
            tablet::PACKET => {
                let Some(r) = self.tablet.as_ref().and_then(|t| t.read_status(w, l)) else {
                    return;
                };
                if r.out_of_range || r.overflow || r.data.2 {
                    return;
                }
                pos = r.data.0;
                (Key::wintab(r.buttons), 0)
            }
            WM_POINTERUPDATE | WM_POINTERDOWN => {
                if self.mode == Mode::WinTab && self.tablet.is_some() {
                    return;
                }
                let mut p = POINTER_PEN_INFO::default();
                if GetPointerPenInfo(w as u16 as u32, &mut p) == 0
                    || p.pointerInfo.pointerFlags & POINTER_FLAG_CANCELED != 0
                    || p.penFlags & (PEN_FLAG_BARREL | PEN_FLAG_INVERTED | PEN_FLAG_ERASER)
                        != PEN_FLAG_BARREL
                {
                    return;
                }
                pos = p.pointerInfo.ptPixelLocation;
                (Some(Key::Ink), 0)
            }
            WM_HSCROLL | WM_VSCROLL
                if l == 0 && matches!(w as u16 as i32, SB_LINELEFT | SB_LINERIGHT) =>
            {
                if GetCursorPos(&mut pos) == 0 {
                    return;
                }
                (
                    Some(if m == WM_HSCROLL {
                        Key::Horizontal
                    } else {
                        Key::Wheel
                    }),
                    0,
                )
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => (Key::mouse(m, w), w),
            WM_POINTERWHEEL | WM_POINTERHWHEEL if w >> 16 != 0 => (
                Some(if m == WM_POINTERHWHEEL {
                    Key::Horizontal
                } else {
                    Key::Wheel
                }),
                0,
            ),
            WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN => {
                if ClientToScreen(pad, &mut pos) == 0 {
                    return;
                }
                (Key::mouse(m, w), w)
            }
            _ => return,
        };
        let mut area = RECT::default();
        if GetWindowRect(pad, &mut area) == 0 || !hit(area, pos.x, pos.y) {
            return;
        }
        if let (Some(key), Some(mods)) = (key, Mods::current(flags)) {
            let t = Trigger::Pointer(Chord { key, mods });
            if key.wheel() {
                let positive = if matches!(m, WM_HSCROLL | WM_VSCROLL) {
                    (w as u16 as i32 == SB_LINERIGHT) == (key == Key::Horizontal)
                } else {
                    (w >> 16) as i16 > 0
                };
                let arrow = match (key, positive) {
                    (Key::Horizontal, true) => "→",
                    (Key::Horizontal, false) => "←",
                    (_, true) => "↑",
                    _ => "↓",
                };
                let text = format!("{}   {arrow}", t.name(self.l));
                if self.live.as_ref() == Some(&text) {
                    return;
                }
                self.detect(h, t);
                self.live = Some(text);
                InvalidateRect(pad, null_mut(), 0);
            } else {
                self.detect(h, t);
            }
        }
    }
}
unsafe extern "system" fn procedure(
    pad: HWND,
    m: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    match m {
        WM_NCDESTROY => {
            RemoveWindowSubclass(pad, Some(procedure), id);
        }
        WM_SETFOCUS | WM_KILLFOCUS => {
            InvalidateRect(pad, null_mut(), 0);
        }
        WM_LBUTTONDOWN => {
            SetFocus(pad);
            return 0;
        }
        WM_GETDLGCODE if !matches!(w as u16, VK_TAB | VK_RETURN | VK_ESCAPE) => {
            return DLGC_WANTMESSAGE as isize;
        }
        WM_CHAR | WM_CONTEXTMENU => return 0,
        WM_KEYDOWN if matches!(w as u16, VK_TAB | VK_RETURN | VK_ESCAPE) => {}
        WM_SYSKEYDOWN if w as u16 != VK_MENU && !(VK_F13..=VK_F24).contains(&(w as u16)) => {}
        WM_KEYDOWN | WM_SYSKEYDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
        | WM_MOUSEWHEEL | WM_MOUSEHWHEEL | WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERWHEEL
        | WM_POINTERHWHEEL => {
            SendMessageW(GetParent(pad), BASE + m, w, l);
            return 1;
        }
        _ => {}
    }
    DefSubclassProc(pad, m, w, l)
}
impl Panel for Special {
    unsafe fn event(&mut self, h: HWND, m: u32, w: usize, l: isize) -> isize {
        let lang = self.l;
        match m {
            WM_INITDIALOG => {
                self.progress.attach(h);
                let pad = GetDlgItem(h, PAD);
                if SetWindowSubclass(pad, Some(procedure), 1, 0) == 0 {
                    EndDialog(h, 0);
                    return 1;
                }
                if self.mode != Mode::Ink {
                    self.tablet = tablet::Tablet::new(h).filter(|t| t.active(true));
                }
                self.redraw(h);
                SetFocus(GetDlgItem(h, IDOK));
                return 0;
            }
            WM_TIMER if w == crate::onboarding::LIBRARY_TIMER => self.progress.update(h),
            WM_ACTIVATE if w as u16 == 0 => {
                if GetFocus() == GetDlgItem(h, PAD) {
                    SetFocus(null_mut());
                }
            }
            WM_DESTROY => {
                self.tablet = None;
            }
            WM_CLOSE => {
                EndDialog(h, 0);
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut ps);
                style::heading(h, dc, title(lang), 4);
                EndPaint(h, &ps);
            }
            WM_DRAWITEM if l != 0 => {
                let id = w as i32;
                if id == PAD {
                    let it = &*(l as *const DRAWITEMSTRUCT);
                    let on = GetFocus() == it.hwndItem;
                    let color = if on || self.review {
                        style::ACCENT
                    } else {
                        style::MUTED
                    };
                    paint::fill(it.hDC, it.rcItem, style::CARD);
                    let text = if self.review
                        && let Some(i) = self.selected
                    {
                        format!(
                            "{} / {}    ·    {}",
                            i + 1,
                            self.rows.len(),
                            self.rows[i].signal.name(lang)
                        )
                    } else if !on {
                        tr(
                            lang,
                            [
                                "點此試按",
                                "点击测试",
                                "クリックしてテスト",
                                "Click to test",
                                "클릭하여 테스트",
                            ],
                        )
                        .to_owned()
                    } else if let Some(live) = &self.live {
                        live.clone()
                    } else if let Some(i) = self.selected {
                        self.rows[i].signal.name(lang)
                    } else {
                        tr(
                            lang,
                            [
                                "請按鍵或轉動觸控圈",
                                "请按键或转动触控环",
                                "ボタンを押すかホイールを回してください",
                                "Press a button or turn the dial",
                                "버튼을 누르거나 링을 돌리세요",
                            ],
                        )
                        .to_owned()
                    };
                    let saved = SaveDC(it.hDC);
                    SetBkMode(it.hDC, TRANSPARENT as _);
                    paint::label(
                        it.hDC,
                        it.rcItem,
                        &text,
                        color,
                        style::px(h, 12),
                        true,
                        true,
                    );
                    RestoreDC(it.hDC, saved);
                } else {
                    style::draw_button(h, l, id == IDOK, false);
                }
            }
            WM_COMMAND if w >> 16 == LBN_SELCHANGE as usize && w as u16 as i32 == SIGNALS => {
                let i = SendDlgItemMessageW(h, SIGNALS, LB_GETCURSEL, 0, 0) as usize;
                if i < self.rows.len() {
                    self.selected = Some(i);
                    self.review = true;
                    self.redraw(h);
                }
            }
            WM_COMMAND if w >> 16 == CBN_SELCHANGE as usize && w as u16 as i32 == CHOICE => {
                if self.review
                    && let Some(i) = self.selected
                {
                    let k = SendDlgItemMessageW(h, CHOICE, CB_GETCURSEL, 0, 0) as usize;
                    if let Some(&choice) = self.choices(&self.rows[i].signal).get(k) {
                        self.rows[i].choice = choice;
                        self.redraw(h);
                    }
                }
            }
            WM_COMMAND if w >> 16 == 0 => match w as i32 {
                ARM | RESET => {
                    self.live = None;
                    self.review = false;
                    if w as i32 == RESET {
                        self.rows.clear();
                        self.selected = None;
                    }
                    caption(
                        h,
                        580,
                        tr(
                            lang,
                            [
                                "請在試按區繼續按鍵或轉動觸控圈。",
                                "请在测试区继续按键或转动触控环。",
                                "テスト欄でボタンやホイールを操作してください。",
                                "Try more buttons or dials over the test pad.",
                                "테스트 영역에서 버튼이나 링을 사용하세요.",
                            ],
                        ),
                    );
                    self.redraw(h);
                    SetFocus(GetDlgItem(h, PAD));
                }
                SKIP if self.review => {
                    self.selected = Some(self.selected.unwrap_or(0).saturating_sub(1));
                    self.redraw(h);
                }
                IDOK => {
                    if self.rows.is_empty() {
                        SetFocus(GetDlgItem(h, PAD));
                    } else if !self.review || self.selected.unwrap_or(0) + 1 < self.rows.len() {
                        self.selected = Some(if self.review {
                            self.selected.unwrap_or(0) + 1
                        } else {
                            0
                        });
                        self.review = true;
                        self.redraw(h);
                        SetFocus(GetDlgItem(h, IDOK));
                    } else if self.result().is_none() {
                        caption(h, NOTE, &words::issue(lang, Issue::Full));
                    } else {
                        EndDialog(h, 1);
                    }
                }
                IDCANCEL => {
                    EndDialog(h, 0);
                }
                _ => return 0,
            },
            _ if (BASE..=BASE + WM_POINTERHWHEEL).contains(&m) => self.input(h, m - BASE, w, l),
            tablet::PACKET
            | WM_MOUSEWHEEL
            | WM_MOUSEHWHEEL
            | WM_POINTERWHEEL
            | WM_POINTERHWHEEL
            | WM_HSCROLL
            | WM_VSCROLL
            | WM_POINTERDOWN
            | WM_POINTERUPDATE => {
                if GetForegroundWindow() != h {
                    return 0;
                }
                self.input(h, m, w, l);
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
    mode: Mode,
    nested: bool,
    progress: onboarding::LibraryTitle,
) -> Result<bool, String> {
    let mut ui = Special::new(prefs, pen, mode);
    ui.nested = nested;
    ui.progress=progress;
    if onboarding::present(h,ui.form(),&mut ui)? == 1
        && let Some(draft) = ui.result()
    {
        let (p, b) = draft.result();
        prefs.keys = p.keys;
        *pen = b;
        return Ok(true);
    }
    Ok(false)
}
