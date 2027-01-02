#include "input-map.inc"
static GtkWidget *glaze_rail, *glaze_wheel;
static const char *brush_name(int id, char *s, size_t cap) {
    if (id == 0)
        return T("沾水筆", "ペン", "Pen", "蘸水笔", "펜");
    if (id == 1)
        return T("鉛筆", "鉛筆", "Pencil", "铅笔", "연필");
    if (id == 2)
        return T("橡皮擦", "消しゴム", "Eraser", "橡皮擦", "지우개");
    if (id == 3)
        return L("藏色筆");
    if (id == 4)
        return T("混色", "色混ぜ", "Smudge", "混色", "색 혼합");
    if (id == 5)
        return T("模糊", "ぼかし", "Blur", "模糊", "흐림");
    if ((id >= 10 && id < 20) || (id >= 148 && id <= 153))
        return essentials[id >= 148 ? id - 138 : id - 10][lang];
    iw_brush_name(a.doc, id, (guint8 *)s, cap);
    return *s ? s : "—";
}
static void refresh_colors(void) {
    sync_channels();
    GdkRGBA c = unpack(gw_wheel_value(a.doc, 1));
    gtk_color_chooser_set_rgba(GTK_COLOR_CHOOSER(a.color), &c);
    for (int i = 0; i < 2; i++) {
        c = unpack(I(50 + i));
        gtk_color_chooser_set_rgba(GTK_COLOR_CHOOSER(a.lamps[i]), &c);
    }
    gtk_widget_queue_draw(a.wheel);
    gtk_widget_queue_draw(ink_pair);
    for (int i = 0; i < 9; i++)
        gtk_widget_queue_draw(a.chips[i]);
}
static gboolean color_draw(GtkWidget *w, cairo_t *cr, gpointer user) {
    int n = GPOINTER_TO_INT(user);
    int width = gtk_widget_get_allocated_width(w), height = gtk_widget_get_allocated_height(w);
    if (n >= 0) {
        GdkRGBA c = unpack(n < 4 ? (unsigned)I(60 + n) : gw_wheel_value(a.doc, 6 + n));
        gdk_cairo_set_source_rgba(cr, &c);
        cairo_paint(cr);
    } else {
        int side = MIN(width, height);
        if (side < 24)
            return TRUE;
        int pixels = CLAMP(side, 96, 768);
        GdkPixbuf *image = gdk_pixbuf_new(GDK_COLORSPACE_RGB, TRUE, 8, pixels, pixels);
        if (iw_panel_preview(a.doc, 1400, gdk_pixbuf_get_pixels(image), 4 * pixels * pixels, pixels,
                             pixels)) {
            cairo_save(cr);
            cairo_translate(cr, (width - side) * .5, (height - side) * .5);
            cairo_scale(cr, (double)side / pixels, (double)side / pixels);
            gdk_cairo_set_source_pixbuf(cr, image, 0, 0);
            cairo_paint(cr);
            cairo_restore(cr);
        }
        g_object_unref(image);
    }
    return TRUE;
}
static gboolean wheel_input(GtkWidget *w, GdkEvent *e, gpointer user) {
    int n = GPOINTER_TO_INT(user);
    if (a.drag)
        return FALSE;
    if (n >= 0) {
        if (e->type != GDK_BUTTON_PRESS)
            return FALSE;
        if (n < 4)
            iw_action(a.doc, 55, n);
        else
            gw_wheel_set(a.doc, 4, n - 4);
    } else {
        double x, y;
        if (!gdk_event_get_coords(e, &x, &y))
            return FALSE;
        int width = gtk_widget_get_allocated_width(w), height = gtk_widget_get_allocated_height(w),
            side = MIN(width, height);
        x = (x - (width - side) / 2.) / side;
        y = (y - (height - side) / 2.) / side;
        if (e->type == GDK_BUTTON_PRESS)
            a.choosing = iw_panel_drag(a.doc, 1400, 0, x, y);
        else if (e->type == GDK_MOTION_NOTIFY && a.choosing)
            iw_panel_drag(a.doc, 1400, 1, x, y);
        else if (e->type == GDK_BUTTON_RELEASE && a.choosing) {
            iw_panel_drag(a.doc, 1400, 2, x, y);
            a.choosing = FALSE;
        } else
            return FALSE;
    }
    if (n >= 0 || a.choosing)
        clear_ink = FALSE;
    refresh_colors();
    return TRUE;
}
static void color_set(GtkColorButton *button, gpointer u) {
    GdkRGBA c;
    gtk_color_chooser_get_rgba(GTK_COLOR_CHOOSER(button), &c);
    int op = GPOINTER_TO_INT(u);
    if (!op) {
        if (gw_wheel_set(a.doc, 0, rgb(c)))
            clear_ink = FALSE;
    } else
        iw_action(a.doc, op, rgb(c));
    refresh_colors();
}
static void set_tool(int tool) {
    if (sketch_active() && !sketch_finish(TRUE))
        return;
    a.tool = tool;
    gboolean glaze_selected = tool == BRUSH && a.tip == 3;
    GtkWidget *glaze_buttons[] = {glaze_rail, glaze_wheel};
    for (guint j = 0; j < G_N_ELEMENTS(glaze_buttons); j++) {
        if (!glaze_buttons[j])
            continue;
        GtkStyleContext *style = gtk_widget_get_style_context(glaze_buttons[j]);
        if (glaze_selected)
            gtk_style_context_add_class(style, "on");
        else
            gtk_style_context_remove_class(style, "on");
    }
    for (int i = 0; i < 33; i++)
        if (a.tools[i]) {
            GtkStyleContext *c = gtk_widget_get_style_context(a.tools[i]);
            if (i == tool && !glaze_selected)
                gtk_style_context_add_class(c, "on");
            else
                gtk_style_context_remove_class(c, "on");
        }
    extended_panel();
    gtk_widget_set_visible(a.selection, tool >= RECT && tool <= FILL);
    gtk_widget_set_visible(a.combine, tool >= RECT && tool <= WAND);
    gtk_widget_set_visible(gtk_widget_get_parent(a.tolerance), tool == WAND || tool == FILL);
    gtk_widget_set_visible(a.sample, tool == WAND || tool == FILL);
    gtk_widget_set_visible(a.props, tool == BRUSH);
    clean_refresh();
    if (gtk_widget_get_realized(a.paper)) {
        GdkCursor *cursor =
            gdk_cursor_new_from_name(gtk_widget_get_display(a.paper), tool == HAND   ? "grab"
                                                                      : tool == MOVE ? "move"
                                                                                     : "crosshair");
        gdk_window_set_cursor(gtk_widget_get_window(a.paper), cursor);
        g_clear_object(&cursor);
    }
}
static void select_tip(int id) {
    a.tip = id;
    int d = id < 6 ? (int[]){16, 9, 42, 40, 48, 32}[id] : I(490 + id);
    gtk_range_set_value(GTK_RANGE(a.size), CLAMP(d, 1, 1024));
    set_tool(BRUSH);
}
static void brush_selected(GtkListBox *box, GtkListBoxRow *r, gpointer u) {
    (void)box;
    (void)u;
    if (!a.frozen && r && !a.drag)
        select_tip(GPOINTER_TO_INT(g_object_get_data(G_OBJECT(r), "id")));
}
static void select_row(int id) {
    gtk_entry_set_text(GTK_ENTRY(a.search), "");
    gtk_list_box_invalidate_filter(GTK_LIST_BOX(a.brushes));
    GList *rows = gtk_container_get_children(GTK_CONTAINER(a.brushes));
    for (GList *n = rows; n; n = n->next)
        if (GPOINTER_TO_INT(g_object_get_data(G_OBJECT(n->data), "id")) == id) {
            gtk_list_box_select_row(GTK_LIST_BOX(a.brushes), GTK_LIST_BOX_ROW(n->data));
            set_tool(BRUSH);
            break;
        }
    g_list_free(rows);
}
static gboolean filter_brush(GtkListBoxRow *r, gpointer userdata) {
    (void)userdata;
    const char *q = gtk_entry_get_text(GTK_ENTRY(a.search));
    if (!*q)
        return TRUE;
    char title[512] = {0};
    int id = GPOINTER_TO_INT(g_object_get_data(G_OBJECT(r), "id"));
    char *name = g_utf8_casefold(brush_name(id, title, sizeof title), -1);
    char *needle = g_utf8_casefold(q, -1);
    gboolean found = strstr(name, needle) != NULL;
    g_free(name);
    g_free(needle);
    return found;
}
static void refresh_brushes(void) {
    gtk_entry_set_text(GTK_ENTRY(a.search), "");
    a.frozen = TRUE;
    clear(a.brushes);
    const int ids[] = {10,  11, 12,  13,  14,  15, 16, 17, 18, 151, 152,
                       153, 19, 148, 149, 150, 0,  1,  2,  3,  4,   5};
    for (int j = 0; j < 22 + I(17); j++) {
        int id = j >= 22 ? 20 + j - 22 : ids[j];
        char name[512] = {0};
        GtkWidget *r = gtk_list_box_row_new(), *line = row(5);
        g_object_set_data(G_OBJECT(r), "id", GINT_TO_POINTER(id));
        gtk_container_add(GTK_CONTAINER(a.brushes), r);
        gtk_container_add(GTK_CONTAINER(r), line);
        if (id < 6)
            put(line, mark(((int[]){0, 11, 10, 16, 14, 15})[id], 19), 0);
        else {
            GtkWidget *preview = put(line, gtk_drawing_area_new(), 0);
            gtk_widget_set_size_request(preview, 48, 17);
            g_signal_connect(preview, "draw", G_CALLBACK(draw_tip), GINT_TO_POINTER(id));
        }
        GtkWidget *l = put(line, label(brush_name(id, name, sizeof name)), 1);
        gtk_label_set_ellipsize(GTK_LABEL(l), PANGO_ELLIPSIZE_END);
        gtk_label_set_max_width_chars(GTK_LABEL(l), 16);
        gtk_widget_set_tooltip_text(r, gtk_label_get_text(GTK_LABEL(l)));
        if (id >= 10) {
            char sz[32];
            g_snprintf(sz, sizeof sz, "%d", I(490 + id));
            GtkWidget *v = put(line, label(sz), 0);
            gtk_widget_set_name(v, "muted");
        }
        if (id == a.tip)
            gtk_list_box_select_row(GTK_LIST_BOX(a.brushes), GTK_LIST_BOX_ROW(r));
    }
    gtk_widget_show_all(a.brushes);
    a.frozen = FALSE;
}
static void layer_selection(void) {
    GList *rows = gtk_container_get_children(GTK_CONTAINER(a.layers));
    int i = W(2) - 1;
    for (GList *n = rows; n; n = n->next, i--) {
        GtkStyleContext *context = gtk_widget_get_style_context(n->data);
        if ((iw_layer_state(a.doc, i) & 128) && i != W(3))
            gtk_style_context_add_class(context, "also");
        else
            gtk_style_context_remove_class(context, "also");
    }
    g_list_free(rows);
}
static gboolean layer_press(GtkWidget *widget, GdkEventButton *event, gpointer user) {
    (void)user;
    if (event->button != 1 || event->type != GDK_BUTTON_PRESS || a.frozen || a.drag)
        return FALSE;
    GtkListBoxRow *r = gtk_list_box_get_row_at_y(GTK_LIST_BOX(widget), event->y);
    if (!r)
        return FALSE;
    int row = W(2) - 1 - gtk_list_box_row_get_index(r);
    int mod = ((event->state & GDK_CONTROL_MASK) ? 1 : 0) + ((event->state & GDK_SHIFT_MASK) ? 2 : 0);
    if (!mod && !(row == W(3) && I(1600) > 1))
        return FALSE;
    if (iw_action(a.doc, 1600 + mod, row)) {
        a.frozen = TRUE;
        gtk_list_box_select_row(GTK_LIST_BOX(widget),
                                gtk_list_box_get_row_at_index(GTK_LIST_BOX(widget), W(2) - 1 - W(3)));
        a.frozen = FALSE;
        layer_selection();
        update(FALSE);
    }
    return TRUE;
}
static void layer_selected(GtkListBox *list, GtkListBoxRow *r, gpointer u) {
    (void)list;
    (void)u;
    if (a.frozen || !r || a.drag)
        return;
    int id = W(2) - 1 - gtk_list_box_row_get_index(r);
    if (id != W(3) && gw_action(a.doc, 4, id)) {
        layer_selection();
        update(FALSE);
        sketch_select_layer();
    }
}
static void visibility(GtkButton *b, gpointer data) {
    (void)b;
    if (a.frozen || a.drag)
        return;
    int id = GPOINTER_TO_INT(data), previous = W(3);
    if (id != previous && !gw_action(a.doc, 4, id))
        return;
    gw_action(a.doc, 5, 0);
    if (id != previous)
        gw_action(a.doc, 4, previous);
    update(TRUE);
}
static void update(gboolean layers) {
    gboolean resized_view = a.w != W(0) || a.h != W(1);
    if (!adjust_display()) {
        note(T("無法配置畫布顯示記憶體", "キャンバス表示用のメモリ不足",
               "Canvas display memory exhausted", "画布显示内存不足", "캔버스 표시 메모리 부족"));
        return;
    }
    if (resized_view)
        fit();
    invalidate_frame();
    a.frozen = TRUE;
    if (!layers && a.revision != gw_info(a.doc, 4)) {
        GtkListBoxRow *row = gtk_list_box_get_selected_row(GTK_LIST_BOX(a.layers));
        GtkWidget *thumb = row ? g_object_get_data(G_OBJECT(row), "thumbnail") : NULL;
        if (thumb) {
            GdkPixbuf *pix = gdk_pixbuf_new(GDK_COLORSPACE_RGB, TRUE, 8, 34, 34);
            if (iw_thumbnail(a.doc, W(3), gdk_pixbuf_get_pixels(pix), 34 * 34 * 4, 34))
                gtk_image_set_from_pixbuf(GTK_IMAGE(thumb), pix);
            g_object_unref(pix);
        }
    }
    if (a.revision != gw_info(a.doc, 4)) {
        a.dirty = TRUE;
        a.revision = gw_info(a.doc, 4);
    }
    char *file = a.filename ? g_path_get_basename(a.filename)
                            : g_strdup(T("未命名", "無題", "Untitled", "未命名", "제목 없음"));
    char *title = g_strdup_printf("%s%s    —    Irism 0.2.1   ·   Linux", a.dirty ? "●  " : "", file);
    char *proof =
        I(1650) ? g_strdup_printf("%s   ·   %s", title, I(1650) == 1 ? "CMYK" : "Δ CMYK") : NULL;
    gtk_window_set_title(GTK_WINDOW(a.win), proof ? proof : title);
    g_free(proof);
    update_tab();
    g_free(title);
    g_free(file);
    if (layers) {
        clear(a.layers);
        for (int i = W(2) - 1; i >= 0; i--) {
            char text[512] = {0};
            iw_layer_name(a.doc, i, (guint8 *)text, sizeof text);
            if (!*text)
                g_snprintf(text, sizeof text, "Layer %d", i + 1);
            GtkWidget *r = gtk_list_box_row_new(), *line = row(4);
            gtk_container_add(GTK_CONTAINER(a.layers), r);
            gtk_container_add(GTK_CONTAINER(r), line);
            int state = iw_layer_state(a.doc, i);
            GtkWidget *eye = gtk_check_button_new();
            put(line, eye, 0);
            gtk_toggle_button_set_active(GTK_TOGGLE_BUTTON(eye), state & 1);
            g_signal_connect(eye, "clicked", G_CALLBACK(visibility), GINT_TO_POINTER(i));
            if (W(2) <= 40) {
                GdkPixbuf *pix = gdk_pixbuf_new(GDK_COLORSPACE_RGB, TRUE, 8, 34, 34);
                if (iw_thumbnail(a.doc, i, gdk_pixbuf_get_pixels(pix), 34 * 34 * 4, 34)) {
                    GtkWidget *thumb = put(line, gtk_image_new_from_pixbuf(pix), 0);
                    g_object_set_data(G_OBJECT(r), "thumbnail", thumb);
                }
                g_object_unref(pix);
            }
            const char *colors[] = {NULL,      "#e75c63", "#ef9344", "#e8c746", "#59b973",
                                    "#40b8bf", "#5890e8", "#ac77db", "#999da5"};
            int tag = (state >> 16) & 15;
            if (tag && tag < 9) {
                GtkWidget *dot = put(line, label(""), 0);
                char *markup = g_strdup_printf("<span foreground=\"%s\">●</span>", colors[tag]);
                gtk_label_set_markup(GTK_LABEL(dot), markup);
                g_free(markup);
            }
            if (state & 32)
                put(line, gtk_image_new_from_icon_name("folder-symbolic", GTK_ICON_SIZE_MENU), 0);
            else if (state & 64)
                put(line, label("◇"), 0);
            GtkWidget *v = put(line, label(text), 1);
            if (state & (1 << 20))
                put(line, label("◩"), 0);
            if (state & (1 << 22))
                put(line, label("fx"), 0);
            gtk_label_set_ellipsize(GTK_LABEL(v), PANGO_ELLIPSIZE_END);
            gtk_label_set_max_width_chars(GTK_LABEL(v), 14);
            gtk_widget_set_tooltip_text(v, text);
            if (state & 2)
                put(line, gtk_image_new_from_icon_name("changes-prevent-symbolic", GTK_ICON_SIZE_MENU),
                    0);
            if (i == W(3))
                gtk_list_box_select_row(GTK_LIST_BOX(a.layers), GTK_LIST_BOX_ROW(r));
        }
        gtk_widget_show_all(a.layers);
        layer_selection();
    }
    for (int i = 0; i < 4; i++)
        gtk_toggle_button_set_active(GTK_TOGGLE_BUTTON(a.flags[i]), I(11 + i) != 0);
    gtk_range_set_value(GTK_RANGE(a.layer_alpha), round(I(10) * 100. / 255.));
    gtk_combo_box_set_active(GTK_COMBO_BOX(a.blend), I(15));
    gtk_widget_set_sensitive(a.undo, W(7));
    gtk_widget_set_sensitive(a.redo, W(8));
    gtk_widget_set_sensitive(a.layers, !a.drag);
    sketch_refresh();
    render_mask();
    refresh_colors();
    view_status();
    a.frozen = FALSE;
}
static void cancel_input(void) {
    if (a.drag == RIG_DRAG)
        sketch_step(3, (Pt){0, 0});
    invalidate_frame();
    if (a.choosing) {
        iw_panel_drag(a.doc, 1400, 3, 0, 0);
        a.choosing = FALSE;
        refresh_colors();
    }
    if (a.drag == STROKE)
        gw_action(a.doc, 1, 0);
    if (a.drag > 0 && a.drag <= 30)
        iw_gesture(a.doc, a.drag, 3, 0, 0);
    end_modifier();
    a.drag = IDLE;
    a.button = 0;
    redraw();
}
static void packet(GdkEvent *ev, Pt p, gboolean begin) {
    invalidate_frame();
    GdkDevice *dev = gdk_event_get_source_device(ev);
    GdkInputSource src = dev ? gdk_device_get_source(dev) : GDK_SOURCE_MOUSE;
    gboolean pen = src == GDK_SOURCE_PEN || src == GDK_SOURCE_ERASER;
    gboolean eraser = src == GDK_SOURCE_ERASER || side_erase;
    double pressure = 1, tx = 0, ty = 0;
    gboolean reported = pen && gdk_event_get_axis(ev, GDK_AXIS_PRESSURE, &pressure);
    if (pen) {
        gdk_event_get_axis(ev, GDK_AXIS_XTILT, &tx);
        gdk_event_get_axis(ev, GDK_AXIS_YTILT, &ty);
    }
    if (begin) {
        a.tablet = pen;
        a.using_eraser = eraser;
        a.min_pressure = 1.;
        a.max_pressure = 0.;
        a.pressure_samples = 0;
    }
    if (reported && isfinite(pressure)) {
        a.min_pressure = MIN(a.min_pressure, pressure);
        a.max_pressure = MAX(a.max_pressure, pressure);
        a.pressure_samples++;
    }
    gw_pen_context(a.doc, pen ? 4 : 0, eraser, 0, reported);
    gw_pen_axes(a.doc, tx * 90, ty * 90, -1, gdk_event_get_time(ev));
    float normalized =
        reported && device.custom ? iw_pressure_value(pressure, device.xy, device.number) : pressure;
    float force = reported ? gw_pressure(normalized, a.curve) : 1;
    if (begin) {
        guint tip = eraser ? 2 : (a.tip | (clear_ink ? 0x100 : 0));
        if (gw_begin(a.doc, p.x, p.y, force, tip, range(a.size), gw_wheel_value(a.doc, 0),
                     lround(range(a.opacity) * 2.55)))
            a.drag = STROKE;
    } else
        gw_move(a.doc, p.x, p.y, force);
}
static gboolean pointer(GtkWidget *w, GdkEvent *e, gpointer data) {
    (void)data;
    Pt p;
    if (!gdk_event_get_coords(e, &p.x, &p.y))
        return FALSE;
    Pt q = to_doc(p);
    guint button_id = 0;
    gdk_event_get_button(e, &button_id);
    if (e->type == GDK_BUTTON_PRESS) {
        if (a.drag || a.choosing)
            return TRUE;
        gtk_widget_grab_focus(w);
        a.button = button_id;
        a.start = a.last = p;
        g_array_set_size(a.path, 0);
        GdkDevice *source_device = gdk_event_get_source_device(e);
        GdkInputSource source = source_device ? gdk_device_get_source(source_device) : GDK_SOURCE_MOUSE;
        GdkModifierType modifiers = 0;
        gdk_event_get_state(e, &modifiers);
        if (button_id == 1 && (modifiers & GDK_CONTROL_MASK) && (modifiers & GDK_SHIFT_MASK) &&
            q.x >= 0 && q.y >= 0 && q.x < a.w && q.y < a.h) {
            if (iw_action(a.doc, 1630, (int)q.y * a.w + (int)q.x))
                update(TRUE);
            return TRUE;
        }
        guint flags = (a.space ? 1 : 0) | (button_id == 3 ? 2 : 0) | (button_id == 2 ? 4 : 0) |
                      ((a.tool >= RECT && a.tool <= WAND) ? 8 : 0) |
                      ((modifiers & GDK_SHIFT_MASK) ? 16 : 0) | ((modifiers & GDK_MOD1_MASK) ? 32 : 0);
        guint route = iw_nav_button(button_id == 3   ? device.right
                                    : button_id == 2 ? device.left
                                                     : 0,
                                    flags);
        float amount = 0;
        guint bound = button_id == 1 ? held_action
                                     : learned_event(button_kind(source), button_id, modifiers,
                                                     source == GDK_SOURCE_ERASER ? 8 : 0, 1, &amount);
        if (bound > 3) {
            perform_special(bound, amount, p);
            return TRUE;
        }
        if (bound)
            route = bound;
        else if (button_id > 3)
            return TRUE;
        if (route == 4)
            return TRUE;
        if (sketch_active() && route != 2) {
            if (button_id == 1 && q.x >= 0 && q.y >= 0 && q.x < a.w && q.y < a.h && sketch_step(0, q))
                a.drag = RIG_DRAG;
            return TRUE;
        }
        side_erase = route == 3;
        int tool = route == 2                                  ? HAND
                   : route == 1                                ? PICK
                   : source == GDK_SOURCE_ERASER || side_erase ? BRUSH
                                                               : a.tool;
        if (route >= 5 && route <= 7 && tool >= RECT && tool <= WAND) {
            restore_combine = I(40);
            iw_action(a.doc, 40, route - 4);
        }
        if (tool == HAND)
            a.drag = DRAG;
        else if (tool == ROTATE)
            a.drag = TURN;
        else if (q.x >= 0 && q.y >= 0 && q.x < a.w && q.y < a.h) {
            if (tool == BRUSH)
                packet(e, q, TRUE);
            else if (tool == SMART_CLEAN && !I(393))
                note(inapplicable());
            else if (iw_gesture(a.doc, tool, 0, q.x, q.y)) {
                a.drag = tool;
                if (tool >= 16 && tool <= 19)
                    invalidate_frame();
            }
        }
        if (!a.drag)
            end_modifier();
    } else if (e->type == GDK_MOTION_NOTIFY && a.drag) {
        if (a.drag == RIG_DRAG) {
            sketch_step(1, q);
        } else if (a.drag == DRAG) {
            a.dx += p.x - a.last.x;
            a.dy += p.y - a.last.y;
        } else if (a.drag == TURN) {
            a.angle += (p.x - a.last.x) * .01;
            view_status();
        } else if (a.drag == STROKE)
            packet(e, q, FALSE);
        else {
            // Motion packets can outnumber frames. Drop only the cached surface;
            // GTK coalesces draw requests on its frame clock.
            if (iw_gesture(a.doc, a.drag, 1, q.x, q.y) && a.drag >= 16 && a.drag <= 19)
                invalidate_frame();
            if ((a.drag == LASSO || a.drag == FILL || (a.drag >= 12 && a.drag <= 15) ||
                 (a.drag >= 25 && a.drag <= 28)) &&
                a.path->len < 65536)
                g_array_append_val(a.path, q);
        }
        a.last = p;
    } else if (e->type == GDK_BUTTON_RELEASE && a.drag && a.button == (int)button_id) {
        if (a.drag == RIG_DRAG) {
            sketch_step(2, q);
            a.drag = IDLE;
            a.button = 0;
            return TRUE;
        }
        if (a.drag == STROKE) {
            gw_action(a.doc, 0, 0);
            const char *device = a.using_eraser ? T("筆尾", "消しゴム", "Eraser", "笔尾", "지우개")
                                 : a.tablet ? T("數位筆", "ペン", "Pen", "数位笔", "펜")
                                            : T("滑鼠", "マウス", "Mouse", "鼠标", "마우스");
            char text[80];
            if (a.pressure_samples)
                g_snprintf(text, sizeof text, "%s   %.0f–%.0f%%", device, a.min_pressure * 100,
                           a.max_pressure * 100);
            else
                g_snprintf(text, sizeof text, "%s   —", device);
            gtk_label_set_text(GTK_LABEL(a.device_label), text);
        } else if (a.drag <= 30 && !iw_gesture(a.doc, a.drag, 2, q.x, q.y) && a.drag >= 8)
            note(inapplicable());
        int op = a.drag;
        if (op == PICK)
            clear_ink = FALSE;
        end_modifier();
        a.drag = IDLE;
        a.button = 0;
        update(op >= 8 && op <= 30);
    } else
        return FALSE;
    redraw();
    return TRUE;
}
static gboolean scroll_input(GtkWidget *w, GdkEventScroll *e, gpointer data) {
    (void)w;
    (void)data;
    if (a.drag)
        return TRUE;
    double x = 0, y = 0;
    if (!scroll_pair(e, &x, &y))
        return TRUE;
    GdkDevice *source = gdk_event_get_source_device((GdkEvent *)e);
    gboolean trackpad = source && gdk_device_get_source(source) == GDK_SOURCE_TOUCHPAD;
    gboolean vertical = fabs(y) >= fabs(x);
    guint flags = (fabs(x) > .001 && fabs(y) > .001 ? 1 : 0) | (trackpad ? 2 : 0);
    float amount = 0;
    guint action = learned_event(vertical ? 4 : 5, 0, e->state, flags, vertical ? y : x, &amount);
    if (action) {
        perform_special(action, amount, (Pt){e->x, e->y});
        return TRUE;
    }
    if (e->state & GDK_MOD1_MASK) {
        a.angle += CLAMP(fabs(y) > fabs(x) ? y : x, -5, 5) * .0872664626 *
                   (device.invertTurn ? -1 : 1) * device.rotation / 100.;
        view_status();
        redraw();
    } else if (!(e->state & GDK_CONTROL_MASK) &&
               (fabs(x) > 0.001 || trackpad || (e->state & GDK_SHIFT_MASK))) {
        double rate = 38. * device.pan / 100. * (device.invertPan ? -1 : 1);
        a.dx -= x * rate;
        a.dy -= y * rate;
        redraw();
    } else if (y)
        zoom_at((Pt){e->x, e->y},
                exp(CLAMP(y, -4, 4) * .15 * device.zoom / 100. * (device.invertZoom ? -1 : 1)));
    return TRUE;
}
