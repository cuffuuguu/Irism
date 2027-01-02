//! New canvas uses the selected unit as the source of truth. Document creation
//! always goes through the same checked integer pixel dimensions as the preview.
use super::*;
pub(super) mod chrome;
mod preview;
use crate::migration::tr;
use crate::publishing::{Form, Panel, caption, value};

use preview::number_frame;
use windows_sys::Win32::UI::{
    Controls::{DRAWITEMSTRUCT, EM_SETSEL, ODS_FOCUS, ODS_SELECTED, WM_MOUSELEAVE},
    Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
};

const PRESET: i32 = 38403;
const WIDTH: i32 = 38404;
const HEIGHT: i32 = 38405;
const DPI: i32 = 38406;
const PAGES: i32 = 38407;
const SWAP: i32 = 38408;
const STATUS: i32 = 38409;
const LABEL: i32 = 38410;
const UNIT: i32 = LABEL + 7;
const RESOLUTIONS: i32 = UNIT + 1;
const PAPER: i32 = UNIT + 2;
const PREVIEW: i32 = UNIT + 3;
use irism_core::workbench::canvas::{
    self, RES, SIZES, Size::*, UNITS, decimal, length, render_length, scale, short_mm,
};
fn form(l: Lang) -> Form {
    let mut f = Form::new(
        tr(
            l,
            [
                "新增畫布",
                "新建画布",
                "新規キャンバス",
                "New canvas",
                "새 캔버스",
            ],
        ),
        312,
        208,
    );
    let combo = WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32;
    f.label(
        LABEL,
        [13, 16, 55, 12],
        tr(
            l,
            ["預設尺寸", "预设尺寸", "プリセット", "Preset", "프리셋"],
        ),
    );
    f.control(0x85, PRESET, WS_GROUP | combo, [72, 12, 122, 165], "");
    f.label(
        LABEL + 5,
        [207, 16, 40, 12],
        tr(l, ["單位", "单位", "単位", "Unit", "단위"]),
    );
    f.control(0x85, UNIT, combo, [250, 12, 49, 84], "");
    for (id, y, label, initial) in [
        (
            WIDTH,
            44,
            tr(l, ["寬度", "宽度", "幅", "Width", "너비"]),
            "2048",
        ),
        (
            HEIGHT,
            68,
            tr(l, ["高度", "高度", "高さ", "Height", "높이"]),
            "2048",
        ),
        (
            DPI,
            96,
            tr(
                l,
                [
                    "解析度 (dpi)",
                    "分辨率 (dpi)",
                    "解像度 (dpi)",
                    "Resolution (dpi)",
                    "해상도 (dpi)",
                ],
            ),
            "300",
        ),
        (
            PAGES,
            120,
            tr(l, ["頁數", "页数", "ページ数", "Pages", "페이지 수"]),
            "1",
        ),
    ] {
        f.label(LABEL + 1 + id - WIDTH, [13, y + 4, 58, 13], label);
        f.edit(id, [72, y, if id == PAGES { 112 } else { 85 }, 18], initial);
    }
    f.control(
        0x80,
        SWAP,
        WS_TABSTOP | BS_OWNERDRAW as u32,
        [161, 44, 23, 42],
        tr(
            l,
            [
                "寬高互換",
                "宽高互换",
                "縦横を入れ替え",
                "Swap width and height",
                "가로세로 전환",
            ],
        ),
    );
    f.control(
        0x80,
        RESOLUTIONS,
        WS_TABSTOP | BS_OWNERDRAW as u32,
        [161, 96, 23, 18],
        tr(
            l,
            [
                "常用解析度",
                "常用分辨率",
                "解像度の一覧",
                "Common resolutions",
                "해상도 목록",
            ],
        ),
    );
    f.label(
        LABEL + 6,
        [13, 148, 58, 13],
        tr(
            l,
            [
                "紙張顏色",
                "纸张颜色",
                "用紙色",
                "Paper colour",
                "용지 색상",
            ],
        ),
    );
    f.control(
        0x80,
        PAPER,
        WS_TABSTOP | BS_OWNERDRAW as u32,
        [72, 144, 112, 18],
        tr(
            l,
            [
                "選擇紙張顏色",
                "选择纸张颜色",
                "用紙色を選択",
                "Choose paper colour",
                "용지 색상 선택",
            ],
        ),
    );
    f.control(
        0x82,
        PREVIEW,
        13,
        [195, 44, 104, 118],
        tr(l, ["預覽", "预览", "プレビュー", "Preview", "미리보기"]),
    ); // SS_OWNERDRAW
    f.label(STATUS, [13, 175, 148, 29], "");
    f.button(
        IDCANCEL,
        [166, 178, 62, 19],
        tr(l, ["取消", "取消", "キャンセル", "Cancel", "취소"]),
    );
    f.button(
        IDOK,
        [235, 178, 64, 19],
        tr(l, ["建立", "创建", "作成", "Create", "만들기"]),
    );
    f
}

struct Create {
    l: Lang,
    result: Option<Engine>,
    unit: usize,
    paper: Rgb,
    custom: [u32; 16],
}
impl Create {
    fn new(l: Lang) -> Self {
        Self {
            l,
            result: None,
            unit: 0,
            paper: [255; 3],
            custom: [0xffffff; 16],
        }
    }
    unsafe fn dpi(&self, h: HWND) -> Result<usize, i32> {
        value(h, DPI)
            .trim()
            .parse::<usize>()
            .ok()
            .filter(|d| (1..=9600).contains(d))
            .ok_or(DPI)
    }
    unsafe fn parameters(&self, h: HWND) -> Result<[usize; 4], i32> {
        let dpi = self.dpi(h)?;
        let pages = value(h, PAGES).trim().parse().unwrap_or(0);
        canvas::validate(&value(h, WIDTH), &value(h, HEIGHT), self.unit, dpi, pages).map_err(|id| {
            match id {
                1 => WIDTH,
                2 => HEIGHT,
                3 => DPI,
                4 => PAGES,
                _ => PREVIEW,
            }
        })
    }
    unsafe fn set_unit(&mut self, h: HWND, id: usize) {
        self.unit = id;
        SendDlgItemMessageW(h, UNIT, CB_SETCURSEL, id, 0);
    }
    unsafe fn select_size(&mut self, h: HWND, idx: usize) {
        if let Some(size) = idx.checked_sub(1).and_then(|i| SIZES.get(i)) {
            let (w, y) = match *size {
                Pixels(w, y, dpi) => {
                    self.set_unit(h, 0);
                    caption(h, DPI, &dpi.to_string());
                    (w, y)
                }
                Paper(_, w, y) => {
                    self.set_unit(h, 1);
                    (w, y)
                }
            };
            caption(h, WIDTH, &w.to_string());
            caption(h, HEIGHT, &y.to_string());
        }
        self.summary(h);
    }
    unsafe fn convert(&mut self, h: HWND, to: usize) {
        if to == self.unit || to >= UNITS.len() {
            return;
        }
        let Ok(dpi) = self.dpi(h) else {
            self.set_unit(h, self.unit);
            return;
        };
        let convert = |id| length(&value(h, id), self.unit).map(|n| n * scale(self.unit, dpi));
        let (Some(x), Some(y)) = (convert(WIDTH), convert(HEIGHT)) else {
            self.set_unit(h, self.unit);
            return;
        };
        if [x, y]
            .iter()
            .any(|n| !n.is_finite() || n.round() < 1. || n.round() > MAX_DIM as f64)
        {
            self.set_unit(h, self.unit);
            return;
        }
        caption(h, WIDTH, &render_length(x, to, dpi));
        caption(h, HEIGHT, &render_length(y, to, dpi));
        self.set_unit(h, to);
        self.sync_preset(h);
        self.summary(h);
    }
    unsafe fn sync_preset(&self, h: HWND) {
        let index = SendDlgItemMessageW(h, PRESET, CB_GETCURSEL, 0, 0);
        if index <= 0 {
            return;
        }
        let Some(size) = SIZES.get(index as usize - 1) else {
            return;
        };
        let w = length(&value(h, WIDTH), self.unit).unwrap_or(0.);
        let y = length(&value(h, HEIGHT), self.unit).unwrap_or(0.);
        let (a, b, factor) = match *size {
            Pixels(x, y, dpi) if self.unit == 0 && self.dpi(h) == Ok(dpi as usize) => (x, y, 1.),
            Paper(_, x, y) if self.unit != 0 => (x, y, [0., 1., 10., 25.4][self.unit]),
            _ => (0, 0, 0.),
        };
        let same = |v: f64, u: u32| (v * factor - u as f64).abs() < 0.00002;
        if a == 0 || !((same(w, a) && same(y, b)) || (same(w, b) && same(y, a))) {
            SendDlgItemMessageW(h, PRESET, CB_SETCURSEL, 0, 0);
        }
    }
    unsafe fn summary(&self, h: HWND) {
        let l = self.l;
        let dims = self.parameters(h);
        let text = match dims {
            Ok([w, y, dpi, _]) => {
                // Show the requested trim size, not its rounded pixel approximation.
                let mm = |field, px: usize| {
                    if self.unit == 0 {
                        return short_mm(px as f64 * 25.4 / dpi as f64);
                    }
                    let units = length(&value(h, field), self.unit).unwrap_or_default();
                    let mm = units * [0., 1., 10., 25.4][self.unit];
                    decimal((mm * 1000.).round() / 1000.)
                };
                format!(
                    "{w} × {y} px   ·   {:.2} MP\r\n{} × {} mm   ·   {dpi} dpi",
                    (w * y) as f64 / 1e6,
                    mm(WIDTH, w),
                    mm(HEIGHT, y)
                )
            }
            Err(field) => {
                let rule = match field {
                    DPI => "1–9600 dpi".into(),
                    PAGES => format!(
                        "{} 1–{MAX_PAGES}",
                        tr(l, ["頁數", "页数", "ページ数", "Pages", "페이지 수"])
                    ),
                    PREVIEW => format!("≤ {} MP", MAX_PIXELS / 1_000_000),
                    _ => format!("1–{MAX_DIM} px"),
                };
                format!(
                    "{}\r\n{rule}",
                    tr(
                        l,
                        [
                            "請檢查數值",
                            "请检查数值",
                            "入力値を確認",
                            "Check value",
                            "입력값 확인"
                        ]
                    )
                )
            }
        };
        caption(h, STATUS, &text);
        publishing::enable(h, IDOK, dims.is_ok());
        InvalidateRect(GetDlgItem(h, PREVIEW), null_mut(), 0);
    }
    unsafe fn build(&self, h: HWND) -> Result<Engine, i32> {
        canvas::create(self.parameters(h)?, self.paper, 1).ok_or(WIDTH)
    }
    unsafe fn choose_dpi(&self, h: HWND) {
        let list = CreatePopupMenu();
        if list.is_null() {
            return;
        }
        let mut r = RECT::default();
        GetWindowRect(GetDlgItem(h, DPI), &mut r);
        for &n in &RES {
            let check = if self.dpi(h) == Ok(n as usize) {
                MF_CHECKED
            } else {
                0
            };
            AppendMenuW(
                list,
                MF_STRING | check,
                n as usize,
                wide(&format!("{n} dpi")).as_ptr(),
            );
        }
        let n = TrackPopupMenu(
            list,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_LEFTALIGN,
            r.left,
            r.bottom,
            0,
            h,
            null_mut(),
        );
        DestroyMenu(list);
        if n > 0 {
            caption(h, DPI, &n.to_string());
            self.sync_preset(h);
            self.summary(h);
        }
    }
    unsafe fn choose_paper(&mut self, h: HWND) {
        let mut picker = CHOOSECOLORW {
            lStructSize: size_of::<CHOOSECOLORW>() as u32,
            hwndOwner: h,
            rgbResult: paint::cr(paint::hex(self.paper)),
            lpCustColors: self.custom.as_mut_ptr(),
            Flags: CC_RGBINIT | CC_FULLOPEN,
            ..Default::default()
        };
        if ChooseColorW(&mut picker) != 0 {
            let [r, g, b, _] = picker.rgbResult.to_le_bytes();
            self.paper = [r, g, b];
        }
        for id in [SWAP, PAPER, RESOLUTIONS, PREVIEW] {
            InvalidateRect(GetDlgItem(h, id), null_mut(), 0);
        }
    }
}
impl Panel for Create {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, p: LPARAM) -> isize {
        match m {
            WM_INITDIALOG => {
                let custom = tr(
                    self.l,
                    ["自訂", "自定义", "カスタム", "Custom", "사용자 지정"],
                );
                SendDlgItemMessageW(h, PRESET, CB_ADDSTRING, 0, wide(custom).as_ptr() as isize);
                for &size in SIZES {
                    SendDlgItemMessageW(
                        h,
                        PRESET,
                        CB_ADDSTRING,
                        0,
                        wide(&size.name(self.l)).as_ptr() as isize,
                    );
                }
                for unit in UNITS {
                    SendDlgItemMessageW(h, UNIT, CB_ADDSTRING, 0, wide(unit).as_ptr() as isize);
                }
                SendDlgItemMessageW(h, PRESET, CB_SETCURSEL, 1, 0);
                self.set_unit(h, 0);
                let mut r = RECT::default();
                GetWindowRect(GetDlgItem(h, WIDTH), &mut r);
                for id in [UNIT, PRESET] {
                    SendDlgItemMessageW(
                        h,
                        id,
                        CB_SETITEMHEIGHT,
                        usize::MAX,
                        (r.bottom - r.top - 6).max(14) as isize,
                    );
                }
                for id in WIDTH..=PAGES {
                    let child = GetDlgItem(h, id);
                    SetWindowSubclass(child, Some(number_frame), id as usize, 0);
                    SetWindowPos(
                        child,
                        null_mut(),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                    );
                }
                self.summary(h);
            }
            WM_DRAWITEM if p != 0 && matches!(w as i32, PREVIEW | SWAP | RESOLUTIONS | PAPER) => {
                let item = &*(p as *const DRAWITEMSTRUCT);
                self.draw(h, w as i32, item.hDC, item.rcItem, item.itemState);
            }
            WM_COMMAND => {
                let id = w as u16 as i32;
                let notification = (w >> 16) as u32;
                match id {
                    PRESET if notification == CBN_SELCHANGE => self.select_size(
                        h,
                        SendDlgItemMessageW(h, PRESET, CB_GETCURSEL, 0, 0) as usize,
                    ),
                    UNIT if notification == CBN_SELCHANGE => {
                        self.convert(h, SendDlgItemMessageW(h, UNIT, CB_GETCURSEL, 0, 0) as usize)
                    }
                    SWAP => {
                        let old = value(h, WIDTH);
                        caption(h, WIDTH, &value(h, HEIGHT));
                        caption(h, HEIGHT, &old);
                        self.summary(h);
                    }
                    RESOLUTIONS => self.choose_dpi(h),
                    PAPER => self.choose_paper(h),
                    WIDTH..=PAGES if notification == EN_CHANGE => {
                        if id != PAGES {
                            self.sync_preset(h);
                        }
                        self.summary(h);
                    }
                    IDCANCEL => {
                        EndDialog(h, 0);
                    }
                    IDOK => match self.build(h) {
                        Ok(e) => {
                            self.result = Some(e);
                            EndDialog(h, 1);
                        }
                        Err(id) => {
                            self.summary(h);
                            let bad = GetDlgItem(h, if id == PREVIEW { HEIGHT } else { id });
                            SendMessageW(h, WM_NEXTDLGCTL, bad as usize, 1);
                            SendMessageW(bad, EM_SETSEL, 0, -1);
                        }
                    },
                    _ => return 0,
                }
            }
            WM_CLOSE => {
                EndDialog(h, 0);
            }
            _ => return 0,
        }
        1
    }
}
pub(super) unsafe fn choose(h: HWND, l: Lang) -> Result<Option<Engine>, String> {
    let mut panel = Create::new(l);
    let accepted = form(l).show(h, true, &mut panel)?;
    Ok(if accepted == 1 { panel.result } else { None })
}
