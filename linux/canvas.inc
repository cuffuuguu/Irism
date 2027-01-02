// Linux desktop host. All document edits go through the same Rust session as the other ports.
#include "workspace.h"
#include "labels.h"
#include <gtk/gtk.h>
#include <math.h>
#include <string.h>
#include <stdio.h>
#include <stdlib.h>
#include <glib/gstdio.h>

enum {
    BRUSH = 0,
    RECT = 1,
    ELLIPSE,
    LASSO,
    WAND,
    FILL,
    MOVE,
    PICK,
    SMART_CLEAN = 25,
    HAND = 31,
    ROTATE
};
enum { IDLE = 0, STROKE = 100, DRAG, TURN, RIG_DRAG };
enum {
    NEW = 2000,
    OPEN,
    SAVE,
    SAVE_AS,
    PNG,
    PSD,
    CLIP,
    IMPORT_BRUSH,
    FIT,
    ZOOM_IN,
    ZOOM_OUT,
    RESET_ANGLE,
    LIGHT,
    AMBIENT,
    NEW_TIP,
    PLACE,
    PSB,
    ALPHA_PNG,
    JPEG,
    WEBP,
    TIFF,
    VERSION_COPY,
    HISTORY,
    CLOSE_TAB,
    REOPEN_SAVED,
    NEW_WINDOW,
    PANEL_GEOMETRY,
    PANEL_COLOR,
    PANEL_FILL,
    PANEL_RULER,
    PANEL_BRUSH,
    OPEN_CURVE,
    EDIT_CURVE,
    FIND_COMMAND,
    BRUSH_FAVOURITES,
    FAVOURITE_SAVE,
    FAVOURITE_EXPORT,
    SHOW_DOCK,
    SHOW_NAV,
    SHOW_SECOND,
    CONFIGURE_INPUT,
    NEW_TEXT,
    EDIT_TEXT,
    COMPOSE,
    COMPARE,
    ACTOR,
    CMYK_JPEG,
    CMYK_TIFF,
    NEW_MESH,
    INLINE_RIG,
    EDIT_RIG,
    VALUE_STUDIES,
    REFERENCE_IMAGE,
    RESET_FIRST = 2060,
    DESK_LAYOUT = 2065,
    QUICK_ACCESS,
    GLAZE_LAYER,
    TONE_INTERMEDIATE,
    TONE_SIMILAR,
    MIX_PAD,
    LAYER_COMPS,
    MACROS,
    RUNTIME_PREFS,
    GEOMETRY_BASE = 2080
};
typedef struct {
    double x, y;
} Pt;
typedef struct {
    void *doc;
    GtkWidget *body, *color_header, *nav, *layer_box, *search, *win, *paper, *wheel, *brushes, *layers,
        *size, *opacity, *layer_alpha, *color, *status, *zoom, *chips[9], *lamps[2];
    GtkWidget *context, *tools[33], *props, *selection, *combine, *sample, *undo, *redo, *flow, *steady,
        *blend, *flags[4];
    GtkWidget *pressure_mode;
    GtkWidget *tolerance, *hex, *mode, *channel_label[3], *channels[3];
    void *samples;
    GtkWidget *hbar, *vbar, *overlay;
    gboolean scrolling;
    cairo_surface_t *frame;
    GtkWidget *device_label;
    double min_pressure, max_pressure;
    int pressure_samples;
    gboolean using_eraser;
    GdkPixbuf *pixels;
    cairo_surface_t *mask;
    char *filename;
    int w, h, tip, tool, drag, button, curve;
    double scale, angle, dx, dy;
    Pt start, last;
    GArray *path;
    gboolean frozen, dirty, space, mirror, full, choosing, tablet;
    size_t revision;
    char *notice;
} Desk;
static Desk a;
static GtkWidget *secondary_canvas;
static gboolean exporting;
static void artist_command(int);
static void artist_recall(void);
static void artist_persist(void);
static void layout_refresh(void);
static void layout_open(void);
static gboolean layout_has(int);
static void layout_init(void);

static char *profile;
static int lang;
static const char *L(const char *key) {
    for (int n = 0; desk_messages[n][0]; n++)
        if (!strcmp(key, desk_messages[n][0]))
            return desk_messages[n][lang];
    return key;
}
static void refresh_shelf(void);
static gboolean persist_shelf(void);
static gboolean tip_valid(int);
static guint shelf_version;
static void host_command(int);
#define T(z, j, e, s, k) ((const char *[]){z, j, e, s, k})[lang]
#define W(i) ((int)gw_info(a.doc, i))
#define I(i) ((int)iw_info(a.doc, i))
#define PI G_PI
static void update(gboolean);
static void update_tab(void);
static void extended_panel(void);
static gboolean adjust_display(void);
static void refresh_brushes(void);
static void select_tip(int id);
static void sketch_refresh(void);
static void clean_refresh(void);
static void clean_resize(int direction);
static void sketch_changed_document(void);
static void sketch_select_layer(void);
static gboolean sketch_command(int op);
static gboolean sketch_active(void);
static gboolean sketch_finish(gboolean apply);
static gboolean sketch_step(int phase, Pt point);
static gboolean sketch_paint(cairo_t *);
static void sketch_inserted(gboolean reference);
static void sketch_mode(void);
static void command(int id);
static void open_panel_command(int op);
static void set_tool(int tool);
static void cancel_input(void);
static void render_mask(void);
static void sync_scrollbars(void);
static void redraw(void) {
    sync_scrollbars();
    gtk_widget_queue_draw(a.paper);
    if (secondary_canvas)
        gtk_widget_queue_draw(secondary_canvas);
    if (a.nav)
        gtk_widget_queue_draw(a.nav);
}
static void note(const char *msg) {
    g_free(a.notice);
    a.notice = g_strdup(msg);
    gtk_label_set_text(GTK_LABEL(a.status), msg);
}
static GtkWidget *box(GtkOrientation dir, int gap) { return gtk_box_new(dir, gap); }
static GtkWidget *row(int n) { return box(GTK_ORIENTATION_HORIZONTAL, n); }
static GtkWidget *col(int n) { return box(GTK_ORIENTATION_VERTICAL, n); }
static GtkWidget *put(GtkWidget *p, GtkWidget *child, int stretch) {
    gtk_box_pack_start(GTK_BOX(p), child, stretch, TRUE, 0);
    return child;
}
static GtkWidget *label(const char *text) {
    GtkWidget *w = gtk_label_new(text);
    gtk_label_set_xalign(GTK_LABEL(w), 0);
    return w;
}
static GtkWidget *caption(GtkWidget *p, const char *text) {
    GtkWidget *w = put(p, label(text), 0);
    gtk_widget_set_name(w, "heading");
    return w;
}
static GtkWidget *scroll(GtkWidget *p, GtkWidget *child, int min) {
    GtkWidget *s = put(p, gtk_scrolled_window_new(NULL, NULL), 1);
    gtk_scrolled_window_set_policy(GTK_SCROLLED_WINDOW(s), GTK_POLICY_NEVER, GTK_POLICY_AUTOMATIC);
    gtk_scrolled_window_set_min_content_height(GTK_SCROLLED_WINDOW(s), min);
    gtk_container_add(GTK_CONTAINER(s), child);
    return s;
}
static gboolean symbol(GtkWidget *widget, cairo_t *cr, gpointer data) {
    int side = MIN(gtk_widget_get_allocated_width(widget), gtk_widget_get_allocated_height(widget));
    cairo_scale(cr, side / 24., side / 24.);
    cairo_set_line_width(cr, 1.8);
    cairo_set_line_join(cr, CAIRO_LINE_JOIN_ROUND);
    cairo_set_line_cap(cr, CAIRO_LINE_CAP_ROUND);
    cairo_set_source_rgb(cr, .82, .85, .87);
    const char *p = paths[GPOINTER_TO_INT(data)];
    gboolean start = TRUE;
    while (*p) {
        if (*p == '|') {
            start = TRUE;
            p++;
            continue;
        }
        if (*p == ' ') {
            p++;
            continue;
        }
        char *end = NULL;
        int x = strtol(p, &end, 10);
        if (end == p || *end != ',')
            break;
        p = end + 1;
        int y = strtol(p, &end, 10);
        if (end == p)
            break;
        if (start)
            cairo_move_to(cr, x, y);
        else
            cairo_line_to(cr, x, y);
        p = end;
        start = FALSE;
    }
    cairo_stroke(cr);
    return TRUE;
}
static GtkWidget *mark(int id, int size) {
    GtkWidget *w = gtk_drawing_area_new();
    gtk_widget_set_size_request(w, size, size);
    g_signal_connect(w, "draw", G_CALLBACK(symbol), GINT_TO_POINTER(id));
    return w;
}
static void click(GtkWidget *w, gpointer data) {
    (void)w;
    command(GPOINTER_TO_INT(data));
}
static GtkWidget *button(GtkWidget *p, const char *icon, const char *name, int id, int stretch) {
    GtkWidget *w = put(p,
                       icon ? gtk_button_new_from_icon_name(icon, GTK_ICON_SIZE_SMALL_TOOLBAR)
                            : gtk_button_new_with_label(name),
                       stretch);
    int tag = id == NEW    ? 20
              : id == OPEN ? 21
              : id == SAVE ? 22
              : id == 2    ? 23
              : id == 3    ? 24
              : id == 232  ? 26
              : id == 230  ? 27
              : id == 233  ? 28
                           : -1;
    if (tag >= 0)
        gtk_button_set_image(GTK_BUTTON(w), mark(tag, 20));
    gtk_widget_set_tooltip_text(w, name);
    atk_object_set_name(gtk_widget_get_accessible(w), name);
    gtk_widget_set_can_focus(w, FALSE);
    g_signal_connect(w, "clicked", G_CALLBACK(click), GINT_TO_POINTER(id));
    return w;
}
static void clear(GtkWidget *p) {
    GList *list = gtk_container_get_children(GTK_CONTAINER(p));
    for (GList *node = list; node; node = node->next)
        gtk_widget_destroy(node->data);
    g_list_free(list);
}
static inline double range(GtkWidget *w) { return gtk_range_get_value(GTK_RANGE(w)); }
static int rgb(GdkRGBA c) {
    return (lround(c.red * 255) << 16) | (lround(c.green * 255) << 8) | lround(c.blue * 255);
}
static GdkRGBA unpack(int v) {
    return (GdkRGBA){(v >> 16 & 255) / 255., (v >> 8 & 255) / 255., (v & 255) / 255., 1};
}
static Pt center(void) {
    return (Pt){gtk_widget_get_allocated_width(a.paper) * .5,
                gtk_widget_get_allocated_height(a.paper) * .5};
}
static Pt to_doc(Pt p) {
    Pt c = center();
    double x = (p.x - c.x - a.dx) / a.scale, y = (p.y - c.y - a.dy) / a.scale;
    return (Pt){a.w * .5 + (a.mirror ? -1 : 1) * (x * cos(a.angle) + y * sin(a.angle)),
                a.h * .5 + y * cos(a.angle) - x * sin(a.angle)};
}
static void view_status(void) {
    char s[120];
    g_snprintf(s, sizeof s, "%d × %d px     %.1f%%     %.1f°", a.w, a.h, a.scale * 100,
               remainder(a.angle * 180 / PI, 360));
    gtk_label_set_text(GTK_LABEL(a.zoom), s);
    redraw();
}
static void fit(void) {
    Pt c = center();
    a.dx = a.dy = a.angle = 0;
    a.scale = CLAMP(MIN((c.x * 2 - 58) / a.w, (c.y * 2 - 58) / a.h), .01, 8.);
    view_status();
}
static void zoom_at(Pt p, double factor) {
    Pt c = center();
    double n = CLAMP(a.scale * factor, .01, 64.), r = n / a.scale;
    a.dx = (p.x - c.x) * (1 - r) + r * a.dx;
    a.dy = (p.y - c.y) * (1 - r) + r * a.dy;
    a.scale = n;
    view_status();
}
static void render_mask(void) {
    if (a.mask)
        cairo_surface_destroy(a.mask);
    a.mask = NULL;
    if (!I(16))
        return;
    size_t len = (size_t)a.w * a.h;
    guint8 *alpha = g_try_malloc(len);
    if (!alpha)
        return;
    if (iw_selection(a.doc, alpha, len)) {
        a.mask = cairo_image_surface_create(CAIRO_FORMAT_A8, a.w, a.h);
        if (cairo_surface_status(a.mask) == CAIRO_STATUS_SUCCESS) {
            guint8 *data = cairo_image_surface_get_data(a.mask);
            int stride = cairo_image_surface_get_stride(a.mask);
            for (int y = 0; y < a.h; y++)
                for (int x = 0; x < a.w; x++) {
                    size_t n = (size_t)y * a.w + x;
                    if (alpha[n] && (!x || !y || x == a.w - 1 || y == a.h - 1 || !alpha[n - 1] ||
                                     !alpha[n + 1] || !alpha[n - a.w] || !alpha[n + a.w]))
                        data[(size_t)y * stride + x] = 255;
                }
            cairo_surface_mark_dirty(a.mask);
        }
    }
    g_free(alpha);
}
// Cache GTK's RGBA -> native Cairo conversion across view-only operations.
// Navigator and canvas can be painted in either order during a frame.
static void invalidate_frame(void) { g_clear_pointer(&a.frame, cairo_surface_destroy); }
static gboolean source_pixels(cairo_t *cr) {
    if (!a.pixels)
        return FALSE;
    if (!a.frame) {
        int stride = gdk_pixbuf_get_rowstride(a.pixels);
        if (!iw_render(a.doc, gdk_pixbuf_get_pixels(a.pixels), (size_t)stride * a.h, stride, a.full))
            return FALSE;
        a.full = FALSE;
        gdk_cairo_set_source_pixbuf(cr, a.pixels, 0, 0);
        cairo_surface_t *s = NULL;
        if (cairo_pattern_get_surface(cairo_get_source(cr), &s) == CAIRO_STATUS_SUCCESS && s)
            a.frame = cairo_surface_reference(s);
    } else
        cairo_set_source_surface(cr, a.frame, 0, 0);
    return TRUE;
}
static void scrollbar_move(GtkAdjustment *bar, gpointer data) {
    if (a.scrolling || a.drag)
        return;
    double *offset = GPOINTER_TO_INT(data) ? &a.dy : &a.dx;
    *offset = -gtk_adjustment_get_value(bar) - gtk_adjustment_get_page_size(bar) / 2;
    redraw();
}
static void sync_scrollbars(void) {
    if (!a.doc || !a.vbar || !a.hbar || a.scrolling)
        return;
    Pt c = center();
    double cs = fabs(cos(a.angle)), sn = fabs(sin(a.angle));
    a.scrolling = TRUE;
    for (int axis = 0; axis < 2; axis++) {
        double half = axis ? c.y : c.x;
        double span = a.scale * (axis ? sn * a.w + cs * a.h : cs * a.w + sn * a.h);
        double off = axis ? a.dy : a.dx;
        double edge = MAX(span * .5 + 2 * half, fabs(off) + half);
        GtkAdjustment *bar = gtk_range_get_adjustment(GTK_RANGE(axis ? a.vbar : a.hbar));
        gtk_adjustment_configure(bar, -off - half, -edge, edge, 16, half * 1.7, half * 2);
    }
    a.scrolling = FALSE;
}
static void canvas_grid(GtkWidget *body) {
    GtkWidget *grid = put(body, gtk_grid_new(), 1);
    a.paper = gtk_drawing_area_new();
    gtk_widget_set_hexpand(a.paper, TRUE);
    gtk_widget_set_vexpand(a.paper, TRUE);
    a.overlay = gtk_overlay_new();
    gtk_container_add(GTK_CONTAINER(a.overlay), a.paper);
    gtk_grid_attach(GTK_GRID(grid), a.overlay, 0, 0, 1, 1);
    a.hbar = gtk_scrollbar_new(GTK_ORIENTATION_HORIZONTAL, NULL);
    a.vbar = gtk_scrollbar_new(GTK_ORIENTATION_VERTICAL, NULL);
    gtk_grid_attach(GTK_GRID(grid), a.hbar, 0, 1, 1, 1);
    gtk_grid_attach(GTK_GRID(grid), a.vbar, 1, 0, 1, 1);
    for (int i = 0; i < 2; i++)
        g_signal_connect(gtk_range_get_adjustment(GTK_RANGE(i ? a.vbar : a.hbar)), "value-changed",
                         G_CALLBACK(scrollbar_move), GINT_TO_POINTER(i));
}

static gboolean paint(GtkWidget *w, cairo_t *cr, gpointer unused) {
    (void)w;
    (void)unused;
    GdkRGBA bg = unpack(RGB_DESK);
    gdk_cairo_set_source_rgba(cr, &bg);
    cairo_paint(cr);
    Pt c = center();
    cairo_translate(cr, c.x + a.dx, c.y + a.dy);
    cairo_rotate(cr, a.angle);
    cairo_scale(cr, a.mirror ? -a.scale : a.scale, a.scale);
    cairo_translate(cr, -a.w * .5, -a.h * .5);
    cairo_rectangle(cr, 0, 0, a.w, a.h);
    cairo_clip(cr);
    if (sketch_active() && sketch_paint(cr))
        return TRUE;
    if (!source_pixels(cr))
        return TRUE;
    cairo_pattern_set_filter(cairo_get_source(cr),
                             a.scale >= 3 ? CAIRO_FILTER_NEAREST : CAIRO_FILTER_BILINEAR);
    cairo_pattern_set_extend(cairo_get_source(cr), CAIRO_EXTEND_PAD);
    cairo_paint(cr);
    if (a.mask) {
        cairo_set_operator(cr, CAIRO_OPERATOR_DIFFERENCE);
        cairo_set_source_rgb(cr, 1, 1, 1);
        cairo_mask_surface(cr, a.mask, 0, 0);
        cairo_set_operator(cr, CAIRO_OPERATOR_OVER);
    }
    if (a.drag == RECT || a.drag == ELLIPSE || a.drag == LASSO || (a.drag >= 8 && a.drag <= 30) ||
        (a.drag == FILL && I(1200) > 0)) {
        Pt p = to_doc(a.start), q = to_doc(a.last);
        double dx = q.x - p.x, dy = q.y - p.y;
        if (a.drag >= 16 && a.drag <= 19)
            cairo_arc(cr, q.x, q.y, MAX(1, I(335)) / 2., 0, 2 * PI);
        else if (a.drag == RECT || a.drag == 9 || a.drag == 20 || a.drag == 22)
            cairo_rectangle(cr, p.x, p.y, dx, dy);
        else if ((a.drag == ELLIPSE || a.drag == 10) && dx && dy) {
            cairo_save(cr);
            cairo_translate(cr, p.x + dx * .5, p.y + dy * .5);
            cairo_scale(cr, dx * .5, dy * .5);
            cairo_arc(cr, 0, 0, 1, 0, 2 * PI);
            cairo_restore(cr);
        } else if (a.drag == LASSO || a.path->len) {
            cairo_move_to(cr, p.x, p.y);
            for (guint j = 0; j < a.path->len; j++) {
                Pt r = g_array_index(a.path, Pt, j);
                cairo_line_to(cr, r.x, r.y);
            }
            if (a.drag == LASSO || a.drag == FILL)
                cairo_close_path(cr);
        } else {
            cairo_move_to(cr, p.x, p.y);
            cairo_line_to(cr, q.x, q.y);
        }
        if (a.drag == SMART_CLEAN) {
            // Preview the exact footprint; never modify the artwork until pen-up.
            double diameter = MAX(1, I(379));
            cairo_set_line_cap(cr, CAIRO_LINE_CAP_ROUND);
            cairo_set_line_join(cr, CAIRO_LINE_JOIN_ROUND);
            cairo_set_line_width(cr, diameter);
            cairo_set_source_rgba(cr, .04, .65, .77, .28);
            cairo_stroke(cr);
            cairo_arc(cr, q.x, q.y, diameter / 2., 0, 2 * PI);
            cairo_set_line_width(cr, 2.2 / a.scale);
            cairo_set_source_rgba(cr, 0, 0, 0, .7);
            cairo_stroke_preserve(cr);
            cairo_set_line_width(cr, 1 / a.scale);
            cairo_set_source_rgb(cr, 1, 1, 1);
            cairo_stroke(cr);
            return TRUE;
        }
        cairo_set_source_rgb(cr, 0, 0, 0);
        cairo_set_line_width(cr, 1.6 / a.scale);
        cairo_stroke_preserve(cr);
        double dash = 5 / a.scale;
        cairo_set_dash(cr, &dash, 1, 0);
        cairo_set_source_rgb(cr, 1, 1, 1);
        cairo_stroke(cr);
    }
    return TRUE;
}
