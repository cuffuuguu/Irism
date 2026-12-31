//! Preview and edit share one scrollable list. Only the explicit Run button
//! in the read-only preview authorizes the caller to execute an action.
use super::*;
use crate::publishing::{Form, Panel, caption, enable};

pub(super) const LIST: i32 = 450;
pub(super) const UP: i32 = 451;
pub(super) const DOWN: i32 = 452;
pub(super) const TOGGLE: i32 = 453;
pub(super) const PARAM: i32 = 454;
pub(super) const REMOVE: i32 = 455;
pub(super) const RUN: i32 = 456;
const INFO: i32 = 457;

pub(super) struct Editor {
    lang: Lang,
    name: String,
    menus: Vec<Menu>,
    play: bool,
    steps: Vec<(bool, RecordedAction)>,
    row: usize,
}
impl Editor {
    pub(super) fn new(lang: Lang, set: &Recipe, menus: Vec<Menu>, play: bool) -> Self {
        Self {
            lang,
            name: set.active.name.clone(),
            menus,
            play,
            steps: set.steps(),
            row: 0,
        }
    }
    pub(super) fn recipe(self) -> Option<Recipe> {
        Recipe::from_steps(self.name, self.steps)
    }
    fn active(&self) -> usize {
        self.steps.iter().filter(|(on, _)| *on).count()
    }
    fn mutable(&self, id: i32) -> bool {
        if self.play {
            return false;
        }
        let (on, step) = &self.steps[self.row];
        match id {
            UP => self.row > 0,
            DOWN => self.row + 1 < self.steps.len(),
            TOGGLE | REMOVE => !on || self.active() > 1,
            PARAM => !step.argument.is_empty() && editable(&step.command),
            _ => false,
        }
    }
    pub(super) fn change(&mut self, id: i32, value: &str) -> bool {
        if !self.mutable(id) {
            return false;
        }
        let i = self.row;
        match id {
            UP | DOWN => {
                self.row = if id == UP { i - 1 } else { i + 1 };
                self.steps.swap(i, self.row);
            }
            TOGGLE => self.steps[i].0 = !self.steps[i].0,
            PARAM => {
                let step = &mut self.steps[i].1;
                let value = value.trim();
                if !valid_argument(&step.command, value) {
                    return false;
                }
                step.argument = value.into();
            }
            REMOVE => {
                self.steps.remove(i);
                self.row = i.min(self.steps.len() - 1);
            }
            _ => return false,
        }
        true
    }
    pub(super) fn form(&self) -> Form {
        let l = self.lang;
        let header = if self.play { title(l) } else { edit_title(l) };
        let mut f = Form::new(&format!("{header} · {}", short(&self.name)), 382, 249);
        f.label(INFO, [10, 8, 362, 16], "");
        f.control(
            0x83,
            LIST,
            WS_TABSTOP
                | WS_BORDER
                | WS_VSCROLL
                | WS_HSCROLL
                | (LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32,
            [10, 25, if self.play { 362 } else { 270 }, 188],
            "",
        );
        if self.play {
            f.button(
                RUN,
                [284, 220, 88, 20],
                tr(
                    l,
                    [
                        "套用至目前畫布",
                        "应用到当前画布",
                        "この原稿に適用",
                        "Run on canvas",
                        "현재 캔버스에 적용",
                    ],
                ),
            );
        } else {
            f.button(
                PARAM,
                [286, 25, 86, 20],
                tr(
                    l,
                    [
                        "編輯參數…",
                        "编辑参数…",
                        "設定を編集…",
                        "Edit value…",
                        "설정 편집…",
                    ],
                ),
            );
            f.button(TOGGLE, [286, 50, 86, 20], "");
            f.button(
                UP,
                [286, 83, 86, 20],
                tr(l, ["上移", "上移", "上へ", "Move up", "위로"]),
            );
            f.button(
                DOWN,
                [286, 108, 86, 20],
                tr(l, ["下移", "下移", "下へ", "Move down", "아래로"]),
            );
            f.button(
                REMOVE,
                [286, 141, 86, 20],
                tr(
                    l,
                    [
                        "移除步驟",
                        "移除步骤",
                        "手順を削除",
                        "Remove step",
                        "단계 삭제",
                    ],
                ),
            );
            f.button(
                IDOK,
                [284, 220, 88, 20],
                tr(
                    l,
                    [
                        "儲存變更",
                        "保存更改",
                        "変更を保存",
                        "Save changes",
                        "변경 저장",
                    ],
                ),
            );
        }
        f.button(
            IDCANCEL,
            [205, 220, 73, 20],
            tr(l, ["取消", "取消", "キャンセル", "Cancel", "취소"]),
        );
        f
    }
    pub(super) unsafe fn show(&mut self, h: HWND, dark: bool) -> Result<bool, String> {
        let result = self.form().show(h, dark, self)?;
        Ok(result
            == if self.play {
                RUN as isize
            } else {
                IDOK as isize
            })
    }
    unsafe fn refresh(&self, h: HWND) {
        let l = self.lang;
        let list = GetDlgItem(h, LIST);
        let top = SendMessageW(list, LB_GETTOPINDEX, 0, 0).max(0) as usize;
        SendMessageW(list, LB_RESETCONTENT, 0, 0);
        let mut longest = 0;
        for (i, (on, step)) in self.steps.iter().enumerate() {
            let mark = if *on { "☑" } else { "☐" };
            let arg = step.argument.replace(['\n', '\r', '\t'], " ");
            let name = label(&self.menus, &step.command);
            let row = format!("{mark}   {:02}   {name}   {arg}", i + 1);
            longest = longest.max(row.chars().count());
            if SendMessageW(list, LB_ADDSTRING, 0, wide(&row).as_ptr() as isize) < 0 {
                EndDialog(h, IDCANCEL as isize);
                return;
            }
        }
        SendMessageW(list, LB_SETHORIZONTALEXTENT, longest * 18, 0);
        SendMessageW(list, LB_SETTOPINDEX, top.min(self.row), 0);
        SendMessageW(list, LB_SETCURSEL, self.row, 0);
        let info = if self.play {
            tr(
                l,
                [
                    "只執行勾選的步驟。畫稿變更可一次復原。",
                    "只执行勾选的步骤。画稿更改可一次撤销。",
                    "チェック済みの操作のみ実行。原稿の変更は一度で取り消せます。",
                    "Checked steps only. Undo canvas changes in one step.",
                    "선택한 단계만 실행합니다. 그림 변경은 한 번에 취소할 수 있습니다.",
                ],
            )
        } else {
            tr(
                l,
                [
                    "儲存步驟不會變更畫稿。至少啟用一步。",
                    "保存步骤不会更改画稿。至少启用一步。",
                    "原稿は変更されません。1つ以上の手順を有効にしてください。",
                    "Saving leaves the canvas unchanged. Keep at least one step enabled.",
                    "저장해도 그림은 바뀌지 않습니다. 한 단계 이상 활성화하세요.",
                ],
            )
        };
        caption(
            h,
            INFO,
            &format!("{}/{}   ·   {info}", self.active(), self.steps.len()),
        );
        self.buttons(h);
    }
    unsafe fn buttons(&self, h: HWND) {
        if self.play {
            return;
        }
        caption(
            h,
            TOGGLE,
            if self.steps[self.row].0 {
                tr(
                    self.lang,
                    ["停用", "停用", "無効にする", "Disable", "비활성화"],
                )
            } else {
                tr(
                    self.lang,
                    ["啟用", "启用", "有効にする", "Enable", "활성화"],
                )
            },
        );
        for id in [UP, DOWN, PARAM, TOGGLE, REMOVE] {
            enable(h, id, self.mutable(id));
        }
    }
}

impl Panel for Editor {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, _: LPARAM) -> isize {
        match m {
            WM_INITDIALOG => self.refresh(h),
            WM_CLOSE => {
                EndDialog(h, IDCANCEL as isize);
            }
            WM_COMMAND => {
                let id = (w & 0xffff) as i32;
                if id == LIST && w >> 16 == LBN_SELCHANGE as usize {
                    let row = SendDlgItemMessageW(h, LIST, LB_GETCURSEL, 0, 0) as usize;
                    if row < self.steps.len() {
                        self.row = row;
                        self.buttons(h);
                    }
                } else if w >> 16 == 0 {
                    if id == IDCANCEL || id == RUN && self.play || id == IDOK && !self.play {
                        EndDialog(h, id as isize);
                    } else if self.mutable(id) {
                        if id == PARAM {
                            let step = &self.steps[self.row].1;
                            let title = label(&self.menus, &step.command);
                            let Some(v) = dialogs::prompt(h, self.lang, title, &step.argument)
                            else {
                                return 1;
                            };
                            if !self.change(id, &v) {
                                msg(
                                    h,
                                    tr(
                                        self.lang,
                                        [
                                            "參數無效，已保留原值。",
                                            "参数无效，已保留原值。",
                                            "無効な設定です。元の値を保持しました。",
                                            "Invalid value. Original kept.",
                                            "잘못된 값입니다. 원래 값을 유지했습니다.",
                                        ],
                                    ),
                                    MB_OK | MB_ICONWARNING,
                                );
                            }
                        } else {
                            self.change(id, "");
                        }
                        self.refresh(h);
                    }
                }
            }
            _ => return 0,
        }
        1
    }
}

fn editable(command: &str) -> bool {
    matches!(
        command,
        "layer.name"
            | "layer.opacity"
            | "brush.alpha"
            | "dpi"
            | "blur"
            | "threshold"
            | "sel.feather"
            | "color.fg"
            | "color.bg"
            | "hsv"
            | "balance"
            | "levels"
            | "tone"
    )
}
fn valid_argument(command: &str, value: &str) -> bool {
    if value.len() > 1024 || value.chars().any(char::is_control) {
        return false;
    }
    let number = |a, b| numbers::<1>(value).is_some_and(|[n]| (a..=b).contains(&n));
    match command {
        "layer.name" => !value.is_empty(),
        "layer.opacity" | "brush.alpha" => number(0., 100.),
        "dpi" => number(1., 9600.),
        "blur" => number(1., 96.),
        "threshold" => number(0., 255.),
        "sel.feather" => value.parse::<usize>().is_ok_and(|v| (1..=256).contains(&v)),
        "color.fg" | "color.bg" => rgb_hex(value).is_some(),
        "balance" => numbers::<3>(value).is_some_and(|v| v.iter().all(|c| c.abs() <= 255.)),
        "hsv" => numbers::<3>(value)
            .is_some_and(|[h, s, b]| h.abs() <= 360. && s.abs() <= 100. && b.abs() <= 100.),
        "levels" => numbers::<3>(value).is_some_and(|[a, b, g]| {
            a >= 0. && (a as u8) < (b as u8) && b <= 255. && (0.05..=12.).contains(&g)
        }),
        "tone" => numbers::<2>(value).is_some_and(|[p, _]| (2.0..=65535.0).contains(&p)),
        _ => false,
    }
}
