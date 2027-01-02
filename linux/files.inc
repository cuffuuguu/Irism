static gboolean ask(const char *title, const char *text, const char *yes) {
    GtkWidget *d = gtk_message_dialog_new(GTK_WINDOW(a.win), GTK_DIALOG_MODAL, GTK_MESSAGE_WARNING,
                                          GTK_BUTTONS_NONE, "%s", title);
    gtk_message_dialog_format_secondary_text(GTK_MESSAGE_DIALOG(d), "%s", text);
    gtk_dialog_add_buttons(GTK_DIALOG(d), T("取消", "キャンセル", "Cancel", "取消", "취소"),
                           GTK_RESPONSE_CANCEL, yes, GTK_RESPONSE_OK, NULL);
    gtk_dialog_set_default_response(GTK_DIALOG(d), GTK_RESPONSE_CANCEL);
    gboolean ok = gtk_dialog_run(GTK_DIALOG(d)) == GTK_RESPONSE_OK;
    gtk_widget_destroy(d);
    return ok;
}
static char *choose(gboolean writing, const char *name, const char *ext) {
    const char *action =
        writing ? T("儲存", "保存", "Save", "保存", "저장") : T("開啟", "開く", "Open", "打开", "열기");
    GtkWidget *d = gtk_file_chooser_dialog_new(action, GTK_WINDOW(a.win),
                                               writing ? GTK_FILE_CHOOSER_ACTION_SAVE
                                                       : GTK_FILE_CHOOSER_ACTION_OPEN,
                                               T("取消", "キャンセル", "Cancel", "取消", "취소"),
                                               GTK_RESPONSE_CANCEL, action, GTK_RESPONSE_ACCEPT, NULL);
    if (writing)
        gtk_file_chooser_set_current_name(GTK_FILE_CHOOSER(d), name);
    GtkFileFilter *filter = gtk_file_filter_new();
    gtk_file_filter_set_name(filter, ext);
    char **items = g_strsplit(ext, " ", 0);
    for (char **p = items; *p; p++) {
        char *upper = g_ascii_strup(*p, -1);
        gtk_file_filter_add_pattern(filter, *p);
        gtk_file_filter_add_pattern(filter, upper);
        g_free(upper);
    }
    g_strfreev(items);
    gtk_file_chooser_add_filter(GTK_FILE_CHOOSER(d), filter);
    filter = gtk_file_filter_new();
    gtk_file_filter_set_name(filter, "*");
    gtk_file_filter_add_pattern(filter, "*");
    gtk_file_chooser_add_filter(GTK_FILE_CHOOSER(d), filter);
    char *path = gtk_dialog_run(GTK_DIALOG(d)) == GTK_RESPONSE_ACCEPT
                     ? gtk_file_chooser_get_filename(GTK_FILE_CHOOSER(d))
                     : NULL;
    gtk_widget_destroy(d);
    return path;
}
static gboolean ends(const char *name, const char *suffix) {
    size_t n = strlen(name), s = strlen(suffix);
    return n >= s && !g_ascii_strcasecmp(name + n - s, suffix);
}
#ifdef IRISM_CHECK
static gboolean save_to(int op, const char *path) { return queue_save(op, path, FALSE); }
#endif
static const char *suffix(int op) {
    switch (op) {
    case PSD:
        return ".psd";
    case PSB:
        return ".psb";
    case CLIP:
        return ".clip";
    case CMYK_JPEG:
    case JPEG:
        return ".jpg";
    case CMYK_TIFF:
    case TIFF:
        return ".tiff";
    case WEBP:
        return ".webp";
    case PNG:
    case ALPHA_PNG:
        return ".png";
    default:
        return ".irsp";
    }
}
static gboolean saving_to(int op, gboolean background) {
    if (!current || a.drag || a.choosing)
        return FALSE;
    if (current->writing && !finish_save(current, !background)) {
        if (current->writing)
            note(T("正在儲存", "保存中", "Save in progress", "保存中", "저장 중"));
        return FALSE;
    }
    char *p = NULL;
    if (op == SAVE && a.filename)
        p = g_strdup(a.filename);
    else {
        const char *ext = suffix(op);
        if ((op == CMYK_TIFF || op == CMYK_JPEG) &&
            !ask(op == CMYK_TIFF ? "CMYK TIFF" : "CMYK JPEG",
                 L("輸出目前頁的合併副本，透明區域將轉為白底。"), L("繼續")))
            return FALSE;
        if ((op == PSD || op == PSB || op == CLIP) &&
            !ask(T("匯出副本", "コピーを書き出す", "Export a copy", "导出副本", "사본 내보내기"),
                 T("部分圖層會轉換或合併。請另存 IRSP 保留原稿。",
                   "一部のレイヤーは変換・統合されます。原稿は IRSP で保存してください。",
                   "Some layers may be converted or merged. Keep an IRSP original.",
                   "部分图层会转换或合并。请另存 IRSP 保留原稿。",
                   "일부 레이어가 병합될 수 있습니다. IRSP 원본을 보관하세요."),
                 ext))
            return FALSE;
        char *name = g_strconcat("Irism", ext, NULL), *pattern = g_strconcat("*", ext, NULL);
        p = choose(TRUE, name, pattern);
        g_free(name);
        g_free(pattern);
        if (!p)
            return FALSE;
        if (!ends(p, ext) && !((op == JPEG || op == CMYK_JPEG) && ends(p, ".jpeg")) &&
            !((op == TIFF || op == CMYK_TIFF) && ends(p, ".tif"))) {
            char *next = g_strconcat(p, ext, NULL);
            g_free(p);
            p = next;
        }
        if (g_file_test(p, G_FILE_TEST_EXISTS) && (exchange_format(op) || g_strcmp0(a.filename, p))) {
            note(T("請另選新檔名，原檔保持不變。", "別のファイル名を選んでください。",
                   "Choose a new name. Original preserved.", "请另选新文件名。",
                   "새 파일 이름을 선택하세요."));
            g_free(p);
            return FALSE;
        }
        if (op == PNG && g_file_test(p, G_FILE_TEST_EXISTS)) {
            g_free(p);
            return FALSE;
        }
    }
    gboolean ok = queue_save(op, p, background);
    if (!ok)
        note(T("無法儲存，請另存新檔。", "保存できません。別名で保存してください。",
               "Save failed. Try Save As.", "无法保存，请另存为。",
               "저장 실패. 다른 이름으로 저장하세요."));
    g_free(p);
    return ok;
}
static gboolean save_as(int op) { return saving_to(op, FALSE); }
static gboolean allow_replace(void) {
    if (current && current->writing)
        finish_save(current, TRUE);
    if (!a.dirty)
        return TRUE;
    GtkWidget *d = gtk_message_dialog_new(GTK_WINDOW(a.win), GTK_DIALOG_MODAL, GTK_MESSAGE_QUESTION,
                                          GTK_BUTTONS_NONE, "%s",
                                          T("要先儲存變更嗎？", "変更を保存しますか？", "Save changes?",
                                            "要保存更改吗？", "변경 사항을 저장할까요?"));
    gtk_dialog_add_buttons(GTK_DIALOG(d), T("捨棄", "破棄", "Discard", "放弃", "버리기"),
                           GTK_RESPONSE_REJECT, T("取消", "キャンセル", "Cancel", "取消", "취소"),
                           GTK_RESPONSE_CANCEL, T("儲存", "保存", "Save", "保存", "저장"),
                           GTK_RESPONSE_ACCEPT, NULL);
    gtk_dialog_set_default_response(GTK_DIALOG(d), GTK_RESPONSE_ACCEPT);
    int result = gtk_dialog_run(GTK_DIALOG(d));
    gtk_widget_destroy(d);
    return result == GTK_RESPONSE_REJECT || (result == GTK_RESPONSE_ACCEPT && save_as(SAVE));
}
static gboolean install(void *doc, const char *file) {
    return add_document(doc, file, NULL, (IrismFileRevision){0});
}
static gboolean open_path(const char *path) {
    gboolean native = ends(path, ".irsp");
    unsigned flags = 0;
    IrismFileRevision stamp = {0};
    gboolean exchange =
        ends(path, ".psd") || ends(path, ".psb") || ends(path, ".clip") || ends(path, ".procreate");
    void *next = native     ? iw_open_checked(path, &stamp)
                 : exchange ? iw_import(path, FALSE, &flags)
                            : gw_open(path, FALSE);
    if (!add_document(next, native ? path : NULL, path, stamp)) {
        note(T("無法開啟，已保留目前畫布。", "開けません。現在の作品を保持しました。",
               "Could not open file. Current canvas retained.", "无法打开，保留当前画布。",
               "파일을 열 수 없습니다."));
        return FALSE;
    }
    if (!native)
        note(T("已匯入副本，部分內容可能有損。請另存 IRSP。",
               "コピーを読み込みました。変換による差異があります。IRSP で保存してください。",
               "Imported copy. Conversion may be lossy. Save as IRSP.",
               "已导入副本，部分内容可能有损。请另存 IRSP。",
               "사본을 가져왔습니다. 변환 손실이 있을 수 있습니다. IRSP로 저장하세요."));
    return TRUE;
}
static void create_doc(void) {
    GtkWidget *d = gtk_dialog_new_with_buttons(
        T("新增畫布", "新規キャンバス", "New canvas", "新建画布", "새 캔버스"), GTK_WINDOW(a.win),
        GTK_DIALOG_MODAL, T("取消", "キャンセル", "Cancel", "取消", "취소"), GTK_RESPONSE_CANCEL,
        T("建立", "作成", "Create", "创建", "만들기"), GTK_RESPONSE_OK, NULL);
    GtkWidget *line = put(gtk_dialog_get_content_area(GTK_DIALOG(d)), row(9), 0);
    gtk_container_set_border_width(GTK_CONTAINER(line), 20);
    GtkWidget *x = put(line, gtk_spin_button_new_with_range(1, 300000, 1), 1);
    put(line, label("×"), 0);
    GtkWidget *y = put(line, gtk_spin_button_new_with_range(1, 300000, 1), 1);
    put(line, label("px"), 0);
    gtk_spin_button_set_value(GTK_SPIN_BUTTON(x), 1800);
    gtk_spin_button_set_value(GTK_SPIN_BUTTON(y), 1800);
    put(line, label(L("圖層")), 0);
    GtkWidget *count = put(line, gtk_spin_button_new_with_range(1, 2048, 1), 0);
    gtk_spin_button_set_value(GTK_SPIN_BUTTON(count), 1);
    gtk_widget_show_all(d);
    int result = gtk_dialog_run(GTK_DIALOG(d));
    int width = gtk_spin_button_get_value_as_int(GTK_SPIN_BUTTON(x)),
        height = gtk_spin_button_get_value_as_int(GTK_SPIN_BUTTON(y)),
        layers = gtk_spin_button_get_value_as_int(GTK_SPIN_BUTTON(count));
    gtk_widget_destroy(d);
    if (result == GTK_RESPONSE_OK &&
        (width > 96000000 / height || !install(gw_create(width, height, layers), NULL)))
        note(T("畫布過大", "キャンバスが大きすぎます", "Canvas too large", "画布过大",
               "캔버스가 너무 큽니다"));
}
#include "brushes.inc"
static void custom_tip(void) {
    GtkWidget *d = gtk_dialog_new_with_buttons(
        T("自訂筆刷", "カスタムブラシ", "Custom brush", "自定义画笔", "사용자 브러시"),
        GTK_WINDOW(a.win), GTK_DIALOG_MODAL, T("取消", "キャンセル", "Cancel", "取消", "취소"),
        GTK_RESPONSE_CANCEL, T("建立", "作成", "Create", "创建", "만들기"), GTK_RESPONSE_OK, NULL);
    GtkWidget *fields = put(gtk_dialog_get_content_area(GTK_DIALOG(d)), col(10), 0);
    gtk_container_set_border_width(GTK_CONTAINER(fields), 16);
    GtkWidget *name = put(fields, gtk_entry_new(), 0),
              *shape = put(fields, gtk_combo_box_text_new(), 0);
    gtk_entry_set_max_length(GTK_ENTRY(name), 44);
    gtk_entry_set_text(GTK_ENTRY(name),
                       T("新筆刷", "新しいブラシ", "New brush", "新画笔", "새 브러시"));
    const char *tips[] = {T("圓頭", "丸型", "Round", "圆头", "원형"),
                          T("扁頭", "平型", "Flat", "扁头", "평붓"),
                          T("榛形", "フィルバート", "Filbert", "榛形", "필버트"),
                          T("斜切", "斜め平型", "Angled", "斜切", "사선"),
                          T("目前圖層", "現在のレイヤー", "Current layer", "当前图层", "현재 레이어")};
    for (int i = 0; i < 5; i++)
        gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(shape), tips[i]);
    gtk_combo_box_set_active(GTK_COMBO_BOX(shape), 0);
    gtk_widget_show_all(d);
    if (gtk_dialog_run(GTK_DIALOG(d)) == GTK_RESPONSE_OK) {
        int type = gtk_combo_box_get_active(GTK_COMBO_BOX(shape));
        if (iw_command(a.doc, 944, (type + 4) % 8, gtk_entry_get_text(GTK_ENTRY(name)))) {
            if (profile && !iw_command(a.doc, 1311, 0, profile))
                note(T("筆刷尚未儲存", "ブラシ未保存", "Brush not saved", "画笔未保存", "저장 실패"));
            refresh_brushes();
            select_row(19 + I(17));
        } else
            note(T("無法新增筆刷", "追加できません", "Cannot add brush", "无法新增画笔", "추가 실패"));
    }
    gtk_widget_destroy(d);
}
static gboolean import_path(const char *path, gboolean brush) {
    if (!a.doc || a.drag || a.choosing || !path || !g_file_test(path, G_FILE_TEST_IS_REGULAR))
        return FALSE;
    if (!brush) {
        if (iw_place(a.doc, path)) {
            update(TRUE);
            return TRUE;
        }
        note(L("請確認圖片尺寸、圖層數和鎖定狀態。"));
        return FALSE;
    }
    int prior = I(17);
    if (iw_load_brushes(a.doc, path)) {
        note(I(421) == 1 ? T("部分轉換", "一部変換", "Partial conversion", "部分转换", "일부 변환")
                         : path);
        shelf_changed(20 + prior);
        return TRUE;
    }
    note(T("無法匯入筆刷", "読み込み失敗", "Brush import failed", "导入失败", "가져오기 실패"));
    return FALSE;
}
static void drop_uri(GtkWidget *widget, GdkDragContext *context, gint x, gint y, GtkSelectionData *data,
                     guint info, guint time, gpointer extra) {
    (void)x;
    (void)y;
    (void)info;
    (void)extra;
    gboolean brush = widget == a.brushes;
    if (sketch_active()) {
        gtk_drag_finish(context, FALSE, FALSE, time);
        return;
    }
    gboolean ok = FALSE;
    char **paths = gtk_selection_data_get_uris(data);
    if (paths && paths[0] && !paths[1]) {
        char *hostname = NULL, *path = g_filename_from_uri(paths[0], &hostname, NULL);
        if (path && (!hostname || !*hostname || !g_ascii_strcasecmp(hostname, "localhost"))) {
            if (!brush && (ends(path, ".irsp") || ends(path, ".psd") || ends(path, ".psb") ||
                           ends(path, ".clip") || ends(path, ".procreate")))
                ok = open_path(path);
            else
                ok = import_path(path, brush);
        }
        g_free(hostname);
        g_free(path);
    }
    g_strfreev(paths);
    gtk_drag_finish(context, ok, FALSE, time);
}
static gboolean request_drop(GtkWidget *widget, GdkDragContext *context, gint x, gint y, guint time,
                             gpointer data) {
    (void)x;
    (void)y;
    (void)data;
    GdkAtom type = gtk_drag_dest_find_target(widget, context, NULL);
    if (type == GDK_NONE)
        return FALSE;
    gtk_drag_get_data(widget, context, type, time);
    return TRUE;
}
static void drop_target(GtkWidget *widget) {
    gtk_drag_dest_set(widget, GTK_DEST_DEFAULT_MOTION | GTK_DEST_DEFAULT_HIGHLIGHT, NULL, 0,
                      GDK_ACTION_COPY);
    g_signal_connect(widget, "drag-drop", G_CALLBACK(request_drop), NULL);
    gtk_drag_dest_add_uri_targets(widget);
    g_signal_connect(widget, "drag-data-received", G_CALLBACK(drop_uri), NULL);
}
#include "history.inc"
static void command(int op) {
    if (a.frozen || a.drag || a.choosing)
        return;
    if (sketch_active() && sketch_command(op))
        return;
    if (op == CMYK_TIFF || op == CMYK_JPEG) {
        saving_to(op, TRUE);
        return;
    }
    if (op >= FIND_COMMAND && op < GEOMETRY_BASE) {
        host_command(op);
        return;
    }
    if ((op >= PANEL_GEOMETRY && op <= EDIT_CURVE) || (op > GEOMETRY_BASE && op <= GEOMETRY_BASE + 6)) {
        open_panel_command(op);
        return;
    }
    if (op >= 5000) {
        gtk_range_set_value(GTK_RANGE(a.size), op - 5000);
        set_tool(BRUSH);
        return;
    }
    if (op == 3200) {
        zoom_at(center(), 1 / a.scale);
        return;
    }
    if (op >= 4000) {
        select_row(op - 4000);
        return;
    }
    if (op >= 3000 && op < 3033) {
        set_tool(op - 3000);
        return;
    }
    switch (op) {
    case NEW:
        create_doc();
        return;
    case OPEN:
    case PLACE:
    case IMPORT_BRUSH: {
        char *path = choose(
            FALSE, NULL,
            op == IMPORT_BRUSH ? "*.irbrush *.irbrushset *.abr *.sut *.brush *.brushset *.png"
            : op == PLACE
                ? "*.png *.jpg *.jpeg *.webp *.tiff *.tif"
                : "*.irsp *.png *.jpg *.jpeg *.webp *.tif *.tiff *.psd *.psb *.clip *.procreate");
        if (!path)
            return;
        if (op == OPEN)
            open_path(path);
        else
            import_path(path, op == IMPORT_BRUSH);
        g_free(path);
        return;
    }
    case CLOSE_TAB:
        close_tab();
        return;
    case HISTORY:
        show_history();
        return;
    case VERSION_COPY:
        save_version();
        return;
    case JPEG:
    case WEBP:
    case TIFF:
    case PSB:
    case ALPHA_PNG:
    case SAVE:
    case SAVE_AS:
    case PNG:
    case PSD:
    case CLIP:
        saving_to(op, TRUE);
        return;
    case FIT:
        fit();
        return;
    case ZOOM_IN:
        zoom_at(center(), 1.2);
        return;
    case ZOOM_OUT:
        zoom_at(center(), 1 / 1.2);
        return;
    case RESET_ANGLE:
        a.angle = 0;
        view_status();
        return;
    case NEW_TIP:
        custom_tip();
        return;
    case 949:
    case 947:
    case 1307:
    case 1306:
        brush_file(op);
        return;
    case 3100:
        a.mirror = !a.mirror;
        redraw();
        return;
    default:
        if (op < 10)
            gw_action(a.doc, op, 0);
        else if (!iw_action(a.doc, op, 0))
            note(T("目前圖層無法執行這項操作", "このレイヤーでは実行できません",
                   "Unavailable on this layer", "当前图层不支持此操作",
                   "이 레이어에서 사용할 수 없습니다"));
        update(TRUE);
    }
}
