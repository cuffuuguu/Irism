static void refresh_colors(void);
// Per-session colours remain independent of document pixels and undo.
static GtkWidget *tone_locks[3];
static void tone_tools(GtkWidget *, gpointer);
static void remember_inks(void);
static void recall_inks(void);
static void lock_channel(GtkToggleButton *button, gpointer data) {
    if (a.frozen || a.drag || a.choosing || !a.doc)
        return;
    guint bit = 1u << GPOINTER_TO_UINT(data);
    guint next = gtk_toggle_button_get_active(button) ? I(1800) | bit : I(1800) & ~bit;
    iw_action(a.doc, 1800, next);
    refresh_colors();
}
// The shared wheel edits the active slot. Keep the other colour and the
// transparent toggle separately; entering transparent mode loses neither ink.
static GtkWidget *ink_pair;
static gboolean clear_ink, secondary_ink;
static guint other_ink = 0xffffff;
static void sync_channels(void) {
    gboolean old = a.frozen;
    a.frozen = TRUE;
    const char *names[] = {"HSV", "HSL", "RGB", "LCH"};
    int mode = CLAMP(I(1400), 0, 3);
    gtk_combo_box_set_active(GTK_COMBO_BOX(a.mode), mode);
    for (int j = 0; j < 3; j++)
        gtk_toggle_button_set_active(GTK_TOGGLE_BUTTON(tone_locks[j]), (I(1800) & (1 << j)) != 0);
    char hex[8];
    g_snprintf(hex, sizeof hex, "#%06X", gw_wheel_value(a.doc, 1));
    if (!gtk_widget_has_focus(a.hex))
        gtk_entry_set_text(GTK_ENTRY(a.hex), hex);
    for (int i = 0; i < 3; i++) {
        char caption[] = {names[mode][i], 0}, value[32];
        int v = I(1401 + i);
        gtk_label_set_text(GTK_LABEL(a.channel_label[i]), caption);
        if (mode == 3 && i == 1)
            g_snprintf(value, sizeof value, "%.3f", v / 1000.);
        else
            g_snprintf(value, sizeof value, "%d", v);
        if (!gtk_widget_has_focus(a.channels[i]))
            gtk_entry_set_text(GTK_ENTRY(a.channels[i]), value);
    }
    a.frozen = old;
}
static void channel_change(GtkWidget *widget, gpointer user) {
    if (a.frozen || a.choosing || a.drag)
        return;
    int op = GPOINTER_TO_INT(user);
    if (op == 1400)
        iw_action(a.doc, 1400, gtk_combo_box_get_active(GTK_COMBO_BOX(widget)));
    else {
        const char *s = gtk_entry_get_text(GTK_ENTRY(widget));
        char *end;
        if (!op) {
            if (*s == '#')
                s++;
            guint64 color = g_ascii_strtoull(s, &end, 16);
            if (strlen(s) == 6 && end == s + 6 && color <= 0xffffff && gw_wheel_set(a.doc, 0, color))
                clear_ink = FALSE;
        } else {
            double v = g_ascii_strtod(s, &end);
            if (I(1400) == 3 && op == 1402)
                v *= 1000.;
            if (*s && !*end && v >= 0 && v <= 400 && iw_action(a.doc, op, lround(v)))
                clear_ink = FALSE;
        }
        gtk_widget_grab_focus(a.paper);
    }
    refresh_colors();
}
static void channel_controls(GtkWidget *side) {
    GtkWidget *line = put(side, row(1), 0);
    a.mode = put(line, gtk_combo_box_text_new(), 0);
    const char *modes[] = {"HSV", "HSL", "RGB", "OKLCH"};
    for (int i = 0; i < 4; i++)
        gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(a.mode), modes[i]);
    g_signal_connect(a.mode, "changed", G_CALLBACK(channel_change), GINT_TO_POINTER(1400));
    a.hex = put(line, gtk_entry_new(), 1);
    gtk_entry_set_width_chars(GTK_ENTRY(a.hex), 7);
    gtk_entry_set_max_length(GTK_ENTRY(a.hex), 7);
    g_signal_connect(a.hex, "activate", G_CALLBACK(channel_change), NULL);
    line = put(side, row(2), 0);
    const char *tips[] = {T("鎖定明度", "明度を固定", "Lock lightness", "锁定明度", "명도 고정"),
                          T("鎖定彩度", "彩度を固定", "Lock chroma", "锁定彩度", "채도 고정"),
                          T("鎖定色相", "色相を固定", "Lock hue", "锁定色相", "색상 고정")};
    const char *titles[] = {"L", "C", "H"};
    for (int i = 0; i < 3; i++) {
        tone_locks[i] = put(line, gtk_toggle_button_new_with_label(titles[i]), 0);
        gtk_widget_set_can_focus(tone_locks[i], FALSE);
        gtk_widget_set_tooltip_text(tone_locks[i], tips[i]);
        g_signal_connect(tone_locks[i], "toggled", G_CALLBACK(lock_channel), GINT_TO_POINTER(i));
    }
    GtkWidget *more =
        put(line, gtk_button_new_with_label(T("色彩…", "カラー…", "Colour…", "色彩…", "색상…")), 1);
    gtk_widget_set_tooltip_text(more, T("歷史、比較、光源與藏色", "履歴・比較・光源・隠し色",
                                        "History, comparison, lighting and glaze",
                                        "历史、比较、光源与藏色", "기록, 비교, 조명과 글레이즈"));
    g_signal_connect(more, "clicked", G_CALLBACK(tone_tools), NULL);
    line = put(side, row(2), 0);
    for (int i = 0; i < 3; i++) {
        a.channel_label[i] = put(line, label(""), 0);
        GtkWidget *entry = a.channels[i] = put(line, gtk_entry_new(), 1);
        gtk_entry_set_width_chars(GTK_ENTRY(entry), 4);
        gtk_entry_set_max_length(GTK_ENTRY(entry), 7);
        g_signal_connect(entry, "activate", G_CALLBACK(channel_change), GINT_TO_POINTER(1401 + i));
    }
}
static gboolean draw_tip(GtkWidget *widget, cairo_t *cr, gpointer u) {
    int id = GPOINTER_TO_INT(u);
    GdkPixbuf *mini = g_object_get_data(G_OBJECT(widget), "preview");
    if (!mini) {
        guint8 coverage[224 * 48];
        if (!iw_brush_mark(id >= 20 && id < 148 ? a.doc : a.samples, id, CLAMP(I(490 + id), 6, 32),
                           coverage, sizeof coverage))
            return FALSE;
        GdkPixbuf *full = gdk_pixbuf_new(GDK_COLORSPACE_RGB, TRUE, 8, 224, 48);
        guint8 *p = gdk_pixbuf_get_pixels(full);
        for (int j = 0; j < 224 * 48; j++, p += 4) {
            p[3] = coverage[j];
            p[0] = 229;
            p[1] = 231;
            p[2] = 233;
        }
        mini = gdk_pixbuf_scale_simple(full, 48, 17, GDK_INTERP_BILINEAR);
        g_object_unref(full);
        g_object_set_data_full(G_OBJECT(widget), "preview", mini, g_object_unref);
    }
    gdk_cairo_set_source_pixbuf(cr, mini, 0, (gtk_widget_get_allocated_height(widget) - 17) / 2.);
    cairo_paint(cr);
    return TRUE;
}
