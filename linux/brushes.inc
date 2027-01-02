static void shelf_changed(int next) {
    persist_shelf();
    a.tip = next;
    refresh_brushes();
    select_tip(next);
}
static void brush_file(int id) {
    static const int duplicate = 949, remove = 1307, rename = 1306;
    int tip = a.tip;
    char name[512] = {0};
    const char *current = brush_name(tip, name, sizeof name);
    gboolean user = tip >= 20 && tip < 148;
    if ((id == remove || id == rename) && !user) {
        note(T("請先複製內建筆刷", "標準ブラシを複製してください",
               "Duplicate this built-in brush first", "请先复制内置画笔",
               "기본 브러시를 먼저 복제하세요"));
        return;
    }
    if (id == 947) {
        if (tip < 10 || !(I(940 + tip) & 4)) {
            note(T("這支筆刷無法匯出", "このブラシは書き出せません", "This brush cannot be exported",
                   "此画笔无法导出", "내보낼 수 없습니다"));
            return;
        }
        char *path = choose(TRUE, "Irism.irbrush", "*.irbrush");
        if (!path)
            return;
        if (!ends(path, ".irbrush")) {
            char *next = g_strconcat(path, ".irbrush", NULL);
            g_free(path);
            path = next;
        }
        if (g_file_test(path, G_FILE_TEST_EXISTS) || !iw_command(a.doc, id, tip, path))
            note(T("請另選新的檔名", "別のファイル名を指定してください", "Choose a new file name",
                   "请使用新文件名", "새 이름을 지정하세요"));
        else
            note(path);
        g_free(path);
        return;
    }
    if (id == remove) {
        if (ask(T("移除筆刷？", "削除しますか？", "Remove brush?", "移除画笔？", "브러시 삭제?"),
                current, T("移除", "削除", "Remove", "移除", "삭제")) &&
            iw_action(a.doc, id, tip))
            shelf_changed(10);
        return;
    }
    const char *action =
        id == duplicate ? T("複製筆刷", "ブラシを複製", "Duplicate brush", "复制画笔", "브러시 복제")
                        : T("重新命名", "名前の変更", "Rename", "重命名", "이름 변경");
    GtkWidget *d = gtk_dialog_new_with_buttons(action, GTK_WINDOW(a.win), GTK_DIALOG_MODAL,
                                               T("取消", "キャンセル", "Cancel", "取消", "취소"),
                                               GTK_RESPONSE_CANCEL, action, GTK_RESPONSE_OK, NULL);
    GtkWidget *entry = put(gtk_dialog_get_content_area(GTK_DIALOG(d)), gtk_entry_new(), 0);
    gtk_widget_set_margin_top(entry, 12);
    gtk_widget_set_margin_bottom(entry, 12);
    gtk_entry_set_max_length(GTK_ENTRY(entry), 60);
    char *text = g_strdup_printf("%s%s", current, id == duplicate ? " 2" : "");
    gtk_entry_set_text(GTK_ENTRY(entry), text);
    g_free(text);
    gtk_widget_show_all(d);
    if (gtk_dialog_run(GTK_DIALOG(d)) == GTK_RESPONSE_OK) {
        int size = range(a.size), opacity = lround(range(a.opacity) * 2.55);
        int arg = id == duplicate ? tip | (size << 8) | (opacity << 20) : tip;
        if (iw_command(a.doc, id, arg, gtk_entry_get_text(GTK_ENTRY(entry)))) {
            shelf_changed(id == duplicate ? 19 + I(17) : tip);
            gtk_range_set_value(GTK_RANGE(a.size), size);
        } else
            note(T("無法儲存筆刷", "保存できません", "Brush change failed", "无法保存画笔",
                   "저장 실패"));
    }
    gtk_widget_destroy(d);
}
static void preview_brush(GtkWidget *list, GtkListBoxRow *r, gpointer data) {
    (void)list;
    (void)data;
    if (!r || a.drag)
        return;
    int id = GPOINTER_TO_INT(g_object_get_data(G_OBJECT(r), "id"));
    if (a.tip != id)
        select_tip(id);
    set_tool(BRUSH);
    command(PANEL_BRUSH);
}
static gboolean brush_menu(GtkWidget *w, GdkEventButton *ev, gpointer data) {
    (void)data;
    if (a.drag)
        return FALSE;
    GtkListBoxRow *r = gtk_list_box_get_row_at_y(GTK_LIST_BOX(w), ev->y);
    if (!r)
        return FALSE;
    if (ev->button == 1 && r == gtk_list_box_get_selected_row(GTK_LIST_BOX(w))) {
        set_tool(BRUSH);
        return FALSE;
    }
    if (ev->button != 3)
        return FALSE;
    gtk_list_box_select_row(GTK_LIST_BOX(w), r);
    GtkWidget *m = gtk_menu_new();
    const int ids[] = {NEW_TIP, 949, 1306, IMPORT_BRUSH, 947, 1307};
    const char *titles[] = {T("新增筆刷", "ブラシを作成", "New brush", "新建画笔", "새 브러시"),
                            T("複製筆刷", "ブラシを複製", "Duplicate", "复制画笔", "복제"),
                            T("重新命名", "名前の変更", "Rename", "重命名", "이름 변경"),
                            T("匯入筆刷", "読み込み", "Import", "导入", "가져오기"),
                            T("匯出筆刷", "書き出し", "Export", "导出", "내보내기"),
                            T("移除筆刷", "削除", "Remove", "移除", "삭제")};
    for (int i = 0; i < 6; i++) {
        GtkWidget *item = gtk_menu_item_new_with_label(titles[i]);
        gtk_menu_shell_append(GTK_MENU_SHELL(m), item);
        if (i == 2 || i == 5)
            gtk_widget_set_sensitive(item, a.tip >= 20 && a.tip < 148);
        if (i == 4)
            gtk_widget_set_sensitive(item, a.tip >= 10 && (I(940 + a.tip) & 4));
        g_signal_connect(item, "activate", G_CALLBACK(click), GINT_TO_POINTER(ids[i]));
    }
    GtkWidget *edit = gtk_menu_item_new_with_label(
        T("筆刷編輯器…", "ブラシエディター…", "Brush editor…", "画笔编辑器…", "브러시 편집기…"));
    gtk_menu_shell_prepend(GTK_MENU_SHELL(m), edit);
    g_signal_connect(edit, "activate", G_CALLBACK(click), GINT_TO_POINTER(PANEL_BRUSH));
    gtk_menu_attach_to_widget(GTK_MENU(m), w, NULL);
    g_signal_connect(m, "selection-done", G_CALLBACK(gtk_widget_destroy), NULL);
    gtk_widget_show_all(m);
    gtk_menu_popup_at_pointer(GTK_MENU(m), (GdkEvent *)ev);
    return TRUE;
}
