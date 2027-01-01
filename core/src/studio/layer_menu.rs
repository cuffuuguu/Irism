use super::*;

impl Studio {
    pub(super) fn layer_menus(&self, menus: &mut Vec<Menu>) {
        let l = self.lang();
        let e = &self.e;
        let d = e.doc();
        let cur = d.current();
        let active = d.active();
        let unlocked = d.unlocked(active);
        let selected = e.selected_layers();
        let can_add = d.layer_count() < MAX_LAYERS && d.parent_unlocked(active);
        let siblings = selected
            .iter()
            .all(|&i| d.info(i).is_some_and(|v| v.parent == cur.parent));
        macro_rules! tr {
            ($zh:expr,$ja:expr,$en:expr) => {
                l.text($zh, $ja, $en)
            };
        }
        macro_rules! group {
            ($key:expr,$zh:expr,$ja:expr,$en:expr) => {{
                menus.push(Menu::new($key, tr!($zh, $ja, $en)));
                menus.last_mut().unwrap()
            }};
        }
        let m = group!("layer", "圖層", "レイヤー", "Layer");
        m.add(
            "menu.flats",
            tr!("智慧鋪色", "スマート下塗り", "Smart flats"),
        );
        m.add(
            "layer.add",
            tr!("新增點陣圖層", "新規ラスターレイヤー", "New raster layer"),
        )
        .enabled = can_add;
        m.add("menu.layer_new", tr!("新圖層", "新規レイヤー", "New layer"))
            .enabled = can_add;
        self.glaze_actions(m);
        m.add(
            "menu.cleanup",
            tr!("修線與清稿", "線修正と清書", "Line repair and cleanup"),
        );
        m.add(
            "menu.scene",
            tr!(
                "3D 參考與構圖",
                "3D 参照と構図",
                "3D reference and composition"
            ),
        );
        m.add(
            "menu.layer_tones",
            tr!(
                "新色調補償圖層",
                "新規色調補正レイヤー",
                "New adjustment layer"
            ),
        )
        .enabled = can_add;
        m.add(
            "layer.folder",
            tr!("新圖層資料夾", "新規レイヤーフォルダー", "New layer folder"),
        )
        .enabled = can_add;
        m.add(
            "layer.group",
            tr!(
                "建立資料夾並插入圖層",
                "フォルダーを作成してレイヤーを挿入",
                "Group selected layers"
            ),
        )
        .enabled = can_add && unlocked;
        m.add(
            "layer.ungroup",
            tr!(
                "解除圖層資料夾",
                "レイヤーフォルダーを解除",
                "Ungroup layers"
            ),
        )
        .enabled =
            cur.kind == Kind::Group && unlocked && d.layer_count() > 1 && selected.len() == 1;
        m.add(
            "layer.duplicate",
            tr!("複製圖層", "レイヤーを複製", "Duplicate layers"),
        )
        .enabled = can_add;
        m.add(
            "layer.center",
            match l {
                Lang::Zh => "移回畫布中央",
                Lang::ZhHans => "移回画布中央",
                Lang::Ja => "キャンバス中央に戻す",
                Lang::En => "Move to canvas center",
                Lang::Ko => "캔버스 중앙으로 이동",
            },
        )
        .enabled = e.can_center_layer();
        m.add(
            "layer.remove",
            tr!("刪除圖層", "レイヤーを削除", "Delete selected layers"),
        )
        .enabled = e.can_remove_selected();
        m.add(
            "menu.layer_masks",
            tr!("圖層蒙版", "レイヤーマスク", "Layer mask"),
        )
        .divider = true;
        m.add(
            "menu.layer_settings",
            tr!("設定圖層", "レイヤー設定", "Layer settings"),
        );
        m.mark("layer.sampling", self.mark_sampling_label(), self.references_marked());
        m.add(
            "menu.layer_pixels",
            tr!(
                "根據圖層的選擇範圍",
                "レイヤーから選択範囲",
                "Selection from layer"
            ),
        );
        m.add(
            "layer.properties",
            if selected.len() > 1 {
                layer_words(l, ["批次圖層屬性…", "批量图层属性…", "レイヤーの一括設定…", "Edit selected layers…", "선택한 레이어 일괄 설정…"])
            } else {
                tr!("圖層屬性…", "レイヤープロパティ…", "Layer properties…")
            },
        );
        m.add(
            "layer.rasterize",
            tr!(
                "資料夾點陣圖層化",
                "フォルダーをラスタライズ",
                "Rasterize folder"
            ),
        )
        .enabled = e.can_rasterize_folder();
        if cur.adjustment.is_some() {
            m.add(
                "tone.edit",
                tr!("編輯色調補償…", "色調補正を編集…", "Edit adjustment…"),
            )
            .enabled = unlocked;
        }
        let transfer = m.add(
            "layer.transfer",
            tr!(
                "謄寫到下一圖層",
                "下のレイヤーに転写",
                "Transfer to layer below"
            ),
        );
        transfer.divider = true;
        transfer.enabled = e.can_transfer_down();
        let item = m.add(
            "layer.merge",
            tr!("與下一圖層組合", "下のレイヤーと結合", "Merge down"),
        );
        item.enabled = selected.len() == 1 && e.can_combine_layers(LayerMerge::Down);
        m.add(
            "layer.merge_selected",
            tr!(
                "組合選擇的圖層",
                "選択中のレイヤーを結合",
                "Merge selected layers"
            ),
        )
        .enabled = e.can_combine_layers(LayerMerge::Selected);
        m.add(
            "layer.merge_visible",
            tr!(
                "組合顯示圖層",
                "表示レイヤーを結合",
                "Merge visible artwork"
            ),
        )
        .enabled = e.can_combine_layers(LayerMerge::Visible);
        m.add(
            "layer.stamp",
            tr!(
                "組合顯示圖層的複製",
                "表示レイヤーのコピーを結合",
                "Merge visible artwork to new layer"
            ),
        )
        .enabled = e.can_combine_layers(LayerMerge::Stamp);
        m.add(
            "layer.flatten",
            tr!("影像平面化…", "画像を統合…", "Flatten image…"),
        )
        .enabled = e.can_combine_layers(LayerMerge::Flatten);
        m.add("menu.layer_order", tr!("排序", "並べ替え", "Arrange"))
            .divider = true;
        m.add(
            "menu.layer_choose",
            tr!("設為編輯對象", "編集対象にする", "Select layers"),
        );
        m.add(
            "layer.find",
            tr!("搜尋圖層…", "レイヤーを検索…", "Find layers…"),
        );

        let m = group!(
            "scene",
            "3D 參考與構圖",
            "3D 参照と構図",
            "3D reference and composition"
        );
        m.add(
            "scene.new",
            tr!(
                "新增 3D 人偶參考",
                "3D 人形の参照を追加",
                "New 3D mannequin"
            ),
        )
        .enabled = can_add;
        m.add(
            "scene.open",
            tr!(
                "開啟參考視窗",
                "参照ウィンドウを開く",
                "Open reference window"
            ),
        )
        .enabled = d.reference_id().is_some();
        let external = d.reference_id().and_then(|id| d.scene(id));
        m.add(
            "scene.import",
            tr!(
                "匯入靜態物件（OBJ／GLB）…",
                "静的オブジェクトを読み込み（OBJ／GLB）…",
                "Import static object (OBJ / GLB)…"
            ),
        )
        .enabled = external.map_or(can_add, |s| !s.locks.objects && s.props.len() < 48);
        m.add(
            "scene.replace",
            tr!(
                "以模型替換物件…",
                "物体をモデルで置換…",
                "Replace object with model…"
            ),
        )
        .enabled = external.is_some_and(|s| !s.locks.objects && !s.props.is_empty());
        let item = m.add(
            "scene.compose",
            tr!(
                "從文字探索構圖…",
                "文章から構図を比較…",
                "Explore compositions from text…"
            ),
        );
        item.divider = true;
        item.enabled = self.prefs.assists && can_add;
        m.add(
            "scene.modify",
            tr!(
                "用文字調整場景…",
                "文章でシーンを調整…",
                "Edit scene by text…"
            ),
        )
        .enabled = self.prefs.assists && d.reference_id().is_some();
        let m = group!("layer_new", "新圖層", "新規レイヤー", "New layer");
        m.add(
            "layer.add",
            tr!("點陣圖層", "ラスターレイヤー", "Raster layer"),
        );
        m.add(
            "layer.solid",
            tr!("填入前景色", "描画色で塗りつぶし", "Fill with foreground"),
        );
        m.add(
            "layer.paper",
            tr!("填入背景色", "背景色で塗りつぶし", "Fill with background"),
        );
        m.add(
            "file.place",
            tr!("匯入圖片…", "画像を読み込む…", "Place image…"),
        );

        let m = group!(
            "layer_tones",
            "新色調補償圖層",
            "新規色調補正レイヤー",
            "New adjustment layer"
        );
        for (key, tone) in ToneAdjustment::PRESETS {
            m.add(key, &format!("{}…", tone.title(l)));
        }

        let m = group!("layer_masks", "圖層蒙版", "レイヤーマスク", "Layer mask");
        m.add(
            "mask.add",
            tr!("建立蒙版，顯示選區", "選択範囲外をマスク", "Reveal selection"),
        )
        .enabled = !cur.mask && unlocked;
        m.add(
            "mask.hide",
            tr!("建立蒙版，隱藏選區", "選択範囲をマスク", "Hide selection"),
        )
        .enabled = !cur.mask && unlocked;
        m.mark(
            "mask.edit",
            tr!("在蒙版上繪製", "マスクを編集", "Paint mask"),
            e.target() == Target::Mask,
        )
        .enabled = cur.mask;
        m.mark(
            "mask.alpha_brush",
            match l {
                Lang::Zh => "筆刷顯示，橡皮擦隱藏",
                Lang::ZhHans => "画笔显示，橡皮擦隐藏",
                Lang::Ja => "ブラシで表示、消しゴムで隠す",
                Lang::En => "Brush reveals, eraser hides",
                Lang::Ko => "브러시로 표시, 지우개로 숨기기",
            },
            self.prefs.mask_alpha_brush,
        );
        m.mark(
            "mask.toggle",
            tr!("啟用蒙版", "マスクを有効化", "Enable mask"),
            cur.mask && cur.mask_enabled,
        )
        .enabled = cur.mask && unlocked;
        m.mark(
            "mask.link",
            layer_words(l, ["蒙版與圖層連動", "蒙版与图层链接", "マスクをレイヤーにリンク", "Link mask to layer", "마스크와 레이어 연결"]),
            cur.mask && !cur.mask_unlinked,
        ).enabled = cur.mask && unlocked && selected.len() == 1;
        m.add(
            "mask.move",
            layer_words(l, ["單獨移動蒙版", "单独移动蒙版", "マスクだけを移動", "Move mask only", "마스크만 이동"]),
        ).enabled = cur.mask && cur.mask_enabled && d.editable(active)
            && !d.position_locked(active) && selected.len() == 1;
        m.add(
            "mask.invert",
            tr!("反轉蒙版", "マスクを反転", "Invert mask"),
        )
        .enabled = cur.mask && unlocked;
        m.add(
            "mask.select",
            tr!("從蒙版建立選區", "マスクから選択範囲を作成", "Select from mask"),
        )
        .enabled = cur.mask;
        m.mark(
            "mask.overlay",
            match l {
                Lang::Zh => "顯示蒙版隱藏區域",
                Lang::ZhHans => "显示蒙版隐藏区域",
                Lang::Ja => "マスク範囲を表示",
                Lang::En => "Show masked area",
                Lang::Ko => "마스크 영역 표시",
            },
            self.mask_area_visible(),
        )
        .enabled = cur.mask;
        m.mark(
            "mask.view",
            tr!("僅顯示蒙版", "マスクのみ表示", "View mask only"),
            self.preview == Preview::Mask,
        )
        .enabled = cur.mask || self.preview == Preview::Mask;
        let item = m.add("mask.apply", tr!("套用蒙版", "マスクをレイヤーに適用", "Apply mask"));
        item.divider = true;
        item.enabled = cur.mask && unlocked && cur.kind == Kind::Paint && !cur.alpha_lock;
        m.add(
            "mask.remove",
            tr!("刪除蒙版", "マスクを削除", "Delete mask"),
        )
        .enabled = cur.mask && unlocked;

        let m = group!(
            "layer_settings",
            "設定圖層",
            "レイヤー設定",
            "Layer settings"
        );
        m.field(
            "layer.name",
            tr!("重新命名", "名前を変更", "Rename"),
            &cur.name,
        );
        m.mark("layer.visible", tr!("顯示", "表示", "Visible"), !cur.hidden);
        m.mark("layer.lock", tr!("鎖定", "レイヤーをロック", "Lock"), cur.locked);
        m.mark(
            "layer.position_lock",
            layer_words(l, ["鎖定位置", "锁定位置", "位置をロック", "Lock position", "위치 잠금"]),
            selected.iter().all(|&i| d.layers[i].position_locked),
        );
        let color_title = layer_words(l, ["圖層色標", "图层色标", "パレットカラー", "Palette colour", "팔레트 컬러"]);
        m.add("menu.layer_color_tag", color_title);
        m.mark(
            "layer.alpha",
            tr!("鎖定透明像素", "透明ピクセルをロック", "Lock alpha"),
            cur.alpha_lock,
        );
        m.mark(
            "layer.clip",
            tr!(
                "剪裁至下層",
                "下のレイヤーでクリッピング",
                "Clip to layer below"
            ),
            cur.clip,
        )
        .enabled = selected.len() == 1
            && unlocked
            && cur.kind != Kind::Cleanup
            && (cur.clip || e.can_clip_to_below());
        m.field(
            "layer.opacity",
            tr!("不透明度 %", "不透明度 %", "Opacity %"),
            format!("{:.1}", cur.opacity as f32 / 2.55),
        );
        m.add("menu.blend", tr!("混色模式", "合成モード", "Blending mode"));
        for (key, role, title) in [
            (
                "layer.reference",
                Role::Reference,
                match l {
                    Lang::Zh => "參考素材（交稿排除）",
                    Lang::ZhHans => "参考素材（导出时排除）",
                    Lang::Ja => "参考資料（書き出し対象外）",
                    Lang::En => "Reference material · omit on export",
                    Lang::Ko => "참고 자료 (내보내기 제외)",
                },
            ),
            (
                "layer.draft",
                Role::Guide,
                tr!(
                    "草稿圖層，交稿排除",
                    "下描き・書き出し対象外",
                    "Draft · omit on export"
                ),
            ),
            (
                "layer.practice",
                Role::Practice,
                tr!(
                    "練習圖層，交稿排除",
                    "練習用・書き出し対象外",
                    "Practice · omit on export"
                ),
            ),
        ] {
            let item = m.mark(key, title, cur.role == role);
            item.divider = role == Role::Reference;
            item.enabled = cur.kind != Kind::Scene;
        }
        let m = group!(
            "layer_pixels",
            "根據圖層的選擇範圍",
            "レイヤーから選択範囲",
            "Selection from layer"
        );
        let coverage = cur.kind != Kind::Adjustment || cur.mask || selected.len() > 1;
        m.add(
            "layer.opaque",
            tr!("選取不透明區域", "選択範囲を作成", "Select opaque pixels"),
        )
        .enabled = coverage;
        m.add(
            "layer.opaque_add",
            tr!("加入選取範圍", "選択範囲を追加", "Add to selection"),
        )
        .enabled = coverage;
        m.add(
            "layer.opaque_sub",
            tr!(
                "從選取範圍刪除",
                "選択範囲から削除",
                "Subtract from selection"
            ),
        )
        .enabled = coverage && e.selection().is_some();
        m.add(
            "layer.opaque_intersect",
            tr!(
                "僅保留重疊部分",
                "重なる部分だけを選択",
                "Intersect selection"
            ),
        )
        .enabled = coverage && e.selection().is_some();

        let m = group!("layer_order", "排序", "並べ替え", "Arrange");
        for (key, title) in [
            (
                "layer.front",
                tr!("移至最上層", "最前面へ", "Bring to front"),
            ),
            ("layer.up", tr!("向上移", "上へ移動", "Raise")),
            ("layer.down", tr!("向下移", "下へ移動", "Lower")),
            ("layer.back", tr!("移至最下層", "最背面へ", "Send to back")),
            (
                "layer.by_name",
                tr!(
                    "同層依名稱排序",
                    "同じ階層を名前順に並べる",
                    "Sort siblings by name"
                ),
            ),
            (
                "layer.reverse",
                tr!(
                    "反轉同層順序",
                    "同じ階層を逆順にする",
                    "Reverse sibling order"
                ),
            ),
        ] {
            let item = m.add(key, title);
            item.divider = key == "layer.by_name";
            item.enabled = unlocked
                && siblings
                && (key != "layer.by_name" && key != "layer.reverse"
                    || !d
                        .layers
                        .iter()
                        .any(|l| l.parent == cur.parent && (l.locked || l.clip)));
        }
        m.add(
            "layer.out",
            tr!("移出資料夾", "フォルダーから出す", "Move out of folder"),
        )
        .enabled = cur.parent.is_some() && unlocked && selected.len() == 1;

        let m = group!(
            "layer_choose",
            "設為編輯對象",
            "編集対象にする",
            "Select layers"
        );
        m.add("layer.next", tr!("上一圖層", "上のレイヤー", "Layer above"))
            .enabled = active + 1 < d.layer_count();
        m.add(
            "layer.previous",
            tr!("下一圖層", "下のレイヤー", "Layer below"),
        )
        .enabled = active > 0;
        m.add(
            "layer.only",
            tr!("僅選取目前圖層", "編集中のレイヤーだけを選択", "Current layer only"),
        )
        .enabled = selected.len() > 1;
        m.add("layer.siblings", layer_words(l, [
            "選取同階圖層", "选择同级图层", "同じ階層を選択", "Select siblings", "같은 계층 선택",
        ]));
        m.add("layer.same_tag", layer_words(l, [
            "選取相同色標", "选择相同色标", "同じパレットカラーを選択", "Select same palette colour", "같은 팔레트 컬러 선택",
        ])).enabled = cur.palette_color.is_some();
        m.add("layer.same_kind", layer_words(l, [
            "選取相同類型", "选择相同类型", "同じ種類を選択", "Select same type", "같은 유형 선택",
        ]));
        m.add("layer.inverse", layer_words(l, [
            "反選圖層", "反选图层", "レイヤーの選択を反転", "Invert layer selection", "레이어 선택 반전",
        ])).enabled = selected.len() < d.layer_count();
        for (i, attr) in LayerFilter::ALL.into_iter().enumerate() {
            m.add(&format!("layer.choose.{i}"), attr.title(l)).divider = i == 0;
        }
        let mut colors = Menu::new("layer_color_tag", color_title);
        for (i, name) in layer_color_names(l).iter().enumerate() {
            colors.mark(
                &format!("layer.tag.{i}"), name,
                selected.iter().all(|&row| d.layers[row].palette_color == LAYER_COLORS[i]),
            );
        }
        colors.add("layer.tag.current", layer_words(l, [
            "使用前景色", "使用前景色", "描画色を使用", "Use drawing colour", "그리기색 사용",
        ])).divider = true;
        menus.push(colors);
    }

    pub(super) fn layer_action(&mut self, id: &str, arg: &str) -> Result<bool, String> {
        use crate::workbench::commands::Command;
        let l = self.lang();
        let fg = self.brush.rgb;
        let bg = self.bg;
        let e = &mut self.e;
        let a = e.doc().current().clone();
        let folder = l.text("圖層資料夾", "レイヤーフォルダー", "Folder");
        let merged = l.text("組合圖層", "結合レイヤー", "Merged");
        let bad = || {
            l.text(
                "請檢查圖層及設定值。",
                "レイヤーと設定値を確認してください。",
                "Check the layer and settings.",
            )
            .to_string()
        };
        let ok = match id {
            "layer.sampling" => Command::ToggleReference.apply(e),
            "layer.solid" | "layer.paper" => {
                e.add_colour_layer(if id == "layer.solid" { fg } else { bg })
            }
            "layer.folder" => e.add_empty_group(folder),
            "layer.group" => e.group_selected(folder),
            "layer.name" => e.rename(arg),
            "layer.duplicate" => Command::Duplicate.apply(e),
            "layer.center" => e.center_layer(),
            "layer.rasterize" => e.rasterize_folder(),
            "layer.transfer" => e.transfer_down(),
            "layer.remove" => Command::Remove.apply(e),
            "layer.merge" => {
                e.selected_layers().len() == 1 && e.combine_layers(LayerMerge::Down, merged)
            }
            "layer.merge_selected" => e.combine_layers(LayerMerge::Selected, merged),
            "layer.merge_visible" => e.combine_layers(LayerMerge::Visible, merged),
            "layer.stamp" => e.combine_layers(
                LayerMerge::Stamp,
                l.text("組合副本", "結合コピー", "Merged copy"),
            ),
            "layer.flatten" => {
                e.combine_layers(LayerMerge::Flatten, l.text("背景", "背景", "Background"))
            }
            "layer.ungroup" => e.selected_layers().len() == 1 && e.ungroup(),
            "layer.out" => e.selected_layers().len() == 1 && e.move_out(),
            "layer.up" => Command::Order(LayerOrder::Up).apply(e),
            "layer.down" => Command::Order(LayerOrder::Down).apply(e),
            "layer.front" => Command::Order(LayerOrder::Front).apply(e),
            "layer.back" => Command::Order(LayerOrder::Back).apply(e),
            "layer.by_name" => Command::Order(LayerOrder::Name).apply(e),
            "layer.reverse" => Command::Order(LayerOrder::Reverse).apply(e),
            "layer.visible" => Command::ToggleVisibility.apply(e),
            "layer.lock" => Command::ToggleLock.apply(e),
            "layer.position_lock" => {
                let locked = e.selected_layers().iter().all(|&i| e.doc().layers[i].position_locked);
                e.set_layer_flag(LayerFlag::LockPosition(!locked))
            }
            "layer.tag.current" => e.set_layer_flag(LayerFlag::PaletteColor(Some(fg))),
            key if key.starts_with("layer.tag.") => {
                let index = key[10..].parse::<usize>().map_err(|_| bad())?;
                e.set_layer_flag(LayerFlag::PaletteColor(*LAYER_COLORS.get(index).ok_or_else(bad)?))
            }
            "layer.siblings" | "layer.same_tag" | "layer.same_kind" | "layer.inverse" => {
                let rows: Vec<_> = (0..e.doc().layer_count()).rev().filter(|&i| {
                    let row = &e.doc().layers[i];
                    match id {
                        "layer.siblings" => row.parent == a.parent,
                        "layer.same_tag" => a.palette_color.is_some() && row.palette_color == a.palette_color,
                        "layer.same_kind" => row.kind == a.kind,
                        _ => !e.layer_selected(i),
                    }
                }).collect();
                e.select_layer_rows(&rows)
            }
            "layer.alpha" => Command::ToggleAlphaLock.apply(e),
            "layer.clip" => Command::ToggleClipping.apply(e),
            "layer.reference" | "layer.draft" | "layer.practice" => {
                let role = match id {
                    "layer.reference" => Role::Reference,
                    "layer.draft" => Role::Guide,
                    _ => Role::Practice,
                };
                e.set_layer_flag(LayerFlag::Role(if a.role == role {
                    Role::Artwork
                } else {
                    role
                }))
            }
            "layer.opaque" => Command::SelectCoverage(Combine::Replace).apply(e),
            "layer.opaque_add" => Command::SelectCoverage(Combine::Add).apply(e),
            "layer.opaque_sub" => Command::SelectCoverage(Combine::Subtract).apply(e),
            "layer.opaque_intersect" => Command::SelectCoverage(Combine::Intersect).apply(e),
            "layer.next" => Command::SelectLayer(e.doc().active()+1).apply(e),
            "layer.previous" => e.doc().active().checked_sub(1).is_some_and(|i| Command::SelectLayer(i).apply(e)),
            "layer.only" => Command::SelectLayer(e.doc().active()).apply(e),
            "layer.find" => e.select_layer_rows(&e.doc().find_layers(arg, LayerFilter::Any)),
            s if s.starts_with("layer.choose.") => {
                let index = s[13..].parse::<usize>().map_err(|_| bad())?;
                let filter = *LayerFilter::ALL.get(index).ok_or_else(bad)?;
                e.select_layer_rows(&e.doc().find_layers("", filter))
            }
            "mask.add" | "mask.hide" => e.add_mask(id == "mask.hide"),
            "mask.edit" => e.set_target(if e.target() == Target::Mask {
                Target::Pixels
            } else {
                Target::Mask
            }),
            "mask.toggle" => e.mask_enabled(!a.mask_enabled),
            "mask.link" => e.link_mask(a.mask_unlinked),
            "mask.move" => {
                let i = e.doc().active();
                if !a.mask || !a.mask_enabled || !e.doc().editable(i) || e.doc().position_locked(i)
                    || e.selected_layers().len() != 1
                {
                    return Ok(false);
                }
                if !a.mask_unlinked && !e.link_mask(false) {
                    return Ok(false);
                }
                if !e.set_target(Target::Mask) {
                    return Ok(false);
                }
                self.choose(Tool::Move);
                return Ok(true);
            }
            "mask.alpha_brush" => {
                self.prefs.mask_alpha_brush = !self.prefs.mask_alpha_brush;
                return Ok(true);
            }
            "mask.overlay" => {
                if !a.mask {
                    return Ok(false);
                }
                let show = !self.mask_area_visible();
                if self.preview == Preview::Mask {
                    self.preview_mode(Preview::Normal).map_err(|err| err.to_string())?;
                }
                self.mask_overlay = show.then_some((self.doc().id(), self.doc().page_index(), a.id));
                self.e.invalidate();
                return Ok(true);
            }
            "mask.apply" | "mask.remove" => e.remove_mask(id == "mask.apply"),
            "mask.invert" => e.invert_layer_mask(),
            "mask.select" => e.select_layer_mask(Combine::Replace),
            "mask.view" => {
                let preview = if self.preview == Preview::Mask {
                    Preview::Normal
                } else {
                    Preview::Mask
                };
                self.preview_mode(preview).map_err(|err| err.to_string())?;
                self.mask_overlay = None;
                return Ok(true);
            }
            s if s.starts_with("tone.") => {
                let edit = s == "tone.edit";
                let mut op = if edit {
                    a.adjustment
                } else {
                    ToneAdjustment::preset(s)
                }
                .ok_or_else(bad)?;
                if !arg.is_empty() {
                    let values = arg
                        .split_whitespace()
                        .map(str::parse::<i32>)
                        .collect::<Result<Vec<_>, _>>()
                        .map_err(|_| bad())?;
                    op = op.with_values(&values).ok_or_else(bad)?;
                }
                if edit {
                    e.edit_tone_layer(op)
                } else {
                    e.add_tone_layer(op, l)
                }
            }
            _ => return Err(bad()),
        };
        if ok
            && matches!(id, "mask.remove" | "mask.apply")
            && self.mask_overlay == Some((self.doc().id(), self.doc().page_index(), a.id))
        {
            self.mask_overlay = None;
        }
        if ok && self.preview == Preview::Mask {
            if !self.doc().current().mask {
                self.preview_mode(Preview::Normal)
                    .map_err(|err| err.to_string())?
            }
            self.e.invalidate();
        }
        Ok(ok)
    }
}
