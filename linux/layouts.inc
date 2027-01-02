// Layout changes never replace the document, brush or input profile.
static GtkWidget *quick_button;
static guint desk_flags = 31, desk_slot;
static int pins[6] = {0, 1, 2, 3, 4, 5};
static const int shortcuts[] = {
    SHOW_SECOND, REFERENCE_IMAGE,   GLAZE_LAYER,  MIX_PAD, LAYER_COMPS, MACROS,
    INLINE_RIG,  VALUE_STUDIES,     3025,         4003,    10,          11,
    260,         TONE_INTERMEDIATE, TONE_SIMILAR, SAVE,    PNG,         FIT,
    3100};
static const char *access_title(void) {
    return T("快速存取", "クイックアクセス", "Quick access", "快速访问", "빠른 실행");
}
static const char *layout_title(void) {
    return T("工作區", "ワークスペース", "Workspace", "工作区", "작업 공간");
}
static const char *comp_title(void) {
    return T("圖層構圖", "レイヤーカンプ", "Layer comps", "图层复合", "레이어 구성");
}
static const char *macro_title(void) {
    return T("自動動作", "オートアクション", "Auto actions", "自动动作", "오토 액션");
}
static const char *pin_name(guint i) {
    const char *titles[] = {
        second_name(),
        T("參考圖片", "参考画像", "Reference image", "参考图片", "참고 이미지"),
        glaze_title(),
        pad_title(2),
        comp_title(),
        macro_title(),
        L("人偶"),
        T("明暗小稿", "明暗ラフ", "Value study", "明暗小稿", "명암 스케치"),
        T("智慧清稿", "スマート清書", "Smart cleanup", "智能清稿", "스마트 선 정리"),
        L("藏色筆"),
        L("新增圖層"),
        L("複製圖層"),
        L("新增向量圖層"),
        pad_title(0),
        pad_title(1),
        L("儲存"),
        "PNG",
        L("符合視窗"),
        L("左右翻轉")};
    return titles[i];
}
static gboolean layout_has(int bit) { return !workspace_hidden && (desk_flags & (1u << bit)); }
static void layout_refresh(void) {
    gtk_widget_set_visible(left_rail, layout_has(0));
    gtk_widget_set_visible(left_side, layout_has(1) && !sketch_active());
    gtk_widget_set_visible(gtk_widget_get_parent(a.nav), layout_has(2));
    gtk_widget_set_visible(a.layer_box, layout_has(2));
    gtk_widget_set_visible(top_tools, layout_has(3));
    sketch_refresh();
}
static char *layout_label(int slot) {
    char group[32];
    g_snprintf(group, sizeof group, "layout-%d", slot);
    char *name = g_key_file_get_string(preferences, group, "name", NULL);
    if (name && *name)
        return name;
    g_free(name);
    return g_strdup_printf("%s %d", layout_title(), slot + 1);
}
static void layout_switch(int slot) {
    if (slot < 0 || slot > 3 || !a.body)
        return;
    desk_slot = slot;
    char group[32];
    g_snprintf(group, sizeof group, "layout-%d", slot);
    desk_flags = preference(group, "flags", 31, 0, 63);
    for (guint i = 0; i < G_N_ELEMENTS(pins); i++) {
        char key[24];
        g_snprintf(key, sizeof key, "command-%u", i);
        pins[i] = preference(group, key, i, 0, G_N_ELEMENTS(shortcuts) - 1);
    }
    workspace_hidden = FALSE;
    gboolean mirror = (desk_flags & 32) != 0;
    gtk_box_reorder_child(GTK_BOX(a.body), left_rail, mirror ? -1 : 0);
    gtk_box_reorder_child(GTK_BOX(a.body), left_side, mirror ? -1 : 1);
    if (mirror)
        gtk_box_reorder_child(GTK_BOX(a.body), left_rail, -1);
    gtk_widget_set_size_request(left_side, preference(group, "brush-width", 190, 160, 360), -1);
    gtk_widget_set_size_request(gtk_widget_get_parent(a.nav),
                                preference(group, "colour-width", 206, 206, 360), -1);
    layout_refresh();
}
static void layout_init(void) { layout_switch(preference("desk", "layout", 0, 0, 3)); }
typedef struct {
    GtkWidget *slot, *name, *options[6], *pinned[6], *brush_width, *colour_width;
} LayoutEdit;
static void layout_selection(GtkWidget *w, gpointer data) {
    LayoutEdit *l = data;
    int slot = gtk_combo_box_get_active(GTK_COMBO_BOX(w));
    if (slot < 0)
        return;
    char *name = layout_label(slot);
    gtk_entry_set_text(GTK_ENTRY(l->name), name);
    g_free(name);
    char group[32];
    g_snprintf(group, sizeof group, "layout-%d", slot);
    guint flags = preference(group, "flags", 31, 0, 63);
    for (guint i = 0; i < 6; i++) {
        gtk_toggle_button_set_active(GTK_TOGGLE_BUTTON(l->options[i]), (flags & (1u << i)) != 0);
        char key[24];
        g_snprintf(key, sizeof key, "command-%u", i);
        gtk_combo_box_set_active(GTK_COMBO_BOX(l->pinned[i]),
                                 preference(group, key, i, 0, G_N_ELEMENTS(shortcuts) - 1));
    }
    gtk_spin_button_set_value(GTK_SPIN_BUTTON(l->brush_width),
                              preference(group, "brush-width", 190, 160, 360));
    gtk_spin_button_set_value(GTK_SPIN_BUTTON(l->colour_width),
                              preference(group, "colour-width", 206, 206, 360));
}
static void layout_save(LayoutEdit *l) {
    int slot = gtk_combo_box_get_active(GTK_COMBO_BOX(l->slot));
    char group[32];
    g_snprintf(group, sizeof group, "layout-%d", slot);
    int flags = 0;
    for (int i = 0; i < 6; i++) {
        if (gtk_toggle_button_get_active(GTK_TOGGLE_BUTTON(l->options[i])))
            flags |= 1 << i;
        char key[24];
        g_snprintf(key, sizeof key, "command-%d", i);
        g_key_file_set_integer(preferences, group, key,
                               gtk_combo_box_get_active(GTK_COMBO_BOX(l->pinned[i])));
    }
    g_key_file_set_integer(preferences, group, "flags", flags);
    g_key_file_set_string(preferences, group, "name", nc_text(l->name));
    g_key_file_set_integer(preferences, group, "brush-width",
                           gtk_spin_button_get_value_as_int(GTK_SPIN_BUTTON(l->brush_width)));
    g_key_file_set_integer(preferences, group, "colour-width",
                           gtk_spin_button_get_value_as_int(GTK_SPIN_BUTTON(l->colour_width)));
    g_key_file_set_integer(preferences, "desk", "layout", slot);
    layout_switch(slot);
    store_settings();
}
static void layout_open(void) {
    LayoutEdit l = {0};
    GtkWidget *d = apply_dialog(layout_title());
    GtkWidget *box = put(gtk_dialog_get_content_area(GTK_DIALOG(d)), col(10), 1);
    GtkWidget *line = put(box, row(5), 0);
    l.slot = put(line, gtk_combo_box_text_new(), 1);
    l.name = put(line, gtk_entry_new(), 1);
    gtk_entry_set_max_length(GTK_ENTRY(l.name), 32);
    for (int i = 0; i < 4; i++) {
        char *name = layout_label(i);
        gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(l.slot), name);
        g_free(name);
    }
    GtkWidget *grid = put(box, row(12), 0), *panels = put(grid, col(6), 1),
              *quick = put(grid, col(6), 1);
    caption(panels, layout_title());
    caption(quick, access_title());
    const char *names[] = {
        T("工具列", "ツール", "Tools", "工具栏", "도구"),
        L("筆刷"),
        T("色彩與圖層", "カラーとレイヤー", "Colours and layers", "颜色与图层", "색상 및 레이어"),
        T("命令列", "コマンドバー", "Command bar", "命令栏", "명령 모음"),
        T("畫布輔助", "キャンバス補助", "Canvas aids", "画布辅助", "캔버스 보조"),
        T("筆刷靠右", "ブラシを右側へ", "Brushes on right", "画笔靠右", "브러시 오른쪽 배치")};
    for (int i = 0; i < 6; i++) {
        l.options[i] = put(panels, gtk_check_button_new_with_label(names[i]), 0);
        l.pinned[i] = put(quick, gtk_combo_box_text_new(), 0);
        for (guint j = 0; j < G_N_ELEMENTS(shortcuts); j++)
            gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(l.pinned[i]), pin_name(j));
    }
    l.brush_width = number_input(
        box, T("筆刷欄寬", "ブラシ幅", "Brush panel width", "画笔栏宽", "브러시 패널 너비"), 160, 360,
        190);
    l.colour_width = number_input(
        box, T("色彩欄寬", "カラー欄の幅", "Colour panel width", "颜色栏宽", "색상 패널 너비"), 206,
        360, 206);
    g_signal_connect(l.slot, "changed", G_CALLBACK(layout_selection), &l);
    gtk_combo_box_set_active(GTK_COMBO_BOX(l.slot), desk_slot);
    gtk_widget_show_all(d);
    if (gtk_dialog_run(GTK_DIALOG(d)) == GTK_RESPONSE_OK)
        layout_save(&l);
    gtk_widget_destroy(d);
}
static void quick_access(void) {
    GtkWidget *list = gtk_menu_new();
    for (guint i = 0; i < G_N_ELEMENTS(pins); i++)
        menu_item(list, pin_name(pins[i]), shortcuts[pins[i]]);
    gtk_menu_shell_append(GTK_MENU_SHELL(list), gtk_separator_menu_item_new());
    menu_item(list, layout_title(), DESK_LAYOUT);
    show_list(list, gtk_widget_get_mapped(quick_button) ? quick_button : workspace_menu);
}
