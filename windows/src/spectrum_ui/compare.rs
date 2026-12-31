use super::*;
pub(super) fn title(l: Lang) -> &'static str {
    tr(
        l,
        [
            "比較選色",
            "比较选色",
            "色を比較",
            "Compare colours",
            "색상 비교",
        ],
    )
}
pub(super) fn history_label(l: Lang) -> &'static str {
    tr(
        l,
        [
            "記錄選色歷史",
            "记录选色历史",
            "色の履歴を記録",
            "Record colour history",
            "색상 기록 저장",
        ],
    )
}

use crate::paint::{fill, hex, label};
use crate::publishing::{Form, Panel, caption, enable};
use windows_sys::Win32::UI::Controls::DRAWITEMSTRUCT;
const PREVIEW: i32 = 104;
const REF: i32 = 105;
const RESET: i32 = 106;
const DIFF: i32 = 107;
const INSPECT: i32 = 108;
const SWATCH: i32 = 200;
const TONE: usize = 5;
const HARMONY: usize = 9;
const RECENT: usize = 15;
const ANGLES: [f32; 6] = [-30., 30., 90., 120., 150., 180.];

#[derive(Clone, Copy)]
struct Offer {
    // Keep the source intact; apply the lock exactly once when committing.
    raw: Rgb,
    display: Rgb,
}
pub(super) struct Comparison {
    l: Lang,
    original: Rgb,
    reference: Rgb,
    choices: Vec<Offer>,
    selected: Option<usize>,
    recording: bool,
}
impl Comparison {
    pub(super) fn new(a: &App) -> Option<Self> {
        let space = ColourSpace::new(a.work.doc());
        let original = space.try_to_display(a.work.brush.rgb)?;
        let [l, c, h] = a.spectrum_lch();
        let mut choices = Vec::with_capacity(RECENT + 10);
        let mut push = |raw: Rgb| -> Option<()> {
            choices.push(Offer {
                raw,
                display: space.try_to_display(a.work.resolve_foreground(raw))?,
            });
            Some(())
        };
        for (i, display) in a.spectrum_chips().into_iter().enumerate() {
            push(if i == 2 {
                a.chip_base()
            } else {
                space.try_to_working(display)?
            })?;
        }
        for (i, display) in a.lit_colours().into_iter().enumerate() {
            push(if i == 0 {
                a.local_colour()
            } else {
                space.try_to_working(display)?
            })?;
        }
        for d in ANGLES {
            push(space.try_to_working(from_lch(l, c.max(0.055), h + d))?)?;
        }
        for &colour in a.spaces.colors.history.iter().take(10) {
            push(colour)?;
        }
        Some(Self {
            l: a.work.lang(),
            original,
            reference: original,
            choices,
            selected: None,
            recording: a.spaces.colors.record_history,
        })
    }
    pub(super) fn form(&self) -> Form {
        let l = self.l;
        let mut f = Form::new(title(l), 336, 297);
        f.label(
            30,
            [10, 7, 145, 14],
            tr(l, ["基準色", "基准色", "基準色", "Reference", "기준색"]),
        );
        f.label(
            31,
            [169, 7, 150, 14],
            tr(l, ["候選色", "候选色", "候補色", "Candidate", "후보색"]),
        );
        f.control(0x82, PREVIEW, 0x0d, [10, 22, 316, 38], "");
        f.label(DIFF, [10, 64, 316, 15], "");
        f.button(
            REF,
            [10, 80, 155, 18],
            tr(
                l,
                [
                    "用候選色當基準",
                    "用候选色作基准",
                    "候補色を基準にする",
                    "Use candidate as reference",
                    "후보색을 기준으로",
                ],
            ),
        );
        f.button(
            RESET,
            [169, 80, 157, 18],
            tr(
                l,
                [
                    "回到原基準",
                    "恢复原基准",
                    "元の基準色に戻す",
                    "Reset reference",
                    "기준색 초기화",
                ],
            ),
        );
        for (n, (start, end, y, name)) in [
            (
                0,
                TONE,
                103,
                tr(l, ["藏色", "藏色", "明度を保つ色", "Glaze", "색 변주"]),
            ),
            (
                TONE,
                HARMONY,
                137,
                tr(
                    l,
                    ["光與影", "光与影", "光と影", "Light & shade", "빛과 그림자"],
                ),
            ),
            (
                HARMONY,
                RECENT,
                171,
                tr(
                    l,
                    [
                        "色相關係",
                        "色相关系",
                        "色相の関係",
                        "Hue shifts",
                        "색상 관계",
                    ],
                ),
            ),
            (
                RECENT,
                self.choices.len(),
                205,
                tr(
                    l,
                    [
                        "最近選色",
                        "最近选色",
                        "色の履歴",
                        "Recent picks",
                        "최근 색상",
                    ],
                ),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            f.label(40 + n as i32, [10, y + 7, 66, 15], name);
            let cols = if start == RECENT { 10 } else { end - start };
            for i in start..end {
                let left = 78 + (i - start) * 248 / cols;
                let right = 78 + (i - start + 1) * 248 / cols;
                let rgb = self.choices[i].display;
                f.control(
                    0x80,
                    SWATCH + i as i32,
                    BS_OWNERDRAW as u32 | WS_TABSTOP,
                    [left as u16, y, (right - left - 2) as u16, 30],
                    &format!("{}  {}", name, hex_color(rgb)),
                );
            }
        }
        if self.choices.len() == RECENT {
            f.label(
                44,
                [78, 213, 245, 17],
                tr(
                    l,
                    [
                        "尚無選色紀錄",
                        "暂无选色记录",
                        "履歴はありません",
                        "No recent picks",
                        "기록 없음",
                    ],
                ),
            );
        }
        let foot = if self.recording {
            tr(
                l,
                [
                    "點選色塊可預覽，確定後才改變筆色。",
                    "点击色块预览，确认后才更改画笔颜色。",
                    "色をクリックして比較します。確定するまで描画色は変わりません。",
                    "Select a swatch to preview. Only Apply changes your brush.",
                    "색을 골라 비교합니다. 적용하기 전에는 브러시 색이 바뀌지 않습니다.",
                ],
            )
        } else {
            tr(
                l,
                [
                    "已暫停記錄。確認後才換筆色。",
                    "已暂停记录。确认后才换画笔颜色。",
                    "履歴の記録は停止中です。確定するまで描画色は変わりません。",
                    "Recording paused. Only Apply changes your brush.",
                    "기록 중지됨. 적용할 때만 색이 바뀝니다.",
                ],
            )
        };
        f.label(45, [10, 242, 316, 18], foot);
        f.button(
            INSPECT,
            [10, 266, 116, 21],
            tr(
                l,
                [
                    "查看 CMYK…",
                    "查看 CMYK…",
                    "CMYK で確認…",
                    "Check CMYK…",
                    "CMYK 확인…",
                ],
            ),
        );
        f.button(
            IDCANCEL,
            [134, 266, 77, 21],
            tr(l, ["取消", "取消", "キャンセル", "Cancel", "취소"]),
        );
        f.button(
            IDOK,
            [216, 266, 110, 21],
            tr(
                l,
                [
                    "設為筆色",
                    "设为画笔颜色",
                    "描画色にする",
                    "Apply to brush",
                    "브러시에 적용",
                ],
            ),
        );
        f
    }
    fn current(&self) -> Rgb {
        self.selected
            .map_or(self.original, |i| self.choices[i].display)
    }
    fn delta(&self) -> String {
        let d = compare_colours(self.reference, self.current());
        let relation = match d.relation {
            HueRelation::Neutral => tr(
                self.l,
                [
                    "近無彩色",
                    "近无彩色",
                    "無彩色に近い",
                    "Near neutral",
                    "무채색 계열",
                ],
            ),
            HueRelation::Same => tr(
                self.l,
                ["同色相", "同色相", "同系色", "Same hue", "같은 색상"],
            ),
            HueRelation::Neighbour => harmony(self.l, 2),
            HueRelation::Complement => harmony(self.l, 1),
            HueRelation::Split => harmony(self.l, 3),
            HueRelation::Triad => tr(
                self.l,
                [
                    "三色配色中的兩色",
                    "三色配色中的两色",
                    "トライアドの2色",
                    "Triad pair",
                    "삼색 배색 중 두 색",
                ],
            ),
            HueRelation::Quarter => tr(
                self.l,
                [
                    "直角色相差",
                    "直角色相差",
                    "直角の色相差",
                    "Quarter turn",
                    "직각 색상 차이",
                ],
            ),
            HueRelation::Other => tr(
                self.l,
                ["色相差", "色相差", "色相差", "Hue shift", "색상 차이"],
            ),
        };
        let h = d
            .hue
            .map_or_else(|| "—".to_owned(), |v| format!("{v:+.0}°"));
        format!(
            "{relation}      ΔL {:+.1}%     ΔC {:+.3}     ΔH {h}",
            d.lightness * 100.,
            d.chroma
        )
    }
    unsafe fn refresh(&self, h: HWND) {
        caption(h, DIFF, &self.delta());
        enable(h, IDOK, self.selected.is_some());
        enable(h, REF, self.selected.is_some());
        enable(h, RESET, self.reference != self.original);
        InvalidateRect(GetDlgItem(h, PREVIEW), null_mut(), 0);
    }
    unsafe fn draw(&self, d: &DRAWITEMSTRUCT) {
        let r = d.rcItem;
        let dc = d.hDC;
        let id = d.CtlID as i32;
        let px = ((r.bottom - r.top) / 3).clamp(11, 22);
        SetBkMode(dc, TRANSPARENT as i32);
        let swatch = |area: RECT, rgb: Rgb, text: &str| {
            fill(dc, area, hex(rgb));
            if !text.is_empty() {
                label(
                    dc,
                    area,
                    text,
                    if grey(rgb) > 141 { 0x17191c } else { 0xffffff },
                    px,
                    true,
                    true,
                );
            }
        };
        if id == PREVIEW {
            for (i, rgb) in [self.reference, self.current()].into_iter().enumerate() {
                let rect = colors_panel::cell(r, i as i32, 0, 2, 1);
                swatch(rect, rgb, &hex_color(rgb));
            }
            return;
        }
        let i = (id - SWATCH) as usize;
        let Some(c) = self.choices.get(i) else {
            return;
        };
        let text = match i {
            2 => tr(self.l, ["原色", "原色", "元の色", "Base", "원색"]).into(),
            TONE..HARMONY => theory::role(self.l, i - TONE).to_string(),
            HARMONY..RECENT => compare_colours(self.reference, c.display)
                .hue
                .map_or_else(|| "—".to_owned(), |h| format!("{h:+.0}°")),
            _ => String::new(),
        };
        swatch(r, c.display, &text);
        rendering::ring(dc, r, self.selected == Some(i), d.itemState & 0x10 != 0);
    }
    pub(super) fn commit(self, a: &mut App) {
        let Some(i) = self.selected else {
            return;
        };
        if (TONE..HARMONY).contains(&i) {
            a.select_role(i - TONE);
            return;
        }
        let base = a.chip_base();
        a.work.color(self.choices[i].raw);
        a.transparent = false;
        a.sync_color();
        a.spectrum_ui.audition = (i < TONE).then_some((a.work.doc().id(), base, a.work.brush.rgb));
    }
}
impl Panel for Comparison {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, p: LPARAM) -> isize {
        match m {
            WM_INITDIALOG => self.refresh(h),
            WM_CLOSE => {
                EndDialog(h, 0);
            }
            WM_DRAWITEM if p != 0 => self.draw(&*(p as *const DRAWITEMSTRUCT)),
            WM_COMMAND if w >> 16 == 0 => {
                let id = w as i32;
                match id {
                    IDOK if self.selected.is_some() => {
                        EndDialog(h, 1);
                        return 1;
                    }
                    IDCANCEL => {
                        EndDialog(h, 0);
                        return 1;
                    }
                    INSPECT => {
                        EndDialog(h, 2);
                        return 1;
                    }
                    REF if self.selected.is_some() => self.reference = self.current(),
                    RESET => self.reference = self.original,
                    _ if id >= SWATCH && ((id - SWATCH) as usize) < self.choices.len() => {
                        if let Some(i) = self.selected {
                            InvalidateRect(GetDlgItem(h, SWATCH + i as i32), null_mut(), 0);
                        }
                        self.selected = Some((id - SWATCH) as usize);
                        InvalidateRect(GetDlgItem(h, id), null_mut(), 0);
                    }
                    _ => return 0,
                }
                if matches!(id, REF | RESET) {
                    for index in HARMONY..RECENT {
                        InvalidateRect(GetDlgItem(h, SWATCH + index as i32), null_mut(), 0);
                    }
                }
                self.refresh(h);
            }
            _ => return 0,
        }
        1
    }
}
impl App {
    pub(super) unsafe fn compare_picker(&mut self, h: HWND) -> Result<(), String> {
        if let Some(mut dialog) = Comparison::new(self) {
            loop {
                match dialog.form().show(h, true, &mut dialog)? {
                    1 => {
                        dialog.commit(self);
                        break;
                    }
                    2 => {
                        let rgb = dialog.selected.map_or(self.work.brush.rgb, |i| {
                            self.work.resolve_foreground(dialog.choices[i].raw)
                        });
                        self.proof_inspect(h, rgb)?;
                    }
                    _ => break,
                }
            }
        }
        Ok(())
    }
}
