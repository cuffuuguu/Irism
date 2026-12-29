use super::*;

impl Studio {
    pub(super) fn cleanup_menu(&self) -> Menu {
        let l = self.lang();
        let d = self.doc();
        let source = d.cleanup_index(d.active).map_or(d.active, |i| i - 1);
        let fx = d.cleanup_index(d.active);
        let edit = fx.is_some_and(|i| d.editable(i) && d.visible(i - 1));
        let selected = self.e.selection().is_some();
        let manual =
            d.current().kind == Kind::Paint && d.editable(d.active) && !d.current().alpha_lock;
        let create = self.prefs.assists
            && fx.is_none()
            && d.current().kind == Kind::Paint
            && !d.layers[source].extra.selection_layer
            && d.layer_count() < MAX_LAYERS
            && d.parent_unlocked(source)
            && d.visible(source);
        let mut m = Menu::new(
            "cleanup",
            l.text("修線與清稿", "線の修正と清書", "Line repair and cleanup"),
        );
        m.add(
            "brush.stabilize",
            l.text("防手震…", "手ブレ補正…", "Stabilizer…"),
        );
        for (key, title, tool) in [
            (
                "cleanup.trim",
                l.text(
                    "交線修剪　點選多餘線段",
                    "交点まで消去　不要な線分をクリック",
                    "Trim at intersections · click segment",
                ),
                LineRepair::Trim,
            ),
            (
                "cleanup.push",
                l.text(
                    "推拉　拖曳線條",
                    "線を移動　ドラッグで調整",
                    "Push or pull · drag a stroke",
                ),
                LineRepair::Push,
            ),
            (
                "cleanup.thicken",
                l.text("加粗筆刷", "線幅を太くするブラシ", "Thicken brush"),
                LineRepair::Thicken,
            ),
            (
                "cleanup.thin",
                l.text("減細筆刷", "線幅を細くするブラシ", "Thin brush"),
                LineRepair::Thin,
            ),
        ] {
            m.mark(key, title, self.line_repair() == Some(tool)).enabled = manual;
        }
        let local = m.add(
            "cleanup.local",
            l.text(
                "預覽選區清稿…",
                "選択範囲の清書をプレビュー…",
                "Preview cleanup in selection…",
            ),
        );
        local.divider = true;
        local.enabled = (create || edit) && selected;
        if fx.is_some() {
            local.title = l
                .text(
                    "預覽選區加強或還原…",
                    "選択範囲の強弱をプレビュー…",
                    "Preview regional strength…",
                )
                .into();
        }
        m.add(
            "cleanup.full",
            l.text(
                "預覽整層清稿…",
                "レイヤー全体の清書をプレビュー…",
                "Preview whole-layer cleanup…",
            ),
        )
        .enabled = create;
        m.add(
            "cleanup.strength",
            l.text(
                "調整清稿強度…",
                "清書の強さを調整…",
                "Adjust cleanup strength…",
            ),
        )
        .enabled = edit;
        m.mark(
            "cleanup.show",
            l.text("顯示清稿效果", "清書を表示", "Show cleanup"),
            fx.is_some_and(|i| !d.layers[i].hidden),
        )
        .enabled = fx.is_some();
        m.add(
            "cleanup.next",
            l.text(
                "複製清稿結果為新點陣圖層，保留上一輪",
                "清書を新しいラスターレイヤーに複製して前の工程を保持",
                "Copy cleanup to a new raster and keep the previous pass",
            ),
        )
        .enabled = edit && d.editable(source) && d.layer_count() < MAX_LAYERS;
        let item = m.add(
            "cleanup.source",
            l.text("回原稿繪製", "元のレイヤーに描画", "Draw on source"),
        );
        item.divider = true;
        item.enabled = fx.is_some() && d.editable(source);
        m.mark(
            "cleanup.paint",
            l.text("加強筆刷", "効果を強めるブラシ", "Strengthen brush"),
            self.e.target() == Target::Influence && self.tool == Tool::Ink,
        )
        .enabled = edit;
        m.mark(
            "cleanup.erase",
            l.text(
                "還原原稿筆刷",
                "元の線に戻すブラシ",
                "Restore original brush",
            ),
            self.e.target() == Target::Influence && self.tool == Tool::Erase,
        )
        .enabled = edit;
        m.add(
            "cleanup.protect",
            l.text(
                "保護選區，顯示原稿",
                "選択範囲を保護して原画を表示",
                "Protect selection · show original",
            ),
        )
        .enabled = edit && selected;
        m.add(
            "cleanup.reset",
            l.text(
                "選區跟隨圖層強度",
                "選択範囲をレイヤーの強さに戻す",
                "Reset selection to layer strength",
            ),
        )
        .enabled = edit && selected;
        m.add(
            "cleanup.uncertain",
            l.text(
                "選取保留的近鄰線條",
                "保持した近接線を選択",
                "Select preserved neighbouring lines",
            ),
        )
        .enabled = self.prefs.assists && d.layers[source].kind == Kind::Paint;
        if self.e.quick_mask() {
            for item in &mut m.items {
                if item.key.starts_with("cleanup.") {
                    item.enabled = false;
                }
            }
        }
        m
    }
    pub fn line_repair(&self) -> Option<LineRepair> {
        self.repair.filter(|_| {
            !self.e.quick_mask()
                && self.e.target() == Target::Pixels
                && self.imported.is_none()
                && self.doc().current().kind == Kind::Paint
                && self.tool == Tool::Ink
        })
    }
    pub fn repair_hint(&self) -> Option<&'static str> {
        let l = self.lang();
        Some(match self.line_repair()? {
            LineRepair::Trim => l.text(
                "點選要刪除的線段，保留交點。Esc 結束。",
                "消す線分をクリック。交点を保持。Esc で終了。",
                "Click a segment to trim. Crossings stay intact. Esc to exit.",
            ),
            LineRepair::Push => l.text(
                "拖曳推拉線條。Esc 結束。",
                "ドラッグして線を移動。Esc で終了。",
                "Drag to push or pull a stroke. Esc to exit.",
            ),
            LineRepair::Thicken => l.text(
                "沿線刷過加粗。Esc 結束。",
                "なぞって線を太くします。Esc で終了。",
                "Brush along a stroke to thicken it. Esc to exit.",
            ),
            LineRepair::Thin => l.text(
                "沿線刷過減細。Esc 結束。",
                "なぞって線を細くします。Esc で終了。",
                "Brush along a stroke to thin it. Esc to exit.",
            ),
        })
    }
    pub(super) fn cleanup_action(&mut self, id: &str, arg: &str) -> Result<bool, String> {
        let l = self.lang();
        let Some(item) = self
            .cleanup_menu()
            .items
            .into_iter()
            .find(|i| i.key == id && i.enabled)
        else {
            return Ok(false);
        };
        self.status.clear();
        let fx = self.doc().cleanup_index(self.doc().active);
        let ok = match id {
            "cleanup.trim" | "cleanup.push" | "cleanup.thicken" | "cleanup.thin" => {
                let repair = match id {
                    "cleanup.trim" => LineRepair::Trim,
                    "cleanup.push" => LineRepair::Push,
                    "cleanup.thicken" => LineRepair::Thicken,
                    _ => LineRepair::Thin,
                };
                let toggle = self.repair == Some(repair);
                self.choose(Tool::Ink);
                self.repair = (!toggle).then_some(repair);
                self.e.set_target(Target::Pixels)
            }
            "cleanup.full" | "cleanup.local" | "cleanup.strength" => {
                let [value] = numbers::<1>(arg)
                    .filter(|v| (0.0..=100.).contains(&v[0]))
                    .ok_or_else(|| {
                        l.text(
                            "請輸入 0 至 100 的強度。",
                            "強さは 0〜100 で指定してください。",
                            "Enter a strength from 0 to 100.",
                        )
                        .to_owned()
                    })?;
                let strength = cleanup_percent(value, id == "cleanup.local" && fx.is_some());
                if id == "cleanup.strength" {
                    self.e.set_cleanup_strength(strength)
                } else if id == "cleanup.local" && fx.is_some() {
                    self.e.set_cleanup_influence(strength)
                } else {
                    let name = l.text("清稿", "清書", "Cleanup");
                    let ok = self.e.add_cleanup(name, id == "cleanup.local", strength);
                    if ok {
                        self.choose(Tool::Ink);
                    }
                    ok
                }
            }
            "cleanup.uncertain" => self.e.select_uncertain_lines(),
            "cleanup.protect" => self.e.set_cleanup_influence(0),
            "cleanup.reset" => self.e.set_cleanup_influence(CLEANUP_NEUTRAL),
            "cleanup.show" => self.e.toggle_cleanup(),
            "cleanup.next" => {
                let ok =
                    self.e
                        .next_cleanup_pass(l.text("清稿副本", "清書のコピー", "Cleanup copy"));
                if ok {
                    self.choose(Tool::Ink);
                }
                ok
            }
            "cleanup.source" | "cleanup.paint" | "cleanup.erase" => {
                let Some(i) = fx else { return Ok(false) };
                self.choose(if id == "cleanup.erase" {
                    Tool::Erase
                } else {
                    Tool::Ink
                });
                self.choose_layer(if id == "cleanup.source" { i - 1 } else { i })
            }
            _ => false,
        };
        if let Some(hint) = self.repair_hint() {
            self.status = hint.into();
        } else if !ok {
            self.status = l
                .text(
                    "沒有變更。請檢查圖層或選區。",
                    "変更なし。レイヤーまたは選択範囲を確認してください。",
                    "No change. Check the layer or selection.",
                )
                .into();
        } else {
            self.status = item.title;
        }
        Ok(ok)
    }
}
