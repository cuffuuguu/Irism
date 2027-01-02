typedef struct {
    GtkWidget *window, *surface, *mode, *size, *anchors[4], *color;
    int page;
    gboolean drag;
    GdkPixbuf *cache;
} ColorPad;
static const char *pad_title(int page) {
    const char *titles[] = {T("中間色", "中間色", "Intermediate colours", "中间色", "중간색"),
                            T("近似色", "近似色", "Similar colours", "近似色", "유사색"),
                            T("色彩混合", "色混ぜ", "Colour mixing", "颜色混合", "색 혼합")};
    return titles[page];
}
static gboolean pad_draw(GtkWidget *w, cairo_t *cr, gpointer data) {
    ColorPad *pad = data;
    int width = gtk_widget_get_allocated_width(w), height = gtk_widget_get_allocated_height(w);
    if (pad->page == 2) {
        if (iw_mix_rgba(a.doc, gdk_pixbuf_get_pixels(pad->cache), 384 * 384 * 4)) {
            cairo_set_source_rgb(cr, 1, 1, 1);
            cairo_paint(cr);
            cairo_scale(cr, width / 384., height / 384.);
            gdk_cairo_set_source_pixbuf(cr, pad->cache, 0, 0);
            cairo_paint(cr);
        }
        return TRUE;
    }
    int start = pad->page ? 2300 : 2200;
    for (int y = 0; y < 9; y++)
        for (int x = 0; x < 9; x++) {
            GdkRGBA c = unpack(I(start + y * 9 + x));
            gdk_cairo_set_source_rgba(cr, &c);
            cairo_rectangle(cr, x * width / 9, y * height / 9, (x + 1) * width / 9 - x * width / 9 - 1,
                            (y + 1) * height / 9 - y * height / 9 - 1);
            cairo_fill(cr);
        }
    return TRUE;
}
static gboolean pad_event(GtkWidget *w, GdkEvent *e, gpointer data) {
    ColorPad *pad = data;
    double x, y;
    if (!gdk_event_get_coords(e, &x, &y))
        return FALSE;
    double u = CLAMP(x / MAX(1, gtk_widget_get_allocated_width(w)), 0., .99999);
    double v = CLAMP(y / MAX(1, gtk_widget_get_allocated_height(w)), 0., .99999);
    if (pad->page != 2) {
        if (e->type != GDK_BUTTON_PRESS)
            return FALSE;
        guint color = I((pad->page ? 2300 : 2200) + (int)(v * 9) * 9 + (int)(u * 9));
        if (gw_wheel_set(a.doc, 0, color))
            clear_ink = FALSE;
        refresh_colors();
        gtk_widget_queue_draw(w);
        return TRUE;
    }
    int phase;
    if (e->type == GDK_BUTTON_PRESS && e->button.button == 1)
        phase = 0;
    else if (e->type == GDK_MOTION_NOTIFY && pad->drag)
        phase = 1;
    else if (e->type == GDK_BUTTON_RELEASE && pad->drag)
        phase = 2;
    else
        return FALSE;
    gboolean ok = iw_gesture(a.doc, 31, phase, u * 383, v * 383);
    pad->drag = ok && phase != 2;
    if (I(2123) == 2 && ok) {
        clear_ink = FALSE;
        refresh_colors();
        tone_color(pad->color, gw_wheel_value(a.doc, 1));
    }
    gtk_widget_queue_draw(w);
    return TRUE;
}
static void pad_set(GtkWidget *w, gpointer data) {
    ColorPad *p = data;
    int id = GPOINTER_TO_INT(g_object_get_data(G_OBJECT(w), "pad-op")), value = 0;
    if (GTK_IS_COLOR_BUTTON(w)) {
        GdkRGBA c;
        gtk_color_chooser_get_rgba(GTK_COLOR_CHOOSER(w), &c);
        value = rgb(c);
    }
    if (GTK_IS_COMBO_BOX(w))
        value = gtk_combo_box_get_active(GTK_COMBO_BOX(w));
    if (GTK_IS_RANGE(w))
        value = lround(range(w));
    iw_action(a.doc, id, value);
    gtk_widget_queue_draw(p->surface);
}
static GtkWidget *pad_link(ColorPad *p, GtkWidget *w, int id, const char *event) {
    g_object_set_data(G_OBJECT(w), "pad-op", GINT_TO_POINTER(id));
    g_signal_connect(w, event, G_CALLBACK(pad_set), p);
    return w;
}
static GtkWidget *pad_choices(ColorPad *p, GtkWidget *line, int op, const char **values, int count) {
    GtkWidget *w = study_choices(line, values, count);
    gtk_combo_box_set_active(GTK_COMBO_BOX(w), I(op));
    return pad_link(p, w, op, "changed");
}
static void pad_build(ColorPad *p, int page) {
    p->page = page;
    GtkWidget *d = p->window = editor_dialog(pad_title(page), 456, 534);
    GtkWidget *box = put(gtk_dialog_get_content_area(GTK_DIALOG(d)), col(7), 1);
    GtkWidget *top = put(box, row(5), 0);
    p->surface = put(box, gtk_drawing_area_new(), 1);
    gtk_widget_set_size_request(p->surface, 384, 384);
    gtk_widget_add_events(p->surface,
                          GDK_BUTTON_PRESS_MASK | GDK_BUTTON1_MOTION_MASK | GDK_BUTTON_RELEASE_MASK);
    g_signal_connect(p->surface, "draw", G_CALLBACK(pad_draw), p);
    g_signal_connect(p->surface, "event", G_CALLBACK(pad_event), p);
    if (!page) {
        GtkWidget *bottom = put(box, row(5), 0);
        for (int i = 0; i < 4; i++) {
            GtkWidget *w = p->anchors[i] = put(i < 2 ? top : bottom, gtk_color_button_new(), 1);
            tone_color(w, I(2110 + i));
            pad_link(p, w, 2110 + i, "color-set");
        }
    } else if (page == 1) {
        const char *axes[] = {"H × V", "H × S", "S × V"};
        const char *ranges[] = {T("小", "小", "Small", "小", "작게"),
                                T("中", "中", "Medium", "中", "보통"),
                                T("大", "大", "Large", "大", "크게")};
        p->mode = pad_choices(p, top, 2114, axes, 3);
        p->size = pad_choices(p, top, 2115, ranges, 3);
    } else {
        p->cache = gdk_pixbuf_new(GDK_COLORSPACE_RGB, TRUE, 8, 384, 384);
        const char *modes[] = {L("畫筆"), T("混色", "色混ぜ", "Blend", "混色", "혼색"), L("取色")};
        p->mode = pad_choices(p, top, 2123, modes, 3);
        p->color = put(top, gtk_color_button_new(), 0);
        tone_color(p->color, gw_wheel_value(a.doc, 1));
        g_signal_connect(p->color, "color-set", G_CALLBACK(color_set), NULL);
        p->size = slider(top, T("筆徑", "ブラシ径", "Size", "笔径", "크기"), 0, 4, 128, I(2124));
        pad_link(p, p->size, 2124, "value-changed");
        GtkWidget *line = put(box, row(5), 0);
        const char *names[] = {T("清空", "消去", "Clear", "清空", "지우기"), L("復原"), L("重做")};
        for (int i = 0; i < 3; i++)
            pad_link(p, put(line, gtk_button_new_with_label(names[i]), 1), 2120 + i, "clicked");
    }
    gtk_widget_show_all(d);
}
static void pad_close(ColorPad *p) {
    if (p->drag)
        iw_gesture(a.doc, 31, 3, 0, 0);
    gtk_widget_destroy(p->window);
    g_clear_object(&p->cache);
    artist_persist();
    refresh_colors();
}
static void open_pad(int page) {
    ColorPad p = {0};
    pad_build(&p, page);
    gtk_dialog_run(GTK_DIALOG(p.window));
    pad_close(&p);
}
static const char *glaze_title(void) {
    return T("藏色圖層", "隠し色レイヤー", "Glaze layer", "藏色图层", "글레이즈 레이어");
}
static void edit_glaze(void) {
    gboolean edit = I(2100) != 0;
    GtkWidget *d = apply_dialog(glaze_title()),
              *box = put(gtk_dialog_get_content_area(GTK_DIALOG(d)), col(7), 1);
    if (!edit) {
        GtkWidget *name = put(box, gtk_entry_new(), 0);
        gtk_entry_set_text(GTK_ENTRY(name), glaze_title());
        gtk_entry_set_max_length(GTK_ENTRY(name), 48);

        gtk_widget_show_all(d);
        int reply = gtk_dialog_run(GTK_DIALOG(d));
        if (reply == GTK_RESPONSE_OK) {
            if (iw_command(a.doc, 2100, 0, nc_text(name)))
                update(TRUE);
            else
                note(inapplicable());
        }
        gtk_widget_destroy(d);
        return;
    }
    GtkWidget *source = put(box, gtk_combo_box_text_new(), 0);
    for (int i = 0; i < W(2); i++) {
        char name[512] = {0};
        iw_layer_name(a.doc, i, (guint8 *)name, sizeof name);
        gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(source), name);
    }
    gtk_combo_box_set_active(GTK_COMBO_BOX(source), I(2101) - 1);
    const char *names[] = {T("色相偏移", "色相シフト", "Hue shift", "色相偏移", "색상 이동"),
                           T("彩度", "彩度", "Chroma", "彩度", "채도"),
                           T("冷暖", "寒暖", "Warmth", "冷暖", "색 온도"),
                           T("不透明度", "不透明度", "Opacity", "不透明度", "불투명도")};
    GtkWidget *spins[4];
    for (int i = 0; i < 4; i++)
        spins[i] = number_input(box, names[i],
                                i == 3 ? 0
                                : i    ? -100
                                       : -180,
                                i ? 100 : 180, I(2102 + i));
    gtk_dialog_add_button(
        GTK_DIALOG(d), T("重設參數", "設定をリセット", "Reset tuning", "重置参数", "설정 초기화"), 2);
    gtk_dialog_add_button(GTK_DIALOG(d),
                          T("點陣化…", "ラスタライズ…", "Rasterize…", "栅格化…", "래스터화…"), 3);
    gtk_widget_show_all(d);
    int reply = gtk_dialog_run(GTK_DIALOG(d));
    gboolean ok = TRUE;
    if (reply == GTK_RESPONSE_OK) {
        int selected = gtk_combo_box_get_active(GTK_COMBO_BOX(source));
        int values[4];
        gboolean change = FALSE;
        for (int i = 0; i < 4; i++) {
            gtk_spin_button_update(GTK_SPIN_BUTTON(spins[i]));
            values[i] = gtk_spin_button_get_value_as_int(GTK_SPIN_BUTTON(spins[i]));
            change |= I(2102 + i) != values[i];
        }
        if (selected != I(2101) - 1)
            ok = iw_action(a.doc, 2102, selected);
        if (ok && change) {
            char *args = g_strdup_printf("%d %d %d %d", values[0], values[1], values[2], values[3]);
            ok = iw_command(a.doc, 2103, 0, args);
            g_free(args);
        }
    } else if (reply == 2)
        ok = iw_action(a.doc, 2104, 0);
    else if (reply == 3 &&
             ask(glaze_title(),
                 T("將效果轉為像素？", "効果をピクセルに変換しますか？",
                   "Convert the effect to pixels?", "将效果转换为像素？", "효과를 픽셀로 변환할까요?"),
                 T("確定", "確定", "OK", "确认", "확인")))
        ok = iw_action(a.doc, 2101, 0);
    gtk_widget_destroy(d);
    update(TRUE);
    if (!ok)
        note(inapplicable());
}
