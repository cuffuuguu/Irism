use super::*;

impl Studio {
    pub(crate) fn glaze_actions(&self, m: &mut Menu) {
        let l = self.lang();
        let p = self.doc();
        let a = p.active;
        let linked = p.layers[a].extra.has_pigment;
        m.add(
            "glaze.add",
            l.text(
                "新增藏色圖層（目前圖層為明度來源）",
                "明度連動レイヤーを作成（選択中のレイヤーを参照）",
                "New glaze from selected layer",
            ),
        )
        .enabled = p.layer_count() < MAX_LAYERS && p.parent_unlocked(a) && p.source_id(a).is_some();
        if linked {
            let title = if let Some(i) = p.glaze_source(a) {
                format!(
                    "{}  ·  {}…",
                    l.text("變更明度來源", "明度の参照先を変更", "Change value source"),
                    p.layers[i].name
                )
            } else {
                l.text(
                    "⚠ 重新指定明度來源…",
                    "⚠ 明度の参照先を再指定…",
                    "⚠ Reconnect value source…",
                )
                .into()
            };
            m.add("menu.glaze", &title).enabled = p.unlocked(a);
            let tune = p.glaze_tuning(a).unwrap_or_default();
            let editable = p.unlocked(a) && !p.glaze_missing(a);
            m.field(
                "glaze.tune",
                GlazeTuning::title(l),
                format!("{} {} {}", tune.hue, tune.saturation, tune.warmth),
            )
            .enabled = editable;
            m.add(
                "glaze.reset",
                l.text(
                    "重設藏色調整",
                    "明度連動の色をリセット",
                    "Reset glaze colour",
                ),
            )
            .enabled = editable && tune != GlazeTuning::default();
            m.add(
                "glaze.bake",
                l.text(
                    "保留藏色外觀並轉為點陣圖層",
                    "表示を維持してラスタライズ",
                    "Rasterize glaze at current appearance",
                ),
            )
            .enabled = p.unlocked(a);
        }
    }

    /// Resolve indices only when opening the popup. Names can collide,
    /// so both command payloads and visible suffixes carry stable IDs.
    pub fn glaze_menu(&self) -> Menu {
        let l = self.lang();
        let mut m = Menu::new("glaze", l.text("明度來源", "明度の参照先", "Value source"));
        let p = self.doc();
        if !p.layers[p.active].extra.has_pigment {
            return m;
        }
        if p.glaze_missing(p.active) {
            m.add("glaze.hint", self.glaze_warning()).enabled = false;
        }
        // Any consumer of this layer is an invalid direct/indirect source.
        // Determine them once, even in a 512-layer project.
        let (users, _) = dependencies(p);
        let mut blocked = vec![false; p.layer_count()];
        let mut queue = vec![p.active];
        while let Some(i) = queue.pop() {
            if !blocked[i] {
                blocked[i] = true;
                queue.extend(users[i].iter().copied());
            }
        }
        let unlocked = p.unlocked(p.active);
        for i in (0..p.layer_count()).rev() {
            let layer = &p.layers[i];
            if p.source_id(i) != Some(layer.id) || i == p.active {
                continue;
            }
            let label = format!(
                "{}{}  ·  #{}",
                "  ".repeat(p.depth(i)),
                layer.name,
                layer.id
            );
            m.mark(
                &format!("glaze.source.{}", layer.id),
                &label,
                p.current().source == Some(layer.id),
            )
            .enabled = unlocked && !blocked[i];
        }
        m
    }

    pub fn glaze_warning(&self) -> &'static str {
        self.lang().text(
            "藏色已保留最後外觀，請到「圖層」重新指定明度來源。",
            "現在の表示を保持しました。「レイヤー」で明度の参照先を再指定してください。",
            "Glaze appearance frozen. Reconnect the value source in Layer.",
        )
    }

    pub fn glaze_label(&self, i: usize) -> String {
        let p = self.doc();
        let layer = &p.layers[i];
        if p.glaze_missing(i) {
            format!(
                "⚠ {}  ·  {}",
                self.lang()
                    .text("重設明度來源", "参照先を再指定", "Reconnect source"),
                layer.name
            )
        } else if layer.extra.has_pigment {
            format!("↗  {}", layer.name)
        } else {
            layer.name.clone()
        }
    }
}
