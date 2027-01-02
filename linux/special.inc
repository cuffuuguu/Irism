static void special_load(Learn *l) {
    int action = gtk_combo_box_get_active(GTK_COMBO_BOX(l->action));
    gboolean adjustable = action >= 8;
    gtk_widget_set_sensitive(l->rate, adjustable);
    gtk_widget_set_sensitive(l->invert, adjustable);
    int rate = adjustable ? iw_pen_speed(l->draft.special, action, 0) : 100;
    gtk_spin_button_set_value(GTK_SPIN_BUTTON(l->rate), CLAMP(abs(rate), 10, 400));
    gtk_toggle_button_set_active(GTK_TOGGLE_BUTTON(l->invert), rate < 0);
}
static void special_action(GtkWidget *w, gpointer user) {
    (void)w;
    special_load(user);
}
static gboolean special_record(GtkWidget *w, GdkEvent *e, gpointer user) {
    Learn *l = user;
    guint kind = 0, code = 0, mods = 0;
    gdk_event_get_state(e, &mods);
    char *name = NULL;
    if (e->type == GDK_BUTTON_PRESS) {
        gtk_widget_grab_focus(w);
        if (e->button.button == 1)
            return TRUE;
        GdkDevice *d = gdk_event_get_source_device(e);
        kind = button_kind(d ? gdk_device_get_source(d) : GDK_SOURCE_MOUSE);
        code = e->button.button;
        name = g_strdup_printf(
            "%s %u", kind == 1 ? T("筆鍵", "ペンボタン", "Pen button", "笔键", "펜 버튼") : L("滑鼠"),
            code);
    } else if (e->type == GDK_SCROLL) {
        double x = 0, y = 0;
        if (!scroll_pair(&e->scroll, &x, &y))
            return TRUE;
        if (fabs(x) > .001 && fabs(y) > .001)
            return TRUE;
        kind = fabs(y) > fabs(x) ? 4 : 5;
        name = g_strdup(kind == 4
                            ? T("垂直滾輪", "縦スクロール", "Vertical wheel", "垂直滚轮", "세로 휠")
                            : T("水平滾輪", "横スクロール", "Horizontal wheel", "水平滚轮", "가로 휠"));
    } else if (e->type == GDK_KEY_PRESS) {
        if (e->key.is_modifier)
            return TRUE;
        kind = 3;
        code = norm_key(e->key.keyval, &mods);
        if (code == GDK_KEY_Escape || code == GDK_KEY_Tab)
            return FALSE;
        if (code == GDK_KEY_space || code > 65535)
            return TRUE;
        name = gtk_accelerator_get_label(code, mods);
    } else
        return FALSE;
    if (mods & GDK_SUPER_MASK) {
        g_free(name);
        return TRUE;
    }
    char *message = kind == 3 ? g_strdup(name)
                              : g_strdup_printf("%s%s%s%s", mods & GDK_CONTROL_MASK ? "Ctrl + " : "",
                                                mods & GDK_SHIFT_MASK ? "Shift + " : "",
                                                mods & GDK_MOD1_MASK ? "Alt + " : "", name);
    gtk_label_set_text(GTK_LABEL(l->signal), message);
    g_free(message);
    g_free(name);
    l->kind = kind;
    l->code = code;
    l->mods = special_mods(mods);
    int bound = iw_pen_bind(l->draft.special, kind, code, l->mods, -1);
    gtk_combo_box_set_active(GTK_COMBO_BOX(l->action), CLAMP(bound, 0, 11));
    gtk_widget_set_sensitive(l->save_binding, TRUE);
    special_load(l);
    return TRUE;
}
static void special_save(GtkWidget *w, gpointer user) {
    (void)w;
    Learn *l = user;
    int action = gtk_combo_box_get_active(GTK_COMBO_BOX(l->action));
    if (!l->kind || action < 0)
        return;
    if (l->kind >= 4 && action > 0 && action < 4) {
        gtk_label_set_text(GTK_LABEL(l->signal),
                           T("滾輪請選擇單次動作", "スクロール用の操作を選択", "Choose a wheel action",
                             "滚轮请选择单次动作", "휠 동작을 선택하세요"));
        return;
    }
    if (iw_pen_bind(l->draft.special, l->kind, l->code, l->mods, action) < 0) {
        gtk_label_set_text(GTK_LABEL(l->signal), L("目前無法執行此操作"));
        return;
    }
    if (action >= 8) {
        int pct = gtk_spin_button_get_value_as_int(GTK_SPIN_BUTTON(l->rate));
        iw_pen_speed(l->draft.special, action,
                     gtk_toggle_button_get_active(GTK_TOGGLE_BUTTON(l->invert)) ? -pct : pct);
    }
    gtk_label_set_text(GTK_LABEL(l->signal),
                       T("已指定，按下另一個鍵可繼續", "割り当てました。次の入力も設定できます",
                         "Assigned. Try another input.", "已指定，可继续按下其他键",
                         "지정됨. 다른 입력을 시도하세요."));
    gtk_widget_set_sensitive(l->save_binding, FALSE);
    l->kind = 0;
    gtk_widget_grab_focus(l->sensor);
}
static void special_page(Learn *l) {
    GtkWidget *panel = editor_page(l->pages, T("筆鍵與觸控圈", "ペンとタッチホイール", "Pen & ring",
                                               "笔键与触控环", "펜과 터치 링"));
    caption(panel, L("按下想使用的按鍵或轉動觸控圈。"));
    l->sensor = put(panel, gtk_event_box_new(), 0);
    gtk_widget_set_size_request(l->sensor, 360, 78);
    gtk_widget_set_can_focus(l->sensor, TRUE);
    gtk_widget_add_events(l->sensor, GDK_BUTTON_PRESS_MASK | GDK_SCROLL_MASK | GDK_SMOOTH_SCROLL_MASK |
                                         GDK_KEY_PRESS_MASK);
    g_signal_connect(l->sensor, "event", G_CALLBACK(special_record), l);
    l->signal =
        label(T("在此區域試按", "ここで入力", "Test input here", "在此区域试按", "여기에서 입력"));
    gtk_label_set_xalign(GTK_LABEL(l->signal), .5);
    gtk_widget_set_name(l->signal, "heading");
    gtk_container_add(GTK_CONTAINER(l->sensor), l->signal);
    const char *actions[] = {L("跟隨系統"),
                             L("取色"),
                             L("平移"),
                             L("橡皮擦"),
                             L("復原"),
                             L("重做"),
                             L("忽略"),
                             L("搜尋指令"),
                             T("縮放", "ズーム", "Zoom", "缩放", "확대/축소"),
                             L("旋轉"),
                             T("左右平移", "左右移動", "Pan horizontally", "左右平移", "좌우 이동"),
                             T("上下平移", "上下移動", "Pan vertically", "上下平移", "상하 이동")};
    l->action = study_choices(flabel(panel, T("動作", "操作", "Action", "动作", "동작")), actions, 12);
    GtkWidget *line = flabel(panel, T("速度", "速度", "Speed", "速度", "속도"));
    l->rate = put(line, gtk_spin_button_new_with_range(10, 400, 5), 0);
    put(line, label("%"), 0);
    l->invert = put(line, gtk_check_button_new_with_label(L("轉向相反")), 0);
    l->save_binding =
        put(line, gtk_button_new_with_label(T("指定", "割り当て", "Assign", "指定", "지정")), 0);
    g_signal_connect(l->action, "changed", G_CALLBACK(special_action), l);
    g_signal_connect(l->save_binding, "clicked", G_CALLBACK(special_save), l);
    gtk_widget_set_sensitive(l->save_binding, FALSE);
    special_load(l);
}
