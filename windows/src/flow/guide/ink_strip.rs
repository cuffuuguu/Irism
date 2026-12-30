//! Context tools follow the selected layer. They do not dispatch the
//! workflow's next step. The explicit advance button stays on the first row.
use super::*;

const PREFIX: &str = "desk.guide.quick.";
const MORE: &str = "desk.guide.quick.more";
const BRUSH: &str = "desk.guide.brushes";
macro_rules! actions {
    ($($cmd:literal),* $(,)?) => { &[$(concat!("desk.guide.quick.", $cmd)),*] };
}
const PREPARE: &[&str] = actions!("cleanup.local", "cleanup.full", "cleanup.uncertain");
const CLEAN: &[&str] = actions!(
    "cleanup.show",
    "cleanup.local",
    "cleanup.strength",
    "cleanup.protect",
    "cleanup.reset",
    "cleanup.next",
    "cleanup.erase",
    "cleanup.paint",
    "cleanup.source",
    "cleanup.uncertain",
);
const FLATS: &[&str] = actions!(
    "flat.fill",
    "flat.gap",
    "flat.draw",
    "flat.hint",
    "flat.apply",
    "flat.guard",
    "flat.paint",
    "flat.erase",
    "flat.transparent",
    "flat.enclose",
    "flat.show",
    "flat.hints",
    "flat.last_hint",
);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lane {
    Prepare,
    Clean,
    Flats,
}
impl Lane {
    fn actions(self) -> &'static [&'static str] {
        match self {
            Self::Prepare => PREPARE,
            Self::Clean => CLEAN,
            Self::Flats => FLATS,
        }
    }
    pub(super) fn brush_index(self) -> usize {
        match self {
            Self::Prepare => 1,
            Self::Clean => 2,
            Self::Flats => 3,
        }
    }
}

type Words = [&'static str; 5];
const PICK_INK: Words = [
    "請先選取完成的線稿或顯示清稿層，再建立底色。",
    "请先选择完成的线稿或显示清稿层，再建立底色。",
    "完成した線画を選ぶか、清書レイヤーを表示してから下塗りを始めます。",
    "Select finished line art or show its cleanup layer before adding flats.",
    "완성한 선화를 선택하거나 정리 레이어를 표시한 다음 밑색을 추가하세요.",
];
const SELECT: Words = [
    "用套索圈選範圍，再按一次。",
    "用套索圈选范围，再按一次。",
    "投げなわで囲んでもう一度押してください。",
    "Lasso an area, then press again.",
    "올가미로 영역을 선택한 뒤 다시 누르세요.",
];
const UNAVAILABLE: Words = [
    "請選取可編輯的對應圖層。",
    "请选择可编辑的对应图层。",
    "操作できるレイヤーを選んでください。",
    "Select an editable layer for this tool.",
    "편집할 수 있는 해당 레이어를 선택하세요.",
];
const ADD_HINT: Words = [
    "先用提示筆標記要填的顏色或透明區。",
    "先用提示笔标记要填的颜色或透明区。",
    "色ヒントで塗る色や透明な部分を指定してください。",
    "Mark a colour or a transparent area first.",
    "먼저 힌트 펜으로 색상이나 투명 영역을 표시하세요.",
];
impl App {
    pub(super) fn ink_lane(&self) -> Option<Lane> {
        let d = self.work.doc();
        if d.workflow() != WorkflowKind::Illustration
            || !self.work.prefs.assists
            || self.direct_mode().is_some()
        {
            return None;
        }
        let row = d.active();
        if d.flat_data(row).is_some() {
            return Some(Lane::Flats);
        }
        if d.cleanup_index(row).is_some() {
            return Some(Lane::Clean);
        }
        let p = self.flow.guide.resolve(d);
        let here = Some(d.current().id);
        if d.current().kind != Kind::Paint || p.painting.contains(&here) {
            return None;
        }
        if p.layers[2] == here
            || p.draft == here && p.next >= 2
            || d.traces(row).is_some_and(|v| !v.is_empty())
            || p.scene.is_none() && self.work.e.selection().is_some() && d.tile_count() != 0
        {
            return Some(Lane::Prepare);
        }
        None
    }

    pub(super) fn ink_ready_for_flats(&mut self, p: &Progress) -> bool {
        let d = self.work.doc();
        let row = d.active();
        let ok = if d.flat_data(row).is_some() {
            d.editable(row) && d.flat_source(row).is_some_and(|i| d.visible(i))
        } else if let Some(i) = d.cleanup_index(row) {
            d.visible(i) && d.visible(i - 1)
        } else {
            // Deliberately selected finished raster ink is allowed. A guided
            // sketch, a paint pass or an unfinished cleanup copy is not ink.
            let here = Some(d.current().id);
            d.current().kind == Kind::Paint
                && d.current().role == Role::Artwork
                && d.visible(row)
                && d.tile_count() > 0
                && p.draft != here
                && p.layers[2] != here
                && !p.painting.contains(&here)
        };
        if !ok {
            self.status = five(self.work.lang(), PICK_INK).into();
        }
        ok
    }

    pub(super) fn ink_tip(&self, key: &str) -> Option<(&'static str, &'static str)> {
        let l = self.work.lang();
        let w = |label: Words, action: Words| (five(l, label), five(l, action));
        Some(match key.strip_prefix(PREFIX)? {
            "more" => w(
                ["更多", "更多", "その他", "More", "더 보기"],
                [
                    "目前圖層的清稿或底色工具",
                    "当前图层的清稿或底色工具",
                    "レイヤーに応じた清書・下塗りツール",
                    "Tools for the current line or flat layer",
                    "현재 선화 또는 밑색 레이어 도구",
                ],
            ),
            "cleanup.local" => w(
                ["局部清稿", "局部清稿", "部分清書", "Local", "부분 정리"],
                [
                    "圈選後預覽局部清稿或調整局部強度。",
                    "圈选后预览局部清稿或调整局部强度。",
                    "選択範囲の清書や強さをプレビューします。",
                    "Preview cleanup or strength inside the selection.",
                    "선택 영역의 선 정리 또는 강도를 미리 봅니다.",
                ],
            ),
            "cleanup.full" => w(
                [
                    "整層預覽",
                    "整层预览",
                    "全体を確認",
                    "Preview",
                    "전체 미리보기",
                ],
                [
                    "預覽整層清稿。套用後保留原稿。",
                    "预览整层清稿。应用后保留原稿。",
                    "元の線を残してレイヤー全体の清書を確認。",
                    "Preview the full layer. Keep the original ink.",
                    "원본을 보존하며 전체 레이어를 미리 봅니다.",
                ],
            ),
            "cleanup.uncertain" => w(
                ["近鄰線", "邻近线", "近接線", "Close lines", "인접선"],
                [
                    "選取保留下來的近鄰線條。",
                    "选择保留下来的邻近线条。",
                    "保護された近接線を選択。",
                    "Select neighbouring lines preserved by cleanup.",
                    "유지한 인접선을 선택합니다.",
                ],
            ),
            "cleanup.show" => w(
                if self.ink_checked("cleanup.show") {
                    [
                        "顯示清稿",
                        "显示清稿",
                        "清書を表示",
                        "Show clean",
                        "정리본 보기",
                    ]
                } else {
                    [
                        "對照原稿",
                        "对照原稿",
                        "原画と比較",
                        "Original",
                        "원본 비교",
                    ]
                },
                [
                    "切換原稿與清稿，不合併圖層。",
                    "切换原稿与清稿，不合并图层。",
                    "統合せずに元の線と清書を切り替えます。",
                    "Toggle original and cleaned lines without merging layers.",
                    "레이어를 합치지 않고 원본과 정리본을 전환합니다.",
                ],
            ),
            "cleanup.strength" => w(
                ["強度", "强度", "強さ", "Strength", "강도"],
                [
                    "比對原稿，預覽不同清稿強度。",
                    "对照原稿，预览不同清稿强度。",
                    "元の線と比べながら清書の強さを確認。",
                    "Preview strength against the original ink.",
                    "원본과 비교하며 정리 강도를 조절합니다.",
                ],
            ),
            "cleanup.protect" => w(
                ["保護選區", "保护选区", "範囲を保護", "Protect", "선택 보호"],
                [
                    "選區內保留原稿，例如兩根相鄰的髮絲。",
                    "选区内保留原稿，如相邻的两根发丝。",
                    "選択した髪の毛などを元の線のまま保護。",
                    "Keep selected details such as two close hair strands unchanged.",
                    "선택한 머리카락 등의 원본 선을 보호합니다.",
                ],
            ),
            "cleanup.reset" => w(
                ["重算選區", "重算选区", "再適用", "Reapply", "다시 적용"],
                [
                    "選區重新跟隨清稿層強度，取代區內的局部保護。",
                    "选区重新跟随清稿层强度，替换区内的局部保护。",
                    "選択範囲の保護を解除し、レイヤーの強さで再適用。",
                    "Replace local protection in the selection with the layer strength.",
                    "선택 영역의 보호를 해제하고 레이어 강도를 적용합니다.",
                ],
            ),
            "cleanup.next" => w(
                ["下一輪", "下一轮", "次の清書", "Next pass", "다음 정리"],
                [
                    "複製清稿為可畫的新層，上一輪隱藏保留。",
                    "复制清稿为可画的新层，隐藏并保留上一轮。",
                    "清書を新しい描画レイヤーへコピーし、前の工程は非表示で保持。",
                    "Copy the result to a new editable layer. Keep the previous pass hidden.",
                    "정리본을 편집 가능한 레이어에 복사하고 이전 단계는 숨겨 보관합니다.",
                ],
            ),
            "cleanup.erase" => w(
                ["還原筆", "还原笔", "復元ペン", "Restore pen", "복원 펜"],
                [
                    "刷過要顯示原線的地方。",
                    "刷过要显示原线的地方。",
                    "元の線に戻したい場所をなぞります。",
                    "Brush over areas to reveal original lines.",
                    "원래 선을 보이게 할 부분에 칠합니다.",
                ],
            ),
            "cleanup.paint" => w(
                ["加強筆", "加强笔", "強調ペン", "Boost pen", "강화 펜"],
                [
                    "刷過要加強清稿的地方。",
                    "刷过要加强清稿的地方。",
                    "清書を強めたい場所をなぞります。",
                    "Brush to increase local cleanup.",
                    "정리 효과를 강화할 부분에 칠합니다.",
                ],
            ),
            "cleanup.source" => w(
                ["回原稿", "回原稿", "元の線へ", "Edit source", "원본 편집"],
                [
                    "切回原稿圖層繪製。",
                    "切回原稿图层绘制。",
                    "元の線に戻って描画。",
                    "Draw on the original ink layer.",
                    "원본 선화 레이어에 그립니다.",
                ],
            ),
            "flat.fill" => w(
                ["鋪色", "铺色", "塗る", "Fill", "채우기"],
                [
                    "點選或拖過區域鋪色，保留手繪修改。",
                    "点击或拖过区域铺色，保留手绘修改。",
                    "クリックまたはドラッグで塗り、手描きを保持。",
                    "Click or drag across regions. Hand edits stay protected.",
                    "누르거나 드래그해 채웁니다. 직접 그린 부분은 보호됩니다.",
                ],
            ),
            "flat.gap" => w(
                ["封口", "封口", "隙間", "Gap", "틈새"],
                [
                    "調整智慧封口距離 0–12 px。只影響接下來的填色。",
                    "调整智能封口距离 0–12 px。仅影响接下来的填色。",
                    "隙間閉じを0〜12 pxで設定。次の塗りに適用。",
                    "Set the gap for future fills, from 0 to 12 px.",
                    "다음 채우기에 사용할 틈새를 0–12 px로 설정합니다.",
                ],
            ),
            "flat.draw" => w(
                ["隱形分界", "隐形分界", "境界線", "Divider", "경계선"],
                [
                    "在缺口補一筆隱形分界，按鋪色回到油漆桶。",
                    "在缺口补一笔隐形分界，按铺色回到油漆桶。",
                    "隙間に見えない境界線を描き、塗るボタンで戻ります。",
                    "Bridge a gap without changing ink. Use Fill to return.",
                    "원본에 보이지 않는 경계선을 긋고 채우기로 돌아갑니다.",
                ],
            ),
            "flat.erase" => w(
                [
                    "擦分界",
                    "擦分界",
                    "境界消し",
                    "Erase divider",
                    "경계 지우기",
                ],
                [
                    "只擦去隱形分界。",
                    "只擦去隐形分界。",
                    "見えない境界だけを消します。",
                    "Erase invisible dividers only.",
                    "보이지 않는 경계만 지웁니다.",
                ],
            ),
            "flat.hint" => w(
                ["提示筆", "提示笔", "色ヒント", "Hint pen", "힌트 펜"],
                [
                    "用目前顏色標記區域，再按依提示鋪色。",
                    "用当前颜色标记区域，再按依提示铺色。",
                    "描画色で印を付け、ヒントで塗ります。",
                    "Mark regions in the current colour, then apply hints.",
                    "현재 색으로 영역을 표시한 뒤 힌트를 적용합니다.",
                ],
            ),
            "flat.transparent" => w(
                [
                    "透明提示",
                    "透明提示",
                    "透明ヒント",
                    "Clear hint",
                    "투명 힌트",
                ],
                [
                    "標記要留透明的區域。",
                    "标记要留透明的区域。",
                    "透明のまま残す範囲に印を付けます。",
                    "Mark an area to leave transparent.",
                    "투명하게 남길 영역을 표시합니다.",
                ],
            ),
            "flat.apply" => w(
                [
                    "依提示鋪色",
                    "依提示铺色",
                    "ヒントで塗る",
                    "Apply hints",
                    "힌트 적용",
                ],
                [
                    "依目前提示鋪色，保留手繪修改。",
                    "依当前提示铺色，保留手绘修改。",
                    "ヒントに従って塗り、手描きを保持。",
                    "Fill from hints and preserve manual edits.",
                    "직접 그린 부분은 보호하고 힌트로 채웁니다.",
                ],
            ),
            "flat.guard" => w(
                [
                    "查看保護",
                    "查看保护",
                    "保護を表示",
                    "Show edits",
                    "보호 보기",
                ],
                [
                    "只切換手繪保護範圍的顯示，隱藏後仍受保護。",
                    "仅切换手绘保护区域的显示，隐藏后仍受保护。",
                    "保護範囲の表示を切り替えます。非表示でも手描きは保護されます。",
                    "Toggle the protected area overlay. Hiding it keeps hand edits protected.",
                    "직접 그린 영역 표시만 전환합니다. 숨겨도 보호됩니다.",
                ],
            ),
            "flat.paint" => w(
                ["手繪補色", "手绘补色", "手塗り", "Paint", "직접 칠하기"],
                [
                    "用畫筆補色，手繪修改自動保護。",
                    "用画笔补色，手绘修改自动保护。",
                    "手で塗った部分は自動で保護。",
                    "Manual touch-ups are automatically protected.",
                    "직접 수정한 부분은 자동으로 보호됩니다.",
                ],
            ),
            "flat.enclose" => w(
                [
                    "圈選鋪色",
                    "圈选铺色",
                    "囲って塗る",
                    "Enclose",
                    "둘러 채우기",
                ],
                [
                    "圈住要填的完整區域。",
                    "圈住要填的完整区域。",
                    "塗る領域全体を囲みます。",
                    "Enclose whole regions to fill.",
                    "채울 영역 전체를 둘러쌉니다.",
                ],
            ),
            "flat.show" => w(
                [
                    "顯示分界",
                    "显示分界",
                    "境界を表示",
                    "Show dividers",
                    "경계 보기",
                ],
                [
                    "只切換隱形分界的顯示。",
                    "仅切换隐形分界的显示。",
                    "境界の表示を切り替えます。",
                    "Show or hide divider guides.",
                    "보이지 않는 경계 표시를 전환합니다.",
                ],
            ),
            "flat.hints" => w(
                [
                    "顯示提示",
                    "显示提示",
                    "ヒント表示",
                    "Show hints",
                    "힌트 보기",
                ],
                [
                    "切換提示筆跡的顯示。",
                    "切换提示笔迹的显示。",
                    "ヒントの表示を切り替えます。",
                    "Show or hide hint marks.",
                    "힌트 표시를 전환합니다.",
                ],
            ),
            "flat.last_hint" => w(
                [
                    "撤回提示",
                    "撤回提示",
                    "ヒントを戻す",
                    "Undo hint",
                    "힌트 취소",
                ],
                [
                    "移除最後一筆提示，不影響手繪。",
                    "移除最后一笔提示，不影响手绘。",
                    "手描きを変えずに最後のヒントを取り消します。",
                    "Remove the last hint without touching hand edits.",
                    "마지막 힌트만 제거합니다.",
                ],
            ),
            _ => return None,
        })
    }

    fn ink_checked(&self, cmd: &str) -> bool {
        let w = &self.work;
        let d = w.doc();
        let flat =
            |mode| w.e.target() == Target::Pixels && w.tool == Tool::Bucket && w.flats.mode == mode;
        match cmd {
            "cleanup.show" => d
                .cleanup_index(d.active())
                .and_then(|i| d.info(i))
                .is_some_and(|v| v.hidden),
            "cleanup.erase" => w.e.target() == Target::Influence && w.tool == Tool::Erase,
            "cleanup.paint" => w.e.target() == Target::Influence && w.tool == Tool::Ink,
            "flat.fill" => flat(FlatMode::Smart),
            "flat.enclose" => flat(FlatMode::Enclose),
            "flat.hint" => flat(FlatMode::ColourHint),
            "flat.transparent" => flat(FlatMode::ClearHint),
            "flat.draw" => w.e.target() == Target::Divider && w.tool == Tool::Ink,
            "flat.erase" => w.e.target() == Target::Divider && w.tool == Tool::Erase,
            "flat.paint" => w.e.target() == Target::Pixels && w.tool.paints(),
            "flat.show" => w.helpers && w.flats.dividers,
            "flat.guard" => w.helpers && w.flats.protection,
            "flat.hints" => w.helpers && w.flats.hints,
            _ => false,
        }
    }

    pub(super) fn ink_elements(&self, lane: Lane, area: RECT, items: &mut Vec<Element>) {
        let y = area.top + 35;
        let mut x = area.left;
        let max = area.right;
        let brush = 76;
        let more = 34;
        // Keep common brushes and the complete menu reachable even at
        // minimum width. Never compress labels into adjacent hit regions.
        for &key in lane.actions().iter().take(7) {
            let name = self.ink_tip(key).unwrap().0;
            let w = match &key[PREFIX.len()..] {
                "flat.gap" => 106,
                "cleanup.strength" => 109,
                _ => (name
                    .chars()
                    .map(|c| if c.is_ascii() { 8 } else { 14 })
                    .sum::<i32>()
                    + 18)
                    .max(52),
            };
            let free = max - x - brush - more;
            if w > free && (x != area.left || free < 60) {
                break;
            }
            let w = w.min(free);
            items.push((rect(x, y, w - 3, 25), Click::Cmd(key)));
            x += w;
        }
        items.push((rect(x, y, brush - 3, 25), Click::Cmd(BRUSH)));
        items.push((rect(x + brush, y, more - 3, 25), Click::Cmd(MORE)));
    }
    fn ink_caption(&self, key: &str) -> String {
        let d = self.work.doc();
        let title = self.ink_tip(key).unwrap().0;
        match key.strip_prefix(PREFIX) {
            Some("flat.gap") => d.flat_data(d.active()).map_or_else(
                || title.to_owned(),
                |data| format!("{title} {} px ▾", data.gap),
            ),
            Some("cleanup.strength") => d
                .cleanup_index(d.active())
                .and_then(|i| d.info(i))
                .map_or_else(
                    || title.to_owned(),
                    |layer| format!("{title} {}%", (layer.strength as u32 * 100 + 127) / 255),
                ),
            Some("more") => "⋯".into(),
            _ => title.into(),
        }
    }
    pub(super) unsafe fn paint_ink_action(&self, dc: HDC, r: RECT, key: &str, over: bool) {
        let dark = self.painter();
        let active = self.ink_checked(&key[PREFIX.len()..]);
        let bg = match (active, over, dark) {
            (true, true, _) => 0x427ea1,
            (true, _, _) => 0x356483,
            (_, true, true) => 0x555b65,
            (_, true, false) => 0xc9e0f4,
            (_, _, true) => 0x40444a,
            _ => 0xe4ecf4,
        };
        let text = if active {
            0xffffff
        } else if dark {
            0xe3e6ee
        } else {
            0x253243
        };
        paint::boxy(dc, r, bg, 4);
        let caption = if r.right - r.left < 72 {
            let l = self.work.lang();
            match &key[PREFIX.len()..] {
                "cleanup.local" => five(l, ["局部", "局部", "部分", "Local", "부분"]).into(),
                "cleanup.show" if active => {
                    five(l, ["清稿", "清稿", "清書", "Clean", "정리본"]).into()
                }
                "cleanup.show" => five(l, ["原稿", "原稿", "原画", "Raw", "원본"]).into(),
                _ => self.ink_caption(key),
            }
        } else {
            self.ink_caption(key)
        };
        paint::label(dc, r, &caption, text, 12, active, true);
    }
    pub(super) unsafe fn ink_command(&mut self, h: HWND, key: &str) -> Result<(), String> {
        let l = self.work.lang();
        let Some(lane) = self.ink_lane() else {
            self.status = five(l, UNAVAILABLE).into();
            return Ok(());
        };
        let actions = lane.actions();
        let target = if key == MORE {
            if h.is_null() {
                return Ok(());
            }
            let title = if lane == Lane::Flats {
                ILLUSTRATION[3]
            } else {
                ILLUSTRATION[2]
            };
            let mut menu = Menu::new("ink_rows", Guide::name(title, l));
            for &item in actions {
                let cmd = &item[PREFIX.len()..];
                menu.mark(item, &self.ink_caption(item), self.ink_checked(cmd))
                    .divider = matches!(cmd, "cleanup.erase" | "flat.erase");
            }
            let Some(choice) = dialogs::popup(h, &menu, None) else {
                return Ok(());
            };
            choice.key
        } else {
            key.to_string()
        };
        let Some(&key) = actions.iter().find(|&&k| k == target.as_str()) else {
            self.status = five(l, UNAVAILABLE).into();
            return Ok(());
        };
        let cmd = &key[PREFIX.len()..];
        let d = self.work.doc();
        let row = d.active();
        let fx = d.cleanup_index(row);
        if cmd != "cleanup.show"
            && (!d.editable(row) || fx.is_some_and(|i| !d.editable(i) || !d.visible(i - 1)))
        {
            self.status = five(l, UNAVAILABLE).into();
            return Ok(());
        }
        if matches!(cmd, "cleanup.local" | "cleanup.protect" | "cleanup.reset")
            && self.work.e.selection().is_none()
        {
            self.work.choose(Tool::Lasso);
            self.status = five(l, SELECT).into();
            return Ok(());
        }
        if lane == Lane::Flats
            && matches!(cmd, "flat.fill" | "flat.enclose" | "flat.apply")
            && !d.flat_source(row).is_some_and(|i| d.visible(i))
        {
            self.status = five(l, PICK_INK).into();
            return Ok(());
        }
        if matches!(cmd, "flat.apply" | "flat.last_hint")
            && d.flat_data(row).is_none_or(|f| f.hints.is_empty())
        {
            self.status = five(l, ADD_HINT).into();
            return Ok(());
        }
        if cmd == "flat.gap" {
            if h.is_null() {
                return Ok(());
            }
            let Some(gap) = d.flat_data(row).map(|f| f.gap) else {
                return Ok(());
            };
            let mut menu = Menu::new("ink_gap", self.ink_tip(key).unwrap().0);
            for value in 0..=MAX_FLAT_GAP {
                menu.mark(&value.to_string(), &format!("{value} px"), gap == value);
            }
            let Some(choice) = dialogs::popup(h, &menu, None) else {
                return Ok(());
            };
            if let Ok(n) = choice.key.parse::<u8>() {
                self.ink_gap(n)?;
            }
            return Ok(());
        }
        if matches!(cmd, "cleanup.strength" | "cleanup.local" | "cleanup.full") {
            if h.is_null() {
                return Ok(());
            }
            // Existing proof dialog rechecks the source and selection. Only
            // Apply edits the document. Cancel leaves page progress intact.
            let before = d.version();
            self.cleanup_command(h, cmd)?;
            if fx.is_none() && self.work.doc().version() != before {
                self.record_ink_source();
            }
            return Ok(());
        }
        if self.work.action(cmd, "")? {
            if cmd == "cleanup.next" {
                self.record_ink_source();
            }
            if cmd == "flat.apply" {
                self.work.action("flat.fill", "")?;
            }
            if matches!(
                cmd,
                "flat.fill"
                    | "flat.paint"
                    | "flat.apply"
                    | "flat.enclose"
                    | "flat.hint"
                    | "flat.transparent"
                    | "flat.draw"
                    | "flat.erase"
                    | "cleanup.next"
                    | "cleanup.paint"
                    | "cleanup.source"
                    | "cleanup.erase"
            ) {
                self.transparent = false;
            }
            self.status = if cmd == "cleanup.show" {
                if self.ink_checked(cmd) {
                    five(
                        l,
                        [
                            "顯示原稿",
                            "显示原稿",
                            "原画を表示中",
                            "Showing original",
                            "원본 표시 중",
                        ],
                    )
                } else {
                    five(
                        l,
                        [
                            "顯示清稿",
                            "显示清稿",
                            "清書を表示中",
                            "Showing cleaned lines",
                            "정리본 표시 중",
                        ],
                    )
                }
                .to_owned()
            } else {
                self.ink_tip(key).unwrap().1.into()
            };
        } else {
            self.status = five(
                l,
                [
                    "未變更。請檢查選區或圖層。",
                    "未更改。请检查选区或图层。",
                    "変更なし。選択範囲とレイヤーを確認してください。",
                    "No change. Check the selection or layer.",
                    "변경 없음. 선택 영역이나 레이어를 확인하세요.",
                ],
            )
            .into();
        }
        Ok(())
    }
    fn record_ink_source(&mut self) {
        let d = self.work.doc();
        let mut p = self.flow.guide.resolve(d);
        p.layers[2] = Some(d.current().id);
        p.explicit = false;
        p.next = if d.cleanup_index(d.active()).is_some() {
            3
        } else {
            2
        };
        self.flow.guide.store(p);
    }
    fn ink_gap(&mut self, value: u8) -> Result<(), String> {
        let d = self.work.doc();
        if self.ink_lane() != Some(Lane::Flats)
            || value > MAX_FLAT_GAP
            || !d.editable(d.active())
            || d.flat_data(d.active()).is_none_or(|f| f.gap == value)
        {
            return Ok(());
        }
        if self.work.action("flat.gap", &value.to_string())? {
            self.status = self.ink_caption("desk.guide.quick.flat.gap");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn app() -> App {
        let mut a =
            App::init(std::env::temp_dir().join(format!("irism-quick-{}", blank().doc().id())));
        a.work.install(Engine::new(128, 112, 1).unwrap());
        a.work.prefs.assists = true;
        assert!(a.work.e.init_workflow(WorkflowKind::Illustration));
        a.w = 1480;
        a.h = 830;
        command(&mut a, ILLUSTRATION[1]);
        assert!(a.work.e.begin(Brush::default(), Sample::new(10., 32., 1.)));
        a.work.e.push(Sample::new(110., 32., 1.));
        assert!(a.work.e.end());
        a
    }
    fn command(a: &mut App, key: &str) {
        unsafe {
            a.guide_command(null_mut(), key).unwrap();
        }
    }
    fn action(a: &mut App, key: &str) {
        command(a, &format!("{PREFIX}{key}"));
    }
    #[test]
    fn ink_controls_do_not_overlap_at_narrow_width_or_depend_on_language() {
        let mut a = app();
        for lane in [Lane::Prepare, Lane::Clean, Lane::Flats] {
            if lane == Lane::Clean {
                command(&mut a, ILLUSTRATION[2]);
            }
            if lane == Lane::Flats {
                command(&mut a, ILLUSTRATION[3]);
            }
            assert_eq!(a.ink_lane(), Some(lane));
            let before = a.work.doc().encode();
            for lang in [Lang::Zh, Lang::ZhHans, Lang::Ja, Lang::En, Lang::Ko] {
                a.work.prefs.lang = lang;
                for &key in lane.actions() {
                    let (name, tip) = a.guide_tip(Click::Cmd(key)).unwrap();
                    assert!(!name.is_empty() && !tip.is_empty());
                }
                for width in [174, 209, 306, 540, 780, 1312] {
                    let pane = rect(21, 40, width, 65);
                    let cells = a.narrative_elements(pane);
                    assert!(matches!(cells[0].1, Click::Cmd("desk.guide.compose")));
                    assert!(matches!(cells[2].1, Click::Cmd("desk.guide.back")));
                    assert!(cells.iter().any(|(_, c)| matches!(c, Click::Cmd(BRUSH))));
                    assert!(cells.iter().any(|(_, c)| matches!(c, Click::Cmd(MORE))));
                    for (i, (r, c)) in cells.iter().enumerate() {
                        assert!(
                            r.left >= pane.left && r.right <= pane.right && r.bottom <= pane.bottom
                        );
                        assert!(r.right - r.left >= 22 && r.bottom - r.top >= 22);
                        assert!(a.guide_tip(*c).is_some());
                        for (q, _) in &cells[..i] {
                            assert!(
                                q.right <= r.left
                                    || r.right <= q.left
                                    || q.bottom <= r.top
                                    || r.bottom <= q.top
                            );
                        }
                    }
                }
            }
            assert_eq!(before, a.work.doc().encode());
        }
    }
    #[test]
    fn ink_compare_protect_and_continue_preserve_the_original_and_do_not_advance_to_flats() {
        let mut a = app();
        let sketch = a.work.doc().encode();
        command(&mut a, ILLUSTRATION[3]);
        assert_eq!(a.work.doc().encode(), sketch);
        action(&mut a, "cleanup.local");
        assert_eq!(a.work.tool, Tool::Lasso);
        assert_eq!(a.work.doc().encode(), sketch);
        let ink = a.work.doc().layer_rgba(0).unwrap();
        command(&mut a, ILLUSTRATION[2]);
        let fx = a.work.doc().current().id;
        let history = a.work.e.history_position();
        action(&mut a, "cleanup.protect");
        assert_eq!(a.work.e.history_position(), history);
        assert_eq!(a.work.tool, Tool::Lasso);
        assert!(
            a.work
                .e
                .select_rect([8, 20, 80, 52], false, Combine::Replace)
        );
        action(&mut a, "cleanup.protect");
        assert_eq!(a.work.doc().cleanup_influence(0, 32, 32), Some(0));
        action(&mut a, "cleanup.reset");
        assert_eq!(
            a.work.doc().cleanup_influence(0, 32, 32),
            Some(CLEANUP_NEUTRAL)
        );
        action(&mut a, "cleanup.show");
        assert!(a.work.doc().current().hidden);
        let n = a.work.doc().layer_count();
        command(&mut a, ILLUSTRATION[3]);
        assert_eq!(a.work.doc().layer_count(), n);
        action(&mut a, "cleanup.show");
        assert_eq!(a.work.doc().current().id, fx);
        assert!(!a.work.doc().current().hidden);
        action(&mut a, "cleanup.next");
        assert_eq!(a.work.doc().layer_count(), n + 1);
        assert_eq!(a.ink_lane(), Some(Lane::Prepare));
        assert_eq!(a.flow.guide.suggested(a.work.doc()), Some(2));
        assert_eq!(a.work.doc().layer_rgba(0).unwrap(), ink);
        assert!(a.work.e.undo());
        assert_eq!(a.work.doc().current().id, fx);
        assert_eq!(a.ink_lane(), Some(Lane::Clean));
    }
    #[test]
    fn flats_use_clean_lines_preserve_gap_and_leave_ink_untouched() {
        let mut a = app();
        command(&mut a, ILLUSTRATION[2]);
        let fx = a.work.doc().current().id;
        command(&mut a, ILLUSTRATION[3]);
        let row = a.work.doc().active();
        assert_eq!(a.work.doc().flat_source(row), a.work.doc().find(fx));
        let ink = a
            .work
            .doc()
            .layer_rgba(a.work.doc().find(fx).unwrap())
            .unwrap();
        let original = a.work.doc().flat_data(row).unwrap().gap;
        let history = a.work.e.history_position();
        a.ink_gap(13).unwrap();
        a.ink_gap(original).unwrap();
        action(&mut a, "flat.apply");
        assert_eq!(a.work.e.history_position(), history);
        a.ink_gap(6).unwrap();
        assert!(a.ink_caption("desk.guide.quick.flat.gap").contains("6 px"));
        let before = a.work.e.history_position();
        action(&mut a, "flat.draw");
        assert_eq!(a.work.e.target(), Target::Divider);
        action(&mut a, "flat.fill");
        assert_eq!(a.work.e.target(), Target::Pixels);
        assert_eq!(a.work.tool, Tool::Bucket);
        action(&mut a, "flat.guard");
        assert!(a.work.flats.protection && a.work.helpers);
        action(&mut a, "flat.hint");
        assert_eq!(a.work.flats.mode, FlatMode::ColourHint);
        action(&mut a, "flat.paint");
        assert_eq!(a.work.tool, Tool::Ink);
        command(&mut a, ILLUSTRATION[3]);
        assert_eq!(a.work.doc().flat_data(row).unwrap().gap, 6);
        assert_eq!(a.work.e.history_position(), before);
        assert_eq!(
            a.work
                .doc()
                .layer_rgba(a.work.doc().find(fx).unwrap())
                .unwrap(),
            ink
        );
        assert_eq!(a.ink_lane(), Some(Lane::Flats));
        assert_eq!(a.flow.guide.suggested(a.work.doc()), Some(4));
    }
}
