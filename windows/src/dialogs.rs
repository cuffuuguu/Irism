//! Native, DPI-aware dialogs. File I/O always uses a snapshot or a new Engine.
use super::*;
mod create;
pub(crate) use create::chrome::style_children;

#[derive(Default)]
struct Input {
    result: Option<String>,
}
impl publishing::Panel for Input {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, _: LPARAM) -> isize {
        match m {
            WM_INITDIALOG => {
                use windows_sys::Win32::UI::Controls::{EM_SETLIMITTEXT, EM_SETSEL};
                let field = GetDlgItem(h, 100);
                SendMessageW(field, EM_SETLIMITTEXT, 2048, 0);
                SetFocus(field);
                SendMessageW(field, EM_SETSEL, 0, -1);
                return 0;
            }
            WM_COMMAND if w as u16 == IDOK as u16 => {
                // Retain intentional spaces in captions and text layers.
                let mut buf = [0u16; 2049];
                let n = GetDlgItemTextW(h, 100, buf.as_mut_ptr(), buf.len() as i32);
                self.result = Some(String::from_utf16_lossy(&buf[..n as usize]));
                EndDialog(h, 1);
            }
            WM_CLOSE => { EndDialog(h, 0); }
            WM_COMMAND if w as u16 == IDCANCEL as u16 => { EndDialog(h, 0); }
            _ => return 0,
        }
        1
    }
}

fn input_form(lang: Lang, title: &str, value: &str) -> publishing::Form {
    let name = match lang {
        Lang::Zh => "調整設定",
        Lang::ZhHans => "调整设置",
        Lang::Ja => "設定",
        Lang::En => "Settings",
        Lang::Ko => "설정",
    };
    let mut form = publishing::Form::new(name, 290, 94);
    form.label(99, [12, 10, 266, 22], title);
    form.edit(100, [12, 33, 266, 17], value);
    form.button(IDCANCEL, [146, 63, 62, 20], lang.text("取消", "キャンセル", "Cancel"));
    form.button(IDOK, [215, 63, 63, 20], lang.text("確定", "決定", "OK"));
    form
}
pub(super) unsafe fn prompt(h: HWND, lang: Lang, title: &str, value: &str) -> Option<String> {
    let mut input = Input::default();
    match input_form(lang, title, value).show(h, true, &mut input) {
        Ok(1) => input.result,
        Ok(_) => None,
        Err(err) => { msg(h, &err, MB_ICONERROR); None }
    }
}
#[test]
fn dark_prompt_preserves_unicode_whitespace_and_cancel() {
    unsafe {
        for lang in [Lang::Zh, Lang::ZhHans, Lang::Ja, Lang::En, Lang::Ko] {
            for action in [IDOK, IDCANCEL] {
                let mut input=Input::default();
                publishing::test_form(input_form(lang,"胸部 (0–100%)","50.000"),&mut input,true,|h,_|{
                    assert_eq!(publishing::value(h,100),"50.000");
                    publishing::caption(h,100,"  指先 한글  ");
                    SendMessageW(h,WM_COMMAND,action as usize,0);
                });
                assert_eq!(input.result.as_deref(),(action==IDOK).then_some("  指先 한글  "));
            }
        }
    }
}

pub(super) unsafe fn choose_file(
    h: HWND,
    open: bool,
    filter: &str,
    ext: &str,
    default: &str,
) -> Option<PathBuf> {
    pick_file(h, open, filter, ext, default, true)
}
pub(super) unsafe fn pick_file(
    h: HWND,
    open: bool,
    filter: &str,
    ext: &str,
    default: &str,
    replace: bool,
) -> Option<PathBuf> {
    let mut file = vec![0u16; 32768];
    let f = wide(filter);
    let extension = wide(ext);
    let name = wide(default);
    if name.len() < file.len() {
        file[..name.len()].copy_from_slice(&name)
    }
    let mut of = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as _,
        hwndOwner: h,
        lpstrFile: file.as_mut_ptr(),
        nMaxFile: file.len() as _,
        lpstrFilter: f.as_ptr(),
        lpstrDefExt: extension.as_ptr(),
        Flags: OFN_EXPLORER
            | OFN_NOCHANGEDIR
            | OFN_PATHMUSTEXIST
            | OFN_DONTADDTORECENT
            | if open {
                OFN_FILEMUSTEXIST
            } else if replace {
                OFN_OVERWRITEPROMPT
            } else {
                0
            },
        ..Default::default()
    };
    let ok = if open {
        GetOpenFileNameW(&mut of)
    } else {
        GetSaveFileNameW(&mut of)
    };
    if ok == 0 {
        return None;
    }
    let path = PathBuf::from(std::ffi::OsString::from_wide(
        &file[..file.iter().position(|&x| x == 0)?],
    ));
    if !open
        && !path
            .extension()
            .is_some_and(|v| v.eq_ignore_ascii_case(ext))
    {
        msg(h, &format!("Irism  ·  .{ext}"), MB_ICONWARNING);
        return None;
    }
    Some(path)
}
pub(super) unsafe fn popup(h: HWND, menu: &Menu, pos: Option<POINT>) -> Option<Item> {
    let root = CreatePopupMenu();
    if root.is_null() {
        return None;
    }
    for (i, item) in menu.items.iter().enumerate() {
        if item.divider && i > 0 {
            AppendMenuW(root, MF_SEPARATOR, 0, null_mut());
        }
        let mut label = item.title.replace('&', "&&");
        if item.value.is_some() && !label.ends_with('…') {
            label.push('…')
        }
        if !item.shortcut.is_empty() {
            label.push('\t');
            label.push_str(&item.shortcut)
        }
        let flags = MF_STRING
            | if item.checked { MF_CHECKED } else { 0 }
            | if item.enabled { 0 } else { MF_GRAYED };
        AppendMenuW(root, flags, i + 1, wide(&label).as_ptr());
    }
    let mut p = pos.unwrap_or_default();
    if pos.is_none() {
        GetCursorPos(&mut p);
    } else {
        ClientToScreen(h, &mut p);
    }
    let choice = crate::menu_skin::track(h,root,p);
    if choice > 0 {
        menu.items.get(choice as usize - 1).cloned()
    } else {
        None
    }
}
impl App {
    pub(super) unsafe fn show_menu(&mut self, h: HWND, key: &str, pos: Option<(i32, i32)>) {
        let menus = self.all_menus();
        let pt = pos.filter(|(x, _)| *x >= 0).map(|(x, y)| POINT {
            x: x * self.dpi / 96,
            y: y * self.dpi / 96,
        });
        if let Some(item) = menu_tree::choose(h, &menus, key, pt) {
            self.invoke(h, &item.key)
        }
        self.tablet_down = false;
        self.pointer = None;
        self.hover = None;
    }
    pub(super) unsafe fn invoke(&mut self, h: HWND, id: &str) {
        if self.drag != Drag::Idle || self.coach.is_some() {
            return;
        }
        if self.liquify_command(h, id) || self.shape_command(id) || self.transform_command(h, id) {
            if !h.is_null() {
                InvalidateRect(h, null_mut(), 0);
            }
            return;
        }
        let l = self.work.lang();
        if let Some(note)=self.updates.command(id,l) {
            self.status=note;
            if !h.is_null(){InvalidateRect(h,null_mut(),0);}
            return;
        }
        if id==migration::handbook::COMMAND {
            match migration::handbook::show(h,l) {
                Ok(Some(action)) => self.invoke(h, action),
                Ok(None)=>{},
                Err(error)=>{msg(h,&error,MB_ICONERROR);},
            }
            return;
        }
        let version = self.work.doc().version();
        let before_session = self.session.clone();
        let size = (
            self.work.doc().width(),
            self.work.doc().height(),
            self.work.doc().page_index(),
        );
        let result = (|| -> Result<(), String> {
            if matches!(id, "paste" | "paste.view" | "file.clipboard")
                && !self.import_clipboard()
                && self.work.clip.is_none()
            {
                return Err(l
                    .text(
                        "剪貼簿沒有可貼上的影像。",
                        "クリップボードに画像がありません。",
                        "No image on the clipboard.",
                    )
                    .into());
            }
            match id {
                migration::COMMAND => migration::manual(self, h)?,
                "assets.place" => self.place_imported_asset(h)?,
                "values.study" => self.open_studies(h,None)?,
                "photo.pose" => self.start_photo_pose(h)?,
                "coach.brush" | "coach.colour" => self.open_coach(id == "coach.colour"),
                "assist" => {
                    self.work.action(id, "")?;
                    if !self.work.prefs.assists {
                        self.cancel_assistance();
                    }
                    self.save_due = true;
                }
                k if k.starts_with("local.") => self.assistance_action(h, k)?,
                "scene.new" | "scene.open" | "scene.compose" | "scene.modify" | "scene.import"
                | "scene.replace" => self.scene_text(h, id, "")?,
                "desk.history" => {
                    if self.spaces.current.hidden.contains(&Pane::Layers) {
                        self.spaces.current.dock(Pane::Layers, 3, None)
                    }
                    self.history = !self.history;
                    self.history_scroll = (self.work.e.history_position().1 + 1)
                        .saturating_sub(self.dock().history_rows);
                    self.workspace_changed()
                }
                s if s.starts_with("desk.") => self.flow_command(h, s)?,
                "file.exit" => {
                    if !h.is_null() {
                        PostMessageW(h, WM_CLOSE, 0, 0);
                    }
                }
                "file.print" | "file.print_order" => self.print_page(h, id == "file.print_order")?,
                "file.pagesetup" => self.page_setup(h),
                "file.fitpage" | "file.actual" => self.printer.actual = id == "file.actual",
                "file.copy" => {
                    let Some(p) = choose_file(
                        h,
                        false,
                        "Irism\0*.irsp\0",
                        "irsp",
                        &format!("{}-copy.irsp", self.stem()),
                    ) else {
                        return Ok(());
                    };
                    if self.copy_name_reserved(&p) {
                        return Err(l
                            .text(
                                "請另取檔名",
                                "別のファイル名を選んでください",
                                "Choose a different file name",
                            )
                            .into());
                    }
                    let copy = self
                        .work
                        .doc()
                        .save_checked(&p, Revision::read(&p).ok().flatten())
                        .map_err(|e| e.to_string())?;
                    self.status = format!(
                        "{}  ·  {}",
                        l.text("已存副本", "コピーを保存", "Copy saved"),
                        copy.path.display()
                    )
                }
                "paste.view" => {
                    self.paste_at_view();
                }
                "brush.studio" => self.edit_brush(h)?,
                "brush.import" | "brush.library" => self.manage_brushes(h, id == "brush.import")?,
                "layer.find" | "layer.properties" | "layer.flatten" | "glaze.tune" => {
                    self.layer_dialog(h, id)?
                }
                s if s.starts_with("tone.") => self.layer_dialog(h, s)?,
                s if s.starts_with("comic.") => self.comic_command(h, s)?,
                s if s.starts_with("vector.") => self.vector_command(s)?,
                s if s.starts_with("cleanup.") => self.cleanup_command(h, s)?,
                "file.new" | "file.open" | "file.place" => self.open_or_create(h, id, None)?,
                "file.clipboard" | "file.close" | "file.revert" => self.document_action(h, id)?,
                s if s.starts_with("tab.")
                    || s.starts_with("recent.")
                    || s.starts_with("recovery.") =>
                {
                    self.document_action(h, s)?
                }
                "file.save" | "file.saveas" => {
                    self.save_document(h, id == "file.saveas")?;
                }
                "file.export" => self.show_menu(h, "export", None),
                "public.showcase" => self.showcase(h)?,
                "public.png" => self.public_png(h)?,
                "public.read" => self.read_public_png(h)?,
                "file.info" => {
                    let d = self.work.doc();
                    msg(
                        h,
                        &format!(
                            "{}\n\n{} × {} px   ·   {} dpi\n{}   ·   {}\n{}  {}   /   {}  {}\n\n{}\n{}",
                            self.title,
                            d.width(),
                            d.height(),
                            d.settings().dpi,
                            d.settings().profile_name,
                            d.proof_name(),
                            l.text("圖層", "レイヤー", "Layers"),
                            d.layer_count(),
                            l.text("頁數", "ページ", "Pages"),
                            d.page_count(),
                            l.text("自動保存", "自動保存", "Recovery"),
                            self.session.display()
                        ),
                        MB_OK,
                    );
                }
                "file.rgb" | "file.assign" | "file.proof" => {
                    let Some(path) = choose_file(h, true, "ICC\0*.icc;*.icm\0", "icc", "") else {
                        return Ok(());
                    };
                    if path.metadata().map_err(|e| e.to_string())?.len() > PROFILE_LIMIT as u64 {
                        return Err("ICC > 16 MiB".into());
                    }
                    let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
                    if bytes.is_empty() {
                        return Err("ICC".into());
                    }
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    if id == "file.proof" {
                        self.work.e.set_proof(&name, &bytes)
                    } else {
                        self.work.e.set_rgb(&name, &bytes, id == "file.rgb")
                    }
                    .map_err(|e| e.to_string())?;
                }
                "page.manager" => self.manage_pages(h)?,
                "page.team" => self.merge_offline(h)?,
                "page.spread" => self.draw_spread(h)?,
                s if s.starts_with("publish.") => self.publish(h, s)?,
                s if s.starts_with("out.") => self.export_as(h, s)?,
                s if self.view_zoom_command(s) => (),
                "view.focus" => self.focus = !self.focus,
                s if s.starts_with("ws.") => {
                    match s {
                        "ws.save" => {
                            let Some(n) = prompt(
                                h,
                                l,
                                l.text("工作區名稱", "ワークスペース名", "Workspace name"),
                                "Studio",
                            ) else {
                                return Ok(());
                            };
                            if self.spaces.named.iter().any(|(v, _)| v == n.trim())
                                && msg(
                                    h,
                                    l.text(
                                        "覆蓋同名布局？",
                                        "上書きしますか？",
                                        "Replace the existing layout?",
                                    ),
                                    MB_YESNO | MB_ICONQUESTION,
                                ) != IDYES
                            {
                                return Ok(());
                            }
                            if !self.spaces.snapshot(&n) {
                                return Err(l
                                    .text(
                                        "請檢查名稱，最多 24 組。",
                                        "名前を確認してください。上限 24 件。",
                                        "Check the name. Limit of 24 layouts.",
                                    )
                                    .into());
                            }
                        }
                        "ws.reset" => {
                            self.spaces.current = Arrangement::default();
                            self.work.prefs.painter = true;
                            self.history = false;
                        }
                        "ws.collect" => {
                            for f in self.spaces.current.floating.clone() {
                                self.spaces.current.dock(f.pane, f.pane.home(), None)
                            }
                        }
                        "ws.remove" => {
                            let mut rm = Menu::new("rm", "");
                            for (i, (n, _)) in self.spaces.named.iter().enumerate() {
                                rm.add(&i.to_string(), n);
                            }
                            if let Some(choice) = popup(h, &rm, None)
                                && let Ok(i) = choice.key.parse::<usize>()
                                && i < self.spaces.named.len()
                                && msg(
                                    h,
                                    l.text("移除此布局？", "削除しますか？", "Remove this layout?"),
                                    MB_YESNO | MB_ICONQUESTION,
                                ) == IDYES
                            {
                                self.spaces.named.remove(i);
                            }
                        }
                        _ => {
                            let index = s
                                .rsplit('.')
                                .next()
                                .and_then(|v| v.parse::<usize>().ok())
                                .unwrap_or(usize::MAX);
                            if s.starts_with("ws.toggle.")
                                && let Some(&p) = Pane::ALL.get(index)
                            {
                                self.work.prefs.painter = true;
                                if self.spaces.current.hidden.contains(&p) {
                                    self.spaces.current.dock(p, p.home(), None)
                                } else if let Some(c) = self.spaces.current.column(p)
                                    && self.spaces.current.columns[c].collapsed
                                {
                                    self.spaces.current.columns[c].collapsed = false
                                } else {
                                    self.spaces.current.hide(p)
                                }
                            } else if s.starts_with("ws.load.")
                                && let Some((_, v)) = self.spaces.named.get(index)
                            {
                                self.spaces.current = v.clone();
                                self.work.prefs.painter = true
                            }
                        }
                    }
                    self.close_palettes();
                    self.workspace_changed();
                    self.remember();
                }
                "dock.brush" => {
                    self.work.prefs.hide_brushes = !self.work.prefs.hide_brushes;
                    self.save_due = true
                }
                "dock.color" => {
                    self.work.prefs.hide_colors = !self.work.prefs.hide_colors;
                    self.save_due = true
                }
                "dock.layer" => {
                    self.work.prefs.hide_layers = !self.work.prefs.hide_layers;
                    self.save_due = true
                }
                "dock.stack" => {
                    if self.history {
                        self.history = false
                    } else {
                        self.show_menu(h, "layer", None)
                    }
                }
                "dock.history" => {
                    self.history = true;
                    self.history_scroll = (self.work.e.history_position().1 + 1)
                        .saturating_sub(self.dock().history_rows)
                }
                "palette.switch" => self.choose_palette(h),
                "transparent" => self.transparent = !self.transparent,
                "cursor.shape" | "cursor.round" | "cursor.cross" => {
                    self.flow.cursor = match id {
                        "cursor.round" => pointer_preview::Style::Round,
                        "cursor.cross" => pointer_preview::Style::Cross,
                        _ => pointer_preview::Style::Shape,
                    };
                    self.remember();
                    self.sync_pointer_icon(h);
                }
                "device" | "device.auto" => self.set_pen(
                    h,
                    Mode::selected(self.tablet.is_some(), id == "device.auto"),
                    true,
                ),
                "keys.custom" => self.show_menu(h, "keys", None),
                s if s.starts_with("fx.") => self.filter_dialog(h, s)?,
                s if s.starts_with("menu.") => self.show_menu(h, &s[5..], None),
                "about" => {
                    let slogan = match l {
                        Lang::Zh => {
                            "現在正是復權的時刻，重鑄畫師的榮光——AI時代為人類而生的繪圖軟體，Irism。"
                        }
                        Lang::ZhHans => {
                            "现在正是复权的时刻，重铸画师的荣光——AI时代为人类而生的绘图软件，Irism。"
                        }
                        Lang::Ja => {
                            "今こそ復権の時。絵師の栄光を、再び。——AI時代に人のために生まれたペイントソフト、Irism。"
                        }
                        Lang::Ko => {
                            "이제 우리의 자리를 되찾고 그림을 그리는 이들의 영광을 다시 세울 때입니다. AI 시대, 사람을 위해 태어난 드로잉 소프트웨어 Irism."
                        }
                        Lang::En => {
                            "Now is the time to reclaim our place and restore the glory of illustrators — Irism, a drawing app born for humans in the age of AI."
                        }
                    };
                    msg(
                        h,
                        &format!(
                            "Irism  ·  IriSpectrum\nWindows x64   {}\n\n{slogan}",
                            env!("CARGO_PKG_VERSION")
                        ),
                        MB_OK,
                    );
                }
                "help" => {
                    let guide = match l {
                        Lang::Zh => "開始創作\nCtrl+N 新建作品　Ctrl+O 打開檔案\n插畫可直接落筆，或在畫布上方描述場景、人物與初期明暗，按 Enter 送出。\n之後按 Enter 描述微調，Shift+Enter 另起構圖，Ctrl+Enter 採用當前建議。\n「‹」或 Ctrl+Shift+Enter 回到上一步，不會撤銷筆跡。\n構圖 → 草稿 → 清稿 → 底色 → 上色 → 光影 → 打磨\n從「檔案」匯入 CSP 筆刷與設定，再到「輔助工具」按筆種找筆刷。\n\nCSP 預設快捷鍵（自訂後以目前設定為準）\nP 沾水筆　N 鉛筆　E 橡皮擦　[ ] 筆刷尺寸\nAlt 取色　空白鍵平移　滾輪縮放　R 旋轉\nTab 隱藏面板　F 鏡像檢視　Ctrl+0 適合畫面\nCtrl+Z 復原　Ctrl+Shift+N 新增圖層\nM 選取　L 套索　K 移動　Ctrl+T 變形\nShift 加選　Alt 在選區工具中減選\nF6 切換壓感來源　Shift+F6 自動\n\n以 .irsp 保存原稿，交稿前檢查匯出副本。",
                        Lang::ZhHans => "开始创作\nCtrl+N 新建作品　Ctrl+O 打开文件\n插画可直接落笔，或在画布上方描述场景、人物与初期明暗，按 Enter 发送。\n之后按 Enter 描述微调，Shift+Enter 另起构图，Ctrl+Enter 采用当前建议。\n按 ‹ 或 Ctrl+Shift+Enter 返回上一步，保留笔迹。\n构图 → 草稿 → 清稿 → 底色 → 上色 → 光影 → 打磨\n从“文件”导入 CSP 笔刷与设置，再到“辅助工具”按笔种查找笔刷。\n\nCSP 默认快捷键（自定义后以当前设置为准）\nP 沾水笔　N 铅笔　E 橡皮擦　[ ] 笔刷大小\nAlt 取色　空格键平移　滚轮缩放　R 旋转\nTab 隐藏面板　F 镜像视图　Ctrl+0 适合画面\nCtrl+Z 撤销　Ctrl+Shift+N 新建图层\nM 选取　L 套索　K 移动　Ctrl+T 变形\nShift 加选　Alt 在选区工具中减选\nF6 切换压感来源　Shift+F6 自动\n\n以 .irsp 保存原稿，交稿前检查导出副本。",
                        Lang::Ja => "制作を始める\nCtrl+N 新規作成　Ctrl+O ファイルを開く\nイラストでは、すぐに描き始めるか、場面や人物、明暗を入力して Enter で送信します。\nその後は Enter で調整内容を入力、Shift+Enter で別の構図を作成、Ctrl+Enter で提案を適用できます。\n‹ または Ctrl+Shift+Enter で絵を残したまま前の工程に戻れます。\n構図 → ラフ → 清書 → 下塗り → 彩色 → 光と影 → 仕上げ\n「ファイル」から CSP のブラシと設定を読み込むと、「サブツール」に種類別で表示されます。\n\nCSP 配置の初期設定（変更後は現在の設定が優先されます）\nP ペン　N 鉛筆　E 消しゴム　[ ] サイズ\nAlt スポイト　Space 手のひら　ホイール 拡大縮小　R 回転\nTab パレット　F 左右反転表示　Ctrl+0 全体表示\nCtrl+Z 取り消し　Ctrl+Shift+N 新規レイヤー\nM 選択　L 投げなわ　K 移動　Ctrl+T 変形\nShift 選択範囲を追加　Alt 選択範囲を削除\nF6 筆圧入力の切り替え　Shift+F6 自動\n\n原稿は .irsp で保存し、納品前に書き出したファイルを確認してください。",
                        Lang::Ko => "작업 시작\nCtrl+N 새로 만들기　Ctrl+O 파일 열기\n일러스트에서는 바로 그리거나 장면과 인물, 명암을 입력하고 Enter로 전송하세요.\n이후 Enter로 수정 내용을 입력하고 Shift+Enter로 새 구도를 만들거나 Ctrl+Enter로 현재 제안을 적용할 수 있습니다.\n‹ 또는 Ctrl+Shift+Enter로 그림을 유지하고 이전 단계로 돌아갑니다.\n구도 → 스케치 → 선 정리 → 밑색 → 채색 → 빛과 그림자 → 마무리\n파일 메뉴에서 CSP 브러시와 설정을 가져오면 보조 도구에 브러시가 종류별로 표시됩니다.\n\nCSP 기본 단축키 (변경한 경우 현재 설정이 우선합니다)\nP 펜　N 연필　E 지우개　[ ] 브러시 크기\nAlt 색상 추출　Space 화면 이동　휠 확대/축소　R 회전\nTab 패널 숨기기　F 좌우 반전 보기　Ctrl+0 화면에 맞추기\nCtrl+Z 실행 취소　Ctrl+Shift+N 새 레이어\nM 영역 선택　L 올가미　K 이동　Ctrl+T 변형\nShift 선택 영역 추가　Alt 선택 영역 빼기\nF6 필압 입력 전환　Shift+F6 자동\n\n원본은 .irsp로 저장하고 제출 전에 내보낸 사본을 확인하세요.",
                        Lang::En => "Start drawing\nCtrl+N New document    Ctrl+O Open file\nIn Illustration, start drawing or describe the scene, people and lighting above the canvas. Press Enter to submit.\nThen press Enter to describe a change, Shift+Enter for a new composition or Ctrl+Enter to use the current suggestion.\n‹ or Ctrl+Shift+Enter goes back one step without undoing your work.\nCompose → Sketch → Clean lines → Flats → Colour → Light → Polish\nImport CSP brushes and settings from File. Find brushes by type in Sub tool.\n\nCSP layout defaults (your custom shortcuts take priority)\nP Ink   N Pencil   E Eraser   [ ] Brush size\nAlt Sample   Space Pan   Wheel Zoom   R Rotate\nTab Panels   F Mirror view   Ctrl+0 Fit\nCtrl+Z Undo   Ctrl+Shift+N New layer\nM Marquee   L Lasso   K Move   Ctrl+T Transform\nShift adds to a selection. Alt subtracts.\nF6 Switch pen input   Shift+F6 Automatic\n\nSave a .irsp master. Check export copies before delivery.",
                    };
                    msg(h, guide, MB_OK);
                }
                _ => {
                    let item = self
                        .work
                        .menus()
                        .into_iter()
                        .flat_map(|m| m.items)
                        .find(|i| i.key == id);
                    if item.as_ref().is_some_and(|i| !i.enabled) {
                        return Ok(());
                    }
                    let arg = if let Some(i) = item.filter(|i| i.value.is_some()) {
                        let initial = if id == "warp" {
                            self.work.prompt_value(id)
                        } else {
                            i.value.unwrap()
                        };
                        let Some(s) = prompt(h, l, &i.title, &initial) else {
                            return Ok(());
                        };
                        s
                    } else {
                        String::new()
                    };
                    let ok = if let Some(tool)=id.strip_prefix("tool.").and_then(|code|Tool::BRUSHES.into_iter().find(|t|t.code()==code)){
                        self.choose_group(tool,true);
                        true
                    } else if id.starts_with("view.") {
                        self.apply_view_command(id, &arg)?
                    } else {
                        self.work.action(id, &arg)?
                    };
                    if ok {
                        self.flow.record(id, &arg)
                    }
                    if ok
                        && matches!(id, "cut" | "copy" | "copy.merged")
                        && !self.publish_clipboard()
                    {
                        self.status = l
                            .text(
                                "已複製到 Irism，無法寫入系統剪貼簿。",
                                "Irism 内でのみコピーしました。",
                                "Copied in Irism only. System clipboard is unavailable.",
                            )
                            .into()
                    }
                    if id.starts_with("tool.")
                        || id.starts_with("color.")
                        || id.starts_with("favorite.")
                        || id.starts_with("flat.")
                    {
                        self.transparent = false
                    }
                    if id.starts_with("tool.") && self.work.tool.comic() {
                        self.status = self.work.tool.comic_hint(l).into();
                        self.sub_scroll = 0;
                    }
                    if id == "color.save" && ok {
                        self.select_palette(true, None);
                        self.colors.swatch_row = self.swatch_rows().saturating_sub(8);
                    }
                    if !ok
                        || self.work.status == self.work.glaze_warning()
                        || self.status == self.work.glaze_warning()
                    {
                        self.status = self.work.status.clone()
                    }
                    if id == "color.fg"
                        || id == "color.swap"
                        || id == "color.reset"
                        || id.starts_with("swatch.")
                    {
                        self.sync_color()
                    }
                    if id.starts_with("lang.")
                        || id.starts_with("key")
                        || id.starts_with("favorite")
                        || id == "pressure"
                    {
                        self.remember()
                    }
                }
            }
            Ok(())
        })();
        if let Err(error) = result {
            self.status = l
                .text(
                    "操作未完成",
                    "操作できませんでした",
                    "Could not complete operation",
                )
                .into();
            msg(h, &format!("{}\n{error}", self.status), MB_ICONWARNING);
        }
        if self.session == before_session {
            self.reconcile(size, version);
        }
        if matches!(id,"brush.library"|"brush.import"|"brush.studio"|migration::COMMAND){
            self.reload_subtools();
        }else if id.starts_with("favorite.") || id.starts_with("desk.") || id.starts_with("tool."){
            self.reveal_subtool();
        }
        self.hover = None;
        if !h.is_null() {
            InvalidateRect(h, null_mut(), 0);
        }
    }
    pub(super) fn reconcile(&mut self, before: (usize, usize, usize), version: u64) {
        let d = self.work.doc();
        let view = (d.width(), d.height(), d.page_index());
        if view != before {
            self.screen.resize(view.0 * view.1 * 4, 255);
            self.work.e.invalidate();
            self.zoom = 0.;
            self.pan = (0, 0)
        }
        if self.work.doc().version() != version {
            self.modified()
        }
        self.show_active()
    }
    pub(super) unsafe fn save_document(&mut self, h: HWND, ask: bool) -> Result<bool, String> {
        let l = self.work.lang();
        let existing = self.origin.clone().filter(|_| !ask);
        let path = if let Some((path, _)) = existing {
            path
        } else {
            let name = format!("{}.irsp", self.stem());
            let Some(path) = choose_file(h, false, "Irism\0*.irsp\0", "irsp", &name) else {
                return Ok(false);
            };
            path
        };
        let out = self.save_native(&path)?;
        if out.conflict {
            msg(
                h,
                &format!(
                    "{}\n{}",
                    l.text(
                        "原檔已變更，已保留兩份稿件。新副本存於",
                        "元のファイルが変更されたため、両方を保存しました。",
                        "The source changed. Both versions were kept. New copy"
                    ),
                    out.path.display()
                ),
                MB_ICONINFORMATION,
            );
        }
        Ok(true)
    }
    pub(super) unsafe fn save_as(&mut self, h: HWND, _png: bool) -> bool {
        match self.save_document(h, true) {
            Ok(b) => b,
            Err(err) => {
                msg(h, &err, MB_ICONERROR);
                false
            }
        }
    }
    pub(super) fn stem(&self) -> String {
        self.origin
            .as_ref()
            .and_then(|(p, _)| p.file_stem())
            .map(|v| v.to_string_lossy().into_owned())
            .unwrap_or_else(|| {
                self.work
                    .lang()
                    .text("未命名", "名称未設定", "Untitled")
                    .into()
            })
    }
    pub(super) unsafe fn open_or_create(
        &mut self,
        h: HWND,
        id: &str,
        path: Option<PathBuf>,
    ) -> Result<(), String> {
        let l = self.work.lang();
        let mut source = None;
        let mut opened = None;
        let e = if id == "file.new" {
            let Some(engine) = create::choose(h,l)? else {
                return Ok(());
            };
            engine
        } else {
            let Some(p)=path.or_else(||choose_file(h,true,"Irism / Images\0*.irsp;*.irsp.bak;*.gwh;*.gwh.bak;*.png;*.jpg;*.jpeg;*.tif;*.tiff;*.webp;*.psd;*.psb;*.clip;*.procreate\0Irism\0*.irsp;*.irsp.bak;*.gwh;*.gwh.bak\0Procreate\0*.procreate\0","irsp",""))else{return Ok(())};
            let p = std::path::absolute(p).map_err(|e| e.to_string())?;
            if id == "file.open" && self.focus_open_file(&p) {
                return Ok(());
            }
            let revision = if p
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("irsp"))
                && !self.is_recovery_path(&p)
            {
                Revision::read(&p).ok().flatten()
            } else {
                None
            };
            let file = Engine::open(&p).map_err(|e| e.to_string())?;
            if !file.import.warnings.is_empty() {
                let summary = format!(
                    "{}   ·   {} × {}   ·   {} {}\n\n{}\n\n{}",
                    file.import.format,
                    file.doc().width(),
                    file.doc().height(),
                    file.doc().layer_count(),
                    l.text("圖層", "レイヤー", "layers"),
                    file.import.message(l),
                    l.text(
                        "保留來源檔，開啟轉換副本？",
                        "元ファイルを保持して変換版を開きますか？",
                        "Keep the source file and open a converted copy?"
                    )
                );
                if msg(h, &summary, MB_OKCANCEL | MB_ICONINFORMATION) != IDOK {
                    return Ok(());
                }
            }
            if id == "file.place" {
                let mut placed = file;
                placed
                    .set_rgb(
                        &self.work.doc().settings().profile_name,
                        &self.work.doc().profile_bytes().map_err(|e| e.to_string())?,
                        true,
                    )
                    .map_err(|e| e.to_string())?;
                let img = placed.doc();
                let d = self.work.doc();
                let (x, y) = (
                    (d.width() as i32 - img.width() as i32) / 2,
                    (d.height() as i32 - img.height() as i32) / 2,
                );
                let name = p.file_stem().unwrap_or_default().to_string_lossy();
                if !self
                    .work
                    .e
                    .place_rgba(&name, img.width(), img.height(), &img.rgba(false), x, y)
                {
                    return Err(l
                        .text("無法加入圖層", "追加できません", "Cannot add layer")
                        .into());
                }
                return Ok(());
            }
            source = revision.map(|v| (p.clone(), v));
            opened = Some(p);
            file
        };
        let title = opened
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|v| v.to_string_lossy().into_owned());
        let clean = opened.is_none() || source.is_some();
        self.add_document(e, title, source, clean)?;
        if id == "file.new" && self.work.doc().workflow() == WorkflowKind::Illustration {
            self.begin_narrative(h, false);
        }
        if let Some(p) = opened {
            self.note_recent(&p);
        }
        Ok(())
    }
    unsafe fn export_as(&mut self, h: HWND, id: &str) -> Result<(), String> {
        let l = self.work.lang();
        if id == "out.clip" {
            let d = self.work.doc();
            let info=format!("CLIP  ·  sRGB 8  ·  {} × {} px  ·  {} dpi\n\n{}",d.width(),d.height(),d.settings().dpi,
            l.text("另存目前頁面的點陣圖層、群組與遮罩。特殊效果轉為像素，參考與練習層不輸出。請保留 .irsp 原稿，重開副本確認外觀。",
            "現在のページをラスター、フォルダー、マスクで別名保存します。特殊効果はラスタライズされ、参照と練習は除外されます。.irsp を保管してください。",
            "Save this page with raster layers, folders and masks. Effects are rasterized. Helper layers are omitted. Keep the .irsp original and check the copy."));
            let info = if (0..d.layer_count())
                .any(|i| d.info(i).is_some_and(|l| l.adjustment.is_some()))
            {
                format!("{info}\n\n{}", Warning::ToneBaked.text(l))
            } else {
                info
            };
            if msg(h, &info, MB_OKCANCEL | MB_ICONINFORMATION) != IDOK {
                return Ok(());
            }
            let Some(path) = choose_file(
                h,
                false,
                "CLIP STUDIO PAINT\0*.clip\0",
                "clip",
                &format!("{}.clip", self.stem()),
            ) else {
                return Ok(());
            };
            d.save_clip(&path).map_err(|e| e.to_string())?;
            self.status = format!(
                "{}  ·  {}",
                l.text("已另存", "保存しました", "Saved copy"),
                path.display()
            );
            return Ok(());
        }
        if let Some(kind) = Photoshop::command(id) {
            let d = self.work.doc();
            let ext = kind.ext();
            let fmt = ext.to_ascii_uppercase();
            let profile = if kind.print() {
                format!("CMYK  ·  {}", d.proof_name())
            } else if kind == Photoshop::Parts {
                "RGB 8  ·  sRGB".to_owned()
            } else {
                format!("RGB 8  ·  {}", d.settings().profile_name)
            };
            let note = d.psd_preflight(kind).message(l);
            let info = format!(
                "{fmt}  ·  {profile}\n{} × {} px  ·  {} dpi\n\n{}\n{}",
                d.width(),
                d.height(),
                d.settings().dpi,
                l.text(
                    "不含參考、輔助及練習層。保留原生 .irsp 以便修改。",
                    "参照と練習は除外されます。編集用 .irsp は保管してください。",
                    "Omitting helper layers. Keep the editable .irsp file."
                ),
                note
            );
            if msg(h, &info, MB_OKCANCEL | MB_ICONINFORMATION) != IDOK {
                return Ok(());
            }
            let suffix = if kind.print() {
                "-CMYK"
            } else if kind == Photoshop::Parts {
                "-parts"
            } else {
                ""
            };
            let filter = format!("{fmt}\0*.{ext}\0");
            let Some(path) = choose_file(
                h,
                false,
                &filter,
                ext,
                &format!("{}{suffix}.{ext}", self.stem()),
            ) else {
                return Ok(());
            };
            d.save_psd(&path, kind).map_err(|e| e.to_string())?;
            self.status = format!(
                "{}  ·  {}",
                l.text("已匯出", "書き出し完了", "Exported"),
                path.display()
            );
            return Ok(());
        }
        let Some((kind, white)) = output_kind(id) else {
            return Err(id.into());
        };
        let ext = kind.ext();
        let filter = format!("{}\0*.{}\0", ext.to_ascii_uppercase(), ext);
        let note = l.text(
            "本頁將合併為點陣副本，排除參考與練習層。",
            "このページを統合して書き出します。参照と練習は除外されます。",
            "This page will be flattened. Reference and practice layers are omitted.",
        );
        let d = self.work.doc();
        let profile = if kind.print() {
            d.proof_name()
        } else {
            &d.settings().profile_name
        };
        let summary = format!(
            "{}    {}   ·   {} × {} px   ·   {} dpi\n{}\n\n{note}",
            ext.to_uppercase(),
            if kind.print() {
                "CMYK"
            } else if white {
                "RGB"
            } else {
                "RGBA"
            },
            d.width(),
            d.height(),
            d.settings().dpi,
            profile
        );
        if msg(h, &summary, MB_OKCANCEL | MB_ICONINFORMATION) != IDOK {
            return Ok(());
        }
        let Some(p) = choose_file(h, false, &filter, ext, &format!("{}.{}", self.stem(), ext))
        else {
            return Ok(());
        };
        d.save_raster(&p, kind, white).map_err(|e| e.to_string())?;
        self.status = format!(
            "{}  ·  {}",
            l.text("已匯出", "書き出し完了", "Exported"),
            p.display()
        );
        Ok(())
    }
}
