// Personal input setup. The calibration pad has no access to canvas pixels.
typedef struct {
    float x, y, raw;
    gboolean begin, pen;
} TestPoint;
typedef struct {
    GtkWidget *sheet, *pages, *pad, *curve, *note, *custom, *select, *capture, *key_note, *left, *right,
        *speeds[3], *reverse[3];
    GtkWidget *sensor, *signal, *action, *rate, *invert, *save_binding;
    guint kind, code, mods;
    DeviceSettings draft;
    GArray *samples, *dots;
    gboolean down;
    int drag;
} Learn;
static void save_device(void) {
    g_key_file_set_integer(preferences, "device", "done", 1);
    g_key_file_set_integer(preferences, "device", "custom", device.custom);
    g_key_file_set_integer(preferences, "device", "right", device.right);
    g_key_file_set_integer(preferences, "device", "middle", device.left);
    g_key_file_set_integer(preferences, "device", "zoom", device.zoom);
    g_key_file_set_integer(preferences, "device", "rotation", device.rotation);
    g_key_file_set_integer(preferences, "device", "pan", device.pan);
    g_key_file_set_integer(preferences, "device", "zoom-flip", device.invertZoom);
    g_key_file_set_integer(preferences, "device", "rotation-flip", device.invertTurn);
    g_key_file_set_integer(preferences, "device", "pan-flip", device.invertPan);
    double pts[32];
    for (int i = 0; i < device.number * 2; i++)
        pts[i] = device.xy[i];
    g_key_file_set_double_list(preferences, "device", "curve", pts, device.number * 2);
    for (guint i = 0; i < G_N_ELEMENTS(presets); i++) {
        Assignment x = device.keys[i];
        char *chord = x.code ? gtk_accelerator_name(x.code, x.mods) : g_strdup("-");
        g_key_file_set_string(preferences, "shortcuts", x.key, chord);
        g_free(chord);
    }
    guint8 data[8192] = {0};
    size_t size = iw_pen_encode(device.special, data, sizeof data);
    if (size && size <= sizeof data) {
        char *encoded = g_base64_encode(data, size);
        g_key_file_set_string(preferences, "device", "special", encoded);
        g_free(encoded);
    }
    store_settings();
}
static void read_device(void) {
    defaults_for_device(&device);
    if (!preferences)
        return;
    char *encoded = g_key_file_get_string(preferences, "device", "special", NULL);
    if (encoded && strlen(encoded) < 12288) {
        gsize size = 0;
        guchar *bytes = g_base64_decode(encoded, &size);
        if (!iw_pen_decode(device.special, bytes, size))
            memset(device.special, 0, sizeof device.special);
        g_free(bytes);
    }
    g_free(encoded);
    device.zoom = preference("device", "zoom", 100, 10, 400);
    device.rotation = preference("device", "rotation", 100, 10, 400);
    device.pan = preference("device", "pan", 100, 10, 400);
    device.invertZoom = preference("device", "zoom-flip", 0, 0, 1);
    device.invertTurn = preference("device", "rotation-flip", 0, 0, 1);
    device.invertPan = preference("device", "pan-flip", 0, 0, 1);
    device.right = preference("device", "right", 0, 0, 4);
    device.left = preference("device", "middle", 0, 0, 4);
    gsize count = 0;
    double *points = g_key_file_get_double_list(preferences, "device", "curve", &count, NULL);
    if (points && count <= 32 && !(count % 2)) {
        float xy[32];
        for (guint i = 0; i < count; i++)
            xy[i] = points[i];
        if (iw_pressure_valid(xy, count / 2)) {
            device.number = count / 2;
            memcpy(device.xy, xy, count * sizeof(float));
            device.custom = preference("device", "custom", 0, 0, 1);
        }
    }
    g_free(points);
    for (guint i = 0; i < G_N_ELEMENTS(presets); i++) {
        Assignment *a = &device.keys[i];
        char *binding = g_key_file_get_string(preferences, "shortcuts", a->key, NULL);
        if (binding) {
            guint code = 0;
            GdkModifierType state = 0;
            gtk_accelerator_parse(binding, &code, &state);
            if (code || !strcmp(binding, "-")) {
                a->code = code;
                a->mods = state;
            }
            g_free(binding);
        }
    }
    for (guint i = 0; i < G_N_ELEMENTS(presets); i++) {
        Assignment *x = &device.keys[i];
        if (find_binding(&device, x->code, x->mods, i) >= 0)
            x->code = 0;
    }
}
static void display_shortcut(Learn *l) {
    int i = gtk_combo_box_get_active(GTK_COMBO_BOX(l->select));
    if (i < 0)
        return;
    Assignment *entry = &l->draft.keys[i];
    char *label = entry->code ? gtk_accelerator_get_label(entry->code, entry->mods) : g_strdup("—");
    gtk_entry_set_text(GTK_ENTRY(l->capture), label);
    g_free(label);
}
static void selected_shortcut(GtkWidget *w, gpointer data) {
    (void)w;
    Learn *l = data;
    display_shortcut(l);
    gtk_widget_grab_focus(l->capture);
}
static gboolean read_shortcut(GtkWidget *w, GdkEventKey *e, gpointer data) {
    (void)w;
    Learn *l = data;
    int i = gtk_combo_box_get_active(GTK_COMBO_BOX(l->select));
    guint mods = e->state, code = norm_key(e->keyval, &mods);
    if (e->is_modifier || i < 0)
        return TRUE;
    if (code == GDK_KEY_Escape)
        return FALSE;
    if (code == GDK_KEY_space)
        return TRUE;
    if (code == GDK_KEY_BackSpace && !mods)
        code = 0;
    int j = find_binding(&l->draft, code, mods, i);
    if (j >= 0) {
        char *warning = g_strdup_printf("%s · %s", L("已被使用"), L(l->draft.keys[j].label));
        gtk_label_set_text(GTK_LABEL(l->key_note), warning);
        g_free(warning);
        return TRUE;
    }
    l->draft.keys[i].code = code;
    l->draft.keys[i].mods = mods;
    gtk_label_set_text(GTK_LABEL(l->key_note), L("按下想使用的按鍵或轉動觸控圈。"));
    display_shortcut(l);
    return TRUE;
}
static void reset_assignments(GtkWidget *w, gpointer data) {
    (void)w;
    Learn *l = data;
    memcpy(l->draft.keys, presets, sizeof presets);
    gtk_label_set_text(GTK_LABEL(l->key_note), "");
    display_shortcut(l);
}
static void show_pad(Learn *l) {
    gtk_widget_queue_draw(l->curve);
    gtk_widget_queue_draw(l->pad);
}
static float learn_response(Learn *l, float raw) {
    DeviceSettings *d = &l->draft;
    return gtk_toggle_button_get_active(GTK_TOGGLE_BUTTON(l->custom))
               ? iw_pressure_value(raw, d->xy, d->number)
               : raw;
}
static gboolean draw_pad(GtkWidget *w, cairo_t *c, gpointer data) {
    Learn *l = data;
    double width = gtk_widget_get_allocated_width(w), height = gtk_widget_get_allocated_height(w);
    cairo_set_source_rgb(c, .97, .97, .97);
    cairo_paint(c);
    cairo_set_line_cap(c, CAIRO_LINE_CAP_ROUND);
    cairo_set_line_join(c, CAIRO_LINE_JOIN_ROUND);
    double px = 0, py = 0;
    for (guint i = 0; i < l->dots->len; i++) {
        TestPoint pt = g_array_index(l->dots, TestPoint, i);
        float x = pt.x * width, y = pt.y * height;
        if (pt.begin) {
            px = x;
            py = y;
        }
        float radius = pt.pen ? learn_response(l, pt.raw) : .25;
        cairo_set_line_width(c, MAX(.7, 18 * radius));
        cairo_set_source_rgb(c, .12, .18, .23);
        cairo_move_to(c, px, py);
        cairo_line_to(c, x, y);
        cairo_stroke(c);
        px = x;
        py = y;
    }
    return TRUE;
}
static gboolean draw_response(GtkWidget *w, cairo_t *c, gpointer data) {
    Learn *l = data;
    int width = gtk_widget_get_allocated_width(w) - 16,
        height = gtk_widget_get_allocated_height(w) - 16;
    cairo_set_source_rgb(c, .12, .13, .14);
    cairo_paint(c);
    cairo_translate(c, 8, 8);
    cairo_set_line_width(c, 1);
    cairo_set_source_rgb(c, .29, .3, .31);
    for (int j = 0; j <= 4; j++) {
        cairo_move_to(c, 0, height * j * .25);
        cairo_line_to(c, width, height * j * .25);
        cairo_move_to(c, width * j * .25, 0);
        cairo_line_to(c, width * j * .25, height);
    }
    cairo_move_to(c, 0, height);
    cairo_line_to(c, width, 0);
    cairo_stroke(c);
    cairo_set_source_rgb(c, .48, .87, .93);
    cairo_set_line_width(c, 2);
    cairo_move_to(c, 0, height);
    for (int j = 0; j < l->draft.number; j++)
        cairo_line_to(c, width * l->draft.xy[2 * j], height * (1 - l->draft.xy[2 * j + 1]));
    cairo_line_to(c, width, 0);
    cairo_stroke(c);
    for (int i = 0; i < l->draft.number; i++) {
        cairo_arc(c, width * l->draft.xy[2 * i], height * (1 - l->draft.xy[2 * i + 1]), 4, 0, 2 * PI);
        cairo_fill(c);
    }
    if (l->samples->len) {
        float x = g_array_index(l->samples, float, l->samples->len - 1);
        cairo_set_source_rgb(c, 1, .67, .24);
        cairo_arc(c, x * width, height * (1 - learn_response(l, x)), 5, 0, 2 * PI);
        cairo_fill(c);
    }
    return TRUE;
}
static gboolean draw_sample(GtkWidget *w, GdkEvent *e, gpointer data) {
    Learn *l = data;
    double x, y, raw = 0;
    if (!gdk_event_get_coords(e, &x, &y))
        return FALSE;
    gboolean begin = e->type == GDK_BUTTON_PRESS;
    if (begin)
        l->down = TRUE;
    else if (e->type == GDK_BUTTON_RELEASE) {
        l->down = FALSE;
        return TRUE;
    } else if (e->type != GDK_MOTION_NOTIFY || !l->down)
        return FALSE;
    GdkDevice *dev = gdk_event_get_source_device(e);
    GdkInputSource src = dev ? gdk_device_get_source(dev) : GDK_SOURCE_MOUSE;
    gboolean pen = (src == GDK_SOURCE_PEN || src == GDK_SOURCE_ERASER) &&
                   gdk_event_get_axis(e, GDK_AXIS_PRESSURE, &raw) && isfinite(raw);
    TestPoint v = {(float)x / gtk_widget_get_allocated_width(w),
                   (float)y / gtk_widget_get_allocated_height(w), pen ? CLAMP(raw, 0, 1) : 0, begin,
                   pen};
    if (l->dots->len < 8192)
        g_array_append_val(l->dots, v);
    if (pen && raw > 0 && l->samples->len < 8192)
        g_array_append_val(l->samples, v.raw);
    char msg[160];
    if (pen)
        g_snprintf(msg, sizeof msg, "%.0f%% → %.0f%%   ·   %u", 100 * v.raw,
                   100 * learn_response(l, v.raw), l->samples->len);
    else
        g_snprintf(msg, sizeof msg, "%s   ·   %s", L("滑鼠"), L("只接受數位筆筆壓"));
    gtk_label_set_text(GTK_LABEL(l->note), msg);
    show_pad(l);
    return TRUE;
}
static gboolean adjust_curve(GtkWidget *w, GdkEvent *e, gpointer data) {
    Learn *l = data;
    double x, y;
    if (!gdk_event_get_coords(e, &x, &y))
        return FALSE;
    DeviceSettings *d = &l->draft;
    int width = gtk_widget_get_allocated_width(w) - 16,
        height = gtk_widget_get_allocated_height(w) - 16;
    float a = CLAMP((x - 8) / MAX(1, width), .01, .99),
          b = CLAMP(1. - (y - 8) / MAX(1, height), 0., 1.);
    if (e->type == GDK_BUTTON_RELEASE) {
        l->drag = -1;
        return TRUE;
    }
    if (e->type == GDK_BUTTON_PRESS || e->type == GDK_2BUTTON_PRESS) {
        int i = -1, at = 0;
        double closest = 12;
        for (int j = 0; j < d->number; j++) {
            double dist = hypot((d->xy[2 * j] - a) * width, (d->xy[2 * j + 1] - b) * height);
            if (dist < closest) {
                closest = dist;
                i = j;
            }
            if (d->xy[2 * j] < a)
                at = j + 1;
        }
        if (i >= 0 && (e->type == GDK_2BUTTON_PRESS || e->button.button == 3)) {
            if (d->number > 1) {
                memmove(d->xy + 2 * i, d->xy + 2 * i + 2, (d->number - i - 1) * 2 * sizeof(float));
                d->number--;
            }
            l->drag = -1;
            show_pad(l);
            return TRUE;
        }
        if (i < 0 && d->number < 16) {
            float left = at ? d->xy[2 * at - 2] : 0, right = at < d->number ? d->xy[2 * at] : 1;
            if (right - left < .021)
                return TRUE;
            memmove(d->xy + 2 * at + 2, d->xy + 2 * at, (d->number - at) * 2 * sizeof(float));
            d->number++;
            i = at;
        }
        l->drag = i;
    } else if (e->type != GDK_MOTION_NOTIFY)
        return FALSE;
    int j = l->drag;
    if (j < 0 || j >= d->number)
        return TRUE;
    float minx = j ? d->xy[j * 2 - 2] + .01 : .01,
          maxx = j + 1 < d->number ? d->xy[j * 2 + 2] - .01 : .99;
    float miny = j ? d->xy[j * 2 - 1] : 0, maxy = j + 1 < d->number ? d->xy[j * 2 + 3] : 1;
    d->xy[2 * j] = CLAMP(a, minx, maxx);
    d->xy[2 * j + 1] = CLAMP(b, miny, maxy);
    gtk_toggle_button_set_active(GTK_TOGGLE_BUTTON(l->custom), TRUE);
    show_pad(l);
    return TRUE;
}
static void learn_click(GtkWidget *b, gpointer data) {
    Learn *l = data;
    int op = GPOINTER_TO_INT(g_object_get_data(G_OBJECT(b), "op"));
    if (op == 1) {
        if (!iw_pressure_fit((float *)l->samples->data, l->samples->len, l->draft.xy, 32)) {
            gtk_label_set_text(GTK_LABEL(l->note), L("筆壓變化不足，請再試幾筆。"));
            return;
        }
        l->draft.number = 3;
        gtk_toggle_button_set_active(GTK_TOGGLE_BUTTON(l->custom), TRUE);
        gtk_label_set_text(GTK_LABEL(l->note), L("個人筆壓曲線"));
    } else if (op == 2) {
        memcpy(l->draft.xy, (float[]){.1, .1, .5, .5, .95, .95}, 6 * sizeof(float));
        l->draft.number = 3;
        gtk_toggle_button_set_active(GTK_TOGGLE_BUTTON(l->custom), FALSE);
    } else if (op == 3) {
        g_array_set_size(l->samples, 0);
        g_array_set_size(l->dots, 0);
        gtk_label_set_text(GTK_LABEL(l->note), "");
    }
    show_pad(l);
}
static GtkWidget *learn_area(Learn *l, GtkWidget *row, GCallback draw, GCallback input, int min,
                             gboolean stretch) {
    GtkWidget *canvas = put(row, gtk_drawing_area_new(), stretch);
    gtk_widget_set_size_request(canvas, min, 195);
    gtk_widget_add_events(canvas,
                          GDK_BUTTON_PRESS_MASK | GDK_BUTTON_RELEASE_MASK | GDK_POINTER_MOTION_MASK);
    g_signal_connect(canvas, "draw", draw, l);
    g_signal_connect(canvas, "event", input, l);
    return canvas;
}
#include "special.inc"
static void build_learn(Learn *l) {
    l->drag = -1;
    l->draft = device;
    l->samples = g_array_new(FALSE, FALSE, sizeof(float));
    l->dots = g_array_new(FALSE, FALSE, sizeof(TestPoint));
    l->sheet = gtk_dialog_new_with_buttons(L("輸入裝置"), GTK_WINDOW(a.win), GTK_DIALOG_MODAL,
                                           L("略過"), GTK_RESPONSE_CANCEL, L("上一步"), 1, L("下一步"),
                                           2, L("完成"), GTK_RESPONSE_OK, NULL);
    gtk_window_set_default_size(GTK_WINDOW(l->sheet), 700, 432);
    GtkWidget *content = gtk_dialog_get_content_area(GTK_DIALOG(l->sheet));
    gtk_container_set_border_width(GTK_CONTAINER(content), 12);
    l->pages = put(content, gtk_notebook_new(), 1);
    GtkWidget *panel = editor_page(l->pages, L("筆壓曲線"));
    caption(panel, L("你希望筆壓有什麼手感？"));
    put(panel, label(L("請用平常的力道，從輕到重畫幾筆。")), 0);
    GtkWidget *strip = put(panel, row(6), 1);
    l->pad = learn_area(l, strip, G_CALLBACK(draw_pad), G_CALLBACK(draw_sample), 180, 1);
    l->curve = learn_area(l, strip, G_CALLBACK(draw_response), G_CALLBACK(adjust_curve), 226, 0);
    gtk_widget_set_tooltip_text(l->curve, L("拖曳控制點，點空白處新增，雙擊刪除。"));
    l->note = put(panel, label(""), 0);
    GtkWidget *ops = put(panel, row(4), 0);
    l->custom = put(ops, gtk_check_button_new_with_label(L("使用個人曲線")), 1);
    gtk_toggle_button_set_active(GTK_TOGGLE_BUTTON(l->custom), device.custom);
    g_signal_connect(l->custom, "toggled", G_CALLBACK(learn_click), l);
    const char *names[] = {L("自動調整筆壓"), L("還原線性"), L("清除試筆")};
    for (int i = 0; i < 3; i++) {
        GtkWidget *b = put(ops, gtk_button_new_with_label(names[i]), 0);
        g_object_set_data(G_OBJECT(b), "op", GINT_TO_POINTER(i + 1));
        g_signal_connect(b, "clicked", G_CALLBACK(learn_click), l);
    }
    panel = editor_page(l->pages, L("畫布操作"));
    caption(panel, L("你希望如何操作畫布？"));
    const char *choices[] = {L("跟隨系統"), L("取色"), L("平移"), L("橡皮擦"), L("忽略")};
    l->right = study_choices(flabel(panel, L("滑鼠右鍵")), choices, 5);
    l->left = study_choices(flabel(panel, L("滑鼠中鍵")), choices, 5);
    gtk_combo_box_set_active(GTK_COMBO_BOX(l->right), device.right);
    gtk_combo_box_set_active(GTK_COMBO_BOX(l->left), device.left);
    const char *speeds[] = {L("縮放速度"), L("旋轉速度"), L("平移速度")};
    int values[] = {device.zoom, device.rotation, device.pan};
    gboolean inverted[] = {device.invertZoom, device.invertTurn, device.invertPan};
    for (int i = 0; i < 3; i++) {
        GtkWidget *line = flabel(panel, speeds[i]);
        l->speeds[i] = put(line, gtk_spin_button_new_with_range(10, 400, 5), 0);
        gtk_spin_button_set_value(GTK_SPIN_BUTTON(l->speeds[i]), values[i]);
        put(line, label("%"), 0);
        l->reverse[i] = put(line, gtk_check_button_new_with_label(L("轉向相反")), 0);
        gtk_toggle_button_set_active(GTK_TOGGLE_BUTTON(l->reverse[i]), inverted[i]);
    }
    panel = editor_page(l->pages, L("自訂快捷鍵"));
    caption(panel, L("你希望如何使用快捷鍵？"));
    GtkWidget *pair = put(panel, row(8), 0);
    l->select = put(pair, gtk_combo_box_text_new(), 1);
    for (guint i = 0; i < G_N_ELEMENTS(presets); i++) {
        char *title =
            g_strdup_printf("%s%s", L(presets[i].label), !strcmp(presets[i].key, "redo2") ? "  2" : "");
        gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(l->select), title);
        g_free(title);
    }
    l->capture = put(pair, gtk_entry_new(), 1);
    gtk_editable_set_editable(GTK_EDITABLE(l->capture), FALSE);
    gtk_entry_set_alignment(GTK_ENTRY(l->capture), .5);
    gtk_combo_box_set_active(GTK_COMBO_BOX(l->select), 0);
    l->key_note = put(panel, label(L("按下想使用的按鍵或轉動觸控圈。")), 0);
    g_signal_connect(l->capture, "key-press-event", G_CALLBACK(read_shortcut), l);
    g_signal_connect(l->select, "changed", G_CALLBACK(selected_shortcut), l);
    display_shortcut(l);
    GtkWidget *reset = put(panel, gtk_button_new_with_label(L("使用預設")), 0);
    g_signal_connect(reset, "clicked", G_CALLBACK(reset_assignments), l);
    special_page(l);
}
static void close_learn(Learn *l, gboolean accept) {
    if (accept) {
        if (iw_pressure_valid(l->draft.xy, l->draft.number)) {
            l->draft.custom = gtk_toggle_button_get_active(GTK_TOGGLE_BUTTON(l->custom));
            l->draft.left = gtk_combo_box_get_active(GTK_COMBO_BOX(l->left));
            l->draft.right = gtk_combo_box_get_active(GTK_COMBO_BOX(l->right));
            l->draft.zoom = gtk_spin_button_get_value_as_int(GTK_SPIN_BUTTON(l->speeds[0]));
            l->draft.rotation = gtk_spin_button_get_value_as_int(GTK_SPIN_BUTTON(l->speeds[1]));
            l->draft.pan = gtk_spin_button_get_value_as_int(GTK_SPIN_BUTTON(l->speeds[2]));
            l->draft.invertZoom = gtk_toggle_button_get_active(GTK_TOGGLE_BUTTON(l->reverse[0]));
            l->draft.invertTurn = gtk_toggle_button_get_active(GTK_TOGGLE_BUTTON(l->reverse[1]));
            l->draft.invertPan = gtk_toggle_button_get_active(GTK_TOGGLE_BUTTON(l->reverse[2]));
            device = l->draft;
            save_device();
        } else
            note(L("無法儲存設定"));
    } else if (preferences && profile) {
        g_key_file_set_integer(preferences, "device", "done", 1);
        store_settings();
    }
    gtk_widget_destroy(l->sheet);
    g_array_free(l->samples, TRUE);
    g_array_free(l->dots, TRUE);
}
static void setup_step(GtkNotebook *book, GtkWidget *page, guint at, gpointer data) {
    (void)book;
    (void)page;
    Learn *l = data;
    gtk_dialog_set_response_sensitive(GTK_DIALOG(l->sheet), 1, at > 0);
    gtk_dialog_set_response_sensitive(GTK_DIALOG(l->sheet), 2, at < 3);
    if (at == 3)
        gtk_widget_grab_focus(l->sensor);
}
static void setup_device(int page) {
    Learn l = {0};
    build_learn(&l);
    gtk_widget_show_all(l.sheet);
    g_signal_connect(l.pages, "switch-page", G_CALLBACK(setup_step), &l);
    gtk_notebook_set_current_page(GTK_NOTEBOOK(l.pages), page);
    setup_step(NULL, NULL, page, &l);
    int result;
    while ((result = gtk_dialog_run(GTK_DIALOG(l.sheet))) == 1 || result == 2) {
        if (result == 1)
            gtk_notebook_prev_page(GTK_NOTEBOOK(l.pages));
        else
            gtk_notebook_next_page(GTK_NOTEBOOK(l.pages));
        if (gtk_notebook_get_current_page(GTK_NOTEBOOK(l.pages)) == 2)
            gtk_widget_grab_focus(l.capture);
    }
    close_learn(&l, result == GTK_RESPONSE_OK);
    gtk_widget_grab_focus(a.paper);
}
static gboolean begin_setup(gpointer u) {
    (void)u;
    if (gtk_widget_get_mapped(a.win) && !a.drag && !a.choosing)
        setup_device(0);
    return G_SOURCE_REMOVE;
}
