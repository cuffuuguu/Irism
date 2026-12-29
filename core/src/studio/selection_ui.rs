use super::*;

impl Studio {
    pub(super) fn selection_menu(&self, m: &mut Menu) {
        let e = &self.e;
        let d = self.doc();
        let l = self.lang();
        let selected = e.selection().is_some();
        m.add("sel.all", l.text("全部選擇", "すべて選択", "Select all"));
        m.add("sel.none", l.text("解除選擇", "選択を解除", "Deselect"))
            .enabled = selected;
        m.add("sel.reselect", l.text("再選擇", "再選択", "Reselect"))
            .enabled = e.can_reselect();
        m.add(
            "sel.invert",
            l.text("反轉選擇範圍", "選択範囲を反転", "Invert selection"),
        )
        .enabled = selected;
        let grow = m.field(
            "sel.grow",
            l.text(
                "擴大選擇範圍　px",
                "選択範囲を拡張　px",
                "Expand selection · px",
            ),
            "2",
        );
        grow.divider = true;
        grow.enabled = selected;
        m.field(
            "sel.shrink",
            l.text(
                "縮小選擇範圍　px",
                "選択範囲を縮小　px",
                "Shrink selection · px",
            ),
            "2",
        )
        .enabled = selected;
        m.field(
            "sel.feather",
            l.text("邊界模糊　px", "境界をぼかす　px", "Feather · px"),
            "4",
        )
        .enabled = selected;
        m.field(
            "sel.range",
            l.text(
                "色域選擇　#RRGGBB、容差 0–255",
                "色域選択　#RRGGBB、許容誤差 0–255",
                "Color range · #RRGGBB, tolerance 0–255",
            ),
            format!("{} {}", hex_color(self.brush.rgb), self.tolerance),
        )
        .divider = true;
        m.mark(
            "sel.quick",
            l.text("快速蒙版", "クイックマスク", "Quick mask"),
            e.quick_mask(),
        )
        .divider = true;
        m.add(
            "sel.save",
            l.text("儲存選擇範圍", "選択範囲をストック", "Save selection"),
        )
        .enabled = selected && d.layer_count() < MAX_LAYERS;
        let restore = l.text(
            "從儲存中還原選擇範圍",
            "ストックから選択範囲を復帰",
            "Restore saved selection",
        );
        if let Some(i) = d.saved_selection_id().and_then(|id| d.find(id)) {
            let name: String = d.layers[i]
                .name
                .chars()
                .filter(|c| !c.is_control())
                .take(28)
                .collect();
            m.add("sel.restore", &format!("{restore}　·　{name}"));
        } else {
            m.add("sel.restore", restore).enabled = false;
        }
        m.add(
            "sel.alpha",
            l.text("取圖層不透明區", "描画部分を選択", "Select opaque pixels"),
        )
        .divider = true;
    }

    pub(super) fn selection_edit_menu(&self, m: &mut Menu) {
        let l = self.lang();
        let e = &self.e;
        let p = self.doc();
        let editable = p.editable(p.active) && !e.quick_mask();
        let pixels = e.target() == Target::Pixels;
        let paint = editable && pixels && p.current().kind == Kind::Paint;
        let selected = editable
            && e.selection().is_some()
            && (e.target() == Target::Mask
                || (pixels && matches!(p.current().kind, Kind::Paint | Kind::Glaze | Kind::Flats)));
        m.add(
            "clear.outside",
            l.text(
                "刪除選擇範圍外部",
                "選択範囲外を消去",
                "Delete outside selection",
            ),
        )
        .enabled = selected && (!pixels || !p.current().alpha_lock);
        m.add(
            "fill.outside",
            l.text(
                "填滿選擇範圍外部",
                "選択範囲外を塗りつぶす",
                "Fill outside selection",
            ),
        )
        .enabled = selected;
        m.field(
            "sel.stroke",
            l.text(
                "選擇範圍加框　內側寬度 px",
                "選択範囲をフチ取り　内側の幅 px",
                "Outline selection · inside width px",
            ),
            "2",
        )
        .enabled = selected;
        let recolor = m.add(
            "line.foreground",
            l.text(
                "將線條顏色變更為繪圖色",
                "線の色を描画色に変更",
                "Change line color to drawing color",
            ),
        );
        recolor.enabled = paint;
        recolor.divider = true;
        m.add(
            "luma.opacity",
            l.text(
                "將亮度轉換為透明度",
                "輝度を透明度に変換",
                "Convert brightness to opacity",
            ),
        )
        .enabled = paint && !p.current().alpha_lock;
    }
    pub(super) fn blocked_in_quick_mask(&self, id: &str) -> bool {
        self.e.quick_mask()
            && ((id.starts_with("sel.") && id != "sel.quick")
                || ["page.", "layer.", "mask.", "blend.", "canvas."]
                    .iter()
                    .any(|prefix| id.starts_with(prefix))
                || matches!(
                    id,
                    "cut"
                        | "paste"
                        | "crop"
                        | "transform"
                        | "warp"
                        | "flip.x"
                        | "flip.y"
                        | "clear.outside"
                        | "fill.outside"
                        | "line.foreground"
                        | "luma.opacity"
                ))
    }
    pub(super) fn selection_action(&mut self, id: &str, arg: &str) -> Result<bool, String> {
        let l = self.lang();
        let radius = || {
            arg.parse::<usize>()
                .ok()
                .filter(|v| (1..=256).contains(v))
                .ok_or_else(|| {
                    l.text(
                        "請輸入 1 到 256 之間的整數像素值。",
                        "1～256 の整数を入力してください。",
                        "Enter a whole number from 1 to 256 px.",
                    )
                    .to_owned()
                })
        };
        let foreground = self.fg();
        let e = &mut self.e;
        Ok(match id {
            "sel.all" => {
                e.select_all();
                true
            }
            "sel.none" => {
                e.deselect();
                true
            }
            "sel.reselect" => e.reselect(),
            "sel.invert" => e.selection().is_some() && e.invert_selection(),
            "sel.alpha" => e.select_layer_coverage(Combine::Replace),
            "sel.grow" | "sel.shrink" => e.resize_selection(radius()?, id == "sel.grow"),
            "sel.feather" => e.feather(radius()?),
            "sel.range" => {
                let bad = || {
                    l.text(
                        "請輸入色碼與容差，例如 #FF0000 20。",
                        "色と許容誤差を入力してください。例 #FF0000 20",
                        "Enter a color and tolerance, e.g. #FF0000 20.",
                    )
                    .to_owned()
                };
                let mut parts = arg
                    .split(|c: char| c.is_whitespace() || matches!(c, ',' | '，' | '、'))
                    .filter(|s| !s.is_empty());
                let color = parts.next().and_then(rgb_hex).ok_or_else(bad)?;
                let tolerance = parts
                    .next()
                    .and_then(|s| s.parse::<u8>().ok())
                    .ok_or_else(bad)?;
                if parts.next().is_some() {
                    return Err(bad());
                }
                e.select_color_range(color, tolerance, self.merged, self.combine)
            }
            "sel.quick" => {
                if e.quick_mask() {
                    e.finish_quick_mask(true)
                } else {
                    let entered = e.start_quick_mask();
                    if entered && !self.tool.paints() {
                        self.choose(Tool::Ink);
                    }
                    entered
                }
            }
            "sel.save" => {
                let name = if arg.is_empty() {
                    format!(
                        "{} {}",
                        l.text("選擇範圍", "選択範囲", "Selection"),
                        e.doc().page.next
                    )
                } else {
                    arg.to_owned()
                };
                e.save_selection(&name)
            }
            "sel.restore" => e
                .doc()
                .saved_selection_id()
                .is_some_and(|id| e.restore_selection(id)),
            "clear.outside" => e.clear_outside(),
            "fill.outside" => e.fill_outside(foreground),
            "sel.stroke" => e.stroke_selection(radius()?, foreground),
            "line.foreground" => e.line_to_foreground(self.brush.rgb),
            "luma.opacity" => e.luminance_to_opacity(),
            _ => {
                return Err(l
                    .text(
                        "此指令無法執行。",
                        "この操作は利用できません。",
                        "Command unavailable.",
                    )
                    .into());
            }
        })
    }
}
