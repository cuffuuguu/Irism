use super::*;

impl Studio {
    pub(super) fn target_command(&mut self, key: &str) -> bool {
        use ClosedTarget::*;
        let current = self.prefs.sampling.closed_target;
        let target = match key {
            "bucket.target_clear" => Transparent,
            "bucket.target_white" => White,
            "bucket.target_both" => TransparentOrWhite,
            "bucket.target_color" => Color(self.brush.rgb),
            "bucket.target" => match current {
                Transparent => White,
                White => TransparentOrWhite,
                TransparentOrWhite => Color(self.brush.rgb),
                Color(_) => Transparent,
            },
            _ => return false,
        };
        self.prefs.sampling.closed_target = target;
        self.status = self.closed_target_hint();
        true
    }
    pub(super) fn closed_target_hint(&self) -> String {
        let target = self.prefs.sampling.closed_target;
        let l = self.lang();
        let action = if self.bucket_mode() == BucketMode::Enclose {
            sample_tools::tr(
                l,
                [
                    "完整圈住封閉區域",
                    "完整圈住闭合区域",
                    "閉じた領域全体を囲みます",
                    "Enclose whole cells",
                    "닫힌 영역 전체를 둘러싸세요",
                ],
            )
        } else {
            sample_tools::tr(
                l,
                [
                    "刷過並完整覆蓋小孔",
                    "刷过并完整覆盖小孔",
                    "塗り残し全体をなぞります",
                    "Brush over each whole gap",
                    "빈틈 전체를 덮어 주세요",
                ],
            )
        };
        let caption = match target {
            ClosedTarget::Transparent => sample_tools::tr(
                l,
                [
                    "保留白色亮部",
                    "保留白色高光",
                    "白いハイライトを保護",
                    "Keep white highlights",
                    "흰색 하이라이트 보호",
                ],
            )
            .to_owned(),
            ClosedTarget::Color(rgb) => hex_color(rgb),
            _ => sample_tools::tr(
                l,
                [
                    "會改變白色亮部",
                    "会改变白色高光",
                    "白いハイライトも対象",
                    "Includes white highlights",
                    "흰색 하이라이트 포함",
                ],
            )
            .to_owned(),
        };
        format!("{} · {} · {caption}", action, target.title(l))
    }
    pub(in crate::studio) fn target_menu(&self, menu: &mut Menu) {
        use ClosedTarget::*;
        let t = self.prefs.sampling.closed_target;
        let l = self.lang();
        let item = menu.mark(
            "bucket.target_clear",
            sample_tools::tr(
                l,
                [
                    "僅透明（保護白色）",
                    "仅透明（保护白色）",
                    "透明部分のみ（白を保護）",
                    "Transparent only (protect white)",
                    "투명 부분만 (흰색 보호)",
                ],
            ),
            t == Transparent,
        );
        item.divider = true;
        menu.mark(
            "bucket.target_white",
            sample_tools::tr(
                l,
                [
                    "僅白色區域",
                    "仅白色区域",
                    "白い部分のみ",
                    "White only",
                    "흰색만",
                ],
            ),
            t == White,
        );
        menu.mark(
            "bucket.target_both",
            sample_tools::tr(
                l,
                [
                    "透明與白色區域",
                    "透明和白色区域",
                    "透明部分と白い部分",
                    "Transparent and white",
                    "투명 및 흰색",
                ],
            ),
            t == TransparentOrWhite,
        );
        let label = sample_tools::tr(
            l,
            [
                "指定目前前景色為目標",
                "指定当前前景色为目标",
                "描画色を対象色に指定",
                "Target current foreground",
                "현재 그리기색을 대상으로 지정",
            ],
        );
        menu.mark(
            "bucket.target_color",
            &format!("{}  {}", label, hex_color(self.brush.rgb)),
            matches!(t, Color(_)),
        );
    }
}
