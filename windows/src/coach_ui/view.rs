use super::*;
use crate::migration::tr;
use crate::paint::{cr, dib, fill, hex, label};

#[derive(Clone, Copy)]
enum Kind {
    Text,
    Title,
    Note,
    Button,
    Channel,
    Swatch,
    TrialTint,
    Draw,
    Preview(bool),
}
struct Cell {
    r: RECT,
    text: String,
    kind: Kind,
    action: Action,
    active: bool,
    colour: Option<Rgb>,
    offer: Option<Offer>,
}
struct Sheet {
    area: RECT,
    cells: Vec<Cell>,
}
const X: i32 = 16;
const COLUMN: i32 = 352;
const RIGHT: i32 = 386;

fn fit(r: RECT, w: usize, h: usize) -> RECT {
    let ratio = ((r.right - r.left) as f32 / w as f32).min((r.bottom - r.top) as f32 / h as f32);
    let w = (w as f32 * ratio).round().max(1.) as i32;
    let h = (h as f32 * ratio).round().max(1.) as i32;
    rect((r.left + r.right - w) / 2, (r.top + r.bottom - h) / 2, w, h)
}

impl Sheet {
    fn cell(
        &mut self,
        mut r: RECT,
        text: impl Into<String>,
        kind: Kind,
        action: Action,
    ) -> &mut Cell {
        r.left += self.area.left;
        r.right += self.area.left;
        r.top += self.area.top;
        r.bottom += self.area.top;
        self.cells.push(Cell {
            r,
            text: text.into(),
            kind,
            action,
            active: false,
            colour: None,
            offer: None,
        });
        self.cells.last_mut().unwrap()
    }
    fn button(
        &mut self,
        r: RECT,
        action: Action,
        text: impl Into<String>,
        active: bool,
    ) -> &mut Cell {
        let c = self.cell(r, text, Kind::Button, action);
        c.active = active;
        c
    }
    fn line(&mut self, r: RECT, text: impl Into<String>) -> &mut Cell {
        self.cell(r, text, Kind::Text, Action::Nothing)
    }
    fn title(&mut self, r: RECT, text: impl Into<String>) {
        self.cell(r, text, Kind::Title, Action::Nothing);
    }
    fn note(&mut self, r: RECT, text: impl Into<String>) {
        self.cell(r, text, Kind::Note, Action::Nothing);
    }
}

impl Panel {
    // Keep the M2.6 pointer pipeline on the main HWND. The active document
    // projection and its rotation are unrelated to this unrotated study.
    pub(crate) fn tip_area(&self, w: i32, h: i32) -> Option<(RECT, f32, &Studio)> {
        if self.original
            || self.sample
            || self.want_art != self.art
            || !matches!(self.action, Action::Nothing | Action::Draw)
        {
            return None;
        }
        let width = (w - 22).clamp(840, 1240);
        let height = (h - 22).clamp(560, 780);
        let frame = rect(
            (w - width) / 2 + RIGHT,
            (h - height) / 2 + 129,
            width - RIGHT - X,
            height - 331,
        );
        let r = fit(frame, self.pad.doc().width(), self.pad.doc().height());
        Some((
            r,
            (r.right - r.left) as f32 / self.pad.doc().width() as f32,
            &self.pad,
        ))
    }
    pub(crate) fn cursor(&self, w: i32, h: i32, x: i32, y: i32) -> *const u16 {
        if self.action == Action::Draw {
            return IDC_CROSS;
        }
        match self.locate(w, h, x, y).map(|(action, _)| action) {
            Some(Action::Draw) => IDC_CROSS,
            Some(Action::Channel(_)) => IDC_SIZEWE,
            Some(_) => IDC_HAND,
            None => IDC_ARROW,
        }
    }
    pub(super) fn locate(&self, w: i32, h: i32, x: i32, y: i32) -> Option<(Action, RECT)> {
        self.layout(w, h)
            .cells
            .into_iter()
            .find(|c| c.action != Action::Nothing && hit(c.r, x, y))
            .map(|c| (c.action, c.r))
    }

    fn layout(&self, w: i32, h: i32) -> Sheet {
        let l = self.language;
        let width = (w - 22).clamp(840, 1240);
        let height = (h - 22).clamp(560, 780);
        let mut out = Sheet {
            area: rect((w - width) / 2, (h - height) / 2, width, height),
            cells: Vec::with_capacity(56),
        };
        let s = &mut out;
        s.title(
            rect(X, 9, 117, 30),
            l.text("試筆與試色", "試し描きと色", "Practice"),
        );
        s.button(
            rect(136, 9, 112, 30),
            Action::Tab(false),
            l.text("選筆", "ブラシ選び", "Brushes"),
            !self.colour,
        );
        s.button(
            rect(252, 9, 136, 30),
            Action::Tab(true),
            l.text("色彩與光影", "色と光", "Colour & light"),
            self.colour,
        );
        if self.hints != Aids::default() {
            s.button(
                rect(width - 268, 9, 135, 30),
                Action::Hide,
                l.text("隱藏全部提示", "ヒントを隠す", "Hide all hints"),
                false,
            );
        }
        s.button(
            rect(width - 128, 9, 112, 30),
            Action::Close,
            l.text("關閉   Esc", "閉じる   Esc", "Close   Esc"),
            false,
        );
        if self.colour {
            self.colour_cells(s);
        } else {
            self.brush_cells(s);
        }
        self.practice_cells(s, width, height);
        if self.failed {
            s.note(
                rect(X, height - 43, COLUMN, 40),
                l.text(
                    "無法取樣，請擴大選區後再試。",
                    "領域を広げて再度お試しください。",
                    "Could not sample. Try a wider selection.",
                ),
            );
        } else if self.worker.is_some() {
            s.line(
                rect(X, height - 43, COLUMN, 34),
                l.text(
                    "正在讀取作品副本…",
                    "作品を読み込み中…",
                    "Reading the art copy…",
                ),
            );
        } else {
            s.note(
                rect(X, height - 44, COLUMN, 40),
                l.text(
                    "關閉後會捨棄試畫筆跡。",
                    "練習の筆跡は閉じると消えます。",
                    "Trial strokes are discarded when you close.",
                ),
            );
        }
        let b = (width - RIGHT - X - 10) / 3;
        for (i, (action, title)) in [
            (
                Action::Accept(true, false),
                l.text("只採用筆刷", "筆だけ使う", "Use brush"),
            ),
            (
                Action::Accept(false, true),
                l.text("只採用顏色", "色だけ使う", "Use colour"),
            ),
            (
                Action::Accept(true, true),
                l.text("採用筆刷與顏色", "両方使う", "Use both"),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            s.button(
                rect(RIGHT + i as i32 * (b + 5), height - 41, b, 30),
                action,
                title,
                false,
            );
        }
        out
    }

    fn brush_cells(&self, s: &mut Sheet) {
        let l = self.language;
        if !self.allowed {
            self.disabled(s);
            return;
        }
        s.title(
            rect(X, 52, COLUMN, 24),
            l.text(
                "想畫出什麼效果？",
                "どんな効果を出したいですか？",
                "What effect do you want?",
            ),
        );
        let text = if self.req.phrase.is_empty() {
            l.text(
                "輸入描述，例如蓬鬆的頭髮…",
                "例  ふわっとした髪…",
                "Describe it, e.g. fluffy hair…",
            )
        } else {
            &self.req.phrase
        };
        s.button(rect(X, 80, COLUMN, 31), Action::Phrase, text, false);
        for (i, (action, title, choice)) in [
            (
                Action::Stage,
                l.text("作畫階段", "工程", "Stage"),
                self.req.stage.title(l),
            ),
            (
                Action::Material,
                l.text("材質", "素材", "Material"),
                self.req.material.title(l),
            ),
            (
                Action::Edge,
                l.text("邊緣", "境界", "Edges"),
                self.req.edge.title(l),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let x = X + i as i32 * 119;
            s.line(rect(x, 119, 114, 21), title);
            s.button(rect(x, 142, 114, 28), action, format!("{choice}  ▾"), false);
        }
        s.button(
            rect(X, 181, COLUMN, 31),
            Action::Suggest,
            if self.hints.brushes {
                l.text("隱藏選筆建議", "候補を隠す", "Hide suggestions")
            } else {
                l.text(
                    "依畫面和條件建議筆刷",
                    "絵と条件からブラシを提案",
                    "Suggest brushes for this area",
                )
            },
            self.hints.brushes,
        );
        if !self.hints.brushes {
            s.note(rect(X,235,COLUMN,98),l.text(
                "右側可直接試筆。想試局部，先在原稿圈選一區。",
                "右側で試し描き。部分的に試すには先に元の絵で範囲を選びます。",
                "Try your brush on the right. For a closer study, select an area on the canvas first."));
            s.title(rect(X, 309, COLUMN, 23), self.pad.brush_title());
            s.cell(rect(X, 340, COLUMN, 70), "", Kind::Swatch, Action::Nothing);
            return;
        }
        let Some(a) = &self.study else {
            return;
        };
        let advice = a.recommend(&self.req);
        s.title(
            rect(X, 219, COLUMN, 24),
            format!(
                "{}  ·  {}  ·  {}",
                advice.stage.title(l),
                advice.material.title(l),
                advice.effect.title(l)
            ),
        );
        if self.current.unwrap_or(0) == 0
            && let Some(reason) = advice.reason(l)
        {
            s.note(rect(X, 245, COLUMN, 39), reason);
        } else if advice.ambiguous {
            s.note(
                rect(X, 245, COLUMN, 39),
                l.text(
                    "灰色區域可能是霧或金屬。可選柔化邊緣或保留硬邊。",
                    "灰色だけでは霧か金属か不明です。境界を選べます。",
                    "Grey could be mist or metal. Choose soft or sharp edges above.",
                ),
            );
        } else {
            s.note(
                rect(X, 245, COLUMN, 39),
                format!(
                    "{}   {} × {} px   ·   {} {}–{}",
                    if a.selected {
                        l.text("選區", "選択範囲", "Selection")
                    } else {
                        l.text("全圖", "全体", "Page")
                    },
                    a.size[0],
                    a.size[1],
                    l.text("明度", "明度", "Values"),
                    a.local.low,
                    a.local.high
                ),
            );
        }
        for (i, b) in advice.offers.iter().enumerate() {
            s.button(
                rect(X, 285 + 41 * i as i32, COLUMN, 36),
                Action::Offer(i),
                format!(
                    "{}     {:.0} px     {:.0}%",
                    b.tool.title(l),
                    b.size,
                    b.opacity as f32 / 2.55
                ),
                self.current == Some(i),
            )
            .offer = Some(*b);
        }
        let choice = advice.offers[self.current.unwrap_or(0)];
        s.title(
            rect(X, 414, COLUMN, 22),
            format!(
                "{}  ·  {}",
                choice.tool.title(l),
                l.text("試畫方法", "試し方", "How to try it")
            ),
        );
        s.note(
            rect(X, 442, COLUMN, 63),
            choice.practice(l, advice.material),
        );
    }

    fn disabled(&self, s: &mut Sheet) {
        s.note(rect(X,65,COLUMN,78),self.language.text(
            "創作輔助已關閉。仍可自由試畫。若要查看建議，請在設定中啟用創作輔助。",
            "制作支援はオフです。試し描きは使えます。ヒントが必要な場合は設定で有効にします。",
            "Drawing aids are off. You can still try brushes and colours. Enable drawing aids in Settings for hints."));
    }

    fn colour_cells(&self, s: &mut Sheet) {
        let l = self.language;
        if self.allowed {
            for (i, (action, title, active)) in [
                (
                    Action::Teach,
                    l.text("提示", "ヒント", "Hints"),
                    self.hints.lesson,
                ),
                (
                    Action::Palette,
                    l.text("配色建議", "配色候補", "Palette"),
                    self.hints.palette,
                ),
                (
                    Action::Analyse,
                    l.text("畫面分析", "分析", "Analysis"),
                    self.hints.analysis,
                ),
            ]
            .into_iter()
            .enumerate()
            {
                s.button(rect(X + i as i32 * 119, 55, 114, 28), action, title, active);
            }
        } else {
            s.line(
                rect(X, 55, COLUMN, 28),
                l.text("創作輔助已關閉", "制作支援オフ", "Drawing aids are off"),
            );
        }
        let c = self.pad.brush.rgb;
        s.button(rect(X, 92, 116, 29), Action::Hex, hex_color(c), false)
            .colour = Some(c);
        s.button(
            rect(X + 121, 92, 78, 29),
            Action::Sample,
            l.text("取色", "スポイト", "Sample"),
            self.sample,
        );
        s.button(
            rect(X + 204, 92, 148, 29),
            Action::Lock,
            format!(
                "{}  {}",
                tr(
                    l,
                    [
                        "鎖定灰階",
                        "锁定灰阶",
                        "グレー固定",
                        "Lock grey",
                        "회색값 잠금"
                    ]
                ),
                grey(self.space.to_display(c))
            ),
            self.picker.anchor.is_some(),
        );
        for (i, name) in ["H", "S", "V"].into_iter().enumerate() {
            let y = 131 + i as i32 * 23;
            s.line(rect(X, y - 2, 20, 20), name);
            s.cell(
                rect(X + 22, y, COLUMN - 22, 16),
                "",
                Kind::Channel,
                Action::Channel(i),
            );
        }
        if self.hints.palette || self.hints.lesson && self.lesson == Lesson::Light {
            for (j, (light, title, rgb)) in [
                (
                    true,
                    tr(
                        l,
                        [
                            "選色當光源",
                            "选色当光源",
                            "選択色を光源に",
                            "Pick as light",
                            "선택색을 광원으로",
                        ],
                    ),
                    self.key,
                ),
                (
                    false,
                    tr(
                        l,
                        [
                            "選色當反光",
                            "选色当反光",
                            "選択色を反射光に",
                            "Pick as bounce",
                            "선택색을 반사광으로",
                        ],
                    ),
                    self.bounce,
                ),
            ]
            .into_iter()
            .enumerate()
            {
                let text = if rgb.is_some() {
                    if light {
                        tr(
                            l,
                            [
                                "清除光源",
                                "清除光源",
                                "光源を解除",
                                "Reset light",
                                "광원 해제",
                            ],
                        )
                    } else {
                        tr(
                            l,
                            [
                                "清除反光",
                                "清除反光",
                                "反射光を解除",
                                "Reset bounce",
                                "반사광 해제",
                            ],
                        )
                    }
                } else {
                    title
                };
                s.button(
                    rect(X + j as i32 * 179, 201, 173, 27),
                    Action::Reference(light),
                    text,
                    rgb.is_some(),
                )
                .colour = rgb;
            }
        } else if self.picker.anchor.is_some() {
            s.line(
                rect(X, 201, COLUMN, 27),
                if matches!(grey(self.space.to_display(c)), 0 | 255) {
                    l.text(
                        "純黑與純白無法改變色相。可先解除鎖定。",
                        "純黒と純白では色相が変わりません。固定を解除します。",
                        "Unlock pure black or white to change hue.",
                    )
                } else {
                    tr(
                        l,
                        [
                            "灰階亮度已鎖定，可拖曳色相與飽和度。",
                            "灰阶亮度已锁定，可拖动色相和饱和度。",
                            "グレーの明るさを保って、色相と彩度を試します。",
                            "Grey value held. Try a new hue or saturation.",
                            "회색값을 유지하며 색상과 채도를 바꿔 보세요.",
                        ],
                    )
                },
            );
        } else if self.study.as_ref().is_some_and(|a| !a.selected) {
            s.line(
                rect(X, 201, COLUMN, 27),
                l.text(
                    "先用套索圈選一區，再開啟以比較鄰色。",
                    "周囲と比べるには、先に投げなわで範囲を選択します。",
                    "Lasso an area first to compare nearby colours.",
                ),
            );
        }
        let Some(a) = &self.study else {
            return;
        };
        if self.hints.lesson {
            s.button(
                rect(X, 234, 166, 26),
                Action::Lesson,
                format!("{}  ▾", self.lesson.title(l)),
                false,
            );
            if self.guessed {
                self.lesson_cells(s, a);
            } else {
                s.button(
                    rect(X + 171, 234, 181, 26),
                    Action::Guess,
                    l.text("以目前顏色比較", "今の色で比較", "Compare this pick"),
                    false,
                );
                s.note(rect(X,270,COLUMN,60),l.text(
                    "先選一個你想試的顏色，再看它與畫面有什麼不同。",
                    "先に試したい色を決めてから、絵の色と比べます。",
                    "Choose a colour yourself first, then compare it with the area you selected."));
            }
        } else if !self.hints.palette && !self.hints.analysis {
            s.note(rect(X,256,COLUMN,95),l.text(
                "用滑桿、色碼或滴管選色，試畫後比較兩張縮圖。",
                "スライダー、カラーコード、スポイトで色を選び、試し塗りの前後を比べます。",
                "Choose a colour with the sliders, HEX or eyedropper. Paint on the copy and compare thumbnails."));
        }
        if self.hints.palette {
            let top = if self.hints.lesson { 345 } else { 244 };
            for (i, (kind, c)) in a.palette(c, self.key, self.bounce).into_iter().enumerate() {
                let x = X + i as i32 * 89;
                let title = if kind == ColourUse::Glaze && l == Lang::Ko {
                    "명도 유지"
                } else {
                    kind.title(l)
                };
                s.button(rect(x, top, 85, 46), Action::Chip(c), title, false)
                    .colour = Some(c);
            }
        }
        if self.hints.analysis {
            let top = match (self.hints.lesson, self.hints.palette) {
                (true, true) => 395,
                (true, false) => 346,
                (false, true) => 306,
                _ => 245,
            };
            s.line(rect(X, top, 117, 19), l.text("平均值", "平均", "Means"));
            s.line(
                rect(X + 129, top, 68, 19),
                tr(l, ["灰階", "灰阶", "グレー", "Grey", "회색값"]),
            );
            s.line(
                rect(X + 201, top, 81, 19),
                l.text("冷暖 −/+", "暖寒 −/+", "Warmth −/+"),
            );
            s.line(rect(X + 283, top, 66, 19), l.text("飽和度", "彩度", "Sat."));
            let records = [
                (l.text("原稿", "元", "Original"), Some(a.local)),
                (l.text("試色後", "試し塗り", "Trial"), self.reading),
                (l.text("鄰色", "周囲", "Nearby"), a.nearby),
                (l.text("全圖", "全体", "Whole"), Some(a.global)),
            ];
            for (i, (title, reading)) in records.into_iter().enumerate() {
                let y = top + 21 + i as i32 * 21;
                s.line(rect(X, y, 115, 20), title).colour = reading.map(|v| v.mean);
                let Some(v) = reading else {
                    s.line(rect(X + 129, y, 216, 20), "—");
                    continue;
                };
                s.line(rect(X + 129, y, 64, 20), v.value.to_string());
                s.line(rect(X + 201, y, 64, 20), format!("{:+}", v.warmth));
                s.line(rect(X + 283, y, 63, 20), format!("{}%", v.saturation));
            }
        }
    }

    fn lesson_cells(&self, s: &mut Sheet, a: &Study) {
        let l = self.language;
        let nearby = self.compare_nearby && a.nearby.is_some();
        let reference = a.nearby.filter(|_| nearby).unwrap_or(a.local).mean;
        let title = tr(
            l,
            if nearby {
                [
                    "對照鄰色 ↔",
                    "对照邻色 ↔",
                    "周囲と比較 ↔",
                    "vs surround ↔",
                    "주변색과 비교 ↔",
                ]
            } else if a.nearby.is_some() {
                [
                    "對照選區 ↔",
                    "对照选区 ↔",
                    "選択範囲と比較 ↔",
                    "vs selection ↔",
                    "선택 영역과 비교 ↔",
                ]
            } else if a.selected {
                [
                    "對照選區",
                    "对照选区",
                    "選択範囲と比較",
                    "vs selection",
                    "선택 영역과 비교",
                ]
            } else {
                [
                    "對照全圖",
                    "对照全图",
                    "全体と比較",
                    "vs picture",
                    "전체와 비교",
                ]
            },
        );
        let area = rect(X + 171, 234, 181, 26);
        if a.nearby.is_some() {
            s.button(area, Action::CompareNearby, title, nearby).colour = Some(reference);
        } else {
            s.line(area, title).colour = Some(reference);
        }
        s.line(rect(X, 262, COLUMN, 20), self.compare_pick(reference));
        if self.lesson != Lesson::Glaze || !self.space.is_supported() {
            s.note(
                rect(X, 284, COLUMN, 60),
                self.lesson.practice(l, a, self.key, self.bounce),
            );
            return;
        }
        let base = self.space.to_display(self.trial_tints[2]);
        let caption = if self.picker.anchor.is_some() {
            format!(
                "{} {}",
                tr(
                    l,
                    [
                        "同灰階",
                        "同灰阶",
                        "同じグレー",
                        "Grey value",
                        "같은 회색값"
                    ]
                ),
                grey(base)
            )
        } else {
            format!(
                "{} L{:.0}",
                tr(
                    l,
                    ["感知明度", "感知明度", "知覚明度", "Lightness", "지각 명도"]
                ),
                100. * to_lch(base)[0]
            )
        };
        s.line(rect(X, 284, 111, 29), caption);
        for (i, &colour) in self.trial_tints.iter().enumerate() {
            let r = rect(X + 116 + i as i32 * 48, 284, 44, 29);
            let cell = s.cell(r, "", Kind::TrialTint, Action::TrialTint(i));
            cell.colour = Some(colour);
            cell.active = i == self.active_tint;
        }
        s.line(rect(X, 316, COLUMN, 24), self.trial_step(reference));
    }

    fn practice_cells(&self, s: &mut Sheet, width: i32, height: i32) {
        let l = self.language;
        let w = width - RIGHT - X;
        let button = (w - 16) / 5;
        for (i, (action, title, active)) in [
            (
                Action::Pad(false),
                l.text("空白", "白紙", "Blank"),
                !self.want_art,
            ),
            (
                Action::Pad(true),
                l.text("作品副本", "作品の写し", "Art copy"),
                self.want_art,
            ),
            (Action::Undo, l.text("復原", "取り消し", "Undo"), false),
            (Action::Redo, l.text("重做", "やり直し", "Redo"), false),
            (Action::Reset, l.text("重置", "リセット", "Reset"), false),
        ]
        .into_iter()
        .enumerate()
        {
            let enabled = match action {
                Action::Undo => self.pad.e.can_undo(),
                Action::Redo => self.pad.e.can_redo(),
                Action::Reset => self.pad.e.can_undo() || self.pad.e.can_redo(),
                _ => true,
            };
            s.button(
                rect(RIGHT + i as i32 * (button + 4), 55, button, 28),
                if enabled { action } else { Action::Nothing },
                title,
                active,
            );
        }
        let p = &self.pad;
        s.button(
            rect(RIGHT, 92, w - 295, 28),
            Action::Tool,
            format!("{}  ▾", p.brush_title()),
            false,
        );
        s.button(
            rect(width - X - 289, 92, 89, 28),
            Action::Size,
            format!("{:.1} px", p.brush.diameter),
            false,
        );
        s.button(
            rect(width - X - 195, 92, 65, 28),
            Action::Alpha,
            format!("{:.0}%", p.brush.opacity as f32 / 2.55),
            false,
        );
        if self.colour {
            s.button(
                rect(width - X - 125, 92, 125, 28),
                Action::Glaze,
                Tool::Glaze.title(l),
                p.tool == Tool::Glaze,
            );
        } else {
            s.button(
                rect(width - X - 125, 92, 125, 28),
                Action::Hex,
                hex_color(p.brush.rgb),
                false,
            )
            .colour = Some(p.brush.rgb);
        }
        let frame = rect(RIGHT, 129, w, height - 331);
        if self.want_art && !self.art {
            s.note(
                frame,
                l.text("正在取樣…", "読み込み中…", "Sampling artwork…"),
            );
        } else {
            let r = fit(frame, p.doc().width(), p.doc().height());
            s.cell(r, "", Kind::Draw, Action::Draw);
        }
        for (i, (mode, title)) in [
            (Preview::Normal, l.text("彩色", "カラー", "Colour")),
            (
                Preview::Greyscale,
                tr(l, ["灰階", "灰阶", "グレー", "Grey", "흑백"]),
            ),
            (Preview::Temperature, l.text("冷暖", "暖寒", "Warmth")),
            (Preview::Saturation, l.text("飽和度", "彩度", "Sat.")),
        ]
        .into_iter()
        .enumerate()
        {
            s.button(
                rect(RIGHT + i as i32 * (button + 4), height - 193, button, 27),
                Action::Preview(mode),
                title,
                p.preview == mode,
            );
        }
        s.button(
            rect(RIGHT + 4 * (button + 4), height - 193, button, 27),
            if self.art {
                Action::Original
            } else {
                Action::Nothing
            },
            if self.original {
                l.text("回到試色", "戻る", "Trial")
            } else {
                l.text("看原稿", "元を見る", "Original")
            },
            self.original,
        );
        if self.art {
            let half = (w - 8) / 2;
            for (i, (after, title)) in [
                (false, l.text("原稿", "元の絵", "Before")),
                (true, l.text("試畫後", "試し塗り", "After")),
            ]
            .into_iter()
            .enumerate()
            {
                let x = RIGHT + i as i32 * (half + 8);
                s.cell(
                    rect(x, height - 159, half, 100),
                    title,
                    Kind::Preview(after),
                    Action::Nothing,
                );
            }
        } else {
            s.note(rect(RIGHT+8,height-146,w-16,79),l.text(
                "Ctrl+Z 只復原試筆。選「作品副本」可對照試畫前後。",
                "Ctrl+Z は試し描きだけを戻します。作品の写しで前後を比較できます。",
                "Ctrl+Z only undoes trial strokes. Choose Art copy to compare before and after."));
        }
    }
}

#[derive(Clone, Copy)]
struct Colours {
    surface: u32,
    cap: u32,
    button: u32,
    selected: u32,
    accent: u32,
    ink: u32,
    dim: u32,
    line: u32,
    desk: u32,
}
impl Colours {
    fn new(dark: bool) -> Self {
        if dark {
            Self {
                surface: 0x3c3d40,
                cap: 0x323335,
                button: 0x505155,
                selected: 0x525f79,
                accent: 0x72cfde,
                ink: 0xe3e4e6,
                dim: 0xbfc1c8,
                line: 0x27282b,
                desk: 0x292a2d,
            }
        } else {
            Self {
                surface: 0xfafafd,
                cap: 0xf2f3f8,
                button: 0xe8ebf1,
                selected: 0xdcdafb,
                accent: 0x554fd0,
                ink: 0x22283a,
                dim: 0x525e79,
                line: 0xced3df,
                desk: 0xdde0e7,
            }
        }
    }
}
unsafe fn note(dc: HDC, r: RECT, text: &str, colour: u32) {
    let text = wide(text);
    let flags = DT_NOPREFIX | DT_WORDBREAK;
    for size in [14, 13, 12] {
        let font = CreateFontW(
            -size,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            0,
            0,
            CLEARTYPE_QUALITY as u32,
            0,
            wide("Microsoft JhengHei UI").as_ptr(),
        );
        let old = SelectObject(dc, font);
        SetTextColor(dc, cr(colour));
        let mut measure = r;
        let height = DrawTextW(dc, text.as_ptr(), -1, &mut measure, flags | DT_CALCRECT);
        let draw = size == 12 || height <= r.bottom - r.top;
        if draw {
            let mut place = r;
            DrawTextW(dc, text.as_ptr(), -1, &mut place, flags);
        }
        SelectObject(dc, old);
        DeleteObject(font);
        if draw {
            break;
        }
    }
}

unsafe fn show(dc: HDC, area: RECT, picture: &Picture) {
    if picture.w > 0 && picture.h > 0 {
        dib(
            dc,
            fit(area, picture.w, picture.h),
            picture.w as i32,
            picture.h as i32,
            picture.bgra.as_ptr().cast(),
            true,
        );
    }
}

impl Panel {

    pub(super) unsafe fn paint(&mut self, dc: HDC, w: i32, h: i32, dark: bool) {
        let sheet = self.layout(w, h);
        let theme = Colours::new(dark);
        let a = sheet.area;
        let pw = a.right - a.left;
        let ph = a.bottom - a.top;
        fill(dc, rect(0, 0, w + 2, h + 2), theme.desk);
        fill(dc, a, theme.surface);
        fill(dc, rect(a.left, a.top, pw, 48), theme.cap);
        fill(dc, rect(a.left, a.bottom - 49, pw, 49), theme.cap);
        fill(
            dc,
            rect(a.left + RIGHT - 10, a.top + 48, 1, ph - 97),
            theme.line,
        );
        fill(
            dc,
            rect(a.left + RIGHT, a.top + 128, pw - RIGHT - X, ph - 329),
            theme.desk,
        );
        let render_ok = self.pad.render(&mut self.screen, true).is_ok();
        for cell in sheet.cells {
            let mut r = cell.r;
            let width = r.right - r.left;
            let height = r.bottom - r.top;
            match cell.kind {
                Kind::Button | Kind::Title | Kind::Text => {
                    let button = matches!(cell.kind, Kind::Button);
                    let title = matches!(cell.kind, Kind::Title);
                    let mut ink = if title || button {
                        theme.ink
                    } else {
                        theme.dim
                    };
                    if button {
                        let disabled = cell.action == Action::Nothing;
                        let highlighted = cell.active || (!disabled && cell.action == self.action);
                        fill(
                            dc,
                            r,
                            if disabled {
                                theme.cap
                            } else if highlighted {
                                theme.selected
                            } else {
                                theme.button
                            },
                        );
                        if disabled {
                            ink = theme.dim;
                        }
                        if highlighted {
                            fill(dc, rect(r.left, r.bottom - 2, width, 2), theme.accent);
                        }
                        r.left += 3;
                        r.right -= 3;
                    }
                    if let (Action::Offer(i), Some(offer)) = (cell.action, cell.offer) {
                        let mut sample = Studio::new(Engine::new(1, 1, 1).unwrap());
                        sample.prefs.gamma = self.pad.prefs.gamma;
                        sample.brush.rgb = self.pad.brush.rgb;
                        offer.try_on(&mut sample);
                        draw_swatch(
                            dc,
                            rect(r.left + 3, r.top + 6, 121, 24),
                            &sample,
                            &mut self.swatches[i],
                        );
                        r.left += 126;
                    }
                    if let Some(c) = cell.colour {
                        let c = self.space.to_display(c);
                        if matches!(cell.action, Action::Chip(_)) {
                            fill(dc, rect(r.left, r.top + 3, width - 6, 21), hex(c));
                            r.top += 24;
                        } else {
                            let size = (height - 6).min(21);
                            fill(
                                dc,
                                rect(r.left + 2, (r.bottom + r.top - size) / 2, size, size),
                                hex(c),
                            );
                            r.left += size + 7;
                        }
                    }
                    label(
                        dc,
                        r,
                        &cell.text,
                        ink,
                        if title { 15 } else { 13 },
                        title || cell.active,
                        button,
                    );
                }
                Kind::Note => note(dc, r, &cell.text, theme.ink),
                Kind::Swatch => draw_swatch(dc, r, &self.pad, &mut self.swatches[3]),
                Kind::TrialTint => {
                    if let Some(colour) = cell.colour {
                        if cell.active || cell.action == self.action {
                            fill(dc, r, theme.accent);
                            fill(
                                dc,
                                rect(r.left + 1, r.top + 1, width - 2, height - 2),
                                theme.desk,
                            );
                        }
                        fill(
                            dc,
                            rect(r.left + 3, r.top + 3, width - 6, height - 6),
                            hex(self.space.to_display(colour)),
                        );
                    }
                }
                Kind::Channel => {
                    let Action::Channel(i) = cell.action else {
                        continue;
                    };
                    let mut strip = Vec::with_capacity(width as usize);
                    for x in 0..width {
                        let q = x as f32 / (width - 1) as f32;
                        let mut p = self.picker;
                        p.hsv[i] = if i == 0 { 359.99 * q } else { q };
                        let rgb = if i == 0 && p.anchor.is_none() {
                            hsv_rgb(p.hsv[0], 0.83, 1.)
                        } else {
                            self.pick_colour(p)
                        };
                        strip.push(hex(self.space.to_display(rgb)));
                    }
                    dib(dc, r, width, 1, strip.as_ptr().cast(), false);
                    let q = self.picker.hsv[i] / if i == 0 { 359.99 } else { 1. };
                    let x = r.left + (q * (width - 1) as f32).round() as i32;
                    fill(dc, rect(x - 2, r.top - 1, 5, height + 2), 0x1f222b);
                    fill(dc, rect(x - 1, r.top, 3, height), 0xffffff);
                }
                Kind::Draw => {
                    if self.original {
                        show(dc, r, &self.baseline);
                    } else if render_ok {
                        let mut marked;
                        let pixels = if let Some(study) = self
                            .study
                            .as_ref()
                            .filter(|a| a.selected && self.art && !self.pad.is_brushing())
                        {
                            marked = self.screen.clone();
                            study.outline(&mut marked);
                            &marked
                        } else {
                            &self.screen
                        };
                        dib(
                            dc,
                            r,
                            self.pad.doc().width() as i32,
                            self.pad.doc().height() as i32,
                            pixels.as_ptr().cast(),
                            false,
                        );
                    } else {
                        note(
                            dc,
                            r,
                            self.language.text(
                                "試畫顯示失敗。",
                                "表示できません。",
                                "Could not display the trial.",
                            ),
                            theme.ink,
                        );
                    }
                }
                Kind::Preview(after) => {
                    fill(dc, r, theme.desk);
                    let p = if after { &self.after } else { &self.before };
                    show(dc, rect(r.left + 1, r.top + 20, width - 2, height - 21), p);
                    label(
                        dc,
                        rect(r.left, r.top, width, 20),
                        &cell.text,
                        theme.ink,
                        13,
                        false,
                        true,
                    );
                }
            }
        }
    }
}

unsafe fn draw_swatch(dc: HDC, r: RECT, work: &Studio, cache: &mut BrushSwatch) {
    // Same pressure sweep and neutral ground used by the M2.6 brush strip.
    let mut rgba = cache.pixels(work, false).to_vec();
    for p in rgba.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
    }
    dib(
        dc,
        r,
        BrushSwatch::WIDTH as i32,
        BrushSwatch::HEIGHT as i32,
        rgba.as_ptr().cast(),
        true,
    );
}

impl Panel {
    pub(crate) fn live_rect(&self, dpi: i32) -> Option<RECT> {
        if self.action != Action::Draw || !self.pad.is_brushing() {
            return None;
        }
        let r = self.start;
        Some(RECT {
            left: r.left * dpi / 96,
            top: r.top * dpi / 96,
            right: (r.right * dpi + 95) / 96,
            bottom: (r.bottom * dpi + 95) / 96,
        })
    }
}
impl App {
    pub(crate) unsafe fn paint_coach(&mut self, hw: HWND) {
        let mut ps = PAINTSTRUCT::default();
        let dest = BeginPaint(hw, &mut ps);
        let mut r = RECT::default();
        GetClientRect(hw, &mut r);
        if r.right > 0
            && r.bottom > 0
            && let Some(panel) = &mut self.coach
        {
            let resize = self
                .tip
                .frame
                .as_ref()
                .is_none_or(|f| f.w != r.right || f.h != r.bottom);
            if resize {
                self.tip.frame = pointer_preview::Frame::allocate(dest, r.right, r.bottom);
                self.tip.old = None;
            }
            let dc = self.tip.frame.as_ref().map_or(dest, |f| f.dc);
            // Only the scratch rectangle changes between pen packets. Avoid
            // rebuilding every control or allocating a full-window bitmap.
            if !resize
                && let Some(live) = panel.live_rect(self.dpi)
                && ps.rcPaint.left >= live.left
                && ps.rcPaint.top >= live.top
                && ps.rcPaint.right <= live.right
                && ps.rcPaint.bottom <= live.bottom
                && panel.pad.render(&mut panel.screen, true).is_ok()
            {
                dib(
                    dc,
                    live,
                    panel.pad.doc().width() as i32,
                    panel.pad.doc().height() as i32,
                    panel.screen.as_ptr().cast(),
                    false,
                );
            } else {
                let saved = SaveDC(dc);
                SetBkMode(dc, TRANSPARENT as i32);
                SetMapMode(dc, MM_ANISOTROPIC);
                SetWindowExtEx(dc, 96, 96, null_mut());
                SetViewportExtEx(dc, self.dpi, self.dpi, null_mut());
                panel.paint(dc, self.w, self.h, self.work.prefs.painter);
                RestoreDC(dc, saved);
            }
            if dc != dest {
                BitBlt(dest, 0, 0, r.right, r.bottom, dc, 0, 0, SRCCOPY);
                if GetForegroundWindow() == hw {
                    self.present_tip(dest);
                }
            }
        }
        EndPaint(hw, &ps);
    }
}
