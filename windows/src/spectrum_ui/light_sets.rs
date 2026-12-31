use super::*;
pub(super) fn title(l: Lang) -> &'static str {
    tr(
        l,
        [
            "光源與環境色組",
            "光源与环境色组",
            "光のセット",
            "Lighting sets",
            "조명 세트",
        ],
    )
}

use crate::paint::{fill, hex, label};
use crate::publishing::{Form, Panel, caption, enable};
use windows_sys::Win32::UI::Controls::DRAWITEMSTRUCT;

const PREVIEW: i32 = 150;
const SAVE: i32 = 151;
const REMOVE: i32 = 152;
const INFO: i32 = 153;
const CURRENT: i32 = 154;
const FIRST: i32 = 200;
const PRESETS: [Lighting; 4] = [
    Lighting {
        key: [255, 225, 179],
        ambient: [147, 177, 217],
        levels: [44, 32, 32],
        show: true,
    },
    Lighting {
        key: [251, 146, 82],
        ambient: [111, 101, 164],
        levels: [68, 52, 42],
        show: true,
    },
    Lighting {
        key: [207, 227, 255],
        ambient: [89, 163, 175],
        levels: [49, 46, 25],
        show: true,
    },
    Lighting {
        key: [165, 194, 251],
        ambient: [66, 70, 123],
        levels: [42, 35, 55],
        show: true,
    },
];

/// All edits, including deleting a saved pair, remain inside this copy
/// until the artist confirms. The document and foreground are not in it.
pub(super) struct Sets {
    l: Lang,
    base: Rgb,
    original: Lighting,
    selected: Option<usize>,
    slots: [Option<Lighting>; 4],
}
impl Sets {
    pub(super) fn new(a: &App) -> Self {
        Self {
            l: a.work.lang(),
            base: a.lit_colours()[0],
            original: a.spaces.colors.lighting,
            selected: None,
            slots: a.spaces.colors.light_sets,
        }
    }
    fn name(&self, i: usize) -> String {
        let l = self.l;
        match i {
            0 => tr(l, ["晨光", "晨光", "朝の光", "Morning", "아침빛"]).into(),
            1 => tr(l, ["晚霞", "晚霞", "夕焼け", "Sunset", "노을"]).into(),
            2 => tr(l, ["陰天", "阴天", "曇り空", "Overcast", "흐림"]).into(),
            3 => tr(l, ["月光", "月光", "月明かり", "Moonlight", "달빛"]).into(),
            _ => format!(
                "{} {}",
                tr(l, ["自訂", "自定义", "保存", "Saved", "저장"]),
                i - 3
            ),
        }
    }
    fn item(&self, i: usize) -> Option<Lighting> {
        if i < 4 {
            Some(PRESETS[i])
        } else {
            self.slots.get(i - 4).copied().flatten()
        }
    }
    fn preview(&self) -> Lighting {
        self.selected
            .and_then(|i| self.item(i))
            .unwrap_or(self.original)
    }
    fn select(&mut self, i: usize) {
        if self.item(i).is_some() {
            self.selected = Some(i);
        }
    }
    fn can_store(&self) -> bool {
        let v = self.preview();
        self.slots.contains(&None)
            && !self
                .slots
                .iter()
                .flatten()
                .any(|s| s.key == v.key && s.ambient == v.ambient && s.levels == v.levels)
    }
    fn store(&mut self) {
        if self.can_store()
            && let Some(i) = self.slots.iter().position(Option::is_none)
        {
            self.slots[i] = Some(self.preview());
            self.selected = Some(i + 4);
        }
    }
    fn remove(&mut self) {
        if let Some(i @ 4..=7) = self.selected {
            self.slots[i - 4] = None;
            self.selected = None;
        }
    }
    pub(super) fn form(&self) -> Form {
        let l = self.l;
        let mut f = Form::new(title(l), 334, 277);
        f.label(
            30,
            [10, 8, 314, 14],
            tr(
                l,
                [
                    "切換光色只更新候選色，畫稿與筆色保持不變。",
                    "切换光色只更新候选色，画稿和画笔颜色保持不变。",
                    "光源色と環境色を切り替えます。描画色やキャンバスは変わりません。",
                    "Switch lighting suggestions without changing your brush or artwork.",
                    "추천 조명만 변경됩니다. 브러시나 그림의 색은 바뀌지 않습니다.",
                ],
            ),
        );
        f.control(0x82, PREVIEW, 0x0d, [10, 24, 314, 28], "");
        f.label(INFO, [10, 56, 314, 15], "");
        for i in 0..8usize {
            let x = 10 + (i % 2) as u16 * 159;
            let y = 74 + (i / 2) as u16 * 35 + if i >= 4 { 4 } else { 0 };
            f.control(
                0x80,
                FIRST + i as i32,
                BS_OWNERDRAW as u32 | WS_TABSTOP,
                [x, y, 155, 32],
                &self.name(i),
            );
        }
        f.button(
            CURRENT,
            [10, 220, 85, 18],
            tr(
                l,
                [
                    "回到原設定",
                    "恢复原设置",
                    "元の設定に戻す",
                    "Original",
                    "원래 설정",
                ],
            ),
        );
        f.button(
            SAVE,
            [99, 220, 137, 18],
            tr(
                l,
                [
                    "將此組存至空位",
                    "将此组存到空位",
                    "空き枠に保存",
                    "Save to free slot",
                    "빈 슬롯에 저장",
                ],
            ),
        );
        f.button(
            REMOVE,
            [240, 220, 84, 18],
            tr(
                l,
                ["移除所選", "移除所选", "選択を削除", "Remove", "선택 삭제"],
            ),
        );
        f.button(
            IDCANCEL,
            [130, 247, 78, 20],
            tr(l, ["取消", "取消", "キャンセル", "Cancel", "취소"]),
        );
        f.button(
            IDOK,
            [212, 247, 112, 20],
            tr(
                l,
                [
                    "套用光色設定",
                    "应用光色设置",
                    "光の設定を適用",
                    "Apply lighting",
                    "조명 적용",
                ],
            ),
        );
        f
    }
    unsafe fn refresh(&self, h: HWND) {
        let p = self.preview();
        let [a, b, c] = p.levels;
        caption(
            h,
            INFO,
            &format!(
                "{} {}    {} {}    ·   {}  {a} / {b} / {c} %",
                theory::source(self.l, true),
                hex_color(p.key),
                theory::source(self.l, false),
                hex_color(p.ambient),
                tr(
                    self.l,
                    [
                        "光／環境／影",
                        "光／环境／影",
                        "光・環境・影",
                        "Light / Ambient / Shade",
                        "빛·환경·그림자"
                    ]
                )
            ),
        );
        enable(h, SAVE, self.can_store());
        enable(h, REMOVE, matches!(self.selected, Some(4..=7)));
        enable(h, CURRENT, self.selected.is_some());
        for i in 0..8 {
            let id = FIRST + i;
            enable(h, id, self.item(i as usize).is_some());
            InvalidateRect(GetDlgItem(h, id), null_mut(), 0);
        }
        InvalidateRect(GetDlgItem(h, PREVIEW), null_mut(), 0);
    }
    unsafe fn draw(&self, d: &DRAWITEMSTRUCT) {
        let r = d.rcItem;
        let dc = d.hDC;
        let h = r.bottom - r.top;
        let w = r.right - r.left;
        let id = d.CtlID as i32;
        SetBkMode(dc, TRANSPARENT as i32);
        if id == PREVIEW {
            for (i, rgb) in self.preview().palette(self.base).into_iter().enumerate() {
                let cell = colors_panel::cell(r, i as i32, 0, 4, 1);
                fill(dc, cell, hex(rgb));
                label(
                    dc,
                    cell,
                    theory::role(self.l, i),
                    if grey(rgb) > 141 { 0x15171a } else { 0xffffff },
                    (h * 29 / 100).max(10),
                    true,
                    true,
                );
            }
            return;
        }
        let i = (id - FIRST) as usize;
        if i >= 8 {
            return;
        }
        let active = self.selected == Some(i);
        fill(dc, r, if active { 0x37545e } else { 0x272a2e });
        let side = h / 2;
        let top = r.top + h / 4;
        let start = r.left + h / 6;
        let size = (h * 25 / 100).max(10);
        let text = if let Some(set) = self.item(i) {
            for (j, colour) in [set.key, set.ambient].into_iter().enumerate() {
                fill(
                    dc,
                    rect(start + j as i32 * (side + 2), top, side, side),
                    hex(colour),
                );
            }
            self.name(i)
        } else {
            format!(
                "{}  ·  {}",
                self.name(i),
                tr(self.l, ["空位", "空位", "空き", "Empty", "비어 있음"])
            )
        };
        label(
            dc,
            rect(start + side * 2 + h / 6, r.top, w - h * 3 / 2, h),
            &text,
            if self.item(i).is_none() {
                0x9499a2
            } else {
                0xf4f5f8
            },
            size,
            true,
            false,
        );
        rendering::ring(dc, r, active, d.itemState & 0x10 != 0);
    }
    pub(super) fn commit(self, a: &mut App) {
        let show = a.spaces.colors.lighting.show;
        a.spaces.colors.lighting = Lighting {
            show,
            ..self.preview()
        };
        a.spaces.colors.light_sets = self.slots;
        a.refresh_lighting();
    }
}
impl Panel for Sets {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, p: LPARAM) -> isize {
        match m {
            WM_INITDIALOG => self.refresh(h),
            WM_CLOSE => {
                EndDialog(h, 0);
            }
            WM_DRAWITEM if p != 0 => self.draw(&*(p as *const DRAWITEMSTRUCT)),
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
                    CURRENT => self.selected = None,
                    SAVE => self.store(),
                    REMOVE => self.remove(),
                    i if (FIRST..FIRST + 8).contains(&i) => self.select((i - FIRST) as usize),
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
    pub(super) unsafe fn light_sets_picker(&mut self, h: HWND) -> Result<(), String> {
        let mut sets = Sets::new(self);
        if sets.form().show(h, true, &mut sets)? == 1 {
            sets.commit(self);
        }
        Ok(())
    }
}
