use super::*;

impl App {
    pub(super) fn flat_quick_tip(&self, cmd: &str) -> Option<(&'static str, &'static str)> {
        let l = self.work.lang();
        let tip = |name: Words, how: Words| (five(l, name), five(l, how));
        Some(match cmd {
            "flat.local" => tip(
                [
                    "局部改色",
                    "局部改色",
                    "部分塗り",
                    "Local fill",
                    "부분 채우기",
                ],
                [
                    "先用套索圈選，再按局部改色，點選要換色的區域。",
                    "先用套索圈选，再按局部改色，点击要换色的区域。",
                    "投げなわで囲み、部分塗りを押してから塗る場所をクリック。",
                    "Lasso an area, choose Local fill again, then click a region.",
                    "올가미로 선택한 뒤 부분 채우기를 다시 누르고 영역을 클릭하세요.",
                ],
            ),
            "flat.fringe" => tip(
                [
                    "白邊修正",
                    "白边修正",
                    "白フチ補正",
                    "Underpaint",
                    "흰 테두리 보정",
                ],
                [
                    "下次鋪色時，底色往線下延伸 0–6 px。",
                    "下次铺色时，底色往线下延伸 0–6 px。",
                    "次の塗りで線の下へ0〜6 px広げます。",
                    "Extend future fills 0–6 px beneath the line.",
                    "다음 채우기에서 선 아래로 0–6 px 확장합니다.",
                ],
            ),
            "flat.selection" => tip(
                [
                    "填滿選區內完整色塊",
                    "填满选区内完整色块",
                    "選択内の閉領域を塗る",
                    "Fill whole enclosed regions",
                    "선택 안의 닫힌 영역 채우기",
                ],
                [
                    "只鋪滿整個落在選區內的封閉區域。",
                    "只铺满整个落在选区内的封闭区域。",
                    "選択範囲に収まる閉領域だけを塗ります。",
                    "Fill only regions completely inside the selection.",
                    "선택 범위 안에 완전히 들어간 닫힌 영역만 채웁니다.",
                ],
            ),
            "flat.release" => tip(
                [
                    "解除選區內手繪保護",
                    "解除选区内手绘保护",
                    "選択内の手描き保護を解除",
                    "Unprotect selected paint",
                    "선택 영역의 손그림 보호 해제",
                ],
                [
                    "只解除選區內的手繪保護，保留現有顏色。",
                    "只解除选区内的手绘保护，保留现有颜色。",
                    "選択範囲内の手描き保護だけを解除し、色は残します。",
                    "Release protection inside the selection without changing its colours.",
                    "현재 색상을 유지한 채 선택 영역 안의 보호만 해제합니다.",
                ],
            ),
            "flat.clear" => tip(
                [
                    "清除選區內分界",
                    "清除选区内分界",
                    "選択内の境界を消す",
                    "Clear selected dividers",
                    "선택 영역의 경계 지우기",
                ],
                [
                    "只清除選區內的隱形分界，不變更線稿和現有底色。",
                    "只清除选区内的隐形分界，不更改线稿和现有底色。",
                    "選択内の境界だけを消し、線画と下塗りは残します。",
                    "Clear only the selected dividers. Keep the ink and paint.",
                    "선화와 밑색은 유지하고 선택한 경계만 지웁니다.",
                ],
            ),
            _ => return None,
        })
    }

    pub(super) fn set_quick_fringe(&mut self, value: u8) -> Result<(), String> {
        let d = self.work.doc();
        if self.ink_lane() == Some(Lane::Flats)
            && value <= MAX_FLAT_FRINGE
            && d.editable(d.active())
            && d.flat_data(d.active()).is_some_and(|v| v.fringe != value)
            && self.work.action("flat.fringe", &value.to_string())?
        {
            self.status = self.ink_caption("desk.guide.quick.flat.fringe");
        }
        Ok(())
    }

    pub(super) unsafe fn flat_quick_action(&mut self, h: HWND, cmd: &str) -> Result<(), String> {
        let l = self.work.lang();
        if self.work.e.quick_mask() || self.work.busy() {
            self.status = five(l, UNAVAILABLE).into();
            return Ok(());
        }
        let (label, tip) = self.flat_quick_tip(cmd).unwrap();
        if cmd == "flat.fringe" {
            if h.is_null() {
                return Ok(());
            }
            let d = self.work.doc();
            let Some(current) = d.flat_data(d.active()) else {
                return Ok(());
            };
            let mut menu = Menu::new("ink_fringe", label);
            for value in 0..=MAX_FLAT_FRINGE {
                menu.mark(
                    &value.to_string(),
                    &format!("{value} px"),
                    current.fringe == value,
                );
            }
            if let Some(choice) = dialogs::popup(h, &menu, None)
                && let Ok(value) = choice.key.parse::<u8>()
            {
                self.set_quick_fringe(value)?;
            }
            return Ok(());
        }
        // Never forward an unselected clear or release to the whole-layer
        // commands. A local operation starts by making a selection.
        if self.work.e.selection().is_none() {
            self.work.choose(Tool::Lasso);
            self.status = format!("{label} · {}", five(l, SELECT));
            return Ok(());
        }
        let result = match cmd {
            "flat.local" => self.work.action("flat.fill", "")?,
            "flat.selection" | "flat.clear" | "flat.release" => self.work.action(cmd, "")?,
            _ => false,
        };
        if !result {
            self.status = five(
                l,
                [
                    "選區內沒有可變更的內容。",
                    "选区内没有可更改的内容。",
                    "選択範囲内に変更できる内容がありません。",
                    "Nothing to change inside the selection.",
                    "선택 영역 안에 변경할 항목이 없습니다.",
                ],
            )
            .into();
            return Ok(());
        }
        if matches!(cmd, "flat.local" | "flat.selection") {
            self.transparent = false;
        }
        self.status = if cmd == "flat.local" {
            five(
                l,
                [
                    "點選區內換色，選區外和手繪保護區保持不變。",
                    "点击选区内换色，选区外和手绘保护区保持不变。",
                    "選択範囲内をクリックして塗ります。手描き部分は保護されます。",
                    "Click inside the selection to recolour. Protected paint stays unchanged.",
                    "선택 안을 눌러 색을 바꿉니다. 보호된 부분은 그대로 유지됩니다.",
                ],
            )
        } else {
            tip
        }
        .into();
        Ok(())
    }
}
