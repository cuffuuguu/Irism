// Menu commands, inspector shortcuts and canvas gestures share stable keys.
// Text for all five languages and the actual numeric limits come from Rust.
static Json *tool_group(const char *slug) {
    Json *groups = field(flow_catalog, "actions");
    for (size_t i = 0; i < array_size(groups); i++) {
        Json *g = element(groups, i);
        if (same(word(g, "id"), slug))
            return g;
    }
    return NULL;
}
static Json *tool_def(int tool) {
    if (tool >= 16 && tool <= 19)
        return filter_for(tool);
    Json *groups = field(flow_catalog, "actions");
    for (size_t i = 0; i < array_size(groups); i++) {
        Json *items = field(element(groups, i), "items");
        for (size_t j = 0; j < array_size(items); j++) {
            Json *r = element(items, j);
            if (same(word(r, "kind"), "tool") && number(r, "op", -1) == tool)
                return r;
        }
    }
    return NULL;
}
static Json *setting_def(int op) {
    if (op >= 290 && op < 340)
        return filter_for(op);
    Json *groups = field(flow_catalog, "actions");
    for (size_t i = 0; i < array_size(groups); i++) {
        Json *items = field(element(groups, i), "items");
        for (size_t j = 0; j < array_size(items); j++) {
            Json *r = element(items, j);
            if (!same(word(r, "kind"), "tool") && number(r, "op", -1) == op)
                return r;
        }
    }
    return NULL;
}
static gboolean apply_action(Json *r, int value, const char *text) {
    if (!r || a.drag || a.choosing)
        return FALSE;
    const char *kind = word(r, "kind");
    int op = number(r, "op", -1);
    if (same(kind, "tool")) {
        if ((op >= 12 && op <= 15 && !I(260)) || (op == SMART_CLEAN && !I(393)) || op == 26 ||
            ((op == 27 || op == 28) && !I(380)) || (op == 29 && !I(472)))
            return FALSE;
        set_tool(op);
        note(word(r, "title"));
        return TRUE;
    }
    if (same(kind, "ink"))
        value = gw_wheel_value(a.doc, 1);
    if (number(r, "negative", 0))
        value = -value;
    if (!iw_command(a.doc, op, value, text ? text : ""))
        return FALSE;
    if (op == 260)
        set_tool(BRUSH);
    if (op == 380)
        set_tool(FILL);
    if (op == 240 || op == 241 || op == 242 || op == 243 || op == 244 || op == 247)
        a.full = TRUE;
    finish_tool_change();
    note(word(r, "title"));
    return TRUE;
}
static GtkWidget *number_input(GtkWidget *container, const char *title, int low, int high,
                               int initial) {
    GtkWidget *line = put(container, row(6), 0);
    put(line, label(title), 1);
    GtkWidget *w = put(line, gtk_spin_button_new_with_range(low, high, 1), 0);
    gtk_entry_set_width_chars(GTK_ENTRY(w), 7);
    gtk_spin_button_set_value(GTK_SPIN_BUTTON(w), CLAMP(initial, low, high));
    gtk_entry_set_activates_default(GTK_ENTRY(w), TRUE);
    return w;
}
static GtkWidget *apply_dialog(const char *title) {
    GtkWidget *d = gtk_dialog_new_with_buttons(
        title, GTK_WINDOW(a.win), GTK_DIALOG_MODAL | GTK_DIALOG_DESTROY_WITH_PARENT,
        T("取消", "キャンセル", "Cancel", "取消", "취소"), GTK_RESPONSE_CANCEL,
        T("套用", "適用", "Apply", "应用", "적용"), GTK_RESPONSE_OK, NULL);
    gtk_dialog_set_default_response(GTK_DIALOG(d), GTK_RESPONSE_OK);
    gtk_container_set_border_width(GTK_CONTAINER(gtk_dialog_get_content_area(GTK_DIALOG(d))), 14);
    gtk_window_set_default_size(GTK_WINDOW(d), 378, -1);
    return d;
}
static void prompt_action(Json *r) {
    if (!r || a.drag || a.choosing)
        return;
    const char *kind = word(r, "kind"), *name = word(r, "title");
    int op = number(r, "op", -1);
    if (same(kind, "profile")) {
        char *path = choose(FALSE, NULL, "*.icc *.icm");
        if (path && !apply_action(r, 0, path))
            note(L("請確認 ICC 色彩模式與檔案大小。"));
        g_free(path);
        return;
    }
    gboolean result = FALSE;
    if (same(kind, "tool") || same(kind, "confirm") || same(kind, "action") || same(kind, "command") ||
        same(kind, "ink")) {
        if (same(kind, "confirm") &&
            !ask(name,
                 T("將修改目前文件。", "現在の作品を変更します。", "This changes the current document.",
                   "将修改当前文件。", "현재 문서를 변경합니다."),
                 name))
            return;
        result = apply_action(r, 0, "");
    } else {
        GtkWidget *d = apply_dialog(name);
        GtkWidget *box = put(gtk_dialog_get_content_area(GTK_DIALOG(d)), col(6), 1);
        GtkWidget *input = NULL;
        GPtrArray *spins = g_ptr_array_new();
        Json *fields = field(r, "fields");
        int initial = number(r, "initial", I(op));
        if (same(kind, "range"))
            input = number_input(box, name, number(r, "min", 0), number(r, "max", 100), initial);
        else if (same(kind, "page"))
            input = number_input(box, name, 1, MAX(1, I(241)), I(240) + 1);
        else if (same(kind, "choice")) {
            input = option_list(box, field(r, "options"));
            gtk_combo_box_set_active(GTK_COMBO_BOX(input), initial);
        } else if (same(kind, "target")) {
            input = put(box, gtk_combo_box_text_new(), 0);
            for (int i = 0; i < W(2); i++) {
                char s[512] = {0};
                iw_layer_name(a.doc, i, (guint8 *)s, sizeof s);
                gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(input), s);
            }
            gtk_combo_box_set_active(GTK_COMBO_BOX(input), W(3));
        } else if (same(kind, "color")) {
            GdkRGBA c = unpack(I(op));
            input = put(box, gtk_color_button_new_with_rgba(&c), 0);
        } else if (same(kind, "text")) {
            input = put(box, gtk_entry_new(), 0);
            char text[512] = {0};
            if (op == 200)
                iw_layer_name(a.doc, W(3), (guint8 *)text, sizeof text);
            else if (op == 201)
                g_strlcpy(text, T("資料夾", "フォルダー", "Folder", "文件夹", "폴더"), sizeof text);
            gtk_entry_set_max_length(GTK_ENTRY(input), 160);
            gtk_entry_set_text(GTK_ENTRY(input), text);
            gtk_entry_set_activates_default(GTK_ENTRY(input), TRUE);
        } else if (array_size(fields)) {
            for (size_t i = 0; i < array_size(fields); i++) {
                Json *f = element(fields, i);
                int initial = same(kind, "setting") ? I(op) : number(f, "initial", 0);
                g_ptr_array_add(spins, number_input(box, word(f, "title"), number(f, "min", 0),
                                                    number(f, "max", 100), initial));
            }
        }
        GtkWidget *error = put(box, label(""), 0);
        gtk_widget_show_all(d);
        while (gtk_dialog_run(GTK_DIALOG(d)) == GTK_RESPONSE_OK) {
            int value = 0;
            GString *text = g_string_new(NULL);
            if (spins->len) {
                for (guint i = 0; i < spins->len; i++) {
                    GtkSpinButton *spin = g_ptr_array_index(spins, i);
                    gtk_spin_button_update(spin);
                    int v = gtk_spin_button_get_value_as_int(spin);
                    if (same(kind, "dialog"))
                        g_string_append_printf(text, i ? " %d" : "%d", v);
                    else
                        value = v;
                }
            } else if (GTK_IS_SPIN_BUTTON(input)) {
                gtk_spin_button_update(GTK_SPIN_BUTTON(input));
                value = gtk_spin_button_get_value_as_int(GTK_SPIN_BUTTON(input)) - same(kind, "page");
            } else if (GTK_IS_COMBO_BOX(input))
                value = gtk_combo_box_get_active(GTK_COMBO_BOX(input));
            else if (GTK_IS_COLOR_BUTTON(input)) {
                GdkRGBA c;
                gtk_color_chooser_get_rgba(GTK_COLOR_CHOOSER(input), &c);
                value = rgb(c);
            } else if (GTK_IS_ENTRY(input))
                g_string_append(text, gtk_entry_get_text(GTK_ENTRY(input)));
            result = apply_action(r, value, text->str);
            g_string_free(text, TRUE);
            if (result)
                break;
            gtk_label_set_text(GTK_LABEL(error), inapplicable());
        }
        gtk_widget_destroy(d);
        g_ptr_array_unref(spins);
        return;
    }
    if (!result)
        note(inapplicable());
}
static void action_click(GtkWidget *w, gpointer data) {
    (void)w;
    prompt_action(data);
}
static GtkWidget *sub_menu(GtkWidget *parent, const char *title) {
    GtkWidget *link = gtk_menu_item_new_with_label(title), *child = gtk_menu_new();
    gtk_menu_item_set_submenu(GTK_MENU_ITEM(link), child);
    gtk_menu_shell_append(GTK_MENU_SHELL(parent), link);
    return child;
}
static void append_items(GtkWidget *parent, Json *group) {
    Json *items = field(group, "items");
    for (size_t i = 0; i < array_size(items); i++) {
        Json *r = element(items, i);
        const char *kind = word(r, "kind");
        gboolean prompt =
            !(same(kind, "command") || same(kind, "action") || same(kind, "tool") || same(kind, "ink"));
        char *name = g_strconcat(word(r, "title"), prompt ? "…" : "", NULL);
        GtkWidget *item = gtk_menu_item_new_with_label(name);
        g_free(name);
        gtk_menu_shell_append(GTK_MENU_SHELL(parent), item);
        g_object_set_data(G_OBJECT(item), "definition", r);
        g_signal_connect(item, "activate", G_CALLBACK(action_click), r);
    }
}
static void group_menu(GtkWidget *parent, const char *slug) {
    Json *group = tool_group(slug);
    append_items(sub_menu(parent, word(group, "title")), group);
}
static void context_action(int op) {
    Json *r = setting_def(op);
    if (!r)
        return;
    GtkWidget *b = put(a.context, gtk_button_new_with_label(word(r, "title")), 0);
    g_signal_connect(b, "clicked", G_CALLBACK(action_click), r);
}
static void extended_panel(void) {
    if (!a.context)
        return;
    clear(a.context);
    int tool = a.tool;
    gboolean extended = tool >= 8 && tool <= 30 && tool != SMART_CLEAN;
    gtk_widget_set_visible(a.context, extended);
    if (!extended)
        return;
    caption(a.context, word(tool_def(tool), "title"));
    if (tool <= 11) {
        context_action(340);
        context_action(350);
        if (tool == 11) {
            context_action(342);
            context_action(343);
        } else if (tool != 8)
            context_action(341);
    } else if (tool <= 15) {
        context_action(262);
        context_action(263);
        context_action(266);
    } else if (tool <= 19) {
        context_action(335);
        context_action(336);
        if (tool == 19)
            context_action(337);
    } else if (tool <= 24) {
        context_action(340);
        if (tool <= 21)
            context_action(344);
        else if (tool <= 23) {
            context_action(345);
            context_action(346);
        } else {
            context_action(347);
            context_action(348);
            context_action(349);
        }
    } else if (tool <= 28) {
        if (tool == 27)
            context_action(385);
        if (tool == 28)
            context_action(386);
        context_action(379);
    }
    button(a.context, NULL,
           T("返回畫筆", "ブラシに戻る", "Back to brush", "返回画笔", "브러시로 돌아가기"), 3000, 0);
    gtk_widget_show_all(a.context);
}
static void filter_menus(GtkWidget *bar) {
    GtkWidget *m = menu(bar, T("濾鏡", "フィルター", "Filters", "滤镜", "필터"));
    for (size_t i = 0; i < array_size(filter_catalog); i++) {
        Json *group = element(filter_catalog, i);
        append_items(sub_menu(m, word(group, "title")), group);
    }
}
