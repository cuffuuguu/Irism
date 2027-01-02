//! Resolve menu links before creating the native popup. Every terminal item
//! maps to a single command; opening a fly-out never performs that command.
use super::*;
mod blend_preview;
fn caption(item: &Item) -> String {
    let shortcut = match item.key.as_str() {
        "file.new" => "N",
        "file.open" => "O",
        "file.close" => "C",
        "file.save" => "S",
        "file.saveas" => "A",
        "file.exit" => "X",
        "menu.recent" => "F",
        "menu.copies" => "R",
        "menu.read" => "I",
        "menu.export" => "W",
        "undo" => "U",
        "redo" => "R",
        "cut" => "X",
        "copy" => "C",
        "paste" => "P",
        "menu.transform" => "A",
        "sel.all" => "A",
        "sel.none" => "D",
        "sel.reselect" => "R",
        "sel.invert" => "I",
        "sel.grow" => "E",
        "sel.shrink" => "U",
        "menu.documents" => "V",
        "menu.workspaces" => "W",
        "desk.bar" => "A",
        "menu.quick" => "Q",
        "desk.tools" => "T",
        "ws.toggle.0" => "S",
        "ws.toggle.1" => "P",
        "ws.toggle.2" => "B",
        "ws.toggle.3" => "G",
        "ws.toggle.4" => "O",
        "ws.toggle.5" => "R",
        "ws.toggle.6" => "L",
        "ws.toggle.7" => "C",
        "ws.toggle.8" => "Z",
        "ws.toggle.9" => "F",
        "ws.toggle.10" => "J",
        "ws.toggle.11" => "X",
        "ws.toggle.12" => "U",
        "ws.toggle.13" => "Y",
        "menu.brush" => "D",
        "layer.find" => "H",
        "layer.properties" => "E",
        "desk.history" => "I",
        "menu.assets" => "M",
        "desk.tabs" => "K",
        "menu.actions" => "N",
        _ => "",
    };
    let mut title = item.title.trim_end_matches('…').replace('&', "&&");
    if !shortcut.is_empty() {
        title.push_str(&format!("(&{shortcut})"))
    }
    if item.value.is_some() || item.title.ends_with('…') {
        title.push('…')
    }
    if !item.shortcut.is_empty() {
        title.push('\t');
        title.push_str(&item.shortcut)
    }
    title
}
pub(super) unsafe fn tree(
    menus: &[Menu],
    key: &str,
    seen: &mut Vec<String>,
    items: &mut Vec<Item>,
) -> Option<HMENU> {
    let menu = menus.iter().find(|m| m.key == key)?;
    if seen.len() >= 6 || seen.iter().any(|s| s == key) || menu.items.is_empty() {
        return None;
    }
    let handle = CreatePopupMenu();
    if handle.is_null() {
        return None;
    }
    seen.push(key.into());
    let mut count = 0;
    for item in &menu.items {
        let mut flags =
            if item.checked { MF_CHECKED } else { 0 } | if item.enabled { 0 } else { MF_GRAYED };
        let mut title = caption(item);
        let id = if let Some(child) = item.key.strip_prefix("menu.") {
            let Some(submenu) = tree(menus, child, seen, items) else {
                continue;
            };
            flags |= MF_POPUP;
            title = title.trim_end_matches('…').into();
            submenu as usize
        } else {
            items.push(item.clone());
            items.len()
        };
        if item.divider && count != 0 {
            AppendMenuW(handle, MF_SEPARATOR, 0, null_mut());
        }
        if AppendMenuW(handle, flags, id, wide(&title).as_ptr()) != 0 {
            count += 1
        } else if flags & MF_POPUP != 0 {
            DestroyMenu(id as HMENU);
        }
    }
    seen.pop();
    if count == 0 {
        DestroyMenu(handle);
        None
    } else {
        Some(handle)
    }
}
pub unsafe fn choose(h: HWND, menus: &[Menu], key: &str, pos: Option<POINT>) -> Option<Item> {
    choose_impl(None, h, menus, key, pos)
}
pub(super) unsafe fn choose_for_canvas(
    app: &App, h: HWND, menus: &[Menu], key: &str, pos: Option<POINT>,
) -> Option<Item> {
    choose_impl(Some(app), h, menus, key, pos)
}
unsafe fn choose_impl(
    app: Option<&App>, h: HWND, menus: &[Menu], key: &str, pos: Option<POINT>,
) -> Option<Item> {
    let mut items = vec![];
    let m = tree(menus, key, &mut vec![], &mut items)?;
    let mut p = pos.unwrap_or_default();
    if pos.is_none() {
        GetCursorPos(&mut p);
    } else {
        ClientToScreen(h, &mut p);
    }
    let index = if let Some(a) = app {
        blend_preview::track(a, h, m, p, &items)
    } else {
        crate::menu_skin::track(h, m, p)
    };
    if index < 1 {
        return None;
    }
    items.get(index as usize - 1).cloned()
}
impl App {
    pub(super) fn all_menus(&self) -> Vec<Menu> {
        let mut menus = self.work.menus();
        if let Some(m) = menus.iter_mut().find(|m| m.key == "favorites") {
            m.add("favorite.groups", stage_brushes::title(self.work.lang())).divider = true;
        }
        if self.work.doc().current().kind == Kind::Glaze {
            menus.push(self.work.glaze_menu());
        }
        let l = self.work.lang();
        if let Some(m) = menus.iter_mut().find(|m| m.key == "comic") { m.add("comic.story", l.text("情節編輯器…", "ストーリーエディター…", "Story editor…")).divider = true; }
        for id in ["recent", "documents", "recovery"] {
            if let Some(menu) = self.document_menu(id) {
                menus.push(menu)
            }
        }
        menus.push(self.spaces.menu(l,|p| self.palette_checked(p)));
        let mut win = Menu::new("settings", l.text("視窗", "ウィンドウ", "Window"));
        win.add("menu.documents", l.text("畫布", "キャンバス", "Canvases"));
        self.secondary_menu(&mut win);
        win.add(
            "menu.workspaces",
            l.text("工作區", "ワークスペース", "Workspaces"),
        );
        win.add("menu.pages",migration::tr(l,["作品與頁面","作品与页面","作品・ページ管理","Projects and pages","작품 및 페이지"]));
        win.mark(
            "desk.bar",
            l.text("命令列", "コマンドバー", "Command bar"),
            self.flow.commands,
        )
        .divider = true;
        win.add(
            "menu.quick",
            l.text("快速存取", "クイックアクセス", "Quick access"),
        )
        .shortcut = "F3".into();
        win.mark(
            "desk.tools",
            l.text("工具", "ツール", "Tool strip"),
            self.flow.tools,
        )
        .divider = true;
        let pane = |win: &mut Menu, p: Pane, split: bool| {
            win.mark(&format!("ws.toggle.{}", p as usize), p.title(l), self.palette_checked(p))
                .divider = split;
        };
        pane(&mut win, Pane::Brush, false);
        pane(&mut win, Pane::Properties, false);
        pane(&mut win, Pane::Sizes, false);
        win.add(
            "menu.brush",
            l.text("輔助工具詳細", "サブツール詳細", "Sub tool details"),
        );
        for (n, p) in [
            Pane::Wheel,
            Pane::Sliders,
            Pane::Swatches,
            Pane::Intermediate,
            Pane::Approximate,
            Pane::ColorHistory,
            Pane::Mixing,
        ]
        .into_iter()
        .enumerate()
        {
            pane(&mut win, p, n == 0)
        }
        pane(&mut win, Pane::Layers, true);
        win.add(
            "layer.find",
            l.text("圖層檢索…", "レイヤー検索…", "Find layers…"),
        );
        win.add(
            "layer.properties",
            l.text("圖層屬性…", "レイヤープロパティ…", "Layer properties…"),
        );
        pane(&mut win, Pane::Navigator, true);
        pane(&mut win, Pane::SubView, false);
        win.mark(
            "desk.history",
            l.text("歷史記錄", "ヒストリー", "History"),
            self.history && self.painter() && !self.focus && self.spaces.current.pane_visible(Pane::Layers),
        ).divider=true;
        win.add(
            "menu.actions",
            l.text("自動動作", "オートアクション", "Auto actions"),
        );
        pane(&mut win, Pane::Info, false);
        win.add(
            "brush.library",
            l.text("筆刷庫…", "ブラシライブラリ…", "Brush library…"),
        );
        win.add("brush.studio", brush_palette::editor_title(l));
        win.add("brush.manage_reset", brush_palette::reset_title(l));
        let (library, imported) = match l {
            Lang::ZhHans => ("素材库", "导入的素材…"),
            Lang::Ko => ("소재 라이브러리", "가져온 소재…"),
            _ => (
                l.text("素材庫", "素材ライブラリ", "Asset library"),
                l.text("匯入的素材…", "読み込んだ素材…", "Imported assets…"),
            ),
        };
        let mut assets = Menu::new("assets", library);
        win.add("menu.assets", &assets.title).divider=true;
        assets.add("assets.place", imported);
        menus.push(assets);
        win.add("menu.flow", migration::tr(l, ["工作區設定", "工作区设置", "ワークスペース設定", "Workspace settings", "작업 공간 설정"]));
        win.mark("desk.guide.toggle", migration::tr(l, [
            "人偶與構圖", "人偶与构图", "人形と構図", "Figures and composition", "인형과 구도",
        ]), self.guide_enabled());
        win.add("menu.coach",l.text("試筆與試色", "試し描きと色", "Practice"));
        win.add("menu.scene",l.text("3D 參考與構圖","3D 参照と構図","3D reference and composition"));
        win.mark(
            "view.focus",
            l.text(
                "顯示所有面板",
                "すべてのパレットを表示",
                "Show all palettes",
            ),
            !self.focus,
        )
        .shortcut = "Tab".into();
        if let Some(item)=win.items.last_mut(){item.divider=true}
        win.mark(
            "desk.title",
            l.text("隱藏標題列", "タイトルバーを隠す", "Hide title bar"),
            self.flow.borderless,
        )
        .shortcut = "Shift+Tab".into();
        win.mark(
            "desk.tabs",
            l.text(
                "始終顯示畫布索引標籤",
                "キャンバスタブを常に表示",
                "Always show tabs",
            ),
            self.flow.tabs,
        );
        let mut docks=Menu::new("palette-dock",migration::tr(l,["面板 Dock","面板停靠栏","パレットドック","Palette docks","팔레트 독"]));
        for (idx,name) in [
            ["左側","左侧","左端","Left","왼쪽"],
            ["左內側","左内侧","左内側","Inner left","왼쪽 안쪽"],
            ["右內側","右内侧","右内側","Inner right","오른쪽 안쪽"],
            ["右側","右侧","右端","Right","오른쪽"]
        ].into_iter().enumerate(){
            let col=&self.spaces.current.columns[idx];
            let exists=!col.stack.is_empty();
            docks.mark(&format!("ws.column.{idx}"),migration::tr(l,name),exists && !col.collapsed && self.painter() && !self.focus).enabled=exists;
        }
        docks.add("ws.collect",migration::tr(l,["收回所有浮動面板","收回所有浮动面板","すべてのパレットをドッキング","Dock all floating panels","모든 팔레트 고정"])).enabled=!self.spaces.current.floating.is_empty();
        win.add("menu.palette-dock",&docks.title);
        menus.push(docks);
        win.add(
            "menu.preferences",
            l.text("環境設定", "環境設定", "Preferences"),
        )
        .divider = true;
        let mut copies = Menu::new("copies", l.text("儲存複製", "複製を保存", "Save a copy"));
        copies.add(
            "file.copy",
            l.text("Irism 原生副本…", "Irism 形式（.irsp）…", "Irism copy…"),
        );
        if let Some(format) = self.work.e.source_format() {
            let title = l.text("保留來源圖層結構", "元のレイヤー構造を保持", "Preserve source layers");
            copies.add("out.source", &format!("{title} ({format})…"));
        }
        copies.add("out.clip", "CLIP STUDIO PAINT (.clip)…");
        copies.add("out.psd", "Photoshop (.psd)…");
        copies.add("out.psb", if l == Lang::Ja { "Photoshop ビッグドキュメント（.psb）…" } else { "Photoshop Big (.psb)…" });
        let mut import = Menu::new("read", l.text("讀取", "読み込み", "Import"));
        import.add("assets.place", imported);
        import.add(
            "file.place",
            l.text("圖片為新圖層…", "画像を新規レイヤーとして読み込む…", "Image as layer…"),
        );
        import.add(
            "brush.import",
            l.text(
                "筆刷與筆刷組…",
                "ブラシ・ブラシセット…",
                "Brush / brush set…",
            ),
        );
        import.add(
            "file.proof",
            l.text("印刷描述檔…", "色校正用プロファイル…", "Print profile…"),
        );
        let mut correction = Menu::new(
            "line_corrections",
            l.text("修正線稿", "線画修正", "Line adjustments"),
        );
        for (cmd, title) in [
            (
                "line.foreground",
                l.text(
                    "將線色變更為描繪色",
                    "線の色を描画色に",
                    "Use foreground for ink",
                ),
            ),
            (
                "luma.opacity",
                l.text(
                    "將輝度轉為透明度",
                    "輝度を透明度に変換",
                    "Luminance to opacity",
                ),
            ),
            (
                "fx.white_alpha",
                l.text("移除紙白…", "用紙の白を除去…", "Remove white paper…"),
            ),
        ] {
            correction.add(cmd, title);
        }
        let mut print = Menu::new("print", l.text("列印設定", "印刷設定", "Print setup"));
        print.add(
            "file.pagesetup",
            l.text("紙張、方向及邊距…", "用紙と余白…", "Paper and margins…"),
        );
        print.mark(
            "file.fitpage",
            l.text("符合紙張", "用紙に合わせる", "Fit to printable area"),
            !self.printer.actual,
        );
        print.mark(
            "file.actual",
            l.text(
                "依作品 dpi 列印原寸",
                "原寸で印刷",
                "Actual size at document dpi",
            ),
            self.printer.actual,
        );
        let mut cursor = Menu::new(
            "cursor",
            l.text("筆刷游標", "ブラシカーソル", "Brush cursor"),
        );
        use pointer_preview::Style;
        for (id, label, style) in [
            (
                "cursor.shape",
                l.text("筆尖輪廓", "ブラシ先端の形状", "Tip outline"),
                Style::Shape,
            ),
            (
                "cursor.round",
                l.text("筆刷尺寸圓圈", "ブラシサイズの円", "Brush size circle"),
                Style::Round,
            ),
            (
                "cursor.cross",
                l.text("十字準星", "十字", "Crosshair"),
                Style::Cross,
            ),
        ] {
            cursor.mark(id, label, self.flow.cursor == style);
        }
        for m in &mut menus {
            if m.key=="view.profile" {
                m.add("proof.inspect",spectrum_ui::proof_title(l));
                m.items.rotate_right(1);
            }
            spatial_fill::menu(self, m);
            if m.key == "layer_choose" {
                let item = m.add("layer.pick_here", migration::tr(l, [
                    "從畫布選取圖層…", "从画布选择图层…", "キャンバスからレイヤーを選択…",
                    "Pick layer on canvas…", "캔버스에서 레이어 선택…",
                ]));
                item.enabled = !self.work.e.quick_mask();
                item.shortcut = migration::tr(l, [
                    "Ctrl+Shift+點擊", "Ctrl+Shift+单击", "Ctrl+Shift+クリック",
                    "Ctrl+Shift+click", "Ctrl+Shift+클릭",
                ]).into();
                m.items.rotate_right(1);
            }
            if m.key == "layer" && self.work.e.source_format().is_some() {
                m.add("layer.retouch_top", l.text("在最上方新增補筆層", "一番上に加筆用レイヤーを追加", "Add retouch layer on top"));
                if self.work.e.can_adjust_clip_gradient() {
                    m.add("layer.clip_gradient", l.text("調整 CLIP 漸層…", "CLIP グラデーションを調整…", "Adjust CLIP gradient…"));
                    m.items.rotate_right(2);
                } else {
                    m.items.rotate_right(1);
                }
            }
            if m.key == "pages" { m.add("page.spread", l.text("合併跨頁作畫與拆頁…", "見開きで描画・分割…", "Draw across spread and split…")); }
            if m.key == "pages" { m.add("page.team", l.text("離線合併團隊副本…", "チームのコピーをオフラインで統合…", "Merge team copies offline…")); }
            if m.key == "export" {
                m.add(
                    "public.showcase",
                    l.text(
                        "公開展示版・水印與藝術顆粒…",
                        "公開用画像・透かしと質感…",
                        "Showcase · Watermark and grain…",
                    ),
                )
                .divider = true;
                m.add(
                    "public.png",
                    l.text(
                        "展示副本・隱形作者 ID（PNG）…",
                        "公開用 PNG に作者 ID を埋め込む…",
                        "Public PNG with invisible author ID…",
                    ),
                )
                .divider = true;
                m.add(
                    "public.read",
                    l.text(
                        "讀取圖片作者 ID…",
                        "画像の作者 ID を読み取る…",
                        "Read image author ID…",
                    ),
                );
            }
            if m.key == "settings" {
                m.add(migration::COMMAND, migration::menu_title(l));
                m.items.rotate_right(1);
                m.add("menu.cursor", &cursor.title).divider = true;
                m.key = "preferences".into();
                m.add(
                    "device",
                    l.text(
                        "切換 Windows Ink／WinTab",
                        "入力方式を変更",
                        "Toggle Ink / WinTab",
                    ),
                )
                .shortcut = "F6".into();
                m.add(
                    "device.auto",
                    l.text(
                        "自動選擇筆壓來源",
                        "筆圧入力を自動選択",
                        "Automatic pen input",
                    ),
                )
                .shortcut = "Shift+F6".into();
                m.add("device.setup",onboarding::replay_title(l));
                m.add(resources::COMMAND,&format!("{}…",resources::title(l)));
                m.add("device.calibrate",l.text("試筆與校正…","試し描きと調整…","Test and calibrate pen…"));
                m.add("device.profiles",l.text("筆與裝置設定檔…","ペンとデバイスのプロファイル…","Pen and device profiles…"));
                m.add("device.buttons",l.text("筆鍵與畫布操作…","ペンとキャンバス操作…","Pen and canvas controls…"));
                m.add("spectrum.settings",spectrum_ui::settings_name(l));
            }
            if m.key == "file" {
                for item in &mut m.items {
                    match item.key.as_str() {
                        "file.revert" => item.enabled = self.origin.is_some(),
                        "file.place" => {
                            item.key = "menu.read".into();
                            item.title = import.title.clone();
                        }
                        "file.export" => {
                            item.key = "menu.export".into();
                            item.title = l.text("匯出交稿副本", "書き出し", "Export").into()
                        }
                        "out.psd" => {
                            item.key = "menu.copies".into();
                            item.title = copies.title.clone()
                        }
                        _ => (),
                    }
                }
                m.items.retain(|i| i.key != "out.clip");
                // Keep the migration action visible without opening a fly-out.
                let at = m.items.iter().position(|i| i.key == "menu.read").unwrap_or(0);
                m.add(migration::COMMAND, migration::menu_title(l)).divider = true;
                m.items[at..].rotate_right(1);
                m.add(migration::handbook::COMMAND, migration::handbook::title(l));
                m.items[at+1..].rotate_right(1);
                m.add("device.setup",migration::tr(l,["開始學習…","开始学习…","初期設定をやり直す…","Start learning…","초기 설정 다시 실행…"]));
                m.items[at+2..].rotate_right(1);
                m.add("menu.print", &print.title).divider = true;
                m.add("file.print", printing::print_title(l)).shortcut = "Ctrl+P".into();
                m.add("file.print_order", printing::order_title(l)).enabled =
                    self.work.doc().page_count() > 1;
                m.add(
                    "menu.preferences",
                    l.text("環境設定", "環境設定", "Preferences"),
                )
                .divider = true;
                m.add(
                    "menu.bar",
                    l.text("設定命令列", "コマンドバー設定", "Command bar settings"),
                );
                m.add(
                    "keys.custom",
                    l.text("捷徑鍵設定…", "ショートカット設定…", "Keyboard shortcuts…"),
                )
                .shortcut = "Ctrl+Shift+Alt+K".into();
                m.add(
                    "about",
                    match l {
                        Lang::Zh => "關於 Irism…",
                        Lang::ZhHans => "关于 Irism…",
                        Lang::Ko => "Irism 정보…",
                        Lang::Ja => "Irism について…",
                        Lang::En => "About Irism…",
                    },
                )
                .divider = true;
                m.add(
                    "file.exit",
                    l.text("結束 Irism", "Irism を終了", "Exit Irism"),
                )
                .shortcut = "Ctrl+Q".into();
            }
            if m.key == "edit" {
                m.add(
                    "canvas.scale",
                    l.text(
                        "變更圖像解析度…",
                        "画像解像度を変更…",
                        "Change image resolution…",
                    ),
                )
                .divider = true;
                m.add(
                    "canvas.size",
                    l.text(
                        "變更畫布尺寸…",
                        "キャンバスサイズ変更…",
                        "Change canvas size…",
                    ),
                );
                m.add(
                    "crop",
                    l.text(
                        "使畫布符合選擇範圍",
                        "選択範囲に合わせる",
                        "Crop to selection",
                    ),
                )
                .enabled = self.work.e.selection().is_some();
            }
        }
        let mut help=migration::handbook::menu(l);
        help.add(pen_keys::guide::COMMAND, pen_keys::guide::title(l));
        help.items[1..].rotate_right(1);
        self.updates.menu(&mut help,l);
        menus.push(help);
        menus.extend([win, copies, import, print, correction, cursor]);
        self.flow_menus(&mut menus);
        menus.push(self.group_menu());
        self.assistance_menus(&mut menus);
        for group in &mut menus {
            self.transform_menu(group)
        }
        self.vector_menus(&mut menus);
        self.liquify_menus(&mut menus);
        menus
    }
}
