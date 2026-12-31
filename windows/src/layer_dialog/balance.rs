//! Edit each tonal range independently. The 3 visible sliders always show
//! one selected range, while the adjustment retains all nine values.
use super::*;
use crate::migration::tr;

const ZONE: i32 = 190;
const KEEP: i32 = 191;
type Shifts = [[i16; 3]; 3];

pub(super) fn controls(values: [i16; 3], l: Lang) -> Vec<ToneControl> {
    let titles = [
        tr(
            l,
            [
                "青 ↔ 紅",
                "青 ↔ 红",
                "シアン ↔ 赤",
                "Cyan ↔ red",
                "청록 ↔ 빨강",
            ],
        ),
        tr(
            l,
            [
                "洋紅 ↔ 綠",
                "洋红 ↔ 绿",
                "マゼンタ ↔ 緑",
                "Magenta ↔ green",
                "자홍 ↔ 초록",
            ],
        ),
        tr(
            l,
            [
                "黃 ↔ 藍",
                "黄 ↔ 蓝",
                "イエロー ↔ 青",
                "Yellow ↔ blue",
                "노랑 ↔ 파랑",
            ],
        ),
    ];
    titles
        .into_iter()
        .zip(values)
        .map(|(title, v)| ToneControl {
            title,
            min: -100,
            max: 100,
            value: v.into(),
        })
        .collect()
}

pub(super) fn fields(t: &mut Template, l: Lang) {
    t.label(
        [162, 115, 83, 14],
        tr(
            l,
            [
                "明暗範圍",
                "明暗范围",
                "階調の範囲",
                "Tone range",
                "색조 범위",
            ],
        ),
    );
    t.combo(ZONE, [247, 112, 125, 94]);
    t.check(
        KEEP,
        [162, 137, 210, 17],
        tr(
            l,
            [
                "保留亮度",
                "保留亮度",
                "輝度を保持",
                "Preserve luminosity",
                "광도 유지",
            ],
        ),
    );
}

pub(super) fn note(l: Lang) -> &'static str {
    tr(
        l,
        [
            "可分別調整暗部、中間調與亮部。",
            "可分别调整暗部、中间调和亮部。",
            "シャドウ・中間調・ハイライトを個別に調整。",
            "Adjust shadows, midtones and highlights separately.",
            "어두운 곳, 중간톤, 밝은 곳을 따로 조절합니다.",
        ],
    )
}

pub(super) struct Editor {
    original: Shifts,
    shifts: Shifts,
    keep: bool,
    selected: usize,
    lang: Lang,
}
impl Editor {
    pub(super) fn new(shifts: Shifts, keep: bool, lang: Lang) -> Self {
        Self {
            original: shifts,
            shifts,
            keep,
            selected: 1,
            lang,
        }
    }
    pub(super) unsafe fn load(&mut self, h: HWND, shifts: Shifts, keep: bool) {
        self.shifts = shifts;
        check(h, KEEP, keep);
        self.select(h, self.selected);
    }
    pub(super) unsafe fn reset(&mut self, h: HWND) -> ToneAdjustment {
        self.selected = 1;
        self.shifts = self.original;
        let labels = [
            tr(
                self.lang,
                ["暗部", "暗部", "シャドウ", "Shadows", "어두운 곳"],
            ),
            tr(
                self.lang,
                ["中間調", "中间调", "中間調", "Midtones", "중간톤"],
            ),
            tr(
                self.lang,
                ["亮部", "亮部", "ハイライト", "Highlights", "밝은 곳"],
            ),
        ];
        SendDlgItemMessageW(h, ZONE, CB_RESETCONTENT, 0, 0);
        combo(h, ZONE, &labels, self.selected);
        check(h, KEEP, self.keep);
        ToneAdjustment::ClipBalance(self.shifts, self.keep)
    }
    pub(super) unsafe fn read(&mut self, h: HWND, values: &[i32]) -> ToneAdjustment {
        self.shifts[self.selected] = std::array::from_fn(|i| values[i] as i16);
        ToneAdjustment::ClipBalance(self.shifts, checked(h, KEEP))
    }
    unsafe fn select(&mut self, h: HWND, next: usize) {
        self.selected = next;
        for (i, v) in self.shifts[next].iter().enumerate() {
            SendDlgItemMessageW(
                h,
                BAR + i as i32,
                SBM_SETPOS,
                (i32::from(*v) + 100) as usize,
                1,
            );
            set_text(h, VALUE + i as i32, &v.to_string());
        }
    }
}

impl ToneEditor {
    pub(super) unsafe fn balance_command(&mut self, h: HWND, l: Lang, id: i32, code: u32) -> bool {
        let Some(b) = &self.balance else {
            return false;
        };
        if id == ZONE && code == CBN_SELCHANGE {
            let next = index(h, ZONE);
            let previous = b.selected;
            if next >= 3 || !self.read(h, l) {
                SendDlgItemMessageW(h, ZONE, CB_SETCURSEL, previous, 0);
            } else if let Some(b) = self.balance.as_mut() {
                b.select(h, next);
            }
            return true;
        }
        if id == KEEP && code == BN_CLICKED {
            if self.read(h, l) {
                SetTimer(h, 1, 35, None);
            }
            return true;
        }
        false
    }
}
