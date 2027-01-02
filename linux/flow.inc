// Device preferences and numbered brush collections. Collections never change the active brush.
static GKeyFile *preferences;
static GtkWidget *favourite_button, *left_side, *left_rail, *top_tools, *workspace_menu;
static gboolean workspace_hidden;
static int preference(const char *group, const char *key, int fallback, int low, int high) {
    if (!preferences || !g_key_file_has_key(preferences, group, key, NULL))
        return fallback;
    GError *e = NULL;
    int n = g_key_file_get_integer(preferences, group, key, &e);
    if (e || n < low || n > high)
        n = fallback;
    g_clear_error(&e);
    return n;
}
static void store_settings(void) {
    if (!profile || !preferences)
        return;
    char *p = g_build_filename(profile, "desktop.ini", NULL);
    if (!g_key_file_save_to_file(preferences, p, NULL))
        note(L("無法儲存設定"));
    g_free(p);
}
static void read_settings(void) {
    preferences = g_key_file_new();
    if (!profile)
        return;
    char *p = g_build_filename(profile, "desktop.ini", NULL);
    if (!g_key_file_load_from_file(preferences, p, G_KEY_FILE_NONE, NULL)) {
        g_key_file_unref(preferences);
        preferences = g_key_file_new();
    }
    g_free(p);
}
static void refresh_shelf(void) {
    if (!a.doc)
        return;
    if (favourite_button) {
        char *s = g_strdup_printf("☆  %s %d   ·   %d  ▾", L("常用筆刷"), I(1300) + 1, I(1301));
        gtk_button_set_label(GTK_BUTTON(favourite_button), s);
        g_free(s);
    }
}
static gboolean tip_valid(int kind) {
    return (kind >= 0 && kind < 6) || (kind >= 10 && kind < 20 + I(17)) || (kind >= 148 && kind < 154);
}
static void dismiss_menu(GtkWidget *w, gpointer u) {
    (void)u;
    gtk_widget_destroy(w);
}
static void show_list(GtkWidget *menu, GtkWidget *anchor) {
    g_signal_connect(menu, "selection-done", G_CALLBACK(dismiss_menu), NULL);
    gtk_widget_show_all(menu);
    gtk_menu_popup_at_widget(GTK_MENU(menu), anchor, GDK_GRAVITY_SOUTH_WEST, GDK_GRAVITY_NORTH_WEST,
                             NULL);
}
static void choose_collection(GtkWidget *w, gpointer data) {
    (void)w;
    if (!a.drag && !a.choosing && iw_command(a.doc, 1300, GPOINTER_TO_INT(data), ""))
        refresh_shelf();
}
static gboolean persist_shelf(void) {
    if (profile && !iw_command(a.doc, 1311, 0, profile)) {
        note(L("無法儲存設定"));
        return FALSE;
    }
    if (profile && current)
        current->shelf_version = ++shelf_version;
    refresh_shelf();
    return TRUE;
}
static void favourite_change(GtkWidget *w, gpointer data) {
    (void)w;
    int op = GPOINTER_TO_INT(data) / 100, index = GPOINTER_TO_INT(data) % 100;
    if (a.drag || index >= I(1301) || !iw_command(a.doc, op, index, ""))
        return;
    if (op == 1302) {
        int tip = I(1320 + index);
        select_row(tip);
        select_tip(tip);
        gtk_range_set_value(GTK_RANGE(a.size), I(1340 + index));
        gtk_range_set_value(GTK_RANGE(a.opacity), (I(1360 + index) * 100 + 127) / 255);
        gtk_range_set_value(GTK_RANGE(a.steady), I(43) == 101 ? -1 : I(43));
        gtk_range_set_value(GTK_RANGE(a.flow), I(44) == 101 ? -1 : I(44));
    } else
        persist_shelf();
}
static gboolean add_favourite(void) {
    char args[32];
    g_snprintf(args, sizeof args, "%d %d", (int)lround(range(a.size)),
               (int)lround(range(a.opacity) * 2.55));
    if (!iw_command(a.doc, 1301, a.tip, args)) {
        note(L("目前無法執行此操作"));
        return FALSE;
    }
    return persist_shelf();
}
static void favourites(void) {
    GtkWidget *list = gtk_menu_new();
    GtkWidget *groups =
        sub_menu(list, T("筆刷組", "ブラシセット", "Brush sets", "画笔组", "브러시 세트"));
    for (int group = 0; group < 8; group++) {
        char *title = g_strdup_printf("%s %d", L("常用筆刷"), group + 1);
        GtkWidget *entry = gtk_check_menu_item_new_with_label(title);
        g_free(title);
        gtk_check_menu_item_set_draw_as_radio(GTK_CHECK_MENU_ITEM(entry), TRUE);
        gtk_check_menu_item_set_active(GTK_CHECK_MENU_ITEM(entry), group == I(1300));
        gtk_menu_shell_append(GTK_MENU_SHELL(groups), entry);
        g_signal_connect(entry, "activate", G_CALLBACK(choose_collection), GINT_TO_POINTER(group));
    }
    menu_item(list, L("收藏目前筆刷"), FAVOURITE_SAVE);
    int n = MIN(I(1301), 16);
    GtkWidget *manage = n ? sub_menu(list, L("管理常用筆刷")) : NULL;
    for (int j = 0; j < n; j++) {
        char name[512] = {0}, title[640];
        g_snprintf(title, sizeof title, "%d   %s     %d px", j + 1,
                   brush_name(I(1320 + j), name, sizeof name), I(1340 + j));
        GtkWidget *it = gtk_menu_item_new_with_label(title);
        gtk_menu_shell_append(GTK_MENU_SHELL(list), it);
        g_signal_connect(it, "activate", G_CALLBACK(favourite_change), GINT_TO_POINTER(130200 + j));
        GtkWidget *sub = sub_menu(manage, title);
        for (int k = 1303; k <= 1305; k++) {
            GtkWidget *option = gtk_menu_item_new_with_label(k == 1303   ? L("移除")
                                                             : k == 1304 ? L("上移")
                                                                         : L("下移"));
            gtk_menu_shell_append(GTK_MENU_SHELL(sub), option);
            gtk_widget_set_sensitive(option, k == 1303 || (k == 1304 ? j > 0 : j < n - 1));
            g_signal_connect(option, "activate", G_CALLBACK(favourite_change),
                             GINT_TO_POINTER(k * 100 + j));
        }
    }
    if (n)
        menu_item(list, L("匯出常用筆刷…"), FAVOURITE_EXPORT);
    show_list(list, favourite_button);
}
static const char *reset_name(int k) {
    const char *titles[] = {L("重設目前筆刷"), L("還原所有內建筆刷"), L("移除所有匯入筆刷"),
                            L("筆刷庫恢復原廠設定"), L("復原上次筆刷庫變更")};
    return titles[k];
}
static gboolean reset_library(int k, gboolean confirm) {
    if (k < 0 || k > 4 || !profile)
        return FALSE;
    const char *why =
        k == 4 ? L("交換目前筆刷庫與上次備份。") : L("會先備份筆刷庫和收藏，僅保留上一份。");
    if (confirm && !ask(reset_name(k), why, reset_name(k)))
        return FALSE;
    int packed =
        a.tip | ((int)lround(range(a.size)) << 8) | ((int)lround(range(a.opacity) * 2.55) << 20);
    if (!iw_command(a.doc, 1312 + k, packed, profile)) {
        note(L("目前無法執行此操作"));
        return FALSE;
    }
    if (current)
        current->shelf_version = ++shelf_version;
    int details = I(1317);
    int tip = details ? details & 255 : 10;
    a.tip = tip;
    refresh_brushes();
    select_row(tip);
    select_tip(tip);
    if (details) {
        gtk_range_set_value(GTK_RANGE(a.size), (details >> 8) & 4095);
        gtk_range_set_value(GTK_RANGE(a.opacity), (((details >> 20) & 255) * 100 + 127) / 255);
    }
    refresh_shelf();
    return TRUE;
}
