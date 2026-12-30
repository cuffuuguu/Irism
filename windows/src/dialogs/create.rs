//! A single new-document transaction. No live document enters the dialog.
use super::*;
pub(super) mod chrome;
use crate::publishing::{Form, Panel, caption, enable, value};
use WorkflowKind::{Blank, Comic, Illustration};
use windows_sys::Win32::UI::{
    Controls::{DRAWITEMSTRUCT, EM_SETSEL, ODS_FOCUS, ODS_SELECTED, WM_MOUSELEAVE},
    Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
};

const CARD: i32 = 38400;
const PRESET: i32 = 38403;
const WIDTH: i32 = 38404;
const HEIGHT: i32 = 38405;
const DPI: i32 = 38406;
const PAGES: i32 = 38407;
const SWAP: i32 = 38408;
const STATUS: i32 = 38409;
const LABEL: i32 = 38410;
const GUIDE: i32 = LABEL + 6;
const HOT_CARD: u32 = WM_APP + 38;
const TYPES: [WorkflowKind; 3] = [Illustration, Comic, Blank];
const SIZES: [(&str, u32, u32, u32); 5] = [
    ("2048 × 2048", 2048, 2048, 300),
    ("HD  ·  1920 × 1080", 1920, 1080, 96),
    ("A4  ·  2480 × 3508", 2480, 3508, 300),
    ("B5  ·  4299 × 6071", 4299, 6071, 600),
    ("1080 × 1920", 1080, 1920, 144),
];
fn tr(l: Lang, s: [&'static str; 5]) -> &'static str {
    s[match l {
        Lang::Zh => 0,
        Lang::ZhHans => 1,
        Lang::Ja => 2,
        Lang::En => 3,
        Lang::Ko => 4,
    }]
}
fn title(l: Lang, i: usize) -> &'static str {
    tr(
        l,
        [
            ["畫插畫", "画插画", "イラスト", "Illustration", "일러스트"],
            ["畫漫畫", "画漫画", "マンガ", "Comic", "만화"],
            [
                "從空白開始",
                "从空白开始",
                "白紙から",
                "Blank canvas",
                "빈 캔버스",
            ],
        ][i],
    )
}
fn hint(l: Lang, i: usize) -> &'static str {
    tr(
        l,
        [
            [
                "從構圖到打磨",
                "从构图到打磨",
                "構図から仕上げまで",
                "Composition to finish",
                "구도부터 마무리까지",
            ],
            [
                "多頁管理與分鏡",
                "多页管理与分镜",
                "ページ管理とコマ割り",
                "Plan pages and panels",
                "페이지 관리와 컷 구성",
            ],
            [
                "自由繪製，不顯示引導",
                "自由绘制，不显示引导",
                "ガイドなしで描く",
                "Draw without a guide",
                "안내 없이 자유롭게 그리기",
            ],
        ][i],
    )
}

fn guidance(l: Lang, kind: WorkflowKind) -> &'static str {
    tr(
        l,
        match kind {
            Illustration => [
                "在畫布上方用一句話描述場景、人物和明暗，也可以直接動筆。",
                "在画布上方用一句话描述场景、人物和明暗，也可以直接动笔。",
                "キャンバス上部に場面・人物・明暗を一文で入力。すぐに描き始めることもできます。",
                "Describe the scene, people and light above the canvas, or start drawing right away.",
                "캔버스 위에 장면과 인물, 명암을 한 문장으로 적거나 바로 그리세요.",
            ],
            Comic => [
                "先設定頁數，之後可以在頁面管理中加頁或調整順序。",
                "先设置页数，之后可以在页面管理中加页或调整顺序。",
                "ページ数は後から変更できます。ページ管理で追加や並べ替えができます。",
                "Set the page count now. You can add or reorder pages later.",
                "페이지 수를 정하세요. 나중에 페이지를 추가하거나 순서를 바꿀 수 있습니다.",
            ],
            Blank => [
                "打開空白畫布。需要引導時，隨時可從「工作流程」開啟。",
                "打开空白画布。需要引导时，随时可从“工作流程”开启。",
                "白紙から自由に描けます。ガイドは「ワークフロー」からいつでも有効にできます。",
                "Start with a blank canvas. Turn on a guide at any time from Workflows.",
                "빈 캔버스에서 시작하세요. 작업 흐름 메뉴에서 언제든지 안내를 켤 수 있습니다.",
            ],
        },
    )
}

fn form(l: Lang) -> Form {
    let mut f = Form::new(
        tr(
            l,
            [
                "新增文件",
                "新建文档",
                "新規作成",
                "New document",
                "새 문서",
            ],
        ),
        390,
        257,
    );
    f.label(
        LABEL,
        [12, 9, 366, 14],
        tr(
            l,
            [
                "工作流程      ←  →  切換       Enter  建立",
                "工作流程      ←  →  切换       Enter  创建",
                "ワークフロー      ←  →  切り替え       Enter  作成",
                "Workflow      ←  →  Switch       Enter  Create",
                "작업 흐름      ←  →  전환       Enter  만들기",
            ],
        ),
    );
    for i in 0..3 {
        f.control(
            0x80,
            CARD + i,
            BS_OWNERDRAW as u32 | if i == 0 { WS_TABSTOP | WS_GROUP } else { 0 },
            [12 + i as u16 * 124, 25, 118, 84],
            title(l, i as usize),
        );
    }
    f.label(GUIDE, [12, 115, 366, 24], "");
    let labels = [
        tr(
            l,
            [
                "畫布尺寸",
                "画布尺寸",
                "キャンバスサイズ",
                "Canvas size",
                "캔버스 크기",
            ],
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
        tr(
            l,
            [
                "漫畫頁數",
                "漫画页数",
                "ページ数",
                "Comic pages",
                "만화 페이지 수",
            ],
        ),
    ];
    f.label(LABEL + 1, [12, 145, 81, 14], labels[0]);
    f.control(
        0x85,
        PRESET,
        WS_GROUP | WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
        [97, 142, 194, 105],
        "",
    );
    f.button(
        SWAP,
        [298, 141, 80, 17],
        tr(
            l,
            [
                "寬高互換",
                "宽高互换",
                "縦横を入替",
                "Swap sides",
                "가로세로 전환",
            ],
        ),
    );
    for (i, text) in ["2048", "2048", "300", "8"].iter().enumerate() {
        let x = 12 + i as u16 * 93;
        f.label(LABEL + 2 + i as i32, [x, 168, 87, 13], labels[i + 1]);
        f.edit(WIDTH + i as i32, [x, 182, 87, 17], text);
    }
    f.label(STATUS, [12, 205, 366, 16], "");
    f.button(
        IDCANCEL,
        [231, 227, 70, 19],
        l.text("取消", "キャンセル", "Cancel"),
    );
    f.button(
        IDOK,
        [308, 227, 70, 19],
        tr(l, ["建立", "创建", "作成", "Create", "만들기"]),
    );
    f
}

// The three cards are one tab stop. Leave IME, accelerators, tab and Escape
// to the dialog manager. Never keep references to the panel in its children.
unsafe extern "system" fn card_proc(
    child: HWND,
    m: u32,
    w: WPARAM,
    p: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    let parent = GetParent(child);
    match m {
        WM_GETDLGCODE => {
            // An owner-drawn button may otherwise consume the first Enter
            // merely to reselect itself instead of creating the document.
            let code = if w == VK_RETURN as usize {
                DLGC_WANTMESSAGE
            } else {
                DLGC_WANTARROWS
            };
            return DefSubclassProc(child, m, w, p) | code as isize;
        }
        WM_KEYDOWN if w == VK_RETURN as usize => {
            SendMessageW(
                parent,
                WM_COMMAND,
                IDOK as usize,
                GetDlgItem(parent, IDOK) as isize,
            );
            return 0;
        }
        WM_KEYDOWN if matches!(w as u16, VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN) => {
            let offset = if matches!(w as u16, VK_LEFT | VK_UP) {
                2
            } else {
                1
            };
            let next = CARD + (id as i32 - CARD + offset) % 3;
            let target = GetDlgItem(parent, next);
            SendMessageW(parent, WM_COMMAND, next as usize, target as isize);
            SendMessageW(parent, WM_NEXTDLGCTL, target as usize, 1);
            return 0;
        }
        WM_MOUSEMOVE => {
            let mut tracker = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: child,
                dwHoverTime: 0,
            };
            if TrackMouseEvent(&mut tracker) != 0 {
                SendMessageW(parent, HOT_CARD, id, 1);
            }
        }
        WM_MOUSELEAVE => {
            SendMessageW(parent, HOT_CARD, id, 0);
        }
        WM_NCDESTROY => {
            RemoveWindowSubclass(child, Some(card_proc), id);
        }
        _ => {}
    }
    DefSubclassProc(child, m, w, p)
}

// Use dialog units rather than scaling device pixels from the last monitor.
unsafe fn arrange_fields(h: HWND, comic: bool) {
    let n = if comic { 4 } else { 3 };
    let pitch = 372 / n;
    for id in [PAGES, LABEL + 5] {
        enable(h, id, comic);
        ShowWindow(GetDlgItem(h, id), if comic { SW_SHOWNA } else { SW_HIDE });
    }
    for i in 0..n {
        for (id, y, height) in [(LABEL + 2 + i, 168, 13), (WIDTH + i, 182, 17)] {
            let mut r = rect(12 + pitch * i, y, pitch - 6, height);
            MapDialogRect(h, &mut r);
            MoveWindow(
                GetDlgItem(h, id),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                1,
            );
        }
    }
}

unsafe fn draw(item: &DRAWITEMSTRUCT, l: Lang, i: usize, selected: bool, hot: bool) {
    let dc = item.hDC;
    let state = SaveDC(dc);
    let r = item.rcItem;
    let w = r.right - r.left;
    let h = r.bottom - r.top;
    let x = |v: i32| r.left + w * v / 100;
    let y = |v: i32| r.top + h * v / 90;
    let bounds = |a, b, c, d| RECT {
        left: x(a),
        top: y(b),
        right: x(c),
        bottom: y(d),
    };
    let accent = [0x90c7ff, 0xf7be87, 0x91d8c5][i];
    chrome::smooth(dc, r, |dc, r| {
        glyph(dc, r, i, selected, hot, item.itemState)
    });
    SetBkMode(dc, TRANSPARENT as i32);
    paint::label(
        dc,
        bounds(3, 50, 97, 67),
        title(l, i),
        if selected { accent } else { 0xd9dee8 },
        h * 11 / 100,
        true,
        true,
    );
    paint::label(
        dc,
        bounds(3, 67, 97, 84),
        hint(l, i),
        0xb9c1cd,
        (h * 85 / 1000).max(11),
        false,
        true,
    );
    if state != 0 {
        RestoreDC(dc, state);
    }
}
unsafe fn glyph(dc: HDC, r: RECT, i: usize, selected: bool, hot: bool, flags: u32) {
    let w = r.right - r.left;
    let h = r.bottom - r.top;
    let x = |v: i32| r.left + w * v / 100;
    let y = |v: i32| r.top + h * v / 90;
    let bounds = |a, b, c, d| RECT {
        left: x(a),
        top: y(b),
        right: x(c),
        bottom: y(d),
    };
    let accent = [0x90c7ff, 0xf7be87, 0x91d8c5][i];
    let ink = 0x252934;
    let rule = if flags & ODS_FOCUS != 0 {
        0xafd6f3
    } else if selected || hot {
        accent
    } else {
        0x656973
    };
    let bg = if flags & ODS_SELECTED != 0 {
        0x1a222e
    } else if selected {
        [0x273e53, 0x483930, 0x27423e][i]
    } else if hot {
        0x363f49
    } else {
        0x292c34
    };
    SetBkMode(dc, TRANSPARENT as i32);
    paint::fill(dc, r, 0x383838);
    paint::boxy(dc, r, rule, h / 9);
    let mut inside = r;
    let stroke = (h * if flags & ODS_FOCUS != 0 { 2 } else { 1 } + 75) / 150;
    InflateRect(&mut inside, -stroke.max(1), -stroke.max(1));
    paint::boxy(dc, inside, bg, h / 10);
    if selected {
        let stroke = (h / 70).max(2);
        paint::line(dc, x(86), y(11), x(89), y(14), accent, stroke);
        paint::line(dc, x(89), y(14), x(94), y(8), accent, stroke);
    }
    match i {
        0 => {
            paint::boxy(dc, bounds(28, 13, 72, 45), accent, h / 23);
            paint::boxy(dc, bounds(31, 16, 69, 42), ink, h / 32);
            paint::boxy(dc, bounds(54, 19, 63, 28), 0xffcc86, h / 7);
            let mut pts = [
                (31, 38),
                (42, 25),
                (53, 36),
                (60, 30),
                (69, 39),
                (69, 42),
                (31, 42),
            ]
            .map(|(a, b)| POINT { x: x(a), y: y(b) });
            let brush = CreateSolidBrush(paint::cr(accent));
            let old = SelectObject(dc, brush);
            let pen = SelectObject(dc, GetStockObject(NULL_PEN));
            Polygon(dc, pts.as_mut_ptr(), pts.len() as i32);
            SelectObject(dc, pen);
            SelectObject(dc, old);
            DeleteObject(brush);
        }
        1 => {
            paint::boxy(dc, bounds(34, 8, 66, 48), accent, h / 30);
            for (a, b, c, d) in [(37, 11, 63, 25), (37, 27, 47, 45), (49, 27, 63, 45)] {
                paint::fill(dc, bounds(a, b, c, d), ink);
            }
            for k in 0..3 {
                paint::line(
                    dc,
                    x(39),
                    y(14 + k * 4),
                    x(55 + k * 2),
                    y(13 + k * 4),
                    accent,
                    (h / 95).max(1),
                );
            }
            paint::boxy(dc, bounds(51, 30, 61, 38), accent, h / 10);
        }
        _ => {
            paint::boxy(dc, bounds(32, 13, 61, 48), 0x568c87, h / 28);
            paint::boxy(dc, bounds(36, 9, 66, 45), bg, h / 28);
            paint::boxy(dc, bounds(38, 7, 68, 43), accent, h / 28);
            paint::fill(dc, bounds(41, 10, 65, 40), bg);
            paint::line(dc, x(47), y(25), x(59), y(25), accent, (h / 70).max(2));
            paint::line(dc, x(53), y(18), x(53), y(32), accent, (h / 70).max(2));
        }
    }
}
struct Create {
    l: Lang,
    selected: usize,
    hot: Option<i32>,
    result: Option<Engine>,
}
impl Create {
    fn new(l: Lang) -> Self {
        Self {
            l,
            selected: 0,
            hot: None,
            result: None,
        }
    }
    unsafe fn select(&mut self, h: HWND, i: usize) {
        self.selected = i;
        for j in 0..3 {
            let item = GetDlgItem(h, CARD + j);
            let style = GetWindowLongPtrW(item, GWL_STYLE) as u32 & !WS_TABSTOP;
            let style = if j == i as i32 {
                style | WS_TABSTOP
            } else {
                style
            };
            SetWindowLongPtrW(item, GWL_STYLE, style as isize);
            InvalidateRect(item, null_mut(), 0);
        }
        arrange_fields(h, TYPES[i] == Comic);
        caption(h, GUIDE, guidance(self.l, TYPES[i]));
        self.summary(h);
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
        if width > MAX_PIXELS / height || width.div_ceil(SIDE) > MAX_TILES / height.div_ceil(SIDE) {
            return Err(HEIGHT);
        }
        Ok([
            width,
            height,
            number(DPI, 9600)?,
            if TYPES[self.selected] == Comic {
                number(PAGES, MAX_PAGES)?
            } else {
                1
            },
        ])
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
                        tr(l, ["頁數", "页数", "ページ", "Pages", "페이지"])
                    ),
                    _ => format!("1–{MAX_DIM} px    ·    ≤ 96 MP"),
                };
                format!(
                    "{}    ·    {rule}",
                    tr(
                        l,
                        [
                            "請檢查尺寸",
                            "请检查尺寸",
                            "サイズを確認",
                            "Check dimensions",
                            "크기 확인"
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
        e.init_workflow_with_pages(TYPES[self.selected], pages)
            .then_some(e)
            .ok_or(PAGES)
    }
}
impl Panel for Create {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, p: LPARAM) -> isize {
        match m {
            WM_INITDIALOG => {
                for id in CARD..PRESET {
                    SetWindowSubclass(GetDlgItem(h, id), Some(card_proc), id as usize, 0);
                }
                let custom = tr(
                    self.l,
                    ["自訂", "自定义", "カスタム", "Custom", "사용자 지정"],
                );
                for label in std::iter::once(custom).chain(SIZES.iter().map(|v| v.0)) {
                    SendDlgItemMessageW(h, PRESET, CB_ADDSTRING, 0, wide(label).as_ptr() as isize);
                }
                SendDlgItemMessageW(h, PRESET, CB_SETCURSEL, 1, 0);
                self.select(h, 0);
            }
            HOT_CARD => {
                let id = w as i32;
                let hot = if p != 0 {
                    Some(id)
                } else {
                    self.hot.filter(|&j| j != id)
                };
                if hot != self.hot {
                    for key in self.hot.into_iter().chain(hot) {
                        InvalidateRect(GetDlgItem(h, key), null_mut(), 0);
                    }
                    self.hot = hot;
                }
            }
            WM_DRAWITEM if p != 0 && (CARD..CARD + 3).contains(&(w as i32)) => {
                let i = (w as i32 - CARD) as usize;
                draw(
                    &*(p as *const DRAWITEMSTRUCT),
                    self.l,
                    i,
                    i == self.selected,
                    self.hot == Some(w as i32),
                );
            }
            WM_COMMAND => {
                let id = w as u16 as i32;
                let notification = (w >> 16) as u32;
                if (CARD..CARD + 3).contains(&id) && notification == 0 {
                    self.select(h, (id - CARD) as usize);
                } else if id == PRESET && notification == CBN_SELCHANGE {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comic_edges_have_partial_coverage_and_buttons_keep_dark_backgrounds() {
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            let mut info = BITMAPINFO::default();
            info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as _;
            info.bmiHeader.biWidth = 1000;
            info.bmiHeader.biHeight = -460;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            let mut bits = null_mut();
            let dib = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            assert!(!dib.is_null());
            let old = SelectObject(dc, dib);
            for dpi in [96, 144, 192] {
                let w = 208 * dpi / 96;
                let h = 156 * dpi / 96;
                chrome::smooth(dc, rect(0, 0, w, h), |dc, r| {
                    glyph(dc, r, 1, false, false, 0)
                });
                GdiFlush();
                let pixels = std::slice::from_raw_parts(bits.cast::<u32>(), 460000);
                let mut partial = 0;
                for y in h * 13 / 90..h * 24 / 90 {
                    for x in w * 39 / 100..w * 60 / 100 {
                        let red = (pixels[(y * 1000 + x) as usize] >> 16) & 255;
                        if (44..240).contains(&red) {
                            partial += 1;
                        }
                    }
                }
                assert!(partial > 15, "no antialiasing at {dpi} DPI");
            }
            let mut panel = Create::new(Lang::Ja);
            publishing::test_form(form(Lang::Ja), &mut panel, true, |h, _| {
                for id in [PRESET, SWAP, IDCANCEL, IDOK] {
                    let child = GetDlgItem(h, id);
                    let mut r = RECT::default();
                    GetClientRect(child, &mut r);
                    paint::fill(dc, r, 0xffffff);
                    SendMessageW(child, WM_PRINTCLIENT, dc as _, PRF_CLIENT as _);
                    let color = GetPixel(dc, r.right / 2, (r.bottom / 6).max(2));
                    assert!(
                        (color & 255) < 150 && ((color >> 8) & 255) < 165,
                        "control {id} {color:x}"
                    );
                }
            });
            SelectObject(dc, old);
            DeleteObject(dib);
            DeleteDC(dc);
        }
    }

    #[test]
    fn keyboard_switches_layout_and_retains_size_and_pages() {
        unsafe {
            let mut panel = Create::new(Lang::Zh);
            publishing::test_form(form(Lang::Zh), &mut panel, true, |h, _| {
                let field_width = || {
                    let mut r = RECT::default();
                    GetWindowRect(GetDlgItem(h, WIDTH), &mut r);
                    r.right - r.left
                };
                let press = |i, key| {
                    let item = GetDlgItem(h, CARD + i);
                    assert_ne!(GetWindowLongPtrW(item, GWL_STYLE) as u32 & WS_TABSTOP, 0);
                    assert_ne!(
                        SendMessageW(item, WM_GETDLGCODE, 0, 0) as u32 & DLGC_WANTARROWS,
                        0
                    );
                    SendMessageW(item, WM_KEYDOWN, key as usize, 0);
                };
                assert!(value(h, GUIDE).contains("一句話"));
                assert!(value(h, STATUS).contains("173.4 × 173.4 mm"));
                let full = field_width();
                press(0, VK_RIGHT);
                assert!(field_width() < full);
                assert_ne!(IsWindowEnabled(GetDlgItem(h, PAGES)), 0);
                caption(h, PAGES, "11");
                press(1, VK_RIGHT);
                assert_eq!(field_width(), full);
                assert_eq!(IsWindowEnabled(GetDlgItem(h, PAGES)), 0);
                press(2, VK_RIGHT);
                assert!(value(h, GUIDE).contains("一句話"));
                press(0, VK_LEFT);
                press(2, VK_LEFT);
                press(1, VK_RETURN);
            });
            let e = panel.result.unwrap();
            assert_eq!(e.doc().workflow(), Comic);
            assert_eq!(e.doc().page_count(), 11);
        }
    }

    #[test]
    fn hidden_new_document_preserves_custom_size_and_starts_without_history() {
        unsafe {
            for l in [Lang::Zh, Lang::ZhHans, Lang::Ja, Lang::En, Lang::Ko] {
                for (i, kind) in TYPES.into_iter().enumerate() {
                    let mut panel = Create::new(l);
                    publishing::test_form(form(l), &mut panel, true, |h, _| {
                        assert_eq!(IsWindowEnabled(GetDlgItem(h, PAGES)), 0);
                        assert_eq!(value(h, WIDTH), "2048");
                        if i != 0 {
                            SendMessageW(h, WM_COMMAND, CARD as usize + i, 0);
                        }
                        assert_eq!(IsWindowEnabled(GetDlgItem(h, PAGES)) != 0, kind == Comic);
                        caption(h, WIDTH, "640");
                        caption(h, HEIGHT, "800");
                        caption(h, DPI, "350");
                        caption(h, PAGES, "6");
                        SendMessageW(h, WM_COMMAND, SWAP as usize, 0);
                        SendMessageW(h, WM_COMMAND, IDOK as usize, 0);
                    });
                    let e = panel.result.unwrap();
                    assert_eq!(e.doc().workflow(), kind);
                    assert_eq!(e.doc().page_count(), if kind == Comic { 6 } else { 1 });
                    assert_eq!(
                        (e.doc().width(), e.doc().height(), e.doc().settings().dpi),
                        (800, 640, 350)
                    );
                    assert_eq!(e.history_position(), (0, 0));
                }
            }
        }
    }
    #[test]
    fn hidden_new_document_validates_pages_and_canvas_before_accepting() {
        unsafe {
            let mut panel = Create::new(Lang::En);
            publishing::test_form(form(Lang::En), &mut panel, true, |h, _| {
                SendDlgItemMessageW(h, PRESET, CB_SETCURSEL, 3, 0);
                SendMessageW(
                    h,
                    WM_COMMAND,
                    PRESET as usize | ((CBN_SELCHANGE as usize) << 16),
                    0,
                );
                assert_eq!(value(h, WIDTH), "2480");
                assert_eq!(value(h, HEIGHT), "3508");
                SendMessageW(h, WM_COMMAND, (CARD + 1) as usize, 0);
                for (field, bad, restore) in [
                    (PAGES, "0", "2"),
                    (PAGES, "257", "2"),
                    (WIDTH, "99999999", "512"),
                    (DPI, "9601", "300"),
                ] {
                    caption(h, field, bad);
                    SendMessageW(h, WM_COMMAND, IDOK as usize, 0);
                    assert!(value(h, STATUS).contains("Check dimensions"));
                    caption(h, field, restore);
                }
                SendMessageW(h, WM_COMMAND, IDCANCEL as usize, 0);
            });
            assert!(panel.result.is_none());
        }
    }

    #[test]
    fn new_document_guide_preview() {
        let Some(dir) = std::env::var_os("IRISM_GUIDE_PREVIEW")
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
        else {
            return;
        };
        std::fs::create_dir_all(&dir).unwrap();
        unsafe {
            let mut panel = Create::new(Lang::Zh);
            publishing::test_form(form(Lang::Zh), &mut panel, true, |h, _| {
                let mut client = RECT::default();
                GetClientRect(h, &mut client);
                crate::flow::export_dib(
                    &dir.join("guide-00-create.png"),
                    client.right,
                    client.bottom,
                    |dc| {
                        paint::fill(dc, client, 0x383838);
                        for id in (CARD..=LABEL + 5).chain([IDCANCEL, IDOK]) {
                            let child = GetDlgItem(h, id);
                            assert!(!child.is_null());
                            let mut r = RECT::default();
                            GetWindowRect(child, &mut r);
                            MapWindowPoints(null_mut(), h, (&raw mut r).cast(), 2);
                            let save = SaveDC(dc);
                            if (CARD..PRESET).contains(&id) {
                                let item = DRAWITEMSTRUCT {
                                    CtlID: id as u32,
                                    hwndItem: child,
                                    hDC: dc,
                                    rcItem: r,
                                    ..Default::default()
                                };
                                SendMessageW(
                                    h,
                                    WM_DRAWITEM,
                                    id as usize,
                                    (&raw const item) as isize,
                                );
                            } else {
                                IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
                                SetViewportOrgEx(dc, r.left, r.top, null_mut());
                                SendMessageW(
                                    child,
                                    WM_PRINTCLIENT,
                                    dc as usize,
                                    (PRF_CLIENT | PRF_ERASEBKGND) as isize,
                                );
                                // Hidden EDIT and combo windows can skip
                                // painting their value. Use the live text,
                                // client bounds, enabled state and HFONT.
                                if (PRESET..=PAGES).contains(&id) {
                                    let mut box_rect =
                                        rect(0, 0, r.right - r.left, r.bottom - r.top);
                                    let enabled = IsWindowEnabled(child) != 0;
                                    if id == PRESET {
                                        box_rect.right -= GetSystemMetrics(SM_CXVSCROLL) + 2;
                                    } else {
                                        paint::fill(
                                            dc,
                                            box_rect,
                                            if enabled { 0x999999 } else { 0x606060 },
                                        );
                                    }
                                    InflateRect(&mut box_rect, -2, -2);
                                    paint::fill(
                                        dc,
                                        box_rect,
                                        if enabled { 0x282828 } else { 0x383838 },
                                    );
                                    let font = SendMessageW(child, WM_GETFONT, 0, 0);
                                    if font != 0 {
                                        SelectObject(dc, font as HGDIOBJ);
                                    }
                                    SetTextColor(dc, if enabled { 0xeaeaea } else { 0x999999 });
                                    SetBkMode(dc, TRANSPARENT as i32);
                                    box_rect.left += 4;
                                    let text = value(h, id);
                                    assert!(!text.is_empty());
                                    DrawTextW(
                                        dc,
                                        wide(&text).as_ptr(),
                                        -1,
                                        &mut box_rect,
                                        DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                                    );
                                }
                            }
                            RestoreDC(dc, save);
                        }
                    },
                );
            });
        }
    }
}
