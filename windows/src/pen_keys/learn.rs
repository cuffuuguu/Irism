//! Opt-in, local to this dialog. Only a recognised pointing-device event
//! inside the capture area can select a chord. No keyboard hook or text input.
use super::*;
use publishing::enable;

const PAD: i32 = 441;
const ARM: i32 = 442;
const INPUT: i32 = 443;
const MOD: i32 = 444;
const ACTION: i32 = 445;
const CLEAR: i32 = 446;
const STATUS: i32 = 447;
const BUTTONS: [Binding; 10] = [Native, Pick, Pan, Erase, Undo, Redo, Ignore, Quick, Zoom, Rotate];

struct Mapper {
    l: Lang,
    cfg: Bindings,
    waiting: bool,
    mode: Mode,
    selected: Chord,
    tablet: Option<tablet::Tablet>,
}

pub(super) unsafe fn run(
    h: HWND,
    l: Lang,
    cfg: &mut Bindings,
    waiting: bool,
    mode: Mode,
) -> Result<Option<String>, String> {
    let mut ui = Mapper::new(l, cfg.clone(), waiting);
    ui.mode = mode;
    if ui.form().show(h, true, &mut ui)? != 1 {
        return Ok(None);
    }
    let c = ui.selected;
    let action = ui.action_name(ui.action());
    *cfg = ui.cfg;
    Ok(Some(format!(
        "{}  →  {action}  ·  {}",
        c.name(l),
        l.text("按「套用」儲存", "［適用］で保存", "Apply to save")
    )))
}
fn combo(f: &mut Form, id: i32, x: u16, y: u16, w: u16) {
    f.control(
        0x85,
        id,
        WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
        [x, y, w, 144],
        "",
    );
}
unsafe fn set_list(h: HWND, id: i32, options: impl Iterator<Item = String>, selected: usize) {
    SendDlgItemMessageW(h, id, CB_RESETCONTENT, 0, 0);
    for item in options {
        SendDlgItemMessageW(h, id, CB_ADDSTRING, 0, wide(&item).as_ptr() as isize);
    }
    SendDlgItemMessageW(h, id, CB_SETCURSEL, selected, 0);
}
unsafe fn choice(h: HWND, id: i32) -> usize {
    SendDlgItemMessageW(h, id, CB_GETCURSEL, 0, 0) as usize
}

impl Mapper {
    fn new(l: Lang, cfg: Bindings, waiting: bool) -> Self {
        Self {
            l,
            cfg,
            waiting,
            mode: Mode::Auto,
            selected: Chord {
                key: Key::Right,
                mods: Mods::Plain,
            },
            tablet: None,
        }
    }
    fn form(&self) -> Form {
        let l = self.l;
        let mut f = Form::new(
            l.text(
                "學習與管理畫布按鍵",
                "ペンとマウスのボタン割り当て",
                "Learn canvas controls",
            ),
            348,
            253,
        );
        f.label(450,[10,8,326,25],l.text(
            "在框內按側鍵、右鍵、中鍵、X1／X2 或滾動滾輪。也可同時按住 Ctrl、Shift、Ctrl＋Shift 或 Alt。",
            "枠内でペンのサイドボタンやマウスのボタンを押すか、ホイールを回します。\r\n右・中・X1・X2 ボタンに対応し、Ctrl、Shift、Ctrl＋Shift、Alt も併用できます。",
            "Inside the box, press a pen button, right, middle, X1 or X2, or scroll. Hold Ctrl, Shift, Ctrl + Shift or Alt for a combination."));
        // Disabled static controls let Windows route pointer input to the dialog.
        f.control(
            0x82,
            PAD,
            WS_BORDER | WS_DISABLED | 0x181,
            [10, 35, 327, 42],
            "",
        );
        f.button(
            ARM,
            [10, 82, 100, 20],
            l.text("開始學習", "入力を検出", "Start learning"),
        );
        f.label(STATUS, [116, 83, 221, 26], "");
        f.label(
            451,
            [10, 112, 112, 13],
            l.text("按鍵或滾輪", "ボタン／ホイール", "Button or wheel"),
        );
        f.label(
            452,
            [128, 112, 83, 13],
            l.text("修飾鍵", "修飾キー", "Modifier"),
        );
        f.label(
            453,
            [219, 112, 110, 13],
            l.text("畫布動作", "割り当てる操作", "Canvas action"),
        );
        combo(&mut f, INPUT, 10, 126, 111);
        combo(&mut f, MOD, 128, 126, 84);
        combo(&mut f, ACTION, 219, 126, 118);
        f.label(454,[10,155,327,34],l.text(
            "預設側鍵 1 吸色、側鍵 2 平移。「快速存取」開啟 Irism 選單。若要使用驅動選單，請在上一頁選「交給驅動」。指定右鍵或滾輪也會影響滑鼠。",
            "初期設定はサイドボタン1がスポイト、2が手のひらです。\r\nペンが右クリックやホイールとして認識される場合はマウスと設定を共有します。\r\nWindows Ink で同じ信号を送るボタンは区別できません。",
            "Side 1 picks, side 2 pans by default. Assigning a right click or wheel also affects the mouse. Identical Ink barrel signals cannot be distinguished."));
        f.label(455,[10,190,327,27],l.text(
            "可直接用選單設定。橡皮擦須接觸畫布。確認後，請在上一頁按「套用」。",
            "一覧からも選べます。消しゴムはペン先をタブレットに当てて使います。\r\n［確定］を押した後、前の画面で［適用］を押してください。",
            "You can also select inputs manually. Erasing requires contact. Confirm here, then Apply on the previous page."));
        f.button(
            CLEAR,
            [10, 222, 106, 20],
            l.text("清除此組合", "この割り当てを解除", "Clear binding"),
        );
        f.button(
            IDCANCEL,
            [190, 222, 69, 20],
            l.text("取消", "キャンセル", "Cancel"),
        );
        f.button(IDOK, [268, 222, 69, 20], l.text("確認", "確定", "Confirm"));
        f
    }
    fn action(&self) -> usize {
        if self.selected.key.wheel() {
            let i = self.cfg.scroll(self.selected) as usize;
            if self.selected.key==Key::Wheel && i==ROTATE_WHEEL as usize {return 4;}
            if i < self.count() { i } else { 0 }
        } else {
            BUTTONS
                .iter()
                .position(|b| *b == self.cfg.button(self.selected))
                .unwrap_or(0)
        }
    }
    fn count(&self) -> usize {
        match self.selected.key {
            Key::Horizontal => 6,
            Key::Wheel => 5,
            _ => BUTTONS.len(),
        }
    }
    fn action_name(&self, i: usize) -> &'static str {
        match self.selected.key {
            Key::Horizontal if i == 0 => self.l.text(
                "預設（左右平移）",
                "標準（左右移動）",
                "Default (horizontal)",
            ),
            Key::Wheel if i==4 => Rotate.label(self.l),
            Key::Horizontal | Key::Wheel => wheel_name(i as u8, self.l),
            _ => BUTTONS[i].label(self.l),
        }
    }
    fn commit(&mut self, i: usize) -> bool {
        if self.waiting || i >= self.count() {
            return false;
        }
        if self.selected.key.wheel() {
            let code = if self.selected.key==Key::Wheel && i==4 { ROTATE_WHEEL } else { i as u8 };
            self.cfg.set_scroll(self.selected, code);
        } else {
            self.cfg.set_button(self.selected, BUTTONS[i]);
        }
        true
    }
    unsafe fn populate(&self, h: HWND) {
        let selected = Key::ALL
            .iter()
            .position(|k| *k == self.selected.key)
            .unwrap_or(0);
        set_list(
            h,
            INPUT,
            Key::ALL.into_iter().map(|key| key.name(self.l)),
            selected,
        );
        set_list(
            h,
            MOD,
            Mods::ALL
                .into_iter()
                .map(|mods| mods.name(self.l).to_string()),
            self.selected.mods as usize,
        );
        set_list(
            h,
            ACTION,
            (0..self.count()).map(|i| self.action_name(i).to_string()),
            self.action(),
        );
        for id in [ACTION, IDOK, CLEAR] {
            enable(h, id, !self.waiting);
        }
        if !self.waiting {
            caption(h, PAD, &self.selected.name(self.l));
            caption(
                h,
                STATUS,
                self.l.text(
                    "選擇畫布動作後按「確認」。",
                    "割り当てる操作を選び、［確定］を押してください。",
                    "Choose a canvas action, then Confirm.",
                ),
            );
            caption(h, ARM, self.l.text("重新學習", "再検出", "Learn again"));
        }
    }
    unsafe fn arm(&mut self, h: HWND) {
        self.waiting = true;
        if self.mode != Mode::Ink && self.tablet.is_none() {
            self.tablet = tablet::Tablet::new(h).filter(|t| t.active(true));
        }
        SetFocus(GetDlgItem(h, ARM));
        self.populate(h);
        caption(
            h,
            PAD,
            self.l.text(
                "在此按側鍵或滾動滾輪",
                "ここでボタンを押すか、ホイールを回してください",
                "Press a button or scroll here",
            ),
        );
        caption(
            h,
            STATUS,
            if self.tablet.is_some() {
                self.l.text(
                    "等待輸入。只取第一次可辨識的按鍵。",
                    "最初に検出したボタンまたはホイールを使います。",
                    "Waiting for the first recognised input.",
                )
            } else if self.mode == Mode::Ink {
                self.l.text(
                    "等待 Ink 或滑鼠輸入。",
                    "Windows Ink またはマウスの入力を待っています。",
                    "Waiting for Ink or mouse.",
                )
            } else {
                self.l.text(
                    "等待 Ink 或滑鼠。WinTab 未啟用。",
                    "WinTab は使用できません。Windows Ink またはマウスで操作してください。",
                    "Listening for Ink or mouse. WinTab unavailable.",
                )
            },
        );
    }
    unsafe fn stop(&mut self, h: HWND, c: Chord) {
        self.waiting = false;
        self.tablet = None;
        self.selected = c;
        self.populate(h);
    }
    unsafe fn observe(
        &mut self,
        h: HWND,
        mut pt: POINT,
        screen: bool,
        key: Key,
        mods: Option<Mods>,
    ) {
        if !self.waiting {
            return;
        }
        let mut r = RECT::default();
        if !screen && ClientToScreen(h, &mut pt) == 0 {
            return;
        }
        if GetWindowRect(GetDlgItem(h, PAD), &mut r) == 0 || !hit(r, pt.x, pt.y) {
            return;
        }
        if let Some(mods) = mods {
            self.stop(h, Chord { key, mods });
        } else {
            caption(
                h,
                STATUS,
                self.l.text(
                    "系統組合鍵已保留，請改用其他組合。",
                    "システムで使用するキーです。別の組み合わせをお試しください。",
                    "System combination reserved. Try another.",
                ),
            );
        }
    }
}
impl Panel for Mapper {
    unsafe fn event(&mut self, h: HWND, m: u32, w: usize, l: isize) -> isize {
        match m {
            WM_INITDIALOG => {
                if self.waiting {
                    self.arm(h);
                    return 0;
                }
                self.populate(h);
            }
            WM_CLOSE => {
                EndDialog(h, 0);
            }
            WM_ACTIVATE if w as u16 == 0 && self.waiting => {
                self.waiting = false;
                self.tablet = None;
                caption(
                    h,
                    PAD,
                    self.l.text(
                        "已暫停，按「重新學習」繼續",
                        "検出を中断しました。［再検出］で再開できます。",
                        "Paused. Start learning to resume.",
                    ),
                );
                caption(h, STATUS, "");
            }
            WM_COMMAND
                if w >> 16 == CBN_SELCHANGE as usize && matches!(w as u16 as i32, INPUT | MOD) =>
            {
                let Some(&key) = Key::ALL.get(choice(h, INPUT)) else {
                    return 0;
                };
                let Some(&mods) = Mods::ALL.get(choice(h, MOD)) else {
                    return 0;
                };
                self.stop(h, Chord { key, mods });
            }
            WM_COMMAND if w >> 16 == 0 => match w as i32 {
                ARM => self.arm(h),
                IDOK => {
                    if self.commit(choice(h, ACTION)) {
                        EndDialog(h, 1);
                    }
                }
                IDCANCEL => {
                    EndDialog(h, 0);
                }
                CLEAR if !self.waiting => {
                    SendDlgItemMessageW(h, ACTION, CB_SETCURSEL, 0, 0);
                    caption(
                        h,
                        STATUS,
                        self.l.text(
                            "按「確認」清除此組合。",
                            "［確定］を押すと、この割り当てが解除されます。",
                            "Confirm to clear this binding.",
                        ),
                    );
                }
                _ => return 0,
            },
            WM_POINTERUPDATE | WM_POINTERDOWN
                if self.waiting && (self.mode != Mode::WinTab || self.tablet.is_none()) =>
            {
                let mut p = POINTER_PEN_INFO::default();
                if GetPointerPenInfo(w as u16 as u32, &mut p) == 0
                    || p.pointerInfo.pointerFlags & POINTER_FLAG_CANCELED != 0
                    || p.penFlags & (PEN_FLAG_BARREL | PEN_FLAG_INVERTED | PEN_FLAG_ERASER)
                        != PEN_FLAG_BARREL
                {
                    return 0;
                }
                self.observe(
                    h,
                    p.pointerInfo.ptPixelLocation,
                    true,
                    Key::Ink,
                    Mods::current(0),
                );
            }
            tablet::PACKET if self.waiting => {
                let Some(read) = self.tablet.as_ref().and_then(|t| t.read_status(w, l)) else {
                    return 0;
                };
                if !read.out_of_range
                    && !read.overflow
                    && !read.data.2
                    && let Some(key) = Key::wintab(read.buttons)
                {
                    self.observe(h, read.data.0, true, key, Mods::current(0));
                }
            }
            _ if self.waiting => {
                let Some(key) = Key::mouse(m, w) else {
                    return 0;
                };
                let pt = POINT {
                    x: l as i16 as i32,
                    y: (l >> 16) as i16 as i32,
                };
                self.observe(h, pt, key.wheel(), key, Mods::current(w));
            }
            _ => return 0,
        }
        1
    }
}
