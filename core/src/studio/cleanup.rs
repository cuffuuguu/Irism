use super::*;

/// Vector-only transient state captured at pen-down. Use the very same
/// camera-linked ruler, axis lock and lens subdivision as raster inking.
pub struct VectorGuide {
    perspective: Option<view::PerspectiveStroke>,
    copies: Vec<SymmetryTransform>,
    stabilizer: f32,
    start: Sample,
    last: Sample,
    tip: Sample,
}

impl VectorGuide {
    /// Both native stroke paths are stabilized downstream. Only constrain
    /// sample positions here, including the intermediate points on fish-eye arcs.
    #[cfg(feature = "experimental-workspace")]
    pub(crate) fn native(ruler: PerspectiveRuler, size: [f32; 2], start: Sample) -> Self {
        Self {
            perspective: ruler.stroke(size, start, true),
            copies: Vec::new(),
            stabilizer: 0.,
            start,
            last: start,
            tip: start,
        }
    }

    pub fn copies(&self) -> &[SymmetryTransform] {
        &self.copies
    }

    pub fn stabilizing(&self) -> bool {
        self.stabilizer > 0.
    }

    pub fn advance(&mut self, mut p: Sample, line: bool, arc: impl FnMut(Sample)) -> Sample {
        if let Some(curve) = &mut self.perspective {
            curve.project(&mut p);
        }
        self.tip = p;
        if !line && self.stabilizer > 0. {
            // Match the spatial response of an ordinary brush. Only smooth
            // position, never pressure. Reproject to keep fisheye arcs exact.
            let dx = p.x - self.last.x;
            let dy = p.y - self.last.y;
            let f = 1. - self.stabilizer * 0.91 / (1. + dx.hypot(dy) / 95.);
            p.x = self.last.x + f * dx;
            p.y = self.last.y + f * dy;
            if let Some(curve) = &mut self.perspective {
                curve.project(&mut p);
            }
        }
        if let Some(curve) = &self.perspective {
            curve.path(if line { self.start } else { self.last }, p, arc);
        }
        self.last = p;
        p
    }

    pub fn finish(&self, arc: impl FnMut(Sample)) -> Sample {
        if let Some(curve) = &self.perspective {
            curve.path(self.last, self.tip, arc);
        }
        self.tip
    }
}

impl Studio {
    pub fn vector_guide(&self, start: Sample, rulers: bool, stabilize: bool) -> VectorGuide {
        let size = [self.doc().width() as f32, self.doc().height() as f32];
        VectorGuide {
            perspective: self.effective_ruler().stroke(
                size,
                start,
                rulers && self.view.snap_enabled,
            ),
            copies: if rulers {
                self.view.symmetry.copies(size).collect()
            } else {
                Vec::new()
            },
            stabilizer: if stabilize {
                self.dynamics.stabilizer.clamp(0., 1.)
            } else {
                0.
            },
            start,
            last: start,
            tip: start,
        }
    }

    pub(super) fn cleanup_menu(&self) -> Menu {
        let mut m = self.cleanup_commands();
        let legacy = self.doc().cleanup_index(self.doc().active).is_some();
        m.items.retain(|item| match item.key.as_str() {
            "cleanup.local" | "cleanup.full" | "cleanup.next" => false,
            "cleanup.strength" | "cleanup.show" | "cleanup.source" | "cleanup.protect"
            | "cleanup.reset" => legacy,
            _ => true,
        });
        m
    }

    fn cleanup_commands(&self) -> Menu {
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
            l.text("修線與清稿", "線修正と清書", "Line repair and cleanup"),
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
                    "交点まで消去",
                    "Trim at intersections · click segment",
                ),
                LineRepair::Trim,
            ),
            (
                "cleanup.push",
                l.text(
                    "推拉　拖曳線條",
                    "線をつまんで移動",
                    "Push or pull · drag a stroke",
                ),
                LineRepair::Push,
            ),
            (
                "cleanup.thicken",
                l.text("加粗筆刷", "線幅修正（太く）", "Thicken brush"),
                LineRepair::Thicken,
            ),
            (
                "cleanup.thin",
                l.text("減細筆刷", "線幅修正（細く）", "Thin brush"),
                LineRepair::Thin,
            ),
        ] {
            m.mark(key, title, self.line_repair() == Some(tool)).enabled = manual;
        }
        let title = match l {
            Lang::Ko => "스마트 선 정리",
            Lang::ZhHans => "智能清稿",
            _ => l.text("智慧清稿", "スマート線画補正", "Smart cleanup"),
        };
        let smart = m.mark(
            "cleanup.smart",
            title,
            self.cleanup_brush_strength().is_some(),
        );
        smart.divider = true;
        smart.enabled = self.prefs.assists && self.e.can_cleanup_brush();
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
                    "選択範囲内の清書の強さを調整…",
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
                "清書結果を新規ラスターレイヤーに複製",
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
        m.add(
            "cleanup.protect",
            l.text(
                "保護選區，顯示原稿",
                "選択範囲内は元の線を残す",
                "Protect selection · show original",
            ),
        )
        .enabled = edit && selected;
        m.add(
            "cleanup.reset",
            l.text(
                "選區跟隨圖層強度",
                "選択範囲内の強さをレイヤー設定に戻す",
                "Reset selection to layer strength",
            ),
        )
        .enabled = edit && selected;
        m.add(
            "cleanup.uncertain",
            l.text(
                "選取保留的近鄰線條",
                "清書で残した隣接線を選択",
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
                "不要な線をクリックして交点まで消去。Esc で終了。",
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
            .cleanup_commands()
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
            "cleanup.smart" => self.start_cleanup_brush(65),
            "cleanup.source" => {
                let Some(i) = fx else { return Ok(false) };
                self.choose(Tool::Ink);
                self.choose_layer(i - 1)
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
