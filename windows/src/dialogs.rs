//! Native, DPI-aware dialogs. File I/O always uses a snapshot or a new Engine.
use super::*;
mod create;
mod exchange_report;
mod raster_copy;
pub(crate) use create::chrome::style_children;

pub(super) fn native_saved(l: Lang, doc: &Snapshot, copy: bool) -> &'static str {
    if doc.uses_extended_format() {
        return migration::tr(l, [
            "已用 IRSP5 儲存。舊版 Irism 可能無法開啟。",
            "已用 IRSP5 保存。旧版 Irism 可能无法打开。",
            "IRSP5 形式で保存しました。旧版の Irism では開けない場合があります。",
            "Saved as IRSP5. Older versions of Irism may not open this file.",
            "IRSP5 형식으로 저장했습니다. 이전 버전의 Irism에서는 열리지 않을 수 있습니다.",
        ]);
    }
    if doc.sheets().any(|p| (0..p.layer_count()).any(|i| p.layer_has_off_canvas(i))) {
        return migration::tr(l, [
            "已保留畫布外內容。舊版 Irism 可能無法開啟。",
            "已保留画布外内容。旧版 Irism 可能无法打开。",
            "キャンバス外も含めて保存しました。旧版の Irism では開けない場合があります。",
            "Saved with off-canvas content. Older versions of Irism may not open this file.",
            "캔버스 밖의 내용도 저장했습니다. 이전 버전의 Irism에서는 열리지 않을 수 있습니다.",
        ]);
    }
    if copy {
        l.text("已存副本", "複製を保存しました", "Copy saved")
    } else {
        l.text("已儲存原生專案", "保存しました", "Project saved")
    }
}

/// Keep system error numbers usable on a Japanese UI even when Windows itself
/// is running in another language. Only the presentation of the error changes.
pub(super) fn file_message(l: Lang, action: &str, err: &std::io::Error) -> String {
    use std::io::ErrorKind::*;
    if matches!(action, "open" | "recovery")
        && let Some(note) = updates::document::notice(l, err)
    {
        return note;
    }
    if matches!(action,"open"|"recovery") && err.kind()==OutOfMemory {
        return crate::migration::tr(l,[
            "記憶體不足。請關閉其他畫稿或調高記憶體預算，再重新開啟。",
            "内存不足。请关闭其他画稿或调高内存预算后再打开。",
            "メモリが不足しています。他の作品を閉じるか、メモリの割り当てを増やしてから開き直してください。",
            "Not enough memory. Close other documents or increase the memory budget, then reopen the file.",
            "메모리가 부족합니다. 다른 작품을 닫거나 메모리 할당량을 늘린 후 다시 열어 주세요."
        ]).into()
    }
    if l != Lang::Ja {
        return err.to_string();
    }
    let reading = matches!(action, "open" | "profile");
    let text = match (err.kind(), err.to_string().as_str()) {
        (_, "The original file changed. Reopen it before editing.") =>
            "元のファイルが変更されたため、複製の保存を中止しました。今の原稿を Irism 形式（.irsp）で保存してから、元のファイルを開き直してください。",
        (_, "PSD exceeds 30,000 px. Use PSB.") =>
            "幅または高さが 30,000 px を超えています。PSB 形式で書き出してください。",
        (_, "No artwork layers for delivery") =>
            "書き出せるレイヤーがありません。レイヤーの種類と表示状態を確認してください。",
        (_, "Image exceeds the size limit for this format") =>
            "この形式で扱える画像サイズを超えています。キャンバス外の描画を含むレイヤーの大きさも確認してください。",
        (_, "Invalid, incomplete or unsupported Irism project") =>
            "この Irism ファイルは未対応の形式か、破損しています。原稿を上書きせず、対応するバージョンかバックアップを確認してください。",
        (_, "Unsupported or malformed colour profile") =>
            "このカラープロファイルは未対応の形式か、破損しています。",
        (NotFound, _) if action == "source" =>
            "読み込み元のファイルが見つかりません。移動や名前の変更がないか確認し、今の原稿は Irism 形式（.irsp）で保存してください。",
        (NotFound, _) if reading => "ファイルが見つかりません。保存場所とファイル名を確認してください。",
        (NotFound, _) => "保存先のフォルダーが見つかりません。別の保存先を選んでください。",
        (PermissionDenied, _) if action == "source" =>
            "元のファイルの読み取りと保存先への書き込みが許可されているか確認してください。",
        (PermissionDenied, _) if reading => "ファイルを読み取れません。アクセス許可を確認してください。",
        (PermissionDenied, _) => "書き込みが許可されていません。別の保存先を選んでください。",
        (StorageFull, _) => "空き容量が不足しています。別のドライブに保存してください。",
        (FileTooLarge, _) => "ファイルサイズが上限を超えています。",
        (AlreadyExists, _) => "この名前はすでに使われています。別の名前で保存してください。",
        (InvalidData | Unsupported | UnexpectedEof, _) if action == "open" =>
            "ファイル形式に対応していないか、データが破損しています。元のファイルを残し、作成元のソフトで開けるか確認してください。",
        _ if action == "gradient" => "グラデーションを調整できませんでした。元のファイルとレイヤーの状態を確認してください。",
        _ if action == "source" =>
            "元のレイヤー構造を保持した複製を保存できませんでした。今の原稿を Irism 形式（.irsp）で保存してください。",
        _ if action == "profile" => "カラープロファイルを適用できませんでした。",
        _ if action == "open" => "ファイルを開けませんでした。",
        _ if action == "export" => "書き出せませんでした。ファイル形式と保存先を確認してください。",
        _ if action == "recovery" => "自動保存先の空き容量とアクセス許可を確認してください。",
        _ => "保存できませんでした。別の名前または保存先を指定してください。",
    };
    match err.raw_os_error() {
        Some(code) => format!("{text}（Windows エラー {code}）"),
        None => text.to_owned(),
    }
}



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
        if let Some(item) = menu_tree::choose_for_canvas(self, h, &menus, key, pt) {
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
        if let Some(note)=self.updates.library_command(id,h,l).or_else(||self.updates.command(id,l)) {
            self.status=note;
            if !h.is_null(){InvalidateRect(h,null_mut(),0);}
            return;
        }
        self.pending_layer_pick = None;
        if id == pen_keys::guide::COMMAND {
            if let Err(error) = pen_keys::guide::show(h,l) { msg(h,&error,MB_ICONERROR); }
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
                secondary_view::COMMAND => self.toggle_secondary(h)?,
                "canvas.size" | "canvas.scale" => self.change_frame(h,id)?,
                "device.buttons"=>self.pen_settings(h)?,
                "spectrum.settings"=>self.spectrum_settings(h)?,
                "proof.inspect"=>self.proof_inspect(h,self.work.brush.rgb)?,
                "device.setup"=>self.onboard(h)?,
                resources::COMMAND=>self.resource_settings(h)?,
                "device.calibrate"=>self.calibrate(h,false)?,
                "device.profiles"=>self.manage_pen_profiles(h)?,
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
                    self.history = !(self.history && self.painter() && !self.focus
                        && self.spaces.current.pane_visible(Pane::Layers));
                    self.work.prefs.painter=true;
                    self.focus=false;
                    self.spaces.current.reveal(Pane::Layers);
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
                                "別のファイル名を指定してください。",
                                "Choose a different file name",
                            )
                            .into());
                    }
                    self.queue_native(p, true)?;
                }
                "paste.view" => {
                    self.paste_at_view();
                }
                "brush.reset" => { self.confirm_reset(h,BrushReset::Current(self.work.imported_id()))?; }
                "brush.manage_reset" => {self.brush_reset_menu(h)?;}
                "brush.studio" => self.edit_brush(h)?,
                "brush.new"|"brush.duplicate"|"brush.export"|"brush.delete"=>self.quick_brush(h,id,self.work.imported_id())?,
                "brush.import" | "brush.library" => self.manage_brushes(h, id == "brush.import")?,
                "layer.pick_here" => self.arm_layer_pick(),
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
                    if path.metadata().map_err(|e| file_message(l, "profile", &e))?.len() > PROFILE_LIMIT as u64 {
                        return Err(if l == Lang::Ja { "16 MiB 以下の ICC プロファイルを選んでください。" } else { "ICC > 16 MiB" }.into());
                    }
                    let bytes = std::fs::read(&path).map_err(|e| file_message(l, "profile", &e))?;
                    if bytes.is_empty() {
                        return Err(if l == Lang::Ja { "ICC プロファイルが空です。" } else { "ICC" }.into());
                    }
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    if id == "file.proof" {
                        self.work.e.set_proof(&name, &bytes)
                    } else {
                        self.work.e.set_rgb(&name, &bytes, id == "file.rgb")
                    }
                    .map_err(|e| file_message(l, "profile", &e))?;
                }
                "page.manager" => self.manage_pages(h)?,
                "page.team" => self.merge_offline(h)?,
                "page.spread" => self.draw_spread(h)?,
                s if s.starts_with("publish.") => self.publish(h, s)?,
                "spatial.solid" | "spatial.gradient" | "spatial.edit" | "spatial.style" | "spatial.tint" | "spatial.reset" => spatial_fill::run(self, h, id)?,
                "layer.clip_gradient" => {
                    let label = l.text("CLIP 漸層　水平位移 px、垂直位移 px、縮放 %", "CLIP グラデーション　移動量 X（px）・Y（px）・倍率（%）", "CLIP gradient   Move X px, Y px, Scale %");
                    if let Some(value) = prompt(h, l, label, "0  0  100") {
                        let input = value.split(|c: char| c.is_whitespace() || matches!(c, ',' | '，' | '、' | '%'))
                            .filter(|t| !t.is_empty()).map(str::parse::<f64>).collect::<Result<Vec<_>,_>>();
                        let fields=input.as_deref().unwrap_or_default();
                        let [x, y, zoom] = fields else {return Err(label.into());};
                        if !x.is_finite() || !y.is_finite() || !(1.0..=10000.0).contains(zoom) {return Err(label.into());}
                        self.work.e.adjust_clip_gradient(*x,*y,*zoom/100.).map_err(|err| {
                            if err.kind()==std::io::ErrorKind::Unsupported {
                                l.text("此漸層無法安全調整，請檢查原稿和點陣筆跡。","このグラデーションは調整できません。元のファイルや加筆内容を確認してください。","Check the original gradient and any raster edits.").to_string()
                            } else {file_message(l, "gradient", &err)}
                        })?;
                    }
                }
                "layer.retouch_top" => {
                    if !self.work.e.add_top_paint_layer(l.text("補筆", "加筆", "Retouch")) {
                        return Err(l.text("無法新增補筆層", "加筆用レイヤーを追加できませんでした。", "Cannot add a retouch layer").into());
                    }
                }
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
                                        "名前を確認してください。ワークスペースは 24 件まで登録できます。",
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
                                let visible=self.palette_checked(p);
                                self.work.prefs.painter=true;
                                self.focus=false;
                                if p==Pane::Layers{self.history=false;}
                                if visible {
                                    self.spaces.current.hide(p)
                                } else {
                                    self.spaces.current.reveal(p)
                                }
                            } else if s.starts_with("ws.column.") && index<self.spaces.current.columns.len(){
                                let shown=self.painter() && !self.focus;
                                let c=&mut self.spaces.current.columns[index];
                                if c.stack.is_empty(){return Ok(())}
                                c.collapsed=shown && !c.collapsed;
                                self.focus=false;
                                self.work.prefs.painter=true;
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
                "color.save" if self.own_palette && self.active_swatch_group().is_some() => self.add_group_colour(h),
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
                            PRODUCT_VERSION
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
                        let response = if let Some(edge) = SelectionEdge::command(id) {
                            self.edge_prompt(h, edge, &initial)?
                        } else {
                            prompt(h, l, &i.title, &initial)
                        };
                        let Some(s) = response else {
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
                    if ok && id.starts_with("combine.") {
                        self.sync_polygon_mode();
                    }
                    if ok && (id.starts_with("sel.") || id.starts_with("tool.")) {
                        self.cancel_polygon();
                        if let Some(mode) = selection_tools::mode(id) {
                            self.transparent = false;
                            self.status = mode.hint(l).into();
                            self.sub_scroll = 0;
                        }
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
                        || id.starts_with("bucket.")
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
                        || id.starts_with("sampling.")
                        || id.starts_with("bucket.")
                        || matches!(id, "merged" | "layer.sampling")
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
                        || id.starts_with("sampling.")
                        || id.starts_with("brush.overflow")
                        || id.starts_with("bucket.")
                        || matches!(id, "merged" | "tolerance" | "mask.alpha_brush")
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
                    "操作を完了できませんでした",
                    "Could not complete operation",
                )
                .into();
            msg(h, &format!("{}\n{error}", self.status), MB_ICONWARNING);
        }
        if self.session == before_session {
            self.reconcile(size, version);
        }
        if id.starts_with("lang.") || matches!(id,"brush.library"|"brush.import"|"brush.studio"|migration::COMMAND){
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
        let existing = self.saving_target().or_else(||self.origin.as_ref().map(|(path,_)|path.clone())).filter(|_| !ask);
        let path = if let Some(path) = existing {
            path
        } else {
            let name = format!("{}.irsp", self.stem());
            let Some(path) = choose_file(h, false, "Irism\0*.irsp\0", "irsp", &name) else {
                return Ok(false);
            };
            path
        };
        self.queue_native(path,false)?;
        Ok(true)
    }
    pub(super) unsafe fn save_as(&mut self, h: HWND, _png: bool) -> bool {
        match self.save_document(h, true) {
            Ok(b) => b && self.wait_for_saves(h,false) && self.manual == Some(self.work.doc().version()),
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
            let Some(p) = path.or_else(|| {
                let title = migration::tr(l, ["支援的檔案", "支持的文件", "対応するすべてのファイル", "Irism / Images", "지원하는 모든 파일"]);
                let filter = format!("{title}\0*.irsp;*.irsp.bak;*.gwh;*.gwh.bak;*.png;*.jpg;*.jpeg;*.tif;*.tiff;*.webp;*.psd;*.psb;*.clip;*.procreate\0Irism\0*.irsp;*.irsp.bak;*.gwh;*.gwh.bak\0Procreate\0*.procreate\0");
                choose_file(h, true, &filter, "irsp", "")
            }) else { return Ok(()) };
            let p = std::path::absolute(p).map_err(|e| file_message(l, "open", &e))?;
            if id == "file.open" && self.focus_open_file(&p) {
                return Ok(());
            }
            let native = p
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("irsp"))
                && !self.is_recovery_path(&p);
            // Both the revision reader and decoder can identify a future
            // envelope. Do not read a large future file a second time.
            let loaded = (|| -> std::io::Result<_> {
                let revision = if native {
                    match Revision::read(&p) {
                        Err(e) if newer_irsp_version(&e).is_some() => return Err(e),
                        result => result.ok().flatten(),
                    }
                } else { None };
                Ok((revision, Engine::open(&p)?))
            })();
            let (revision, file) = match loaded {
                Ok(opened) => opened,
                Err(error) => {
                    if !h.is_null() && let Some(status) = self.updates.document_update(l, &error, |text, ask| {
                        if ask {
                            msg(h, text, MB_ICONQUESTION | MB_YESNO | MB_DEFBUTTON2) == IDYES
                        } else {
                            msg(h, text, MB_ICONINFORMATION | MB_OK);
                            false
                        }
                    }) {
                        self.status = status;
                        return Ok(());
                    }
                    return Err(file_message(l, "open", &error));
                }
            };
            if !file.import.warnings.is_empty() {
                let summary = format!(
                    "{}   ·   {} × {}   ·   {} {}\n\n{}\n\n{}",
                    file.import.format,
                    file.doc().width(),
                    file.doc().height(),
                    file.doc().layer_count(),
                    l.text("圖層", "レイヤー", "layers"),
                    file.import.message(l),
                    if l == Lang::Ja && matches!(id, "file.place" | "file.drop") {
                        "現在のページを統合して、新しいレイヤーとして読み込みますか？"
                    } else { l.text(
                        "保留來源檔，開啟轉換副本？",
                        "元のファイルを残して、変換した内容で開きますか？",
                        "Keep the source file and open a converted copy?"
                    ) }
                );
                if msg(h, &summary, MB_OKCANCEL | MB_ICONINFORMATION) != IDOK {
                    return Ok(());
                }
            }
            if matches!(id,"file.place"|"file.drop") {
                let mut placed = file;
                placed
                    .set_rgb(
                        &self.work.doc().settings().profile_name,
                        &self.work.doc().profile_bytes().map_err(|e| file_message(l, "profile", &e))?,
                        true,
                    )
                    .map_err(|e| file_message(l, "profile", &e))?;
                let d = self.work.doc();
                if id=="file.drop" {
                    let (w,h)=(placed.doc().width(),placed.doc().height());
                    let factor=(d.width() as f64/w as f64).min(d.height() as f64/h as f64);
                    if factor<1. {
                        let size=|v:usize| ((v as f64*factor).round() as usize).max(1);
                        // Work on a flat disposable copy so source layer locks or
                        // imported objects can never be modified by a drop.
                        let mut flat=Engine::from_rgba(w,h,&placed.doc().rgba(false)).ok_or_else(||l.text("無法讀取圖片","画像を読み込めませんでした。","Cannot read image").to_string())?;
                        if !flat.resample(size(w),size(h),false){return Err(l.text("縮放失敗","画像を縮小できませんでした。","Scale failed").into());}
                        placed=flat;
                    }
                }
                let img = placed.doc();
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
                        .text("無法加入圖層", "画像を新規レイヤーに追加できませんでした。", "Cannot add layer")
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
            self.record_opened_version(&p);
            self.note_recent(&p);
            if id == "file.open" && !h.is_null() {
                self.pending_open_focus = Some(self.work.doc().id());
                InvalidateRect(h, null_mut(), 0);
            }
        }
        Ok(())
    }
    unsafe fn export_as(&mut self, h: HWND, id: &str) -> Result<(), String> {
        let l = self.work.lang();
        if id == "out.source" {
            let format = self.work.e.source_format().ok_or_else(|| "PSD / PSB / CLIP".to_string())?;
            let ext = format.to_ascii_lowercase();
            let note = l.text(
                "另存新檔，保留來源檔中的特殊圖層、隱藏內容和中繼資料。適合在最上方新增一般點陣圖層，或修改相容的點陣層。\n\n若來源已變更或無法保留結構，會停止存檔。請在原軟體重開確認外觀。此模式僅限本次開啟來源檔期間。",
                "特殊レイヤー、非表示レイヤー、メタデータも複製に含まれます。加筆は一番上の新規ラスターレイヤーか、編集に対応した既存のレイヤーで行ってください。\n\n元のファイルが変更された場合や、構造を保てない場合は保存を中止します。保存後は作成元のソフトで確認してください。\n\nこの機能は読み込んだ原稿を開いている間だけ使えます。",
                "Save a new copy including the original special layers, hidden content and metadata. Add raster layers on top or edit supported raster layers.\n\nSaving stops if the source changed or the edits cannot be preserved. Check the result in the original app. Available only while the imported document is open.",
            );
            let source = self.work.e.source_path().ok_or_else(|| format.to_string())?;
            let details = exchange_report::source(&self.work.e, l);
            let summary = format!("{note}\n\n{}  ·  {}{details}", l.text("來源檔","元のファイル","Source"), source.display());
            if msg(h, &summary, MB_OKCANCEL | MB_ICONINFORMATION) != IDOK { return Ok(()); }
            let filter = format!("{format}\0*.{ext}\0");
            let Some(path) = choose_file(h,false,&filter,&ext,&format!("{}-copy.{ext}",self.stem())) else { return Ok(()) };
            if self.copy_name_reserved(&path) || path.exists() {
                return Err(l.text("請使用新的檔名，保留原檔。","まだ使われていないファイル名を指定してください。","Choose a new, unused file name.").into());
            }
            self.work.e.save_source_copy(&path).map_err(|e| match e.kind() {
                std::io::ErrorKind::Unsupported => l.text(
                    "目前的修改無法保留來源結構，未寫入檔案。請先存為 .irsp，或另行匯出轉換副本。",
                    "元のレイヤー構造を保持できないため、複製の保存を中止しました。Irism 形式（.irsp）で保存するか、［書き出し］を使ってください。",
                    "Cannot preserve the original structure. No copy was written. Save as .irsp or use a regular export."
                ).to_string(),
                _ => file_message(l, "source", &e),
            })?;
            self.status=format!("{}  ·  {}",l.text("已另存結構副本","複製を保存しました","Source copy saved"),path.display());
            return Ok(());
        }
        if id == "out.clip" {
            let d = self.work.doc();
            let info=format!("CLIP  ·  sRGB 8  ·  {} × {} px  ·  {} dpi\n\n{}",d.width(),d.height(),d.settings().dpi,
            crate::migration::tr(l, ["另存目前頁面的點陣圖層、群組與遮罩。特殊效果轉為像素，輔助圖層不輸出。請保留 .irsp 原稿，重開副本確認外觀。",
            "另存当前页的栅格图层、组和蒙版。特殊效果转换为像素，不导出辅助图层。请保留 .irsp 原稿，重新打开副本检查外观。",
            "現在のページをラスターレイヤー、フォルダー、マスクで書き出します。特殊効果はラスタライズし、参考資料・下描き・練習用レイヤーは除きます。\n\n編集用の .irsp を残し、書き出したファイルを CLIP STUDIO PAINT で確認してください。",
            "Save this page with raster layers, folders and masks. Effects are rasterized. Helper layers are omitted. Keep the .irsp original and check the copy.",
            "현재 페이지의 래스터 레이어, 폴더와 마스크를 저장합니다. 효과는 래스터화되고 보조 레이어는 제외됩니다. .irsp 원본을 보관하고 사본을 다시 열어 확인하세요."]));
            let info = if (0..d.layer_count())
                .any(|i| d.info(i).is_some_and(|l| l.adjustment.is_some()))
            {
                format!("{info}\n\n{}", crate::migration::tr(l, [
                    "色調調整會合成在最上層，未調整的原圖層將隱藏保留。",
                    "色调调整会合成到最上层，未经调整的原图层将隐藏保留。",
                    "補正後の画像を統合して一番上に置きます。元のレイヤーは非表示で残します。",
                    "The top layer contains the adjusted composite. Original layers are kept hidden.",
                    "색조 보정 결과는 맨 위에 합성됩니다. 보정 전 원본 레이어는 숨겨진 상태로 보존됩니다.",
                ]))
            } else {
                info
            };
            let info = format!("{info}{}",exchange_report::converted(&self.work.e, l, "CLIP"));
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
            if self.copy_name_reserved(&path) {
                return Err(l.text("請另外命名，避免覆寫原稿。","元のファイルには上書きできません。別の名前を指定してください。","Choose another name to protect the original.").into());
            }
            d.save_clip(&path).map_err(|e| file_message(l, "export", &e))?;
            self.status = format!(
                "{}  ·  {}",
                l.text("已另存", "複製を保存しました", "Saved copy"),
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
            let note = format!("{}{}", d.psd_preflight(kind).message(l), exchange_report::converted(&self.work.e, l, &fmt));
            let info = format!(
                "{fmt}  ·  {profile}\n{} × {} px  ·  {} dpi\n\n{}\n{}",
                d.width(),
                d.height(),
                d.settings().dpi,
                l.text(
                    "不含參考、輔助及練習層。保留原生 .irsp 以便修改。",
                    "参考資料・下描き・練習用レイヤーは書き出しません。編集用の原稿は Irism 形式（.irsp）で残してください。",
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
            if self.copy_name_reserved(&path) {
                return Err(l.text("請另外命名，避免覆寫原稿。","元のファイルには上書きできません。別の名前を指定してください。","Choose another name to protect the original.").into());
            }
            d.save_psd(&path, kind).map_err(|e| file_message(l, "export", &e))?;
            self.status = format!(
                "{}  ·  {}",
                l.text("已匯出", "書き出しました", "Exported"),
                path.display()
            );
            return Ok(());
        }
        let Some((kind, white)) = output_kind(id) else {
            return Err(id.into());
        };
        raster_copy::export(self, h, kind, white)
    }
}
