// The review view owns this image until the dialog closes. Only twenty
// edited points go back to the active drawing.
typedef struct {
    PoseJob *job;
    GtkWidget *view, *window, *note, *joints;
    GdkPixbuf *image;
    int active;
    gboolean pan, changed;
    float points[40];
} PhotoReview;
static StudyRect photo_bounds(PhotoReview *p) {
    int w = gtk_widget_get_allocated_width(p->view), h = gtk_widget_get_allocated_height(p->view);
    double scale = MIN(w / (double)p->job->w, h / (double)p->job->h);
    return (StudyRect){(w - p->job->w * scale) / 2, (h - p->job->h * scale) / 2, p->job->w * scale,
                       p->job->h * scale};
}
static Pt photo_joint(PhotoReview *p, StudyRect r, int j) {
    return (Pt){r.x + p->points[j * 2] * r.w, r.y + p->points[j * 2 + 1] * r.h};
}
static gboolean photo_draw(GtkWidget *widget, cairo_t *cr, gpointer data) {
    (void)widget;
    PhotoReview *p = data;
    StudyRect r = photo_bounds(p);
    cairo_set_source_rgb(cr, .12, .12, .13);
    cairo_paint(cr);
    render_inside(cr, p->image, r.x, r.y, r.w, r.h);
    static const int parent[] = {0, 1, 2, 1, 4, 5, 6, 1, 8, 9, 10, 0, 12, 13, 14, 0, 16, 17, 18};
    for (int pass = 0; pass < 2; pass++) {
        if (pass)
            cairo_set_source_rgb(cr, .49, .97, .88);
        else
            cairo_set_source_rgba(cr, .03, .09, .09, .8);
        cairo_set_line_width(cr, pass ? 2 : 5);
        for (int i = 1; i < 20; i++) {
            Pt pt = photo_joint(p, r, i), start = photo_joint(p, r, parent[i - 1]);
            cairo_move_to(cr, start.x, start.y);
            cairo_line_to(cr, pt.x, pt.y);
        }
        cairo_stroke(cr);
    }
    for (int i = 0; i < 20; i++) {
        Pt pt = photo_joint(p, r, i);
        cairo_arc(cr, pt.x, pt.y, i == p->active ? 7 : 5.5, 0, 2 * PI);
        if (i == p->active)
            cairo_set_source_rgb(cr, 1, .72, .25);
        else
            cairo_set_source_rgb(cr, .55, .94, .99);
        cairo_fill_preserve(cr);
        cairo_set_source_rgb(cr, .09, .12, .14);
        cairo_set_line_width(cr, 1.6);
        cairo_stroke(cr);
    }
    return TRUE;
}
static void photo_select(GtkComboBox *combo, gpointer data) {
    PhotoReview *p = data;
    p->active = gtk_combo_box_get_active(combo);
    gtk_widget_queue_draw(p->view);
}
static gboolean photo_pointer(GtkWidget *widget, GdkEvent *event, gpointer data) {
    (void)widget;
    PhotoReview *p = data;
    double x, y;
    if (!gdk_event_get_coords(event, &x, &y))
        return FALSE;
    StudyRect r = photo_bounds(p);
    if (event->type == GDK_BUTTON_PRESS && event->button.button == 1) {
        double nearest = 24;
        int picked = -1;
        for (int j = 0; j < 20; j++) {
            Pt at = photo_joint(p, r, j);
            double distance = hypot(x - at.x, y - at.y);
            if (distance < nearest) {
                picked = j;
                nearest = distance;
            }
        }
        if (picked < 0 && event->button.state & GDK_SHIFT_MASK)
            picked = p->active;
        if (picked < 0)
            return FALSE;
        p->pan = TRUE;
        gtk_combo_box_set_active(GTK_COMBO_BOX(p->joints), picked);
    } else if (event->type == GDK_BUTTON_RELEASE && event->button.button == 1 && p->pan)
        p->pan = FALSE;
    else if (event->type != GDK_MOTION_NOTIFY || !p->pan)
        return FALSE;
    if (p->active < 0 || p->active >= 20)
        return FALSE;
    p->points[p->active * 2] = CLAMP((x - r.x) / r.w, 0., 1.);
    p->points[p->active * 2 + 1] = CLAMP((y - r.y) / r.h, 0., 1.);
    p->changed = TRUE;
    gtk_dialog_set_response_sensitive(GTK_DIALOG(p->window), GTK_RESPONSE_OK, TRUE);
    gtk_widget_queue_draw(p->view);
    return TRUE;
}
static void reset_photo(GtkWidget *w, gpointer data) {
    (void)w;
    PhotoReview *p = data;
    PoseJob *s = p->job;
    static const float upright[] = {.50, .52, .50, .30, .50, .20, .50, .11, .35, .23,
                                    .30, .38, .27, .50, .26, .55, .65, .23, .70, .38,
                                    .73, .50, .74, .55, .42, .52, .40, .72, .38, .91,
                                    .33, .95, .58, .52, .60, .72, .62, .91, .67, .95};
    memcpy(p->points, s->detection ? s->joints : upright, sizeof p->points);
    p->changed = p->pan = FALSE;
    gtk_dialog_set_response_sensitive(GTK_DIALOG(p->window), GTK_RESPONSE_OK, s->detection);
    gtk_widget_queue_draw(p->view);
}
static gboolean review_photo(PhotoReview *p) {
    PoseJob *s = p->job;
    if (!s->w || !s->h)
        return FALSE;
    p->image = gdk_pixbuf_new_from_data(s->pixels, GDK_COLORSPACE_RGB, TRUE, 8, s->w, s->h, 4 * s->w,
                                        NULL, NULL);
    if (!p->image)
        return FALSE;
    p->window = apply_dialog(L("以照片設定姿勢"));
    gtk_window_set_default_size(GTK_WINDOW(p->window), 740, 660);
    GtkWidget *box = gtk_dialog_get_content_area(GTK_DIALOG(p->window));
    GtkWidget *bar = put(box, row(8), 0);
    put(bar, label(s->detection ? L("關節") : L("手動標記 · 拖曳關節對齊照片")), 1);
    p->joints = drop_options(bar, 730, 0);
    GtkWidget *reset =
        put(bar, gtk_button_new_with_label(T("重設", "リセット", "Reset", "重置", "초기화")), 0);
    g_signal_connect(reset, "clicked", G_CALLBACK(reset_photo), p);
    g_signal_connect(p->joints, "changed", G_CALLBACK(photo_select), p);
    p->view = put(box, gtk_drawing_area_new(), 1);
    gtk_widget_set_size_request(p->view, 256, 264);
    gtk_widget_add_events(p->view,
                          GDK_BUTTON_PRESS_MASK | GDK_BUTTON_RELEASE_MASK | GDK_POINTER_MOTION_MASK);
    g_signal_connect(p->view, "draw", G_CALLBACK(photo_draw), p);
    g_signal_connect(p->view, "event", G_CALLBACK(photo_pointer), p);
    p->note = put(box, label(""), 0);
    reset_photo(NULL, p);
    gtk_widget_show_all(p->window);
    while (gtk_dialog_run(GTK_DIALOG(p->window)) == GTK_RESPONSE_OK) {
        if ((s->detection || p->changed) && iw_photo_set(a.doc, p->points, 40, s->w, s->h)) {
            finish_tool_change();
            sketch_inserted(TRUE);
            break;
        }
        gtk_label_set_text(GTK_LABEL(p->note), inapplicable());
    }
    gtk_widget_destroy(p->window);
    g_object_unref(p->image);
    return TRUE;
}
static void photo_pose(void) {
    char *path = choose(FALSE, NULL, "*.png *.jpeg *.jpg *.webp *.tiff *.tif");
    if (!path)
        return;
    PoseJob *job = g_new0(PoseJob, 1);
    job->path = path;
    void *session = a.doc;
    if (!run_prediction(job))
        return;
    PhotoReview p = {.job = job};
    if (session == a.doc && !review_photo(&p))
        note(L("無法讀取照片"));
    free_pose(job);
}
