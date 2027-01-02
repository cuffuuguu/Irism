// Independently navigated views. The live view borrows the display buffer only
// during an event; it never owns a document or an undo snapshot.
typedef struct {
    GtkWidget *window, *paper, *picker, *mirror;
    GdkPixbuf *reference;
    double zoom, dx, dy;
    Pt cursor;
    guint drag;
} StudyView;
static const char *second_name(void) {
    return T("第二檢視", "別ウィンドウで表示", "Second view", "第二视图", "두 번째 보기");
}
static double view_scale(StudyView *s, Pt *center) {
    double w = gtk_widget_get_allocated_width(s->paper), h = gtk_widget_get_allocated_height(s->paper);
    if (center)
        *center = (Pt){w * .5, h * .5};
    GdkPixbuf *p = s->reference ? s->reference : a.pixels;
    return p ? MIN(w / gdk_pixbuf_get_width(p), h / gdk_pixbuf_get_height(p)) * s->zoom : 0;
}
static gboolean view_draw(GtkWidget *w, cairo_t *cr, gpointer data) {
    (void)w;
    StudyView *s = data;
    Pt c;
    double z = view_scale(s, &c);
    cairo_set_source_rgb(cr, .105, .115, .125);
    cairo_paint(cr);
    if (z <= 0)
        return TRUE;
    GdkPixbuf *p = s->reference ? s->reference : a.pixels;
    int width = gdk_pixbuf_get_width(p), height = gdk_pixbuf_get_height(p);
    cairo_translate(cr, c.x + s->dx, c.y + s->dy);
    cairo_scale(cr, gtk_toggle_button_get_active(GTK_TOGGLE_BUTTON(s->mirror)) ? -z : z, z);
    cairo_translate(cr, -width * .5, -height * .5);
    cairo_rectangle(cr, 0, 0, width, height);
    cairo_clip(cr);
    if (s->reference)
        gdk_cairo_set_source_pixbuf(cr, p, 0, 0);
    else if (!source_pixels(cr))
        return TRUE;
    cairo_pattern_set_filter(cairo_get_source(cr),
                             z >= 3 ? CAIRO_FILTER_NEAREST : CAIRO_FILTER_BILINEAR);
    cairo_pattern_set_extend(cairo_get_source(cr), CAIRO_EXTEND_PAD);
    cairo_paint(cr);
    return TRUE;
}
static void view_zoom(StudyView *s, Pt p, double factor) {
    Pt c;
    view_scale(s, &c);
    double z = CLAMP(s->zoom * factor, .05, 128.), ratio = z / s->zoom;
    s->dx = (p.x - c.x) * (1 - ratio) + s->dx * ratio;
    s->dy = (p.y - c.y) * (1 - ratio) + s->dy * ratio;
    s->zoom = z;
    gtk_widget_queue_draw(s->paper);
}
static gboolean view_pick(StudyView *s, Pt p) {
    if (a.drag || a.choosing || !a.doc)
        return FALSE;
    Pt c;
    double z = view_scale(s, &c);
    if (z <= 0)
        return FALSE;
    GdkPixbuf *pix = s->reference ? s->reference : a.pixels;
    int w = gdk_pixbuf_get_width(pix), h = gdk_pixbuf_get_height(pix);
    int x = floor((p.x - c.x - s->dx) / z *
                      (gtk_toggle_button_get_active(GTK_TOGGLE_BUTTON(s->mirror)) ? -1 : 1) +
                  w * .5);
    int y = floor((p.y - c.y - s->dy) / z + h * .5);
    if (x < 0 || x >= w || y < 0 || y >= h)
        return FALSE;
    if (!s->reference && !a.frame) {
        cairo_surface_t *tiny = cairo_image_surface_create(CAIRO_FORMAT_RGB24, 1, 1);
        cairo_t *cr = cairo_create(tiny);
        gboolean ok = source_pixels(cr);
        cairo_destroy(cr);
        cairo_surface_destroy(tiny);
        if (!ok)
            return FALSE;
    }
    const guint8 *sample =
        gdk_pixbuf_read_pixels(pix) + (size_t)y * gdk_pixbuf_get_rowstride(pix) + x * 4;
    if (!sample[3] || !gw_wheel_set(a.doc, 0, ((guint)sample[0] << 16) | (sample[1] << 8) | sample[2]))
        return FALSE;
    clear_ink = FALSE;
    refresh_colors();
    return TRUE;
}
static gboolean view_event(GtkWidget *w, GdkEvent *e, gpointer data) {
    (void)w;
    StudyView *s = data;
    Pt p;
    if (!gdk_event_get_coords(e, &p.x, &p.y))
        return FALSE;
    if (e->type == GDK_SCROLL) {
        double x = 0, y = 0;
        if (scroll_pair(&e->scroll, &x, &y))
            view_zoom(s, p, exp(-CLAMP(y, -4., 4.) * .18));
        return TRUE;
    }
    if (e->type == GDK_BUTTON_PRESS) {
        if (e->button.button == 3 ||
            (e->button.button == 1 && gtk_toggle_button_get_active(GTK_TOGGLE_BUTTON(s->picker)))) {
            view_pick(s, p);
            return TRUE;
        }
        if (e->button.button == 1 || e->button.button == 2) {
            s->drag = e->button.button;
            s->cursor = p;
            return TRUE;
        }
    }
    if (e->type == GDK_MOTION_NOTIFY && s->drag) {
        if (!(e->motion.state & (GDK_BUTTON1_MASK | GDK_BUTTON2_MASK))) {
            s->drag = 0;
            return FALSE;
        }
        s->dx += p.x - s->cursor.x;
        s->dy += p.y - s->cursor.y;
        s->cursor = p;
        gtk_widget_queue_draw(s->paper);
        return TRUE;
    }
    if (e->type == GDK_BUTTON_RELEASE && s->drag == e->button.button) {
        s->drag = 0;
        return TRUE;
    }
    return FALSE;
}
static void view_action(GtkWidget *w, gpointer data) {
    StudyView *s = data;
    int op = GPOINTER_TO_INT(g_object_get_data(G_OBJECT(w), "view-action"));
    if (op == 0) {
        s->zoom = 1;
        s->dx = s->dy = 0;
    } else if (op != 2) {
        Pt c;
        view_scale(s, &c);
        view_zoom(s, c, op == 1 ? 1.25 : .8);
    }
    gtk_widget_queue_draw(s->paper);
}
static void view_free(GtkWidget *w, gpointer data) {
    (void)w;
    StudyView *s = data;
    if (s->paper == secondary_canvas)
        secondary_canvas = NULL;
    g_clear_object(&s->reference);
    g_free(s);
}
static StudyView *open_view(GdkPixbuf *image, const char *title) {
    if (!image && secondary_canvas) {
        GtkWidget *win = gtk_widget_get_toplevel(secondary_canvas);
        gtk_window_present(GTK_WINDOW(win));
        return g_object_get_data(G_OBJECT(win), "study");
    }
    StudyView *s = g_new0(StudyView, 1);
    s->reference = image ? g_object_ref(image) : NULL;
    s->zoom = 1;
    GtkWidget *win = s->window = gtk_window_new(GTK_WINDOW_TOPLEVEL);
    gtk_window_set_destroy_with_parent(GTK_WINDOW(win), TRUE);
    gtk_window_set_transient_for(GTK_WINDOW(win), GTK_WINDOW(a.win));
    gtk_window_set_title(GTK_WINDOW(win), title);
    gtk_window_set_default_size(GTK_WINDOW(win), 480, 430);
    GtkWidget *root = col(3);
    gtk_container_add(GTK_CONTAINER(win), root);
    GtkWidget *bar = put(root, row(4), 0);
    const char *labels[] = {L("符合視窗"), "+", "−", L("左右翻轉")};
    for (int i = 0; i < 4; i++) {
        GtkWidget *b = put(bar,
                           i == 3 ? gtk_toggle_button_new_with_label(labels[i])
                                  : gtk_button_new_with_label(labels[i]),
                           0);
        if (i == 3)
            s->mirror = b;
        g_object_set_data(G_OBJECT(b), "view-action", GINT_TO_POINTER(((int[]){0, 1, -1, 2})[i]));
        g_signal_connect(b, "clicked", G_CALLBACK(view_action), s);
    }
    s->picker = put(bar, gtk_toggle_button_new_with_label(L("取色")), 0);
    s->paper = put(root, gtk_drawing_area_new(), 1);
    gtk_widget_set_size_request(s->paper, 180, 120);
    gtk_widget_add_events(s->paper, GDK_SCROLL_MASK | GDK_SMOOTH_SCROLL_MASK | GDK_BUTTON_PRESS_MASK |
                                        GDK_BUTTON_RELEASE_MASK | GDK_BUTTON_MOTION_MASK);
    g_signal_connect(s->paper, "event", G_CALLBACK(view_event), s);
    g_signal_connect(s->paper, "draw", G_CALLBACK(view_draw), s);
    g_signal_connect(win, "destroy", G_CALLBACK(view_free), s);
    g_object_set_data(G_OBJECT(win), "study", s);
    if (!image)
        secondary_canvas = s->paper;
    gtk_widget_show_all(win);
    return s;
}
static void free_reference(guchar *pixels, gpointer user) {
    (void)user;
    g_free(pixels);
}
static StudyView *reference_file(const char *file) {
    guint8 *pixels = g_try_malloc0_n(1440 * 1440, 4);
    guint size = pixels ? iw_reference_decode(file, pixels, 1440 * 1440 * 4) : 0;
    if (!size) {
        g_free(pixels);
        note(T("無法讀取參考圖", "参考画像を読み込めません", "Cannot load reference image",
               "无法读取参考图", "참고 이미지를 불러올 수 없습니다"));
        return NULL;
    }
    int w = size >> 16, h = size & 65535;
    GdkPixbuf *image = gdk_pixbuf_new_from_data(pixels, GDK_COLORSPACE_RGB, TRUE, 8, w, h, w * 4,
                                                free_reference, NULL);
    char *name = g_path_get_basename(file);
    StudyView *s = open_view(image, name);
    g_free(name);
    g_object_unref(image);
    return s;
}
static void reference_image(void) {
    char *path = choose(FALSE, NULL, "*.png *.jpg *.jpeg *.webp *.tif *.tiff");
    if (path)
        reference_file(path);
    g_free(path);
}
