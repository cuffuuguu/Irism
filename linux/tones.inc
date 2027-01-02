// Independent colour controls. Persist preferences only in the desktop profile.
static void remember_inks(void) {
    if (!profile || !preferences || !a.doc)
        return;
    gsize length = gw_ink_dump(a.doc, NULL, 0);
    if (!length || length > 1024 * 1024)
        return;
    guint8 *buf = g_malloc0(length + 1);
    if (gw_ink_dump(a.doc, buf, length + 1) == length) {
        g_key_file_set_string(preferences, "colour", "options", (char *)buf);
        guint active = gw_wheel_value(a.doc, 1);
        g_key_file_set_integer(preferences, "colour", "primary", secondary_ink ? other_ink : active);
        g_key_file_set_integer(preferences, "colour", "secondary", secondary_ink ? active : other_ink);
        store_settings();
    }
    g_free(buf);
}
static void recall_inks(void) {
    if (!profile || !preferences || !a.doc)
        return;
    char *data = g_key_file_get_string(preferences, "colour", "options", NULL);
    if (data && strlen(data) <= 1024 * 1024 && gw_ink_load(a.doc, (const guint8 *)data, strlen(data))) {
        guint fg = preference("colour", "primary", gw_wheel_value(a.doc, 1), 0, 0xffffff);
        other_ink = preference("colour", "secondary", 0xffffff, 0, 0xffffff);
        gw_wheel_set(a.doc, 5, fg);
    }
    g_free(data);
}
typedef struct {
    GtkWidget *window, *history, *record, *current, *candidate, *delta, *apply;
    GtkWidget *lights, *name, *save, *remove, *original, *ambient, *use, *key, *env;
    GtkWidget *params[3], *tips[5];
    gboolean locked;
} Tones;

static void tone_color(GtkWidget *w, guint v) {
    if (GTK_IS_DRAWING_AREA(w)) {
        g_object_set_data(G_OBJECT(w), "rgb", GUINT_TO_POINTER(v));
        gtk_widget_queue_draw(w);
        return;
    }
    GdkRGBA c = unpack(v);
    gtk_color_chooser_set_rgba(GTK_COLOR_CHOOSER(w), &c);
}
static void tone_slots(Tones *p) {
    int which = gtk_combo_box_get_active(GTK_COMBO_BOX(p->lights));
    gtk_combo_box_text_remove_all(GTK_COMBO_BOX_TEXT(p->lights));
    const char *defaults[] = {T("晨光", "朝日", "Morning", "晨光", "아침"),
                              T("晚霞", "夕焼け", "Sunset", "晚霞", "노을"),
                              T("陰天", "曇天", "Overcast", "阴天", "흐림"),
                              T("月光", "月明かり", "Moonlight", "月光", "달빛")};
    for (int i = 0; i < 8; i++) {
        char name[256] = {0};
        if (i >= 4)
            gw_ink_name(a.doc, i, (guint8 *)name, sizeof name - 1);
        char *title = g_strdup_printf(
            "%d   %s", i + 1,
            i < 4 ? defaults[i]
                  : (*name ? name : T("自訂", "カスタム", "Custom", "自定义", "사용자 지정")));
        gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(p->lights), title);
        g_free(title);
    }
    gtk_combo_box_set_active(GTK_COMBO_BOX(p->lights), MAX(0, which));
}
static void tone_select(GtkWidget *w, gpointer data) {
    (void)w;
    Tones *p = data;
    int slot = gtk_combo_box_get_active(GTK_COMBO_BOX(p->lights));
    if (slot < 0)
        return;
    gboolean exists = I(1850 + slot) != 0;
    gtk_widget_set_sensitive(p->save, slot >= 4);
    gtk_widget_set_sensitive(p->remove, slot >= 4 && exists);
    gtk_widget_set_sensitive(p->name, slot >= 4);
    gtk_widget_set_sensitive(p->use, exists);
    char name[256] = {0};
    if (slot >= 4)
        gw_ink_name(a.doc, slot, (guint8 *)name, sizeof name - 1);
    gtk_entry_set_text(GTK_ENTRY(p->name), name);
    tone_color(p->original, exists ? I(1830 + slot) : I(50));
    tone_color(p->ambient, exists ? I(1840 + slot) : I(51));
}
static void tone_sync(Tones *p) {
    p->locked = TRUE;
    gtk_toggle_button_set_active(GTK_TOGGLE_BUTTON(p->record), I(1801) != 0);
    tone_color(p->key, I(50));
    tone_color(p->env, I(51));
    tone_color(p->current, gw_wheel_value(a.doc, 1));
    tone_color(p->candidate, I(1805));
    char delta[120], h[24];
    if (I(1808) == 999)
        g_strlcpy(h, "—", sizeof h);
    else
        g_snprintf(h, sizeof h, "%+d°", I(1808));
    g_snprintf(delta, sizeof delta, "ΔL %+.3f     ΔC %+.3f     Δh %s", I(1806) * .001, I(1807) * .001,
               h);
    gtk_label_set_text(GTK_LABEL(p->delta), delta);
    for (int j = 0; j < 3; j++)
        gtk_range_set_value(GTK_RANGE(p->params[j]), I(1810 + j));
    for (int j = 0; j < 5; j++)
        tone_color(p->tips[j], gw_wheel_value(a.doc, 10 + j));
    gtk_widget_queue_draw(p->history);
    p->locked = FALSE;
}
static gboolean history_draw(GtkWidget *w, cairo_t *cr, gpointer user) {
    (void)user;
    int count = CLAMP(I(1802), 0, 128);
    double width = gtk_widget_get_allocated_width(w) / 16.;
    for (int i = 0; i < count; i++) {
        GdkRGBA c = unpack(I(1900 + i));
        gdk_cairo_set_source_rgba(cr, &c);
        cairo_rectangle(cr, floor((i % 16) * width), i / 16 * 24, floor(width) - 1, 23);
        cairo_fill(cr);
    }
    return TRUE;
}
static gboolean history_choose(GtkWidget *w, GdkEventButton *e, gpointer user) {
    if (e->button != 1 || e->x < 0 || e->y < 0)
        return FALSE;
    int i = (int)(e->y / 24) * 16 + (int)(e->x * 16 / gtk_widget_get_allocated_width(w));
    if (i < 0 || i >= MIN(I(1802), 128))
        return FALSE;
    if (e->type == GDK_2BUTTON_PRESS) {
        if (iw_action(a.doc, 1803, i))
            clear_ink = FALSE;
        refresh_colors();
    } else
        iw_action(a.doc, 1805, I(1900 + i));
    tone_sync(user);
    return TRUE;
}
static void tone_action(GtkWidget *w, gpointer user) {
    Tones *p = user;
    if (p->locked)
        return;
    int op = GPOINTER_TO_INT(g_object_get_data(G_OBJECT(w), "tone-action")), arg = 0;
    gboolean ok = FALSE;
    if (op == 1804 && !ask(T("顏色歷史", "色の履歴", "Colour history", "颜色历史", "색 기록"),
                           T("清空歷史色票？", "色の履歴を消去しますか？", "Clear colour history?",
                             "清空颜色历史？", "색 기록을 지울까요?"),
                           T("清空", "消去", "Clear", "清空", "지우기")))
        return;
    if (op == 1801)
        arg = gtk_toggle_button_get_active(GTK_TOGGLE_BUTTON(w));
    if (op == 1805 || op == 50 || op == 51) {
        GdkRGBA c;
        gtk_color_chooser_get_rgba(GTK_COLOR_CHOOSER(w), &c);
        arg = rgb(c);
    }
    if (op >= 1810 && op <= 1812)
        arg = lround(range(w));
    if (op >= 1820 && op <= 1822)
        arg = gtk_combo_box_get_active(GTK_COMBO_BOX(p->lights));
    if (op == 1821)
        ok = iw_command(a.doc, op, arg, gtk_entry_get_text(GTK_ENTRY(p->name)));
    else
        ok = iw_action(a.doc, op, arg);
    if (ok && op == 1809)
        clear_ink = FALSE;
    if (op == 1821 || op == 1822) {
        if (ok)
            tone_slots(p);
        else
            gtk_widget_grab_focus(p->name);
    }
    if (op == 1820)
        tone_select(NULL, p);
    refresh_colors();
    tone_sync(p);
}
static GtkWidget *tone_connect(Tones *p, GtkWidget *w, int op, const char *event) {
    g_object_set_data(G_OBJECT(w), "tone-action", GINT_TO_POINTER(op));
    g_signal_connect(w, event, G_CALLBACK(tone_action), p);
    return w;
}
static GtkWidget *tone_button(Tones *p, GtkWidget *box, const char *name, int op) {
    return tone_connect(p, put(box, gtk_button_new_with_label(name), 0), op, "clicked");
}
static gboolean draw_patch(GtkWidget *w, cairo_t *cr, gpointer unused) {
    (void)unused;
    GdkRGBA c = unpack(GPOINTER_TO_UINT(g_object_get_data(G_OBJECT(w), "rgb")));
    gdk_cairo_set_source_rgba(cr, &c);
    cairo_paint(cr);
    return TRUE;
}
static GtkWidget *tone_patch(GtkWidget *box) {
    GtkWidget *patch = put(box, gtk_drawing_area_new(), 1);
    gtk_widget_set_size_request(patch, 36, 30);
    g_signal_connect(patch, "draw", G_CALLBACK(draw_patch), NULL);
    return patch;
}
static const char *tone_title(void) {
    return T("顏色歷史與比較", "色の履歴と比較", "History & comparison", "颜色历史与比较",
             "색 기록과 비교");
}
static void tone_build(Tones *p) {
    p->window = gtk_dialog_new_with_buttons(
        T("色彩", "カラー", "Colour", "色彩", "색상"), GTK_WINDOW(a.win), GTK_DIALOG_MODAL,
        T("完成", "完了", "Done", "完成", "완료"), GTK_RESPONSE_CLOSE, NULL);
    GtkWidget *box = put(gtk_dialog_get_content_area(GTK_DIALOG(p->window)), col(10), 1);
    gtk_container_set_border_width(GTK_CONTAINER(box), 12);
    GtkWidget *tabs = put(box, gtk_notebook_new(), 1);
    gtk_widget_set_size_request(tabs, 465, 344);
    GtkWidget *page = editor_page(tabs, tone_title());
    GtkWidget *line = put(page, row(8), 0);
    p->record = tone_connect(p,
                             put(line,
                                 gtk_check_button_new_with_label(T(
                                     "記錄顏色", "色を記録", "Record colours", "记录颜色", "색 기록")),
                                 1),
                             1801, "toggled");
    tone_button(p, line, T("清空", "消去", "Clear", "清空", "지우기"), 1804);
    p->history = put(page, gtk_drawing_area_new(), 0);
    gtk_widget_set_size_request(p->history, 408, 192);
    gtk_widget_add_events(p->history, GDK_BUTTON_PRESS_MASK);
    gtk_widget_set_tooltip_text(p->history,
                                T("點選比較，雙擊取色", "クリックで比較、ダブルクリックで選択",
                                  "Click to compare, double-click to pick", "点击比较，双击取色",
                                  "클릭하여 비교, 두 번 클릭하여 선택"));
    g_signal_connect(p->history, "draw", G_CALLBACK(history_draw), p);
    g_signal_connect(p->history, "button-press-event", G_CALLBACK(history_choose), p);
    line = put(page, row(6), 0);
    put(line, label(T("目前", "現在", "Current", "当前", "현재")), 0);
    p->current = tone_patch(line);
    put(line, label(T("比較", "比較", "Compare", "比较", "비교")), 0);
    p->candidate = tone_connect(p, put(line, gtk_color_button_new(), 1), 1805, "color-set");
    p->apply = tone_button(p, line, T("套用", "適用", "Apply", "应用", "적용"), 1809);
    p->delta = put(page, label(""), 0);

    page = editor_page(tabs, T("光源與環境", "光源と環境", "Lighting", "光源与环境", "조명과 환경"));
    line = put(page, row(6), 0);
    p->lights = put(line, gtk_combo_box_text_new(), 1);
    p->use = tone_button(p, line, T("套用", "適用", "Apply", "应用", "적용"), 1820);
    line = put(page, row(6), 0);
    put(line, label(T("色組", "設定色", "Preset", "色组", "프리셋")), 0);
    p->original = tone_patch(line);
    p->ambient = tone_patch(line);
    line = put(page, row(6), 0);
    put(line, label(T("光源", "光源", "Light", "光源", "광원")), 0);
    p->key = tone_connect(p, put(line, gtk_color_button_new(), 1), 50, "color-set");
    put(line, label(T("環境", "環境", "Ambient", "环境", "환경광")), 0);
    p->env = tone_connect(p, put(line, gtk_color_button_new(), 1), 51, "color-set");
    line = put(page, row(6), 0);
    p->name = put(line, gtk_entry_new(), 1);
    gtk_entry_set_max_length(GTK_ENTRY(p->name), 32);
    p->save = tone_button(p, line, T("儲存", "保存", "Save", "保存", "저장"), 1821);
    p->remove = tone_button(p, line, T("刪除", "削除", "Delete", "删除", "삭제"), 1822);
    g_signal_connect(p->lights, "changed", G_CALLBACK(tone_select), p);
    tone_slots(p);

    page = editor_page(tabs, L("藏色筆"));
    const char *names[] = {T("色相偏移", "色相シフト", "Hue shift", "色相偏移", "색상 이동"),
                           T("彩度", "彩度", "Chroma", "彩度", "채도"),
                           T("冷暖", "寒暖", "Warmth", "冷暖", "색 온도")};
    for (int i = 0; i < 3; i++) {
        int n = i == 0 ? 180 : 100;
        GtkWidget *control = put(page, row(6), 0);
        put(control, label(names[i]), 0);
        p->params[i] = put(control, gtk_scale_new_with_range(GTK_ORIENTATION_HORIZONTAL, -n, n, 1), 1);
        gtk_scale_set_value_pos(GTK_SCALE(p->params[i]), GTK_POS_RIGHT);
        tone_connect(p, p->params[i], 1810 + i, "value-changed");
    }
    line = put(page, row(3), 0);
    for (int i = 0; i < 5; i++)
        p->tips[i] = tone_patch(line);
    tone_button(p, page, T("重設", "リセット", "Reset", "重置", "초기화"), 1813);
    tone_sync(p);
    gtk_widget_show_all(p->window);
}
static void tone_tools(GtkWidget *w, gpointer user) {
    (void)w;
    (void)user;
    if (a.drag || a.choosing || sketch_active())
        return;
    Tones panel = {0};
    tone_build(&panel);
    gtk_dialog_run(GTK_DIALOG(panel.window));
    panel.locked = TRUE;
    gtk_widget_destroy(panel.window);
    remember_inks();
    gtk_widget_grab_focus(a.paper);
}
