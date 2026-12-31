//! Second onboarding page. Only Save can apply the private draft.
use super::*;
use calibration::intro_style as style;
use migration::tr;
use pen_keys::{
    Binding, Bindings,
    chord::{Chord, Key, Mods},
};
use publishing::{Form, Panel, caption, enable};
use windows_sys::Win32::UI::Controls::DRAWITEMSTRUCT;
mod capture;
mod model;
mod preview;
pub(crate) mod special;

mod words;
use model::{ACTIONS, Action, Draft, Issue, PROFILES, Trigger};
use preview::Preview;

const PROFILE: i32 = 301;
const EXPLAIN: i32 = 302;
const FIRST: i32 = 310;
const QUESTION: i32 = 320;
const CHOICE: i32 = 321;
const ARM: i32 = 322;
const HINT: i32 = 323;
const PAD: i32 = 324;
const RESET_PAD: i32 = 325;
const SKIP: i32 = 326;
const NEXT: i32 = 327;
const RESET: i32 = 328;
const COUNT: i32 = 329;
const SKIP_ALL: i32 = 330;

struct Setup {
    l: Lang,
    download: crate::onboarding::LibraryTitle,
    draft: Draft,
    row: usize,
    options: Vec<Trigger>,
    preview: Preview,
    waiting: bool,
    pending: Option<Trigger>,
}

fn combo(f: &mut Form, id: i32, x: u16, y: u16, w: u16) {
    f.control(
        0x85,
        id,
        WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
        [x, y, w, 158],
        "",
    );
}
unsafe fn list(h: HWND, id: i32, options: impl IntoIterator<Item = String>, idx: usize) {
    SendDlgItemMessageW(h, id, CB_RESETCONTENT, 0, 0);
    for name in options {
        SendDlgItemMessageW(h, id, CB_ADDSTRING, 0, wide(&name).as_ptr() as _);
    }
    SendDlgItemMessageW(h, id, CB_SETCURSEL, idx, 0);
}

impl Setup {
    fn new(prefs: &Preferences, pen: &Bindings) -> Self {
        Self {
            l: prefs.lang,
            download: Default::default(),
            draft: Draft::new(prefs, pen),
            row: 0,
            options: vec![],
            preview: Preview::default(),
            waiting: false,
            pending: None,
        }
    }
    fn form(&self) -> Form {
        use style::button;
        let l = self.l;
        let mut f = Form::new(words::title(l), 434, 302);
        button(
            &mut f,
            SKIP_ALL,
            [344, 12, 74, 18],
            tr(
                l,
                [
                    "全部略過",
                    "全部跳过",
                    "すべてスキップ",
                    "Skip all",
                    "모두 건너뛰기",
                ],
            ),
        );
        combo(&mut f, PROFILE, 16, 43, 153);
        f.label(EXPLAIN, [183, 42, 235, 26], "");
        for i in 0..ACTIONS.len() {
            button(
                &mut f,
                FIRST + i as i32,
                [16, 74 + 27 * i as u16, 153, 22],
                "",
            );
        }
        f.control(0x82, QUESTION, 0x0d, [183, 72, 235, 17], ""); // SS_OWNERDRAW
        combo(&mut f, CHOICE, 183, 94, 151);
        button(&mut f, ARM, [340, 92, 78, 20], "");
        f.label(HINT, [183, 118, 235, 25], "");
        // SS_OWNERDRAW | SS_NOTIFY. Only this tab stop accepts shortcuts.
        f.control(
            0x82,
            PAD,
            WS_TABSTOP | 0x010d,
            [183, 145, 235, 83],
            tr(
                l,
                ["試用區", "试用区", "お試し", "Practice area", "연습 영역"],
            ),
        );
        button(
            &mut f,
            RESET_PAD,
            [183, 236, 74, 22],
            tr(
                l,
                [
                    "重置試用區",
                    "重置试用区",
                    "絵を元に戻す",
                    "Reset picture",
                    "그림 초기화",
                ],
            ),
        );
        button(
            &mut f,
            SKIP,
            [263, 236, 74, 22],
            tr(
                l,
                ["略過此項", "跳过此项", "スキップ", "Skip item", "건너뛰기"],
            ),
        );
        button(&mut f, NEXT, [343, 236, 75, 22], "");
        button(
            &mut f,
            RESET,
            [16, 268, 88, 22],
            tr(
                l,
                [
                    "還原本頁變更",
                    "还原本页更改",
                    "変更を取り消す",
                    "Revert changes",
                    "변경 취소",
                ],
            ),
        );
        f.label(COUNT, [114, 273, 142, 16], "");
        button(
            &mut f,
            IDCANCEL,
            [264, 268, 74, 22],
            tr(l, ["取消", "取消", "キャンセル", "Cancel", "취소"]),
        );
        button(
            &mut f,
            IDOK,
            [344, 268, 74, 22],
            tr(l, ["下一步", "下一步", "次へ", "Next step", "다음 단계"]),
        );
        f
    }
    fn action(&self) -> Action {
        ACTIONS[self.row]
    }
    fn selected(&self) -> Option<Trigger> {
        self.draft
            .get(self.action())
            .cloned()
            .or_else(|| self.draft.current(self.action()))
    }
    unsafe fn hint(&self, h: HWND) {
        let l = self.l;
        caption(
            h,
            ARM,
            if self.waiting {
                tr(l, ["停止偵測", "停止检测", "入力を中止", "Stop", "중지"])
            } else {
                tr(
                    l,
                    ["自行按鍵", "自行按键", "直接入力", "Record", "직접 입력"],
                )
            },
        );
        if self.pending.is_none() {
            caption(
                h,
                HINT,
                words::hint(
                    l,
                    self.action(),
                    self.selected().as_ref(),
                    self.waiting,
                    self.preview.active,
                ),
            );
        }
        caption(
            h,
            NEXT,
            if self.pending.is_some() {
                tr(l, ["確認取代", "确认替换", "割り当てを変更", "Replace", "바꾸기"])
            } else if self.row + 1 == ACTIONS.len() {
                tr(
                    l,
                    [
                        "回第一項",
                        "回到第一项",
                        "最初の項目へ",
                        "First item",
                        "첫 항목",
                    ],
                )
            } else {
                tr(l, ["下一項", "下一项", "次へ", "Next", "다음"])
            },
        );
        enable(
            h,
            IDOK,
            self.pending.is_none() && !self.waiting,
        );
        for id in [ARM, NEXT, PAD, IDOK] {
            InvalidateRect(GetDlgItem(h, id), null_mut(), 0);
        }
    }
    unsafe fn refresh(&mut self, h: HWND) {
        self.stop(h);
        self.pending = None;
        self.preview = Preview::default();
        let l = self.l;
        let a = self.action();
        let keep = tr(
            l,
            [
                "保留原設定",
                "保留原设置",
                "現在の設定を維持",
                "Keep current",
                "기존 설정 유지",
            ],
        );
        caption(
            h,
            EXPLAIN,
            tr(l, [
                "只套用打勾的鍵盤和滑鼠設定。下一步可試按筆側鍵和觸控圈。",
                "只应用勾选的键盘和鼠标设置。下一步可测试笔侧键和触控环。",
                "チェックした項目だけを保存します。次の画面でペンのボタンやホイールを試せます。",
                "Only checked shortcuts are saved. Test pen buttons and dials on the next page.",
                "선택한 단축키만 저장합니다. 다음 단계에서 펜 버튼과 터치 링을 테스트하세요.",
            ]),
        );
        for (i, &act) in ACTIONS.iter().enumerate() {
            let name = act.name(l);
            let chosen = self.draft.get(act);
            let value = chosen
                .cloned()
                .or_else(|| self.draft.current(act))
                .map(|t| t.name(l))
                .unwrap_or_else(|| keep.into());
            let id = FIRST + i as i32;
            let mark = if chosen.is_some() { "✓  " } else { "" };
            caption(h, id, &format!("{mark}{name}  ·  {value}"));
            InvalidateRect(GetDlgItem(h, id), null_mut(), 0);
        }
        caption(h, QUESTION, words::prompt(l, a));
        InvalidateRect(GetDlgItem(h, QUESTION), null_mut(), 0);
        let now = self.draft.current(a);
        let unchanged = now
            .as_ref()
            .map(|t| format!("{keep} · {}", t.name(l)))
            .unwrap_or_else(|| keep.into());
        self.options = a.options();
        let index = self.draft.get(a).map_or(0, |t| {
            if let Some(i) = self.options.iter().position(|b| b == t) {
                i + 1
            } else {
                self.options.push(t.clone());
                self.options.len()
            }
        });
        list(
            h,
            CHOICE,
            std::iter::once(unchanged).chain(self.options.iter().map(|t| t.name(l))),
            index,
        );
        let n = self.draft.count();
        caption(
            h,
            COUNT,
            &format!(
                "{}   {n} / 7",
                tr(l, ["已選擇", "已选择", "選択済み", "Selected", "선택됨"])
            ),
        );
        self.hint(h);
    }
    unsafe fn assign(&mut self, h: HWND, t: Trigger, confirm: bool) {
        let result = self.draft.set(self.action(), t.clone(), true, confirm);
        self.refresh(h);
        if let Err(reason) = result {
            if matches!(reason, Issue::Replace(_)) {
                let idx = self
                    .options
                    .iter()
                    .position(|item| *item == t)
                    .map(|i| i + 1)
                    .unwrap_or_else(|| {
                        self.options.push(t.clone());
                        SendDlgItemMessageW(
                            h,
                            CHOICE,
                            CB_ADDSTRING,
                            0,
                            wide(&t.name(self.l)).as_ptr() as _,
                        ) as usize
                    });
                self.pending = Some(t);
                self.hint(h);
                SendDlgItemMessageW(h, CHOICE, CB_SETCURSEL, idx, 0);
            }
            caption(h, HINT, &words::issue(self.l, reason));
        } else {
            SetFocus(GetDlgItem(h, PAD));
        }
    }
    unsafe fn command(&mut self, h: HWND, id: i32) -> isize {
        match id {
            IDOK if self.pending.is_none() && !self.waiting => {
                EndDialog(h, 1);
            }
            IDCANCEL | SKIP_ALL => {
                EndDialog(h, 0);
            }
            ARM => {
                let arm = !self.waiting;
                self.refresh(h);
                self.waiting = arm;
                SetFocus(GetDlgItem(h, PAD));
                self.hint(h);
            }
            RESET_PAD => {
                self.preview = Preview::default();
                SetFocus(GetDlgItem(h, PAD));
                self.hint(h);
            }
            RESET => {
                self.draft.clear();
                self.row = 0;
                SendDlgItemMessageW(h, PROFILE, CB_SETCURSEL, 0, 0);
                self.refresh(h);
            }
            NEXT if self.pending.is_some() => {
                if let Some(t) = self.pending.take() {
                    self.assign(h, t, true);
                }
            }
            NEXT | SKIP => {
                if id == SKIP {
                    self.draft.skip(self.action());
                }
                self.row = (self.row + 1) % ACTIONS.len();
                self.refresh(h);
                SetFocus(GetDlgItem(h, PAD));
            }
            _ if (FIRST..FIRST + ACTIONS.len() as i32).contains(&id) => {
                self.row = (id - FIRST) as usize;
                self.refresh(h);
                SetFocus(GetDlgItem(h, PAD));
            }
            _ => return 0,
        }
        1
    }
}

impl Panel for Setup {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, l: LPARAM) -> isize {
        match m {
            WM_INITDIALOG => {
                self.download.attach(h);
                let names = PROFILES.iter().enumerate().map(|(i, &name)| {
                    if i == 0 {
                        tr(
                            self.l,
                            [
                                "自訂 · 沿用現有設定",
                                "自定义 · 沿用现有设置",
                                "カスタム（現在の設定）",
                                "Custom · current setup",
                                "사용자 지정 · 현재 설정",
                            ],
                        )
                        .to_owned()
                    } else {
                        name.to_owned()
                    }
                });
                list(h, PROFILE, names, 0);
                if !capture::attach(h) {
                    EndDialog(h, 0);
                    return 1;
                }
                self.refresh(h);
                SetFocus(GetDlgItem(h, PAD));
                return 0;
            }
            WM_TIMER if w == crate::onboarding::LIBRARY_TIMER => self.download.update(h),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut ps);
                style::heading(h, dc, words::title(self.l), 2);
                EndPaint(h, &ps);
            }
            WM_DRAWITEM if l != 0 => {
                let id = w as i32;
                if id == PAD {
                    self.preview.draw(
                        h,
                        &*(l as *const DRAWITEMSTRUCT),
                        self.l,
                        self.action(),
                        self.waiting,
                    );
                } else if id == QUESTION {
                    let item = &*(l as *const DRAWITEMSTRUCT);
                    let dc = item.hDC;
                    let saved = SaveDC(dc);
                    paint::fill(dc, item.rcItem, style::BG);
                    SetBkMode(dc, TRANSPARENT as _);
                    paint::label(
                        dc,
                        item.rcItem,
                        words::prompt(self.l, self.action()),
                        style::TEXT,
                        style::px(h, 9),
                        true,
                        false,
                    );
                    RestoreDC(dc, saved);
                } else {
                    style::draw_button(
                        h,
                        l,
                        id == IDOK,
                        id == FIRST + self.row as i32
                            || id == ARM && self.waiting
                            || id == NEXT && self.pending.is_some(),
                    );
                }
            }
            WM_CLOSE => {
                EndDialog(h, 0);
            }
            WM_ACTIVATE if w as u16 == 0 => {
                self.stop(h);
                self.hint(h);
            }
            WM_COMMAND if w >> 16 == CBN_CLOSEUP as usize && matches!(w as u16 as i32, PROFILE | CHOICE) => {
                // Hand the next shortcut (notably Space) back to the pad once
                // the drop-down has finished processing its own selection.
                PostMessageW(h, WM_NEXTDLGCTL, GetDlgItem(h, PAD) as usize, 1);
            }
            WM_COMMAND if w >> 16 == CBN_SELCHANGE as usize => {
                let id = w as u16 as i32;
                let index = SendDlgItemMessageW(h, id, CB_GETCURSEL, 0, 0) as usize;
                match id {
                    PROFILE if index < PROFILES.len() => {
                        self.draft.profile(index);
                        self.refresh(h);
                    }
                    CHOICE if index == 0 => {
                        self.draft.skip(self.action());
                        self.refresh(h);
                    }
                    CHOICE if index <= self.options.len() => {
                        self.assign(h, self.options[index - 1].clone(), false);
                    }
                    _ => return 0,
                }
            }
            WM_COMMAND if w >> 16 == 0 => return self.command(h, w as i32),
            _ if (capture::BASE..=capture::BASE + WM_POINTERLEAVE).contains(&m) => {
                self.pad_input(h, m - capture::BASE, w, l);
            }
            _ => return 0,
        }
        1
    }
}

pub(super) unsafe fn shortcuts_page(h:HWND,prefs:&mut Preferences,pen:&mut Bindings,progress:onboarding::LibraryTitle)->Result<bool,String>{
    let mut ui = Setup::new(prefs,pen);
    ui.download=progress;
    if onboarding::present(h,ui.form(),&mut ui)? != 1 { return Ok(false); }
    (*prefs,*pen)=ui.draft.result();
    Ok(true)
}
impl App {

    pub(super) fn apply_setup(&mut self,prefs:Preferences,pen:Bindings,profile:calibration::Profile)->Result<(),String>{
        let keyboard_changed = prefs.keys != self.work.prefs.keys;
        let pen_changed = pen != self.spaces.pen || profile!=self.spaces.calibration || prefs.gamma!=self.work.prefs.gamma;
        if !keyboard_changed && !pen_changed {
            return Ok(());
        }
        self.work.prefs.keys = prefs.keys;
        self.work.prefs.gamma=prefs.gamma;
        self.spaces.calibration=profile;
        self.spaces.pen = pen;
        self.save_due = true;
        self.remember();
        // remember() also persists the active pen profile. Its normal
        // background save path does not report workspace write failures.
        if pen_changed {
            self.save_pen_profiles()?;
        }
        let stored = |name: &str| std::fs::read(self.session.with_file_name(name)).ok();
        if (keyboard_changed
            && !stored("preferences.json")
                .and_then(|b| Preferences::parse(&b))
                .is_some_and(|p| p.keys == self.work.prefs.keys))
            || (pen_changed
                && !stored("workspace.json")
                    .and_then(|b| Workspaces::from_data(&b))
                    .is_some_and(|s| s.pen == self.spaces.pen && s.calibration==self.spaces.calibration))
        {
            return Err(tr(self.work.lang(),[
                "已套用，但未能儲存所有快捷鍵。請檢查設定資料夾。",
                "已应用，但未能保存所有快捷键。请检查设置文件夹。",
                "設定を適用しましたが、一部を保存できませんでした。設定フォルダーをご確認ください。",
                "Shortcuts are active, but some could not be saved. Check your settings folder.",
                "단축키를 적용했지만 일부를 저장하지 못했습니다. 설정 폴더를 확인하세요.",
            ]).into());
        }
        Ok(())
    }
}
