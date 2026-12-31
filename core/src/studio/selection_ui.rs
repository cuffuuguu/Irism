use super::*;
mod lasso;
pub use lasso::LassoMode;

impl Studio {
    pub(super) fn selection_menu(&self, m: &mut Menu) -> Option<Menu> {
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
        for mode in LassoMode::ALL {
            m.mark(mode.command(), mode.title(l), self.tool == Tool::Lasso && self.lasso_mode == mode)
                .divider = mode == LassoMode::Freehand;
        }
        for (id, radius) in [("sel.grow", 2), ("sel.shrink", 2), ("sel.feather", 4), ("sel.smooth", 2), ("sel.border", 1)] {
            let field = m.field(id, SelectionEdge::command(id).unwrap().title(l), radius);
            field.divider = id == "sel.grow";
            field.enabled = selected;
        }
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
        if e.quick_mask() {
            let cancel = match l {
                Lang::Zh => "取消快速蒙版",
                Lang::ZhHans => "取消快速蒙版",
                Lang::Ja => "クイックマスクを破棄",
                Lang::En => "Discard quick mask",
                Lang::Ko => "퀵 마스크 취소",
            };
            m.add("sel.quick.cancel", cancel).shortcut = "Esc".into();
        }
        let can_save = selected && d.layer_count() < MAX_LAYERS;
        m.add(
            "sel.save",
            l.text("儲存選擇範圍", "選択範囲をストック", "Save selection"),
        )
        .enabled = can_save;
        let named = match l {
            Lang::Zh => "命名並儲存選區…",
            Lang::ZhHans => "命名并保存选区…",
            Lang::Ja => "名前を付けてストック…",
            Lang::En => "Save selection as…",
            Lang::Ko => "선택 영역에 이름을 지정하여 저장…",
        };
        m.field("sel.save_as", named, self.selection_name()).enabled = can_save;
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
        let saved = self.saved_selections();
        if let Some(menu) = &saved {
            m.add("menu.saved_selections", &menu.title).enabled = !e.quick_mask();
        }
        m.add(
            "sel.alpha",
            l.text("取圖層不透明區", "描画部分を選択", "Select opaque pixels"),
        )
        .divider = true;
        saved
    }

    fn selection_name(&self) -> String {
        let name = self.lang().text("選擇範圍", "選択範囲", "Selection");
        format!("{name} {}", self.doc().page.next)
    }

    fn saved_selections(&self) -> Option<Menu> {
        let d = self.doc();
        let l = self.lang();
        let label = match l {
            Lang::Zh => "已存選區",
            Lang::ZhHans => "已存选区",
            Lang::Ja => "ストックした選択範囲",
            Lang::En => "Saved selections",
            Lang::Ko => "저장한 선택 영역",
        };
        let mode = match self.combine {
            Combine::Replace => l.text("新選取", "新規選択", "Replace"),
            Combine::Add => l.text("加入選區", "追加選択", "Add"),
            Combine::Subtract => l.text("減去選區", "部分解除", "Subtract"),
            Combine::Intersect => l.text("交集", "共通部分", "Intersect"),
        };
        let mut menu = Menu::new("saved_selections", &format!("{label} · {mode}"));
        let enabled = self.e.selection().is_some()
            || matches!(self.combine, Combine::Replace | Combine::Add);
        for i in (0..d.layer_count()).rev().filter(|&i| d.is_selection_layer(i)) {
            let layer = &d.layers[i];
            let name: String = layer.name.chars().filter(|c| !c.is_control()).take(40).collect();
            // Layer IDs survive reordering and distinguish duplicate names.
            menu.add(&format!("sel.load.{}", layer.id), &format!("{name}  ·  #{}", layer.id))
                .enabled = enabled;
        }
        (!menu.items.is_empty()).then_some(menu)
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
                "選択範囲をフチ取り（内側・px）",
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
            && ((id.starts_with("sel.") && !matches!(id, "sel.quick" | "sel.quick.cancel"))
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
                        "1～256の整数を入力してください（px）。",
                        "Enter a whole number from 1 to 256 px.",
                    )
                    .to_owned()
                })
        };
        let foreground = self.fg();
        let source = self.sample_options();
        if id == "sel.range" && !self.e.sample_source_available(source) {
            return Err(self.sampling_warning().to_owned());
        }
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
            key if key.starts_with("sel.lasso.") => self.select_lasso_mode(key),
            key if SelectionEdge::command(key).is_some() => e.refine_selection(SelectionEdge::command(key).unwrap(), radius()?),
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
                e.select_color_range_from(color, tolerance, source, self.combine)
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
            "sel.quick.cancel" => e.finish_quick_mask(false),
            "sel.save" if arg.is_empty() => {
                let name = self.selection_name();
                self.e.save_selection(&name)
            }
            "sel.save" | "sel.save_as" => e.save_selection(arg),
            key if key.starts_with("sel.load.") => {
                let Some(i) = key["sel.load.".len()..].parse::<u32>().ok()
                    .and_then(|id| e.doc().find(id))
                    .filter(|&i| e.doc().is_selection_layer(i))
                else {
                    return Ok(false);
                };
                if e.selection().is_none() && matches!(self.combine, Combine::Subtract | Combine::Intersect) {
                    return Ok(false);
                }
                e.select_layer_opacity(i, self.combine)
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
