use super::*;

impl Studio {
    pub(in crate::studio) fn view_menus(&self, menus: &mut Vec<Menu>) {
        let lang = self.lang();
        let tr = |zh, ja, en| lang.text(zh, ja, en);
        let p = &self.prefs.view;
        let a = &self.view;

        let mut m = Menu::new("view", tr("檢視", "表示", "View"));
        m.add(
            "menu.view.rotate",
            tr("旋轉・反轉(V)", "回転・反転", "Rotate / flip"),
        );
        m.add("view.in", tr("放大(I)", "拡大", "Zoom in"));
        m.add("view.out", tr("縮小(O)", "縮小", "Zoom out"));
        m.add("view.actual", "100%");
        m.add("view.double", "200%");
        m.add("view.fit", tr("整體顯示(W)", "全体表示", "Fit to screen"));
        m.add(
            "view.center",
            tr(
                "重置顯示位置(S)",
                "表示位置をリセット",
                "Reset view position",
            ),
        );
        m.add(
            "view.optimize",
            tr("最佳化顯示(F)", "最適化表示", "Fit at a sharp zoom level"),
        );
        m.add("view.print", tr("列印尺寸(Z)", "印刷サイズ", "Print size"));
        m.field(
            "view.screen_dpi",
            tr(
                "螢幕解析度 (dpi)",
                "ディスプレイ解像度 (dpi)",
                "Monitor resolution (dpi)",
            ),
            p.screen_dpi,
        );
        m.mark(
            "view.scrollbars",
            tr("捲軸(B)", "スクロールバー", "Scroll bars"),
            p.scrollbars,
        )
        .divider = true;
        m.mark(
            "view.border",
            tr(
                "選擇範圍的邊界線(E)",
                "選択範囲の境界線",
                "Selection border",
            ),
            p.border,
        );
        m.mark(
            "view.launcher",
            tr(
                "選擇範圍啟動器(L)",
                "選択範囲ランチャー",
                "Selection launcher",
            ),
            p.launcher,
        );
        m.add(
            "menu.view.quick",
            tr(
                "設定選擇範圍啟動器(H)",
                "選択範囲ランチャーの設定",
                "Configure selection launcher",
            ),
        );
        m.mark("view.grid", tr("柵格(G)", "グリッド", "Grid"), a.grid)
            .divider = true;
        m.mark("view.rulers", tr("尺標(R)", "ルーラー", "Rulers"), p.rulers);
        m.add(
            "menu.view.grid_settings",
            tr(
                "設定柵格・尺標(N)",
                "グリッド・ルーラーの設定",
                "Grid and ruler settings",
            ),
        );
        m.add("menu.view.guide_settings", tr("輔助線", "ガイド", "Guides"));
        m.mark(
            "menu.view.symmetry",
            tr("對稱尺", "対称定規", "Symmetry ruler"),
            a.symmetry.enabled,
        );
        m.mark(
            "menu.view.perspective",
            tr("透視尺", "パース定規", "Perspective rulers"),
            a.perspective.visible || a.perspective.enabled && a.snap_enabled,
        );
        m.mark(
            "view.trim",
            tr(
                "十字規矩線・基本框架(M)",
                "トンボ・基本枠",
                "Crop marks and inner border",
            ),
            a.trim,
        );
        m.field(
            "view.trim_settings",
            tr(
                "出血、基本框內縮、安全距離 (mm)",
                "裁ち落とし・基本枠余白・安全余白 (mm)",
                "Bleed, inner border, safe margin (mm)",
            ),
            {
                let [b, i, s] = self.margins_mm();
                format!("{b} {i} {s}")
            },
        );
        m.mark(
            "view.safety",
            tr("安全線(4)", "セーフライン", "Safe area"),
            a.safety,
        );
        m.mark(
            "view.webtoon",
            tr("Webtoon 顯示框(5)", "Webtoon 表示枠", "Webtoon viewport"),
            a.webtoon,
        );
        m.add(
            "view.webtoon_fit",
            tr(
                "Webtoon 符合寬度並移到頂端",
                "Webtoon の幅を合わせて先頭へ",
                "Webtoon · fit width and go to top",
            ),
        );
        let [w, h] = a.webtoon_size;
        m.field(
            "view.webtoon_settings",
            tr(
                "Webtoon 顯示框的設定(6)　寬、高 (px)",
                "Webtoon 表示枠の設定　幅・高さ (px)",
                "Webtoon viewport width, height (px)",
            ),
            format!("{w} {h}"),
        );
        m.mark(
            "view.checkers",
            tr("紙張(Y)", "用紙", "Paper"),
            !self.checkers || self.preview == Preview::Proof,
        )
        .enabled = self.preview != Preview::Proof;
        m.mark(
            "view.helpers",
            tr(
                "顯示參考與練習層",
                "参照と練習を表示",
                "Show reference and practice layers",
            ),
            self.helpers && self.preview != Preview::Proof,
        )
        .enabled = self.preview != Preview::Proof;
        m.add(
            "view.focus",
            tr("隱藏面板", "パレットを隠す", "Hide panels"),
        );
        m.add("menu.view.align", tr("對齊(P)", "スナップ", "Snap"))
            .divider = true;
        m.add(
            "menu.view.profile",
            tr("色彩設定檔(Q)", "カラープロファイル", "Colour profile"),
        )
        .divider = true;
        menus.push(m);
        menus.push(self.symmetry_menu());
        menus.push(self.perspective_menu());

        let mut m = Menu::new(
            "view.rotate",
            tr("旋轉・反轉", "回転・反転", "Rotate / flip"),
        );
        m.add(
            "view.left",
            tr("向左旋轉 15°", "左に 15° 回転", "Rotate left 15°"),
        );
        m.add(
            "view.right",
            tr("向右旋轉 15°", "右に 15° 回転", "Rotate right 15°"),
        );
        m.add(
            "view.left90",
            tr("向左旋轉 90°", "左に 90° 回転", "Rotate left 90°"),
        );
        m.add(
            "view.right90",
            tr("向右旋轉 90°", "右に 90° 回転", "Rotate right 90°"),
        );
        m.add("view.180", tr("旋轉 180°", "180° 回転", "Rotate 180°"));
        m.field(
            "view.angle",
            tr("指定旋轉角度", "回転角度を指定", "Set rotation angle"),
            format!("{:.1}", self.angle),
        );
        m.mark(
            "view.flip",
            tr("左右反轉", "左右反転", "Flip horizontally"),
            self.mirror_x,
        )
        .divider = true;
        m.mark(
            "view.flip_y",
            tr("上下反轉", "上下反転", "Flip vertically"),
            a.mirror_y,
        );
        m.add(
            "view.reset",
            tr(
                "重設旋轉與反轉",
                "回転・反転をリセット",
                "Reset rotation and flips",
            ),
        )
        .divider = true;
        menus.push(m);

        let mut m = Menu::new(
            "view.quick",
            tr("選擇範圍啟動器", "選択範囲ランチャー", "Selection launcher"),
        );
        let single = p.launcher_buttons().filter(|&on| on).count() == 1;
        for (i, (key, on)) in QUICK_COMMANDS.into_iter().zip(p.launcher_buttons()).enumerate() {
            if let Some(item) = menus.iter().flat_map(|m| &m.items).find(|it| it.key == key) {
                m.mark(&format!("view.quick.{i}"), &item.title, on)
                    .enabled = !single || !on;
            }
        }
        m.add(
            "view.quick.reset",
            tr("還原預設按鈕", "初期設定に戻す", "Reset buttons"),
        )
        .divider = true;
        menus.push(m);

        let mut m = Menu::new(
            "view.grid_settings",
            tr("柵格・尺標", "グリッド・ルーラー", "Grid and rulers"),
        );
        m.field(
            "view.grid_spacing",
            tr(
                "間隔 (px)、分割數 (1–64)",
                "間隔 (px)・分割数 (1–64)",
                "Gap (px), subdivisions (1–64)",
            ),
            format!("{} {}", p.spacing, p.divisions),
        );
        let unit = if p.millimeters { "mm" } else { "px" };
        let [x, y] = a.origin.map(|v| v / self.guide_units());
        m.field(
            "view.origin",
            &format!(
                "{} X, Y ({unit})",
                tr("設定原點", "原点の設定", "Set origin")
            ),
            format!("{x} {y}"),
        );
        m.add(
            "view.origin_zero",
            tr("原點設為左上角", "原点を左上に", "Origin at top left"),
        );
        m.add(
            "view.origin_center",
            tr("原點設為畫布中心", "原点を中央に", "Origin at centre"),
        );
        m.mark(
            "view.px",
            tr(
                "尺標單位　像素",
                "ルーラー単位　ピクセル",
                "Rulers in pixels",
            ),
            !p.millimeters,
        )
        .divider = true;
        m.mark(
            "view.mm",
            tr(
                "尺標單位　毫米",
                "ルーラー単位　ミリ",
                "Rulers in millimetres",
            ),
            p.millimeters,
        );
        menus.push(m);

        let mut m = Menu::new("view.guide_settings", tr("輔助線", "ガイド", "Guides"));
        m.mark(
            "view.guides",
            tr("顯示輔助線", "ガイドを表示", "Show guides"),
            a.show_guides,
        );
        m.mark(
            "view.guide_lock",
            tr("鎖定輔助線", "ガイドをロック", "Lock guides"),
            a.lock_guides,
        );
        for (key, title, dim) in [
            (
                "view.guide_x",
                tr(
                    "新增垂直輔助線 X",
                    "垂直ガイドを追加 X",
                    "New vertical guide X",
                ),
                self.doc().width(),
            ),
            (
                "view.guide_y",
                tr(
                    "新增水平輔助線 Y",
                    "水平ガイドを追加 Y",
                    "New horizontal guide Y",
                ),
                self.doc().height(),
            ),
        ] {
            m.field(
                key,
                &format!("{title} ({unit})"),
                (dim as f32 * 0.5 - a.origin[usize::from(key == "view.guide_y")])
                    / self.guide_units(),
            )
            .enabled = !a.lock_guides && a.guides.len() < GUIDE_LIMIT;
        }
        m.add(
            "view.guide_clear",
            tr("清除輔助線", "ガイドを消去", "Clear guides"),
        )
        .enabled = !a.lock_guides && !a.guides.is_empty();
        menus.push(m);

        let mut m = Menu::new("view.align", tr("對齊", "スナップ", "Snap"));
        m.mark(
            "view.snap",
            tr("啟用對齊", "スナップを有効化", "Enable snapping"),
            a.snap_enabled,
        );
        m.mark(
            "view.snap_grid",
            tr("對齊柵格", "グリッドにスナップ", "Snap to grid"),
            a.snap_grid,
        )
        .divider = true;
        m.mark(
            "view.snap_guides",
            tr("對齊輔助線", "ガイドにスナップ", "Snap to guides"),
            a.snap_guides,
        );
        m.mark(
            "view.snap_frame",
            tr(
                "對齊裁切線、基本框與安全線",
                "仕上がり枠・基本枠・安全線にスナップ",
                "Snap to trim, inner border and safe area",
            ),
            a.snap_frame,
        );
        m.mark(
            "view.snap_canvas",
            tr(
                "對齊畫布邊緣、中心",
                "キャンバスの端と中央にスナップ",
                "Snap to canvas edges and centre",
            ),
            a.snap_canvas,
        );
        m.field(
            "view.snap_distance",
            tr(
                "對齊距離 (1–32)",
                "スナップ距離 (1–32)",
                "Snap distance (1–32)",
            ),
            p.snap_distance,
        )
        .divider = true;
        menus.push(m);

        let mut m = Menu::new(
            "view.profile",
            tr("色彩設定檔", "カラープロファイル", "Colour profile"),
        );
        for mode in Preview::ALL {
            m.mark(
                &format!("view.{}", mode.code()),
                mode.title(lang),
                mode == self.preview,
            )
            .divider = mode == Preview::Greyscale;
            if mode==Preview::Proof {
                m.mark("view.gamut",self.gamut_title(),self.gamut_warning_visible()).enabled=matches!(self.preview,Preview::Normal|Preview::Proof);
            }
        }
        if let Some(canvas) = menus.iter().find(|m| m.key == "canvas") {
            m.items.extend(
                canvas
                    .items
                    .iter()
                    .filter(|i| {
                        matches!(i.key.as_str(), "file.proof" | "proof.default")
                            || i.key.starts_with("intent.")
                    })
                    .cloned(),
            );
        }
        menus.push(m);
    }
}
