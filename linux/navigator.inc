// The navigator reads the same retained pixels as the main viewport.
static double nav_scale(GtkWidget *w) {
    return MIN((gtk_widget_get_allocated_width(w) - 14.) / a.w,
               (gtk_widget_get_allocated_height(w) - 14.) / a.h);
}
static gboolean navigator(GtkWidget *w, cairo_t *cr, gpointer unused) {
    (void)unused;
    if (!a.pixels)
        return FALSE;
    double ratio = nav_scale(w);
    if (ratio <= 0)
        return FALSE;
    cairo_translate(cr, (gtk_widget_get_allocated_width(w) - a.w * ratio) / 2.,
                    (gtk_widget_get_allocated_height(w) - a.h * ratio) / 2.);
    cairo_scale(cr, ratio, ratio);
    cairo_rectangle(cr, 0, 0, a.w, a.h);
    cairo_clip(cr);
    if (!source_pixels(cr))
        return TRUE;
    cairo_pattern_set_filter(cairo_get_source(cr), CAIRO_FILTER_FAST);
    cairo_paint(cr);
    Pt c = center(), corners[] = {{0, 0}, {2 * c.x, 0}, {2 * c.x, 2 * c.y}, {0, 2 * c.y}};
    for (int j = 0; j < 4; j++) {
        Pt p = to_doc(corners[j]);
        if (!j)
            cairo_move_to(cr, p.x, p.y);
        else
            cairo_line_to(cr, p.x, p.y);
    }
    cairo_close_path(cr);
    cairo_set_line_width(cr, 2 / ratio);
    cairo_set_source_rgb(cr, .88, .35, .35);
    cairo_stroke(cr);
    return TRUE;
}
static gboolean nav_move(GtkWidget *w, GdkEvent *ev, gpointer u) {
    (void)u;
    if (a.drag || !a.pixels)
        return FALSE;
    double x, y, ratio = nav_scale(w);
    GdkModifierType state = 0;
    gdk_event_get_state(ev, &state);
    if (ev->type != GDK_BUTTON_PRESS && !(ev->type == GDK_MOTION_NOTIFY && (state & GDK_BUTTON1_MASK)))
        return FALSE;
    if (!gdk_event_get_coords(ev, &x, &y) || ratio <= 0)
        return FALSE;
    x = (x - gtk_widget_get_allocated_width(w) * .5) / ratio * (a.mirror ? -1 : 1);
    y = (y - gtk_widget_get_allocated_height(w) * .5) / ratio;
    a.dx = -a.scale * (x * cos(a.angle) - y * sin(a.angle));
    a.dy = -a.scale * (y * cos(a.angle) + x * sin(a.angle));
    redraw();
    return TRUE;
}
static GdkRGBA swatch_color(int x, int y) {
    if (!y) {
        double v = x / 15.;
        return (GdkRGBA){v, v, v, 1};
    }
    double h = x * 6. / 16., v = y <= 2 ? 1. : (9 - y) / 7., s = y == 1 ? .43 : .86;
    double r = CLAMP(fabs(h - 3.) - 1., 0., 1.), g = CLAMP(2. - fabs(h - 2.), 0., 1.),
           b = CLAMP(2. - fabs(h - 4.), 0., 1.);
    return (GdkRGBA){v * (1 - s + s * r), v * (1 - s + s * g), v * (1 - s + s * b), 1};
}
static gboolean palette_draw(GtkWidget *w, cairo_t *cr, gpointer u) {
    (void)u;
    double width = gtk_widget_get_allocated_width(w) / 16.,
           height = gtk_widget_get_allocated_height(w) / 8.;
    for (int y = 0; y < 8; y++)
        for (int x = 0; x < 16; x++) {
            GdkRGBA color = swatch_color(x, y);
            gdk_cairo_set_source_rgba(cr, &color);
            cairo_rectangle(cr, floor(x * width), floor(y * height), ceil(width), ceil(height));
            cairo_fill(cr);
        }
    return TRUE;
}
static gboolean palette_pick(GtkWidget *w, GdkEventButton *e, gpointer u) {
    (void)u;
    if (a.drag)
        return FALSE;
    int x = CLAMP((int)(e->x * 16 / gtk_widget_get_allocated_width(w)), 0, 15);
    int y = CLAMP((int)(e->y * 8 / gtk_widget_get_allocated_height(w)), 0, 7);
    if (gw_wheel_set(a.doc, 0, rgb(swatch_color(x, y))))
        clear_ink = FALSE;
    refresh_colors();
    return TRUE;
}
static void nav_panel(GtkWidget *side) {
    caption(side, T("導航器", "ナビゲーター", "Navigator", "导航器", "내비게이터"));
    a.nav = put(side, gtk_drawing_area_new(), 1);
    gtk_widget_set_size_request(a.nav, 100, 78);
    gtk_widget_add_events(a.nav, GDK_BUTTON_PRESS_MASK | GDK_BUTTON1_MOTION_MASK);
    g_signal_connect(a.nav, "draw", G_CALLBACK(navigator), NULL);
    g_signal_connect(a.nav, "event", G_CALLBACK(nav_move), NULL);
    GtkWidget *tools = put(side, row(2), 0);
    button(tools, NULL, "−", ZOOM_OUT, 1);
    button(tools, NULL, "+", ZOOM_IN, 1);
    button(tools, NULL, "1:1", 3200, 1);
    button(tools, NULL, "0°", RESET_ANGLE, 1);
    button(tools, NULL, T("適合", "全体", "Fit", "适应", "맞춤"), FIT, 1);
    caption(side, T("色板", "カラーセット", "Palette", "色板", "컬러 세트"));
    GtkWidget *swatches = put(side, gtk_drawing_area_new(), 0);
    gtk_widget_set_margin_start(swatches, 10);
    gtk_widget_set_margin_end(swatches, 10);
    gtk_widget_set_size_request(swatches, 160, 95);
    gtk_widget_add_events(swatches, GDK_BUTTON_PRESS_MASK);
    g_signal_connect(swatches, "draw", G_CALLBACK(palette_draw), NULL);
    g_signal_connect(swatches, "button-press-event", G_CALLBACK(palette_pick), NULL);
}
// Reparent only after GTK has finished allocating every child. Doing it from
// size-allocate leaves a mapped layer list at its old, off-screen coordinates.
static guint layout_tick;
static gboolean arrange_sidebar(gpointer unused) {
    (void)unused;
    layout_tick = 0;
    gboolean wide = gtk_widget_get_allocated_width(a.body) >= 1110;
    if (wide == gtk_widget_get_visible(a.nav))
        return G_SOURCE_REMOVE;
    GtkWidget *left = gtk_widget_get_parent(a.nav);
    GList *children = gtk_container_get_children(GTK_CONTAINER(left));
    for (GList *i = children; i; i = i->next) {
        if (i->data == a.color_header)
            break;
        gtk_widget_set_visible(i->data, wide);
    }
    g_list_free(children);
    if (!wide) {
        if (gtk_widget_get_parent(a.layer_box) != left) {
            g_object_ref(a.layer_box);
            gtk_container_remove(GTK_CONTAINER(a.body), a.layer_box);
            put(left, a.layer_box, 1);
            g_object_unref(a.layer_box);
        }
    } else if (gtk_widget_get_parent(a.layer_box) == left) {
        g_object_ref(a.layer_box);
        gtk_container_remove(GTK_CONTAINER(left), a.layer_box);
        put(a.body, a.layer_box, 0);
        g_object_unref(a.layer_box);
    }
    gtk_widget_queue_resize(a.body);
    return G_SOURCE_REMOVE;
}
static void resized(GtkWidget *w, GtkAllocation *size, gpointer unused) {
    (void)w;
    (void)unused;
    if (!layout_tick && (size->width >= 1110) != gtk_widget_get_visible(a.nav))
        layout_tick = g_idle_add(arrange_sidebar, NULL);
    sync_scrollbars();
}
