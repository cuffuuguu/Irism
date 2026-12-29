//! Resolve menu links before creating the native popup. Every terminal item
//! maps to a single command; opening a fly-out never performs that command.
use super::*;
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
unsafe fn tree(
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
    let mut items = vec![];
    let m = tree(menus, key, &mut vec![], &mut items)?;
    let mut p = pos.unwrap_or_default();
    if pos.is_none() {
        GetCursorPos(&mut p);
    } else {
        ClientToScreen(h, &mut p);
    }
    let index = TrackPopupMenu(
        m,
        TPM_NONOTIFY | TPM_RETURNCMD | TPM_RIGHTBUTTON,
        p.x,
        p.y,
        0,
        h,
        null_mut(),
    );
    DestroyMenu(m);
    if index < 1 {
        return None;
    }
    items.get(index as usize - 1).cloned()
}
impl App {
    pub(super) fn all_menus(&self) -> Vec<Menu> {
        let mut menus = self.work.menus();
        if self.work.doc().current().kind == Kind::Glaze {
            menus.push(self.work.glaze_menu());
        }
        let l = self.work.lang();
        for id in ["recent", "documents", "recovery"] {
            if let Some(menu) = self.document_menu(id) {
                menus.push(menu)
            }
        }
        menus.push(self.spaces.menu(l));
        let mut win = Menu::new("settings", l.text("視窗", "ウィンドウ", "Window"));
        win.add("menu.documents", l.text("畫布", "キャンバス", "Canvases"));
        win.add(
            "menu.workspaces",
            l.text("工作區", "ワークスペース", "Workspaces"),
        );
        win.add("menu.flow", l.text("工作流程", "ワークフロー", "Workflows"));
        win.add(
            "menu.coach",
            l.text("試筆與試色", "試し描きと色", "Practice"),
        );
        win.add(
            "menu.scene",
            l.text(
                "3D 參考與構圖",
                "3D 参照と構図",
                "3D reference and composition",
            ),
        );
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
            let active = !self.spaces.current.hidden.contains(&p)
                && self
                    .spaces
                    .current
                    .column(p)
                    .is_none_or(|idx| !self.spaces.current.columns[idx].collapsed);
            win.mark(&format!("ws.toggle.{}", p as usize), p.title(l), active)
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
            l.text("圖層屬性…", "レイヤー設定…", "Layer properties…"),
        );
        pane(&mut win, Pane::Navigator, true);
        pane(&mut win, Pane::SubView, false);
        win.mark(
            "desk.history",
            l.text("歷史記錄", "ヒストリー", "History"),
            self.history,
        );
        win.add(
            "menu.actions",
            l.text("自動動作", "オートアクション", "Auto actions"),
        );
        pane(&mut win, Pane::Info, false);
        win.add(
            "brush.library",
            l.text("筆刷庫…", "ブラシライブラリ…", "Brush library…"),
        );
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
        win.add(
            "menu.preferences",
            l.text("環境設定", "環境設定", "Preferences"),
        )
        .divider = true;
        let mut copies = Menu::new("copies", l.text("儲存複製", "複製を保存", "Save a copy"));
        copies.add(
            "file.copy",
            l.text("Irism 原生副本…", "Irism コピー…", "Irism copy…"),
        );
        copies.add("out.clip", "CLIP STUDIO PAINT (.clip)…");
        copies.add("out.psd", "Photoshop (.psd)…");
        copies.add("out.psb", "Photoshop Big (.psb)…");
        let mut import = Menu::new("read", l.text("讀取", "読み込み", "Import"));
        import.add(
            "file.place",
            l.text("圖片為新圖層…", "画像を新規レイヤーに…", "Image as layer…"),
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
            l.text("印刷描述檔…", "プルーフプロファイル…", "Print profile…"),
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
                m.add("menu.print", &print.title).divider = true;
                m.add(
                    "file.print",
                    l.text(
                        "列印目前頁面…",
                        "現在のページを印刷…",
                        "Print current page…",
                    ),
                )
                .shortcut = "Ctrl+P".into();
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
        menus.extend([win, copies, import, print, correction, cursor]);
        self.flow_menus(&mut menus);
        self.assistance_menus(&mut menus);
        for group in &mut menus {
            self.transform_menu(group)
        }
        self.liquify_menus(&mut menus);
        menus
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_submenus_have_terminal_commands_and_stay_local() {
        let mut a =
            App::init(std::env::temp_dir().join(format!("irism-native-{}", blank().doc().id())));
        for lang in [Lang::Zh, Lang::Ja, Lang::En] {
            a.work.prefs.lang = lang;
            let menus = a.all_menus();
            for key in [
                "file",
                "edit",
                "settings",
                "layer",
                "view",
                "filter",
                "brush",
                "workspaces",
                "keys",
                "flow",
            ] {
                let mut commands = vec![];
                unsafe {
                    let handle = tree(&menus, key, &mut vec![], &mut commands).unwrap();
                    assert!(GetMenuItemCount(handle) > 0);
                    DestroyMenu(handle);
                }
                assert!(!commands.is_empty(), "{key}");
                assert!(
                    commands.iter().all(|i| !i.key.starts_with("menu.")),
                    "{key}"
                );
                if key == "file" {
                    for cmd in [
                        "out.clip",
                        "public.png",
                        "public.read",
                        "out.psd",
                        "brush.import",
                        "file.open",
                        "file.save",
                        "file.print",
                        "cursor.shape",
                        "cursor.round",
                        "cursor.cross",
                    ] {
                        assert!(commands.iter().any(|i| i.key == cmd), "{key} {cmd}");
                    }
                }
                if key == "edit" {
                    assert!(commands.iter().any(|i| i.key == "transform.free"));
                }
            }
        }
    }
}
