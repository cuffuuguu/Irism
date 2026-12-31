use super::*;

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlatMode {
    #[default]
    Smart,
    Enclose,
    ColourHint,
    ClearHint,
    Regular,
}
#[derive(Default)]
pub struct FlatTools {
    pub mode: FlatMode,
    pub dividers: bool,
    pub protection: bool,
    pub hints: bool,
}

impl Studio {
    pub fn smart_flats(&self) -> bool {
        self.doc().flat_data(self.doc().active).is_some()
            && self.e.target() == Target::Pixels
            && self.flats.mode != FlatMode::Regular
            && !self.e.quick_mask()
    }
    pub(super) fn finish_flats(&mut self, path: &[[f32; 2]], fg: Rgba) -> bool {
        match self.flats.mode {
            FlatMode::Smart => self.e.flat_drag(path, fg),
            FlatMode::Enclose => self.e.flat_enclose(path, fg),
            FlatMode::ColourHint => self.e.add_flat_hint(path, fg),
            FlatMode::ClearHint => self.e.add_flat_hint(path, [0; 4]),
            FlatMode::Regular => false,
        }
    }
    pub fn flat_status(&self) -> Option<&'static str> {
        let p = self.doc();
        p.flat_data(p.active)?;
        let l = self.lang();
        if self.e.target() == Target::Divider {
            return Some(l.text(
                "隱形分界 · 選油漆桶回到鋪色",
                "非表示の境界・塗りつぶしで戻る",
                "Invisible dividers · Fill to return",
            ));
        }
        if p.flat_source(p.active).is_none() {
            return Some(l.text(
                "底色已保留，請重新指定參照線稿",
                "下塗りを保持しました。線画を再指定してください",
                "Flats kept. Choose a new ink reference.",
            ));
        }
        if self.tool != Tool::Bucket || !self.smart_flats() {
            return None;
        }
        Some(match self.flats.mode {
            FlatMode::Smart => l.text(
                "點選或拖過多個區域 · 保留手繪",
                "クリックまたはドラッグで塗る・手描きを保護",
                "Click or drag across regions · hand edits protected",
            ),
            FlatMode::Enclose => l.text(
                "圈住要鋪色的完整區域",
                "塗る領域を丸ごと囲む",
                "Enclose complete regions to fill",
            ),
            FlatMode::ColourHint => l.text(
                "畫提示色，再選「依提示鋪色」",
                "色を指定し「ヒントで塗る」を選択",
                "Mark colours, then choose Fill from hints",
            ),
            FlatMode::ClearHint => l.text(
                "標示透明區，再選「依提示鋪色」",
                "透明部分を指定し「ヒントで塗る」を選択",
                "Mark clear areas, then choose Fill from hints",
            ),
            FlatMode::Regular => return None,
        })
    }
    pub(super) fn flat_menus(&self) -> [Menu; 2] {
        let p = self.doc();
        let l = self.lang();
        let d = p.flat_data(p.active);
        let here = d.is_some();
        let edit = here && p.editable(p.active);
        let source = p.flat_source(p.active);
        let ready = edit && source.is_some();
        let hint = edit && d.is_some_and(|v| !v.hints.is_empty());
        let mut m = Menu::new("flats", l.text("智慧鋪色", "スマート下塗り", "Smart flats"));
        m.add(
            "flat.add",
            l.text(
                "依目前線稿新增底色層",
                "現在の線画を参照して下塗りレイヤーを作成",
                "New flats from current ink",
            ),
        )
        .enabled = matches!(p.current().kind, Kind::Paint | Kind::Cleanup)
            && p.parent_unlocked(p.active)
            && p.below_clip_chain(p.active).is_some();
        m.add(
            "menu.flat_sources",
            l.text("指定參照線稿", "参照する線画を指定", "Choose ink reference"),
        )
        .enabled = p.current().kind == Kind::Paint;
        m.add(
            "flat.source",
            l.text("前往參照線稿", "参照線画へ移動", "Go to ink reference"),
        )
        .enabled = here && source.is_some();
        for (key, label, mode) in [
            (
                "flat.fill",
                l.text(
                    "智慧油漆桶 · 點選或拖動連續填色",
                    "スマート塗りつぶし・クリック／ドラッグ",
                    "Smart fill · click or drag",
                ),
                FlatMode::Smart,
            ),
            (
                "flat.enclose",
                l.text("圈選多塊填色", "囲って塗る", "Enclose and fill regions"),
                FlatMode::Enclose,
            ),
            (
                "flat.regular",
                l.text("一般油漆桶", "通常の塗りつぶし", "Regular fill"),
                FlatMode::Regular,
            ),
        ] {
            let item = m.mark(
                key,
                label,
                self.tool == Tool::Bucket && self.flats.mode == mode && here,
            );
            item.enabled = ready || mode == FlatMode::Regular;
            item.divider = mode == FlatMode::Smart;
        }
        m.add(
            "flat.selection",
            l.text(
                "填滿選區內的完整區域",
                "選択範囲内の閉領域を塗る",
                "Fill enclosed regions in selection",
            ),
        )
        .enabled = ready && self.e.selection().is_some();
        m.field(
            "flat.gap",
            l.text("智慧封口 0–12 px", "隙間閉じ 0–12 px", "Close gaps 0–12 px"),
            d.map_or(3, |v| v.gap),
        )
        .enabled = edit;
        m.field(
            "flat.fringe",
            l.text(
                "白邊修正 · 延伸至線下 0–6 px",
                "白フチ補正・線の下まで拡張 0–6 px",
                "Remove white fringe · extend under ink 0–6 px",
            ),
            d.map_or(2, |v| v.fringe),
        )
        .enabled = edit;

        let item = m.mark(
            "flat.draw",
            l.text("隱形分界筆", "非表示の境界を描く", "Draw invisible divider"),
            self.e.target() == Target::Divider && self.tool == Tool::Ink,
        );
        item.enabled = edit;
        item.divider = true;
        m.mark(
            "flat.erase",
            l.text("分界橡皮擦", "境界消しゴム", "Erase divider"),
            self.e.target() == Target::Divider && self.tool == Tool::Erase,
        )
        .enabled = edit;
        m.mark(
            "flat.show",
            l.text("顯示隱形分界", "境界を表示", "Show invisible dividers"),
            self.flats.dividers && self.helpers,
        )
        .enabled = here;
        m.add(
            "flat.clear",
            if self.e.selection().is_some() {
                l.text(
                    "清除選區內分界",
                    "選択内の境界を消去",
                    "Clear selected dividers",
                )
            } else {
                l.text(
                    "清除本層分界",
                    "このレイヤーの境界を消去",
                    "Clear layer dividers",
                )
            },
        )
        .enabled = edit && !p.layers[p.active].divider.is_empty();

        let item = m.mark(
            "flat.hint",
            l.text(
                "提示筆 · 目前顏色",
                "色ヒント・描画色",
                "Hint pen · foreground colour",
            ),
            self.tool == Tool::Bucket && self.flats.mode == FlatMode::ColourHint,
        );
        item.enabled = edit;
        item.divider = true;
        m.mark(
            "flat.transparent",
            l.text(
                "提示筆 · 透明區",
                "色ヒント・透明部分",
                "Hint pen · transparent",
            ),
            self.tool == Tool::Bucket && self.flats.mode == FlatMode::ClearHint,
        )
        .enabled = edit;
        m.add(
            "flat.apply",
            l.text("依提示鋪色", "ヒントで塗る", "Fill from hints"),
        )
        .enabled = ready && hint;
        m.mark(
            "flat.hints",
            l.text("顯示提示筆跡", "ヒントを表示", "Show hints"),
            self.flats.hints && self.helpers,
        )
        .enabled = here;
        m.add(
            "flat.last_hint",
            l.text("移除最後一筆提示", "最後のヒントを削除", "Remove last hint"),
        )
        .enabled = hint;
        m.add(
            "flat.clear_hints",
            l.text("清除所有提示", "ヒントをすべて削除", "Clear all hints"),
        )
        .enabled = hint;

        let item = m.add(
            "flat.paint",
            l.text(
                "手繪補色與擦除",
                "手描きで加筆・消去",
                "Paint or erase by hand",
            ),
        );
        item.enabled = edit;
        item.divider = true;
        m.mark(
            "flat.guard",
            l.text(
                "標示手繪與擦除保護區",
                "手描きと消去の保護範囲を表示",
                "Show protected paint and erasures",
            ),
            self.flats.protection && self.helpers,
        )
        .enabled = here;
        m.add(
            "flat.release",
            if self.e.selection().is_some() {
                l.text(
                    "解除選區內的手繪保護",
                    "選択範囲内の保護を解除",
                    "Release protection in selection",
                )
            } else {
                l.text(
                    "解除整層手繪保護",
                    "レイヤー全体の保護を解除",
                    "Release protection on this layer",
                )
            },
        )
        .enabled = edit && !p.layers[p.active].guard.is_empty();
        m.add(
            "flat.detach",
            l.text(
                "保留底色並移除鋪色輔助",
                "下塗りを残し補助情報を削除",
                "Keep paint and remove fill aids",
            ),
        )
        .enabled = edit;
        let mut sources = Menu::new(
            "flat_sources",
            l.text("參照線稿", "参照線画", "Ink reference"),
        );
        for (i, v) in p.layers.iter().enumerate().rev() {
            if i != p.active && matches!(v.kind, Kind::Paint | Kind::Cleanup) {
                sources
                    .mark(&format!("flat.use.{}", v.id), &v.name, source == Some(i))
                    .enabled = source != Some(i);
            }
        }
        [m, sources]
    }

    pub(super) fn flat_action(&mut self, id: &str, arg: &str) -> Result<bool, String> {
        let l = self.lang();
        let bad = || {
            l.text(
                "請確認數值範圍。",
                "数値の範囲を確認してください。",
                "Check the value and range.",
            )
            .to_owned()
        };
        let ok = match id {
            "flat.add" => {
                let done = self.e.add_flats(l.text("底色", "下塗り", "Flats"));
                if done {
                    self.flats = FlatTools::default();
                    self.choose(Tool::Bucket)
                }
                done
            }
            key if key.starts_with("flat.use.") => {
                let ok = self
                    .e
                    .set_flat_source(key["flat.use.".len()..].parse().map_err(|_| bad())?);
                if ok {
                    self.e.set_target(Target::Pixels);
                    self.choose(Tool::Bucket)
                }
                ok
            }
            "flat.source" => {
                let Some(i) = self.doc().flat_source(self.doc().active) else {
                    return Ok(false);
                };
                if !self.choose_layer(i) {
                    return Ok(false);
                }
                self.choose(Tool::Ink);
                true
            }
            "flat.fill" | "flat.enclose" | "flat.hint" | "flat.transparent" | "flat.regular" => {
                if !self.e.set_target(Target::Pixels) {
                    return Ok(false);
                }
                self.choose(Tool::Bucket);
                if id == "flat.regular" {
                    self.prefs.bucket_mode = BucketMode::Other;
                }
                self.flats.mode = match id {
                    "flat.enclose" => FlatMode::Enclose,
                    "flat.hint" => FlatMode::ColourHint,
                    "flat.transparent" => FlatMode::ClearHint,
                    "flat.regular" => FlatMode::Regular,
                    _ => FlatMode::Smart,
                };
                if matches!(self.flats.mode, FlatMode::ColourHint | FlatMode::ClearHint) {
                    self.helpers = true;
                    self.flats.hints = true
                }
                true
            }
            "flat.draw" | "flat.erase" => {
                if !self.e.set_target(Target::Divider) {
                    return Ok(false);
                }
                self.choose(if id == "flat.draw" {
                    Tool::Ink
                } else {
                    Tool::Erase
                });
                self.helpers = true;
                self.flats.dividers = true;
                true
            }
            "flat.paint" => {
                if !self.e.set_target(Target::Pixels) {
                    return Ok(false);
                }
                self.choose(Tool::Ink);
                true
            }
            "flat.show" | "flat.guard" | "flat.hints" => {
                let value = match id {
                    "flat.show" => &mut self.flats.dividers,
                    "flat.guard" => &mut self.flats.protection,
                    _ => &mut self.flats.hints,
                };
                *value = !(*value && self.helpers);
                self.helpers = true;
                true
            }
            "flat.gap" | "flat.fringe" => {
                let Some(data) = self.doc().flat_data(self.doc().active) else {
                    return Ok(false);
                };
                let n = arg.parse::<u8>().map_err(|_| bad())?;
                let pair = if id == "flat.gap" {
                    (n, data.fringe)
                } else {
                    (data.gap, n)
                };
                if pair.0 > MAX_FLAT_GAP || pair.1 > MAX_FLAT_FRINGE {
                    return Err(bad());
                }
                self.e.flat_settings(pair.0, pair.1)
            }
            "flat.apply" | "flat.selection" => {
                if !self.e.set_target(Target::Pixels) {
                    return Ok(false);
                }
                let ok = if id == "flat.apply" {
                    self.e.apply_flat_hints()
                } else {
                    self.e.flat_enclose_selection(self.fg())
                };
                if ok {
                    self.flats.hints = false;
                    self.choose(Tool::Bucket)
                }
                ok
            }
            "flat.last_hint" | "flat.clear_hints" => {
                self.e.clear_flat_hints(id == "flat.last_hint")
            }
            "flat.clear" => self.e.clear_dividers(),
            "flat.release" => self.e.release_flat_protection(),
            "flat.detach" => self.e.detach_flats(),
            _ => false,
        };
        Ok(ok)
    }
    pub(super) fn flat_overlay(&self) -> Option<(u32, bool, bool)> {
        let d = self.doc();
        (self.helpers
            && !self.e.quick_mask()
            && (self.flats.dividers || self.flats.protection)
            && self.preview == Preview::Normal
            && d.flat_data(d.active).is_some()
            && d.visible(d.active))
        .then_some((d.current().id, self.flats.dividers, self.flats.protection))
    }
    pub(super) fn tint_flats(
        layer: &Layer,
        k: u32,
        tile: &mut [u8],
        dividers: bool,
        protection: bool,
    ) {
        for (on, plane, color, alpha) in [
            (protection, &layer.guard, [255, 165, 36], 150),
            (dividers, &layer.divider, [247, 24, 158], 225),
        ] {
            if !on {
                continue;
            }
            let Some(guide) = plane.get(&k) else { continue };
            for (p, &a) in tile.as_chunks_mut::<4>().0.iter_mut().zip(guide.iter()) {
                if a == 0 {
                    continue;
                }
                for j in 0..3 {
                    p[j] = mix(p[j], color[j], mul(a, alpha))
                }
            }
        }
    }
}
