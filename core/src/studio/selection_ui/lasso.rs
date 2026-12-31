use super::*;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LassoMode {
    #[default]
    Freehand,
    Polygon,
    Fill,
}

fn text(l: Lang, values: [&'static str; 5]) -> &'static str {
    values[match l {
        Lang::Zh => 0,
        Lang::ZhHans => 1,
        Lang::Ja => 2,
        Lang::En => 3,
        Lang::Ko => 4,
    }]
}

impl LassoMode {
    pub const ALL: [Self; 3] = [Self::Freehand, Self::Polygon, Self::Fill];
    pub fn command(self) -> &'static str {
        match self {
            Self::Freehand => "sel.lasso.free",
            Self::Polygon => "sel.lasso.polygon",
            Self::Fill => "sel.lasso.fill",
        }
    }
    pub fn title(self, l: Lang) -> &'static str {
        text(
            l,
            match self {
                Self::Freehand => [
                    "自由套索",
                    "自由套索",
                    "投げなわ選択",
                    "Freehand lasso",
                    "올가미 선택",
                ],
                Self::Polygon => [
                    "折線套索",
                    "折线套索",
                    "折れ線選択",
                    "Polygonal lasso",
                    "꺾은선 선택",
                ],
                Self::Fill => [
                    "套索填色",
                    "套索填色",
                    "投げなわ塗り",
                    "Lasso fill",
                    "올가미 채색",
                ],
            },
        )
    }
    pub fn hint(self, l: Lang) -> &'static str {
        text(
            l,
            match self {
                Self::Freehand => [
                    "拖曳圈選。Shift 加選，Alt 減選。",
                    "拖动圈选。Shift 加选，Alt 减选。",
                    "ドラッグで選択。Shift で追加、Alt で部分解除。",
                    "Draw to select. Shift adds, Alt subtracts.",
                    "드래그해 선택합니다. Shift로 추가, Alt로 뺍니다.",
                ],
                Self::Polygon => [
                    "點選各頂點，點起點或 Enter 閉合。Backspace 回上點，Esc 取消。",
                    "点击各顶点，点起点或 Enter 闭合。Backspace 退一点，Esc 取消。",
                    "クリックで頂点を追加。始点かEnterで確定、Backspaceで1点戻る、Escで中止。",
                    "Click corners. Click the start or Enter to close. Backspace removes a point, Esc cancels.",
                    "꼭짓점을 클릭하세요. 시작점이나 Enter로 확정, Backspace로 한 점 취소, Esc로 종료.",
                ],
                Self::Fill => [
                    "圈住後放筆填色，保留原選區。",
                    "圈住后松笔填色，保留原选区。",
                    "囲んで離すと塗りつぶします。選択範囲はそのままです。",
                    "Draw and release to fill. The selection is preserved.",
                    "영역을 둘러싸고 펜을 떼면 채웁니다. 기존 선택은 유지됩니다.",
                ],
            },
        )
    }
}

impl SelectionEdge {
    pub fn title(self, l: Lang) -> &'static str {
        match self {
            Self::Grow => l.text(
                "擴大選擇範圍　px",
                "選択範囲を拡張（px）",
                "Expand selection · px",
            ),
            Self::Shrink => l.text(
                "縮小選擇範圍　px",
                "選択範囲を縮小（px）",
                "Shrink selection · px",
            ),
            Self::Feather => l.text("邊界模糊　px", "境界をぼかす（px）", "Feather · px"),
            Self::Smooth => text(
                l,
                [
                    "平滑選區　px",
                    "平滑选区　px",
                    "選択範囲を滑らかに（px）",
                    "Smooth selection · px",
                    "선택 영역 부드럽게 · px",
                ],
            ),
            Self::Border => text(
                l,
                [
                    "選取邊界　內外各 px",
                    "选取边界　内外各 px",
                    "境界線を選択（内外各px）",
                    "Select border · px per side",
                    "경계 선택 · 안팎 각각 px",
                ],
            ),
        }
    }
}

impl Studio {
    pub fn lasso_mode(&self) -> LassoMode {
        self.lasso_mode
    }

    pub(in crate::studio) fn select_lasso_mode(&mut self, id: &str) -> bool {
        let Some(mode) = LassoMode::ALL.into_iter().find(|m| m.command() == id) else {
            return false;
        };
        self.choose(Tool::Lasso);
        self.lasso_mode = mode;
        true
    }

    pub(in crate::studio) fn finish_lasso(&mut self, g: Gesture, mut color: Rgba) -> bool {
        match self.lasso_mode {
            LassoMode::Freehand => self.e.select_lasso_aa(&g.path, g.combine),
            LassoMode::Polygon => false, // the host collects vertices across contacts
            LassoMode::Fill => {
                if self.e.target() == Target::Mask && self.prefs.mask_alpha_brush {
                    color[..3].fill(255);
                }
                self.e.lasso_fill(&g.path, color, g.erase_fill)
            }
        }
    }
}
