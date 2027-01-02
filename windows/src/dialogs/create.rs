//! A single new-document transaction. No live document enters the dialog.
use super::*;
pub(super) mod chrome;
use crate::migration::tr;
use crate::publishing::{Form, Panel, caption, value};
use windows_sys::Win32::UI::{
    Controls::{EM_SETSEL, WM_MOUSELEAVE},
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
const SIZES: [(&str, u32, u32, u32); 5] = [
    ("2048 × 2048", 2048, 2048, 300),
    ("HD  ·  1920 × 1080", 1920, 1080, 96),
    ("A4  ·  2480 × 3508", 2480, 3508, 300),
    ("B5  ·  4299 × 6071", 4299, 6071, 600),
    ("1080 × 1920", 1080, 1920, 144),
];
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
        390,
        127,
    );
    let labels = [
        tr(
            l,
            ["預設尺寸", "预设尺寸", "プリセット", "Preset", "프리셋"],
        ),
        tr(
            l,
            [
                "寬度 (px)",
                "宽度 (px)",
                "幅 (px)",
                "Width (px)",
                "너비 (px)",
            ],
        ),
        tr(
            l,
            [
                "高度 (px)",
                "高度 (px)",
                "高さ (px)",
                "Height (px)",
                "높이 (px)",
            ],
        ),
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
        tr(l, ["頁數", "页数", "ページ数", "Pages", "페이지 수"]),
    ];
    f.label(LABEL, [12, 14, 64, 14], labels[0]);
    f.control(
        0x85,
        PRESET,
        WS_GROUP | WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
        [79, 11, 212, 105],
        "",
    );
    f.button(
        SWAP,
        [298, 10, 80, 17],
        tr(
            l,
            [
                "寬高互換",
                "宽高互换",
                "縦横を入れ替え",
                "Swap sides",
                "가로세로 전환",
            ],
        ),
    );
    for (i, text) in ["2048", "2048", "300", "1"].iter().enumerate() {
        let x = 12 + i as u16 * 93;
        f.label(LABEL + 1 + i as i32, [x, 37, 87, 13], labels[i + 1]);
        f.edit(WIDTH + i as i32, [x, 51, 87, 17], text);
    }
    f.label(STATUS, [12, 75, 366, 16], "");
    f.button(
        IDCANCEL,
        [231, 97, 70, 19],
        tr(l, ["取消", "取消", "キャンセル", "Cancel", "취소"]),
    );
    f.button(
        IDOK,
        [308, 97, 70, 19],
        tr(l, ["建立", "创建", "作成", "Create", "만들기"]),
    );
    f
}

struct Create {
    l: Lang,
    result: Option<Engine>,
}
impl Create {
    fn new(l: Lang) -> Self {
        Self { l, result: None }
    }
    unsafe fn parameters(&self, h: HWND) -> Result<[usize; 4], i32> {
        let number = |id, limit| {
            value(h, id)
                .parse::<usize>()
                .ok()
                .filter(|v| (1..=limit).contains(v))
                .ok_or(id)
        };
        let width = number(WIDTH, MAX_DIM)?;
        let height = number(HEIGHT, MAX_DIM)?;
        if width > MAX_PIXELS / height
            || width.div_ceil(SIDE) > MAX_GRID_TILES / height.div_ceil(SIDE)
        {
            return Err(HEIGHT);
        }
        Ok([width, height, number(DPI, 9600)?, number(PAGES, MAX_PAGES)?])
    }
    unsafe fn summary(&self, h: HWND) {
        let l = self.l;
        let text = match self.parameters(h) {
            Ok([w, y, dpi, _]) => format!(
                ".irsp    ·    {w} × {y} px    ·    {:.1} × {:.1} mm    ·    {dpi} dpi",
                w as f64 * 25.4 / dpi as f64,
                y as f64 * 25.4 / dpi as f64
            ),
            Err(field) => {
                let rule = match field {
                    DPI => "1–9600 dpi".to_owned(),
                    PAGES => format!(
                        "{} 1–{MAX_PAGES}",
                        tr(l, ["頁數", "页数", "ページ数", "Pages", "페이지"])
                    ),
                    _ => format!("1–{MAX_DIM} px    ·    ≤ {} MP", MAX_PIXELS / 1_000_000),
                };
                format!(
                    "{}    ·    {rule}",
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
    }
    unsafe fn build(&self, h: HWND) -> Result<Engine, i32> {
        let [w, height, dpi, pages] = self.parameters(h)?;
        let mut e = new_canvas(&format!("{w} {height} {dpi}")).ok_or(WIDTH)?;
        e.init_pages(pages).then_some(e).ok_or(PAGES)
    }
}
impl Panel for Create {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, _: LPARAM) -> isize {
        match m {
            WM_INITDIALOG => {
                let custom = tr(
                    self.l,
                    ["自訂", "自定义", "カスタム", "Custom", "사용자 지정"],
                );
                for label in std::iter::once(custom).chain(SIZES.iter().map(|v| v.0)) {
                    SendDlgItemMessageW(h, PRESET, CB_ADDSTRING, 0, wide(label).as_ptr() as isize);
                }
                SendDlgItemMessageW(h, PRESET, CB_SETCURSEL, 1, 0);
                self.summary(h);
            }
            WM_COMMAND => {
                let id = w as u16 as i32;
                let notification = (w >> 16) as u32;
                if id == PRESET && notification == CBN_SELCHANGE {
                    let idx = SendDlgItemMessageW(h, PRESET, CB_GETCURSEL, 0, 0);
                    if let Some(&(_, x, y, dpi)) = SIZES.get((idx - 1) as usize) {
                        for (id, n) in [(WIDTH, x), (HEIGHT, y), (DPI, dpi)] {
                            caption(h, id, &n.to_string());
                        }
                        self.summary(h);
                    }
                } else if id == SWAP {
                    let old = value(h, WIDTH);
                    caption(h, WIDTH, &value(h, HEIGHT));
                    caption(h, HEIGHT, &old);
                    SendDlgItemMessageW(h, PRESET, CB_SETCURSEL, 0, 0);
                    self.summary(h);
                } else if (WIDTH..=PAGES).contains(&id) && notification == EN_CHANGE {
                    if id != PAGES {
                        SendDlgItemMessageW(h, PRESET, CB_SETCURSEL, 0, 0);
                    }
                    self.summary(h);
                } else if id == IDCANCEL {
                    EndDialog(h, 0);
                } else if id == IDOK {
                    match self.build(h) {
                        Ok(e) => {
                            self.result = Some(e);
                            EndDialog(h, 1);
                        }
                        Err(id) => {
                            self.summary(h);
                            let bad = GetDlgItem(h, id);
                            SendMessageW(h, WM_NEXTDLGCTL, bad as usize, 1);
                            SendMessageW(bad, EM_SETSEL, 0, -1);
                        }
                    }
                } else {
                    return 0;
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
