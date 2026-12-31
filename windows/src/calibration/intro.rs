//! First-launch pressure page. Uses the calibration pad's actual Ink and
//! WinTab routing. The preview, curve edits and samples belong to the dialog.
use super::*;
use intro_style::{self as style, ACCENT, BG, MUTED, area, button, px};
use migration::tr;

const SOFT: i32 = 401;
const NATURAL: i32 = 402;
const FIRM: i32 = 403;
const FIT: i32 = 404;
const CURVE: i32 = 405;
const REMOVE: i32 = 406;
const COMPARE: i32 = 407;
const SKIP: i32 = 408;
const STATUS_AREA: [u16; 4] = [179, 226, 239, 21];

// Win32 batches pen history. Draw just the new segments per paint, and replay
// the stored raw pressures only when switching curves or comparing settings.
struct Preview {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    rendered: usize,
    response: Option<(Profile, f32)>,
}

impl Preview {
    unsafe fn new(dc: HDC, r: RECT) -> Option<Self> {
        let mem = CreateCompatibleDC(dc);
        if mem.is_null() {
            return None;
        }
        let bitmap = CreateCompatibleBitmap(dc, r.right - r.left, r.bottom - r.top);
        if bitmap.is_null() {
            DeleteDC(mem);
            return None;
        }
        let old = SelectObject(mem, bitmap);
        if old.is_null() {
            DeleteObject(bitmap);
            DeleteDC(mem);
            return None;
        }
        SetViewportOrgEx(mem, -r.left, -r.top, null_mut());
        Some(Self {
            dc: mem,
            bitmap,
            old,
            rendered: 0,
            response: None,
        })
    }

    unsafe fn draw(&mut self, dc: HDC, r: RECT, pad: &Pad, profile: &Profile, gamma: f32) {
        if self.response != Some((*profile, gamma)) || pad.dots.len() < self.rendered {
            fill(self.dc, r, 0xf6f5f2);
            self.rendered = 0;
            self.response = Some((*profile, gamma));
        }
        if pad.dots.len() > self.rendered {
            pad.draw_strokes(self.dc, self.rendered, profile, gamma);
            self.rendered = pad.dots.len();
        }
        BitBlt(
            dc,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            self.dc,
            r.left,
            r.top,
            SRCCOPY,
        );
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

fn preset(id: i32) -> Option<[f32; 3]> {
    match id {
        SOFT => Some([0.05, 0.32, 0.77]),
        FIRM => Some([0.19, 0.68, 0.975]),
        _ => None,
    }
}

fn curve_name(l: Lang, expanded: bool) -> &'static str {
    if expanded {
        tr(
            l,
            [
                "返回預設選項",
                "返回预设选项",
                "プリセットに戻る",
                "Back to presets",
                "프리셋으로 돌아가기",
            ],
        )
    } else {
        tr(
            l,
            [
                "進階筆壓曲線",
                "高级笔压曲线",
                "筆圧カーブを調整",
                "Edit pressure curve",
                "필압 곡선 편집",
            ],
        )
    }
}

fn compare_name(l: Lang, before: bool) -> &'static str {
    if before {
        tr(
            l,
            [
                "看調整後",
                "看调整后",
                "調整後を表示",
                "Show after",
                "조정 후 보기",
            ],
        )
    } else {
        tr(
            l,
            [
                "看調整前",
                "看调整前",
                "調整前を表示",
                "Show before",
                "조정 전 보기",
            ],
        )
    }
}

pub(super) struct Intro {
    pub(super) pad: Pad,
    download: crate::onboarding::LibraryTitle,
    original: (Profile, f32),
    choice: i32,
    before: bool,
    fitted: bool,
    preview: Option<Preview>,
}

impl Intro {
    pub(super) fn new(app: &App) -> Self {
        let mut pad = Pad::new(app);
        pad.first_page = true;
        pad.expanded = false;
        let original = (pad.profile, pad.gamma);
        // Reopening the wizard must not replace an existing custom curve
        // merely because the artist wanted to draw on the scratch pad.
        let choice = [SOFT, FIRM, FIT]
            .into_iter()
            .find(|id| {
                let mut p = pad.profile;
                p.set_curve(preset(*id));
                pad.gamma == 1. && pad.profile == p
            })
            .unwrap_or(0);
        Self {
            pad,
            download: app.updates.guide_progress(app.work.lang()),
            original,
            choice,
            before: false,
            fitted: false,
            preview: None,
        }
    }

    pub(super) fn finish(&self, app: &mut App, result: isize) -> Option<bool> {
        match result {
            1 => {
                if (self.pad.profile, self.pad.gamma) != self.original {
                    app.spaces.calibration = self.pad.profile;
                    app.work.prefs.gamma = self.pad.gamma;
                    app.save_due = true;
                    app.remember();
                }
                Some(true)
            }
            2 => Some(false),
            _ => None,
        }
    }

    pub(super) fn form(&self) -> Form {
        let l = self.pad.lang;
        let mut f = Form::new(
            tr(
                l,
                [
                    "筆壓手感",
                    "笔压手感",
                    "筆圧の調整",
                    "Pen pressure",
                    "필압 설정",
                ],
            ),
            434,
            302,
        );
        for (id, y, words) in [
            (SOFT, 42, ["輕柔", "轻柔", "やわらかめ", "Light", "가볍게"]),
            (
                NATURAL,
                82,
                ["自然", "自然", "標準", "Natural", "자연스럽게"],
            ),
            (FIRM, 122, ["用力", "用力", "硬め", "Firm", "강하게"]),
        ] {
            button(&mut f, id, [286, y, 132, 35], tr(l, words));
        }
        button(
            &mut f,
            FIT,
            [286, 164, 132, 24],
            tr(
                l,
                [
                    "依試筆自動調整",
                    "根据试笔自动调整",
                    "試し描きから自動調整",
                    "Auto-fit my strokes",
                    "시험 획으로 자동 조정",
                ],
            ),
        );
        button(
            &mut f,
            REMOVE,
            [286, 169, 132, 19],
            tr(
                l,
                [
                    "移除選取點",
                    "移除选中点",
                    "選択した制御点を削除",
                    "Remove selected point",
                    "선택한 점 삭제",
                ],
            ),
        );
        button(&mut f, CURVE, [286, 194, 132, 24], curve_name(l, false));
        button(&mut f, COMPARE, [16, 226, 85, 21], compare_name(l, false));
        button(
            &mut f,
            CLEAR,
            [106, 226, 65, 21],
            tr(l, ["清空試筆", "清空试笔", "試し描きを消す", "Clear", "지우기"]),
        );
        button(
            &mut f,
            RESET,
            [16, 268, 85, 22],
            tr(
                l,
                [
                    "恢復預設",
                    "恢复默认",
                    "初期値に戻す",
                    "Restore defaults",
                    "기본값 복원",
                ],
            ),
        );
        button(
            &mut f,
            SKIP,
            [264, 268, 74, 22],
            tr(l, ["略過", "跳过", "スキップ", "Skip", "건너뛰기"]),
        );
        button(
            &mut f,
            IDOK,
            [344, 268, 74, 22],
            tr(l, ["下一步", "下一步", "保存して次へ", "Next", "다음"]),
        );
        button(
            &mut f,
            IDCANCEL,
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
        f
    }

    fn fit(&mut self) {
        if let Some(points) = Profile::estimate(&self.pad.raw) {
            self.pad.set_curve(Some(points));
            self.fitted = true;
        }
    }

    unsafe fn controls(&self, h: HWND) {
        let open = self.pad.expanded;
        for id in SOFT..=FIT {
            ShowWindow(GetDlgItem(h, id), if open { SW_HIDE } else { SW_SHOWNA });
        }
        ShowWindow(
            GetDlgItem(h, REMOVE),
            if open { SW_SHOWNA } else { SW_HIDE },
        );
        caption(h, CURVE, curve_name(self.pad.lang, open));
        InvalidateRect(h, &area(h, [286, 42, 132, 146]), 1);
        self.update(h);
    }

    unsafe fn update(&self, h: HWND) {
        caption(h, COMPARE, compare_name(self.pad.lang, self.before));
        publishing::enable(h, COMPARE, !self.pad.dots.is_empty());
        publishing::enable(h, CLEAR, !self.pad.dots.is_empty());
        publishing::enable(h, REMOVE, self.pad.selected.is_some());
        for id in [SOFT, NATURAL, FIRM, FIT, REMOVE, CURVE, COMPARE, CLEAR] {
            InvalidateRect(GetDlgItem(h, id), null_mut(), 0);
        }
        InvalidateRect(h, null_mut(), 0);
    }

    fn status(&self) -> String {
        let p = &self.pad;
        let l = p.lang;
        if self.before {
            return tr(
                l,
                [
                    "調整前的筆觸",
                    "调整前的笔触",
                    "調整前のストローク",
                    "Original pressure",
                    "조정 전 필압",
                ],
            )
            .into();
        }
        if p.dots.is_empty() {
            return tr(
                l,
                [
                    "試筆不會改動畫稿",
                    "试笔不会改动画稿",
                    "試し描きは作品に残りません",
                    "Test strokes stay here",
                    "시험 획은 작품에 남지 않습니다",
                ],
            )
            .into();
        }
        if p.raw.is_empty() || p.peak == 0. {
            return tr(
                l,
                [
                    "請用感壓筆的筆尖試畫",
                    "请用压感笔的笔尖试画",
                    "筆圧を検出できません。ペン先で試してください",
                    "Try the tip of a pressure-sensitive pen",
                    "필압을 지원하는 펜촉으로 그려 보세요",
                ],
            )
            .into();
        }
        if self.choice == FIT && !self.fitted {
            return tr(
                l,
                [
                    "再畫幾筆，從輕到重",
                    "再画几笔，从轻到重",
                    "筆圧に強弱をつけて、もう数本描いてください",
                    "Draw a few more strokes, light to firm",
                    "약하게 시작해 점점 힘을 주세요",
                ],
            )
            .into();
        }
        let title = if p.active.is_some() {
            tr(l, ["筆壓", "笔压", "筆圧", "Pressure", "필압"])
        } else if self.choice == FIT {
            tr(
                l,
                [
                    "已自動調整",
                    "已自动调整",
                    "自動調整済み",
                    "Auto-fit",
                    "자동 조정 완료",
                ],
            )
        } else {
            tr(
                l,
                [
                    "最大筆壓",
                    "最大笔压",
                    "最大筆圧",
                    "Peak pressure",
                    "최대 필압",
                ],
            )
        };
        let raw = if p.active.is_some() {
            *p.raw.last().unwrap()
        } else {
            p.peak
        };
        format!(
            "{title}    {:.0}%  →  {:.0}%",
            raw * 100.,
            p.response(raw) * 100.
        )
    }

    unsafe fn draw(&mut self, h: HWND, dc: HDC) {
        let l = self.pad.lang;
        let saved = SaveDC(dc);
        SetBkMode(dc, TRANSPARENT as i32);
        let r = self.pad.area(h);
        if RectVisible(dc, &r) != 0 {
            if self.pad.dots.is_empty() {
                paint::boxy(dc, r, 0xf6f5f2, px(h, 6));
                label(
                    dc,
                    area(h, [19, 109, 254, 21]),
                    tr(
                        l,
                        [
                            "在這裡試筆",
                            "在这里试笔",
                            "ここで試し描き",
                            "Draw here",
                            "여기에 그려 보세요",
                        ],
                    ),
                    0x424e53,
                    px(h, 12),
                    true,
                    true,
                );
                label(
                    dc,
                    area(h, [19, 130, 254, 16]),
                    tr(
                        l,
                        [
                            "像平常一樣，由輕到重畫幾筆",
                            "像平常一样，由轻到重画几笔",
                            "軽く描き始め、少しずつ力を入れてみましょう",
                            "Use your usual strokes, from light to firm",
                            "평소처럼 가볍게 시작해 힘을 주어 그려 보세요",
                        ],
                    ),
                    0x616d71,
                    px(h, 8),
                    false,
                    true,
                );
            } else {
                let (profile, gamma) = if self.before {
                    self.original
                } else {
                    (self.pad.profile, self.pad.gamma)
                };
                let clip = SaveDC(dc);
                let radius = px(h, 6);
                let boundary = CreateRoundRectRgn(r.left, r.top, r.right, r.bottom, radius, radius);
                if !boundary.is_null() {
                    ExtSelectClipRgn(dc, boundary, RGN_AND);
                    DeleteObject(boundary);
                }
                if self.preview.is_none() {
                    self.preview = Preview::new(dc, r);
                }
                if let Some(buffer) = &mut self.preview {
                    buffer.draw(dc, r, &self.pad, &profile, gamma);
                } else {
                    IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
                    fill(dc, r, 0xf6f5f2);
                    self.pad.draw_strokes(dc, 0, &profile, gamma);
                }
                RestoreDC(dc, clip);
            }
        }
        let status = area(h, STATUS_AREA);
        if RectVisible(dc, &status) != 0 {
            fill(dc, status, BG);
            label(
                dc,
                status,
                &self.status(),
                if self.before || self.fitted {
                    ACCENT
                } else {
                    MUTED
                },
                px(h, 8),
                false,
                false,
            );
        }
        if RectVisible(dc, &area(h, [16, 10, 322, 24])) != 0 {
            style::heading(
                h,
                dc,
                tr(
                    l,
                    [
                        "你希望如何下筆？",
                        "你希望如何下笔？",
                        "どんな描き心地がお好みですか？",
                        "How do you like to draw?",
                        "어떤 필압으로 그리고 싶으세요?",
                    ],
                ),
                1,
            );
        }
        let rule = area(h, [16, 257, 402, 1]);
        line(dc, rule.left, rule.top, rule.right, rule.top, 0x525252, 1);
        let panel = area(h, [286, 42, 132, 125]);
        if self.pad.expanded && RectVisible(dc, &panel) != 0 {
            fill(dc, panel, BG);
            let count = self.pad.profile.points().len();
            let axes = tr(
                l,
                [
                    "輸入 → 輸出",
                    "输入 → 输出",
                    "入力筆圧 → 出力筆圧",
                    "Input → Output",
                    "입력 → 출력",
                ],
            );
            label(
                dc,
                area(h, [286, 42, 132, 13]),
                &format!("{axes}      {count} / {}", model::MAX_POINTS),
                MUTED,
                px(h, 8),
                false,
                true,
            );
            self.pad.draw_graph(dc, self.pad.graph(h));
            label(
                dc,
                area(h, [286, 155, 132, 12]),
                tr(
                    l,
                    [
                        "點一下新增，拖曳調整",
                        "点击新增，拖动调整",
                        "タップで追加、ドラッグで微調整",
                        "Tap to add, drag to adjust",
                        "탭하여 추가, 끌어서 조정",
                    ],
                ),
                MUTED,
                px(h, 7),
                false,
                true,
            );
        }
        RestoreDC(dc, saved);
    }
}

impl Panel for Intro {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, l: LPARAM) -> isize {
        match m {
            WM_INITDIALOG => {
                self.download.attach(h);
                self.pad.input_mode(h);
                self.controls(h);
            }
            WM_TIMER if w == crate::onboarding::LIBRARY_TIMER => self.download.update(h),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut ps);
                self.draw(h, dc);
                EndPaint(h, &ps);
            }
            WM_DRAWITEM if l != 0 => {
                let id = w as i32;
                if (SOFT..=FIRM).contains(&id) {
                    let mut swatch = Profile::default();
                    swatch.set_curve(preset(id));
                    style::draw_choice(h, l, false, self.choice == id, Some(&swatch));
                } else {
                    let selected = (id == FIT && self.choice == FIT)
                        || (id == COMPARE && self.before)
                        || (id == CURVE && self.pad.expanded);
                    style::draw_button(h, l, id == IDOK, selected);
                }
            }
            WM_COMMAND if w >> 16 == 0 => {
                let id = w as i32;
                if id == IDCANCEL || id == SKIP {
                    EndDialog(h, if id == SKIP { 2 } else { 0 });
                    return 1;
                }
                if self.pad.active.is_some() || self.pad.moving.is_some() {
                    return 1;
                }
                match id {
                    IDOK => {
                        EndDialog(h, 1);
                        return 1;
                    }
                    SOFT | NATURAL | FIRM | RESET => {
                        self.pad.set_curve(preset(id));
                        self.choice = if id == RESET { NATURAL } else { id };
                        self.fitted = false;
                    }
                    FIT => {
                        self.choice = FIT;
                        self.fitted = false;
                        self.fit();
                    }
                    CURVE => {
                        self.before = false;
                        self.pad.expanded = !self.pad.expanded;
                        self.controls(h);
                        return 1;
                    }
                    REMOVE if self.pad.expanded => {
                        if let Some(i) = self.pad.selected.take() {
                            self.pad.profile.remove(i);
                            self.choice = 0;
                            self.fitted = false;
                        }
                    }
                    COMPARE if !self.pad.dots.is_empty() => {
                        self.before = !self.before;
                        self.update(h);
                        return 1;
                    }
                    CLEAR => {
                        self.pad.clear(h);
                        self.preview = None;
                        self.fitted = false;
                    }
                    _ => return 0,
                }
                self.before = false;
                self.update(h);
            }
            WM_CLOSE => {
                EndDialog(h, 0);
            }
            WM_DPICHANGED => {
                self.preview = None;
                return 0;
            }
            WM_LBUTTONDOWN
            | WM_LBUTTONUP
            | WM_MOUSEMOVE
            | WM_RBUTTONDOWN
            | WM_POINTERDOWN
            | WM_POINTERUPDATE
            | WM_POINTERUP
            | tablet::PACKET
            | WM_POINTERCAPTURECHANGED
            | WM_ACTIVATE
            | WM_CANCELMODE
            | WM_CAPTURECHANGED => {
                let n = self.pad.dots.len();
                let previous_point = self.pad.selected;
                let editing = self.pad.expanded
                    && matches!(m, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MOUSEMOVE);
                let previous_curve = editing.then(|| self.pad.profile);
                let active = self.pad.active.is_some();
                let source = self.pad.pressure_source;
                let handled = self.pad.event(h, m, w, l);
                if n > self.pad.dots.len() {
                    self.preview = None;
                }
                if source != self.pad.pressure_source {
                    self.fitted = false;
                }
                let first = n == 0 && !self.pad.dots.is_empty();
                let changed = previous_curve.is_some_and(|curve| curve != self.pad.profile);
                let fit = std::mem::take(&mut self.pad.finished_tip) && self.choice == FIT;
                if changed {
                    self.choice = 0;
                    self.fitted = false;
                } else if fit {
                    self.fit();
                }
                if first
                    || fit
                    || previous_point != self.pad.selected
                    || (self.before && (n != self.pad.dots.len() || changed))
                {
                    self.before = false;
                    self.update(h);
                } else if n != self.pad.dots.len() || active != self.pad.active.is_some() {
                    InvalidateRect(h, &area(h, STATUS_AREA), 0);
                }
                return handled;
            }
            _ => return 0,
        }
        1
    }
}
