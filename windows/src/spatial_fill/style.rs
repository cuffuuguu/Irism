//! Layer-local controls. Preview one isolated crop of the selected layer,
//! including its opacity and mask. The live document only changes on OK.
use super::*;

const TINT: i32 = 510;
const BORDER: i32 = 511;
const WIDTH: i32 = 512;
const BLUE: i32 = 513;
const REVERSE: i32 = 514;
const BEFORE: i32 = 515;
fn label(l: Lang) -> &'static str {
    tr(
        l,
        [
            "圖層顏色與外框…",
            "图层颜色与描边…",
            "レイヤーカラーとフチ…",
            "Layer colour and border…",
            "레이어 색상 및 테두리…",
        ],
    )
}
pub(super) fn menu(a: &App, m: &mut Menu) {
    if m.key != "layer" {
        return;
    }
    let d = a.work.doc();
    let l = a.work.lang();
    let available = d.can_style(d.active()) && a.work.e.selected_layers().len() == 1;
    let index = m
        .items
        .iter()
        .position(|i| i.key == "menu.layer_tones")
        .map_or(m.items.len(), |i| i + 1);
    m.add("spatial.style", label(l)).enabled = available;
    m.mark(
        "spatial.tint",
        tr(
            l,
            [
                "切換圖層顏色（預設藍稿）",
                "切换图层颜色（默认蓝稿）",
                "レイヤーカラーを切り替え（初期色は青）",
                "Toggle layer colour (blue by default)",
                "레이어 색상 전환 (기본 파란색)",
            ],
        ),
        d.layer_style(d.active()).is_some_and(|s| s.tint),
    )
    .enabled = available;
    let has_saved = d.layer_style(d.active()).is_some();
    if has_saved {
        m.add(
            "spatial.reset",
            tr(
                l,
                [
                    "移除圖層顏色與外框",
                    "移除图层颜色和描边",
                    "レイヤーカラーとフチを削除",
                    "Remove layer colour and border",
                    "레이어 색상과 테두리 삭제",
                ],
            ),
        )
        .enabled = available;
    }
    m.items[index..].rotate_right(2 + usize::from(has_saved));
}

struct StylePanel {
    doc: Snapshot,
    space: ColourSpace,
    style: LayerStyle,
    presets: [u32; 16],
    l: Lang,
    preview: Option<(LayerStyle, Vec<u32>)>,
}

const W: usize = 228;
const H: usize = 184;

impl StylePanel {
    fn form(&self) -> Form {
        let l = self.l;
        let mut form = Form::new(label(l).trim_end_matches('…'), 342, 208);
        form.control(0x82, PREVIEW, WS_DISABLED | 0x000d, [9, 10, 140, 122], "");
        form.label(
            201,
            [9, 136, 140, 26],
            tr(
                l,
                [
                    "圖層局部預覽（含蒙版）",
                    "图层局部预览（含蒙版）",
                    "選択レイヤーの一部をマスク込みで表示",
                    "Layer detail with mask",
                    "마스크 포함 레이어 부분 미리 보기",
                ],
            ),
        );
        let check = WS_TABSTOP | BS_AUTOCHECKBOX as u32;
        form.control(
            0x80,
            BEFORE,
            check,
            [9, 164, 137, 16],
            tr(
                l,
                [
                    "顯示原色與原輪廓",
                    "显示原色与原轮廓",
                    "元の状態を表示",
                    "Show original",
                    "원본 보기",
                ],
            ),
        );
        form.control(
            0x80,
            TINT,
            check,
            [159, 10, 174, 16],
            tr(
                l,
                [
                    "圖層顏色",
                    "图层颜色",
                    "レイヤーカラー",
                    "Layer colour",
                    "레이어 색상",
                ],
            ),
        );
        form.button(
            BLUE,
            [159, 77, 81, 18],
            tr(
                l,
                ["藍稿", "蓝稿", "青い下描き", "Blue pencil", "파란 밑그림"],
            ),
        );
        form.button(
            REVERSE,
            [244, 77, 89, 18],
            tr(
                l,
                [
                    "交換雙色",
                    "交换双色",
                    "2色を入れ替え",
                    "Swap colours",
                    "두 색 교환",
                ],
            ),
        );
        form.control(
            0x80,
            BORDER,
            check,
            [159, 104, 174, 16],
            tr(l, ["外框", "描边", "フチ", "Border", "테두리"]),
        );
        for (i, (y, text)) in [
            (
                31,
                tr(
                    l,
                    [
                        "黑色替換為",
                        "黑色替换为",
                        "黒の置換色",
                        "Replace black",
                        "검정 대체색",
                    ],
                ),
            ),
            (
                54,
                tr(
                    l,
                    [
                        "白色替換為",
                        "白色替换为",
                        "白の置換色",
                        "Replace white",
                        "흰색 대체색",
                    ],
                ),
            ),
            (
                125,
                tr(
                    l,
                    [
                        "外框顏色",
                        "描边颜色",
                        "フチの色",
                        "Border colour",
                        "테두리 색상",
                    ],
                ),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            form.label(210 + i as i32, [159, y + 2, 87, 15], text);
            form.control(
                0x80,
                PICK + i as i32,
                WS_TABSTOP | BS_OWNERDRAW as u32,
                [248, y, 20, 17],
                "",
            );
            form.edit(COLOR + i as i32, [272, y, 61, 17], "");
        }
        form.label(
            215,
            [159, 151, 105, 16],
            tr(
                l,
                [
                    "粗細 1–32 px",
                    "粗细 1–32 px",
                    "フチの太さ 1–32 px",
                    "Width 1–32 px",
                    "두께 1–32 px",
                ],
            ),
        );
        form.edit(WIDTH, [272, 148, 61, 17], &self.style.width.to_string());
        form.label(NOTE, [9, 181, 192, 20], "");
        form.button(
            IDCANCEL,
            [207, 181, 60, 18],
            l.text("取消", "キャンセル", "Cancel"),
        );
        form.button(IDOK, [272, 181, 61, 18], l.text("確定", "決定", "OK"));
        form
    }
    unsafe fn sync(&self, h: HWND) {
        for (id, checked) in [(TINT, self.style.tint), (BORDER, self.style.border)] {
            SendDlgItemMessageW(h, id, BM_SETCHECK, checked as usize, 0);
        }
        for (i, color) in [self.style.dark, self.style.light, self.style.edge]
            .into_iter()
            .enumerate()
        {
            caption(h, COLOR + i as i32, &hex_color(color));
        }
    }
    unsafe fn read(&self, h: HWND) -> Option<LayerStyle> {
        let mut style = self.style;
        style.tint = SendDlgItemMessageW(h, TINT, BM_GETCHECK, 0, 0) != 0;
        style.border = SendDlgItemMessageW(h, BORDER, BM_GETCHECK, 0, 0) != 0;
        if style.tint {
            style.dark = rgb_hex(&value(h, COLOR))?;
            style.light = rgb_hex(&value(h, COLOR + 1))?;
        }
        if style.border {
            style.edge = rgb_hex(&value(h, COLOR + 2))?;
            style.width = value(h, WIDTH).parse().ok()?;
        }
        style.valid().then_some(style)
    }
    unsafe fn update(&mut self, h: HWND) {
        for (button, ids) in [
            (TINT, &[PICK, PICK + 1, COLOR, COLOR + 1, REVERSE][..]),
            (BORDER, &[PICK + 2, COLOR + 2, WIDTH][..]),
        ] {
            let on = SendDlgItemMessageW(h, button, BM_GETCHECK, 0, 0) != 0;
            for &id in ids {
                enable(h, id, on);
            }
        }
        let valid = self.read(h);
        if let Some(style) = valid {
            self.style = style;
            caption(h, NOTE, "");
        } else {
            caption(
                h,
                NOTE,
                tr(
                    self.l,
                    [
                        "請檢查色碼及粗細。",
                        "请检查色值和粗细。",
                        "色と太さを確認してください。",
                        "Check HEX and width.",
                        "색상 코드와 두께를 확인하세요.",
                    ],
                ),
            );
        }
        enable(h, IDOK, valid.is_some());
        for id in [PREVIEW, PICK, PICK + 1, PICK + 2] {
            InvalidateRect(GetDlgItem(h, id), null_mut(), 0);
        }
    }
    fn bitmap(&mut self, style: LayerStyle) -> Option<&[u32]> {
        if self.preview.as_ref().is_none_or(|(s, _)| s != &style) {
            let mut raw = self.doc.style_preview(self.doc.active(), style, W, H)?;
            self.space.paint_display(&mut raw).ok()?;
            let data = raw
                .as_chunks::<4>()
                .0
                .iter()
                .enumerate()
                .map(|(i, &p)| checker(p, (i % W) as i32, (i / W) as i32))
                .collect();
            self.preview = Some((style, data));
        }
        self.preview.as_ref().map(|(_, data)| data.as_slice())
    }
    unsafe fn draw(&mut self, h: HWND, d: &DRAWITEMSTRUCT) -> isize {
        let id = d.CtlID as i32;
        if (PICK..=PICK + 2).contains(&id) {
            let c = [self.style.dark, self.style.light, self.style.edge][(id - PICK) as usize];
            paint::fill(d.hDC, d.rcItem, paint::hex(self.space.to_display(c)));
            return 1;
        }
        if id != PREVIEW {
            return 0;
        }
        let mut style = self.style;
        if SendDlgItemMessageW(h, BEFORE, BM_GETCHECK, 0, 0) != 0 {
            style.tint = false;
            style.border = false;
        }
        if let Some(data) = self.bitmap(style) {
            paint::dib(
                d.hDC,
                d.rcItem,
                W as i32,
                H as i32,
                data.as_ptr().cast(),
                false,
            );
        }
        1
    }
}
impl Panel for StylePanel {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, l: LPARAM) -> isize {
        match m {
            WM_INITDIALOG => {
                self.sync(h);
                self.update(h);
            }
            WM_DRAWITEM if l != 0 => return self.draw(h, &*(l as *const DRAWITEMSTRUCT)),
            WM_COMMAND => {
                let id = (w & 65535) as i32;
                match id {
                    IDOK => {
                        if let Some(s) = self.read(h) {
                            self.style = s;
                            EndDialog(h, 1);
                        }
                        return 1;
                    }
                    IDCANCEL => {
                        EndDialog(h, 0);
                        return 1;
                    }
                    BLUE => {
                        if let Some(s) = LayerStyle::blue(&self.doc) {
                            self.style.tint = true;
                            self.style.dark = s.dark;
                            self.style.light = s.light;
                            self.sync(h);
                        }
                    }
                    REVERSE => {
                        std::mem::swap(&mut self.style.dark, &mut self.style.light);
                        self.sync(h);
                    }
                    TINT | BORDER | BEFORE => (),
                    i if (PICK..=PICK + 2).contains(&i) => {
                        let c = [self.style.dark, self.style.light, self.style.edge]
                            [(i - PICK) as usize];
                        if let Some(c) = pick_rgb(h, c, &self.space, &mut self.presets) {
                            caption(h, COLOR + i - PICK, &hex_color(c));
                        }
                    }
                    _ if w >> 16 == EN_CHANGE as usize => (),
                    _ => return 0,
                }
                self.update(h);
            }
            _ => return 0,
        }
        1
    }
}

fn unavailable(l: Lang) -> String {
    tr(
        l,
        [
            "請選取一個未鎖定的繪圖圖層。",
            "请选择一个未锁定的绘图图层。",
            "編集できる描画レイヤーを1枚選択してください。",
            "Select one editable drawing layer.",
            "편집 가능한 그리기 레이어 한 개를 선택하세요.",
        ],
    )
    .to_owned()
}
pub(super) unsafe fn run(a: &mut App, h: HWND, id: &str) -> Result<(), String> {
    let l = a.work.lang();
    let d = a.work.doc();
    if !d.can_style(d.active()) || a.work.e.selected_layers().len() != 1 {
        return Err(unavailable(l));
    }
    if id == "spatial.reset" {
        return a
            .work
            .e
            .set_layer_style(None)
            .then_some(())
            .ok_or_else(|| unavailable(l));
    }
    let old = d.layer_style(d.active());
    let mut style = old.unwrap_or(LayerStyle::blue(d).ok_or_else(|| profile_error(l).to_owned())?);
    if id == "spatial.tint" {
        if old.is_some() {
            style.tint = !style.tint;
        }
    } else {
        if old.is_none() {
            style.tint = false;
        }
        let space = ColourSpace::new(d);
        let mut panel = StylePanel {
            doc: d.clone(),
            presets: presets(a, &space),
            space,
            l,
            style,
            preview: None,
        };
        if panel.form().show(h, a.painter(), &mut panel)? != 1 {
            return Ok(());
        }
        if panel.style == style {
            return Ok(());
        }
        style = panel.style;
    }
    if old == Some(style) || a.work.e.set_layer_style(Some(style)) {
        Ok(())
    } else {
        Err(unavailable(l))
    }
}
