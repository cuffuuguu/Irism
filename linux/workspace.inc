static GtkWidget *swatch(GtkWidget *parent, int n, const char *tip) {
    GtkWidget *w = put(parent, gtk_drawing_area_new(), 1);
    gtk_widget_set_size_request(w, 20, 25);
    gtk_widget_set_tooltip_text(w, tip);
    gtk_widget_add_events(w, GDK_BUTTON_PRESS_MASK | GDK_BUTTON_RELEASE_MASK | GDK_BUTTON1_MOTION_MASK);
    g_signal_connect(w, "event", G_CALLBACK(wheel_input), GINT_TO_POINTER(n));
    g_signal_connect(w, "draw", G_CALLBACK(color_draw), GINT_TO_POINTER(n));
    return w;
}
#include "navigator.inc"
// Keep the pair beside the wheel so a click cannot start a wheel drag.
static void ink_frame(cairo_t *cr, int x, int y, int w, int h, gboolean active) {
    cairo_set_source_rgb(cr, .08, .09, .10);
    cairo_set_line_width(cr, 3);
    cairo_rectangle(cr, x + .5, y + .5, w - 1, h - 1);
    cairo_stroke_preserve(cr);
    if (active)
        cairo_set_source_rgb(cr, .45, .88, .94);
    else
        cairo_set_source_rgb(cr, .53, .55, .57);
    cairo_set_line_width(cr, active ? 2.5 : 1);
    cairo_stroke(cr);
}
static gboolean ink_draw(GtkWidget *w, cairo_t *cr, gpointer data) {
    (void)w;
    (void)data;
    if (!a.doc)
        return FALSE;
    guint active = gw_wheel_value(a.doc, 1);
    for (int slot = 1; slot >= 0; slot--) {
        int p = slot ? 15 : 2;
        GdkRGBA c = unpack(slot == secondary_ink ? active : other_ink);
        gdk_cairo_set_source_rgba(cr, &c);
        cairo_rectangle(cr, p, p, 27, 27);
        cairo_fill(cr);
        ink_frame(cr, p, p, 27, 27, slot == secondary_ink && !clear_ink);
    }
    for (int j = 0; j < 4; j++)
        for (int i = 0; i < 10; i++) {
            double v = (i + j) % 2 ? .95 : .55;
            cairo_set_source_rgb(cr, v, v, v);
            cairo_rectangle(cr, 2 + i * 4, 47 + j * 4, 4, 4);
            cairo_fill(cr);
        }
    ink_frame(cr, 2, 47, 40, 16, clear_ink);
    return TRUE;
}
static gboolean ink_press(GtkWidget *w, GdkEventButton *e, gpointer data) {
    (void)w;
    (void)data;
    if (e->button != 1 || e->type != GDK_BUTTON_PRESS)
        return FALSE;
    if (e->y >= 45)
        run_binding(KEY_TRANSPARENT);
    else if (e->x < 29 && e->y < 29)
        select_ink(FALSE, FALSE);
    else if (e->x >= 14 && e->y >= 14)
        select_ink(TRUE, FALSE);
    else
        return FALSE;
    return TRUE;
}
static void right(GtkWidget *body) {
    GtkWidget *side = put(body, col(3), 0);
    gtk_widget_set_size_request(side, 206, -1);
    nav_panel(side);
    a.color_header = caption(side, T("色環", "カラーサークル", "Color wheel", "色环", "색상환"));
    channel_controls(side);
    GtkWidget *disc = put(side, row(0), 0);
    ink_pair = put(disc, gtk_drawing_area_new(), 0);
    gtk_widget_set_size_request(ink_pair, 44, 65);
    gtk_widget_set_valign(ink_pair, GTK_ALIGN_END);
    gtk_widget_add_events(ink_pair, GDK_BUTTON_PRESS_MASK);
    const char *pair_title = T("前景色／背景色／透明色", "メインカラー／サブカラー／透明色",
                               "Foreground / Background / Transparent", "前景色／背景色／透明色",
                               "전경색 / 배경색 / 투명색");
    gtk_widget_set_tooltip_text(ink_pair, pair_title);
    atk_object_set_name(gtk_widget_get_accessible(ink_pair), pair_title);
    g_signal_connect(ink_pair, "draw", G_CALLBACK(ink_draw), NULL);
    g_signal_connect(ink_pair, "button-press-event", G_CALLBACK(ink_press), NULL);
    a.wheel = swatch(disc, -1, "OKLCH");
    gtk_widget_set_size_request(a.wheel, 160, 185);
    GtkWidget *lamps = put(side, row(4), 0);
    for (int i = 0; i < 2; i++) {
        put(lamps,
            label(i ? T("環境", "環境光", "Ambient", "环境", "환경광")
                    : T("光源", "光源", "Light", "光源", "광원")),
            0);
        a.lamps[i] = put(lamps, gtk_color_button_new(), 1);
        g_signal_connect(a.lamps[i], "color-set", G_CALLBACK(color_set), GINT_TO_POINTER(50 + i));
    }
    GtkWidget *strip = put(side, row(3), 0);
    const char *titles[] = {T("固有色", "固有色", "Base", "固有色", "고유색"),
                            T("受光色", "光の当たる色", "Lit", "受光色", "빛"),
                            T("環境反射色", "反射光", "Bounce", "环境反射色", "반사광"),
                            T("陰影色", "影色", "Shade", "阴影色", "그림자")};
    for (int j = 0; j < 4; j++)
        a.chips[j] = swatch(strip, j, titles[j]);
    strip = put(side, row(3), 0);
    glaze_wheel = button(strip, NULL, L("藏色筆"), 4003, 0);
    gtk_widget_set_name(glaze_wheel, "glaze");
    for (int j = 4; j < 9; j++)
        a.chips[j] = swatch(strip, j, T("藏色", "隠し色", "Glaze", "藏色", "숨은색"));
    a.layer_box = side = put(body, col(2), 0);
    gtk_widget_set_size_request(side, 205, -1);
    caption(side, T("圖層", "レイヤー", "Layers", "图层", "레이어"));
    a.blend = combo(side, 30, blends[lang], 29);
    a.layer_alpha =
        slider(side, T("不透明度", "不透明度", "Opacity", "不透明度", "불투명도"), 15, 0, 100, 100);
    strip = put(side, row(1), 0);
    const char *flags[] = {"α", T("鎖定", "ロック", "Lock", "锁定", "잠금"),
                           T("參照", "参照", "Ref.", "参考", "참조"),
                           T("剪裁", "クリップ", "Clip", "剪贴", "클리핑")};
    for (int j = 0; j < 4; j++) {
        a.flags[j] = put(strip, gtk_toggle_button_new_with_label(flags[j]), 1);
        gtk_widget_set_can_focus(a.flags[j], FALSE);
        g_signal_connect(a.flags[j], "clicked", G_CALLBACK(click), GINT_TO_POINTER(16 + j));
    }
    a.layers = gtk_list_box_new();
    scroll(side, a.layers, 90);
    g_signal_connect(a.layers, "row-selected", G_CALLBACK(layer_selected), NULL);
    g_signal_connect(a.layers, "button-press-event", G_CALLBACK(layer_press), NULL);
    strip = put(side, row(1), 0);
    button(strip, "list-add-symbolic", T("新增", "新規", "Add", "新增", "추가"), 10, 1);
    button(strip, "edit-copy-symbolic", T("複製", "複製", "Duplicate", "复制", "복제"), 11, 1);
    button(strip, "go-up-symbolic", T("上移", "上へ", "Up", "上移", "위로"), 13, 1);
    button(strip, "go-down-symbolic", T("下移", "下へ", "Down", "下移", "아래로"), 14, 1);
    button(strip, "user-trash-symbolic", T("刪除", "削除", "Delete", "删除", "삭제"), 12, 1);
}
static void ui(void) {
    GtkCssProvider *css = gtk_css_provider_new();
    gtk_css_provider_load_from_data(
        css,
        "window, headerbar, box, list, menubar, menu, dialog, scrolledwindow, viewport "
        "{background:" DESK_BG ";color:" DESK_INK ";}"
        "label {color:" DESK_INK
        ";}row box {background:transparent;} headerbar {background-image:none;} "
        "entry, textview text, spinbutton, spinbutton entry {background:" DESK_FIELD
        ";color:#eeeeee;caret-color:#eee;}"
        "spinbutton,spinbutton button {border:0;border-radius:2px;box-shadow:none;min-height:22px;}"
        "spinbutton button {padding:1px 3px; min-width:18px;}"
        "spinbutton entry {border:none; padding:1px 4px;}"
        "menubar > menuitem {padding:6px 12px;} menuitem:hover, row:hover {background:" DESK_HOVER ";}"
        "row {padding:6px 8px;min-height:22px;}row:selected, button.on, button:checked "
        "{background:" DESK_SELECT ";box-shadow:inset 3px 0 " DESK_ACTIVE ";}"
        "button {padding:3px "
        "7px;min-height:23px;min-width:16px;border:0;border-radius:3px;background:" DESK_TOOLBAR
        ";color:#"
        "e2e5e6;box-shadow:none;text-shadow:none;}"
        "#glaze { color:" DESK_ACTIVE ";font-size:11px;font-weight:bold;}"
        "button:hover {background:" DESK_HOVER
        ";}button:disabled {opacity:0.45;}#rail button {padding:4px "
        "7px;}"
        "scale {padding:7px;min-width:84px;} scale trough {background:#17191a;} scale highlight "
        "{background:" DESK_TICK ";}"
        "scale slider {min-width:11px;min-height:11px;margin:-5px;background:#cbe1e5;}"
        "scale value {color:#cfe6ea;} #muted {color:" DESK_DIM ";font-size:12px;}#heading {padding:5px "
        "9px;background:" DESK_CAP ";font-weight:600;}"
        "#status {padding:3px 8px;}#canvas {background:" DESK_DESK ";}",
        -1, NULL);
    GtkCssProvider *compact = gtk_css_provider_new();
    gtk_css_provider_load_from_data(
        compact,
        "* {font-size:12px;} menubar {background:" DESK_HEADER_BG ";} "
        "button box,button image,button label {background:transparent;}"
        "button {padding:1px 5px;min-width:14px;min-height:22px;}"
        "#rail button {min-width:32px;padding:3px 2px;background:" DESK_HEADER_BG ";}"
        "#rail button.on {background:" DESK_SELECT ";box-shadow:inset 3px 0 " DESK_ACTIVE ";}"
        "#rail button:hover {background:" DESK_HOVER ";}"
        "row {padding:4px 6px;}scale trough {min-height:3px;} scale slider {border:0;}"
        "#heading {font-weight:bold;background:" DESK_CAP ";padding:4px 6px;}"
        "notebook > header {background:" DESK_FIELD ";padding:0;border:0;}"
        "notebook > header tab {border:0;padding:1px 8px;min-height:23px;background:" DESK_CAP ";}"
        "notebook > header tab:checked {background:" DESK_DESK ";box-shadow:inset 0 2px " DESK_ACTIVE
        ";}"
        "notebook > header tab box,notebook > header tab button {background:transparent;}"
        "grid scrollbar {background:#131415;}grid scrollbar slider "
        "{background:#74777a;border:none;border-radius:2px;min-height:6px;min-width:6px;}"
        "row.also {background:#354750;box-shadow:inset 2px 0 " DESK_ACTIVE ";}"
        "#canvas-actions {padding:2px 6px;background:" DESK_CAP ";}"
        "#canvas-actions button.on {background:" DESK_SELECT ";box-shadow:inset 0 -2px " DESK_ACTIVE
        ";}"
        "#canvas-actions button {padding:3px 7px;}"
        "#rig-tools > box {border:1px solid " DESK_STROKE ";padding:4px;}"
        "#rig-apply {background:" DESK_SELECT ";color:" DESK_ACTIVE ";font-weight:bold;}"
        "entry {min-height:23px;border-radius:3px;padding:1px 5px;} ",
        -1, NULL);
    gtk_style_context_add_provider_for_screen(gdk_screen_get_default(), GTK_STYLE_PROVIDER(compact),
                                              GTK_STYLE_PROVIDER_PRIORITY_APPLICATION + 1);
    g_object_unref(compact);
    gtk_style_context_add_provider_for_screen(gdk_screen_get_default(), GTK_STYLE_PROVIDER(css),
                                              GTK_STYLE_PROVIDER_PRIORITY_APPLICATION);
    g_object_unref(css);
    a.win = gtk_window_new(GTK_WINDOW_TOPLEVEL);
    gtk_window_set_default_size(GTK_WINDOW(a.win), 1280, 810);
    GtkWidget *root = col(1);
    gtk_container_add(GTK_CONTAINER(a.win), root);
    top(root);
    GtkWidget *body = put(root, row(3), 1);
    left(body);
    GtkWidget *middle = put(body, col(0), 1);
    document_bar(middle);
    canvas_grid(middle);
    gtk_widget_set_name(a.paper, "canvas");
    drop_target(a.paper);
    drop_target(a.brushes);
    gtk_widget_set_size_request(a.paper, 226, 160);
    gtk_widget_set_can_focus(a.paper, TRUE);
    gtk_widget_add_events(a.paper, GDK_BUTTON_PRESS_MASK | GDK_BUTTON_RELEASE_MASK |
                                       GDK_POINTER_MOTION_MASK | GDK_SCROLL_MASK |
                                       GDK_SMOOTH_SCROLL_MASK);
    g_signal_connect(a.paper, "draw", G_CALLBACK(paint), NULL);
    g_signal_connect(a.paper, "button-press-event", G_CALLBACK(pointer), NULL);
    g_signal_connect(a.paper, "button-release-event", G_CALLBACK(pointer), NULL);
    g_signal_connect(a.paper, "motion-notify-event", G_CALLBACK(pointer), NULL);
    g_signal_connect(a.paper, "scroll-event", G_CALLBACK(scroll_input), NULL);
    g_signal_connect(a.win, "key-press-event", G_CALLBACK(keys), NULL);
    g_signal_connect(a.win, "key-release-event", G_CALLBACK(keys), NULL);
    g_signal_connect(a.win, "focus-out-event", G_CALLBACK(focus_lost), NULL);
    g_signal_connect(a.win, "delete-event", G_CALLBACK(closing), NULL);
    g_signal_connect(a.win, "destroy", G_CALLBACK(gtk_main_quit), NULL);
    a.body = body;
    right(body);
    g_signal_connect(a.body, "size-allocate", G_CALLBACK(resized), NULL);
    GtkWidget *bar = put(root, row(8), 0);
    a.device_label = put(bar, label("  —"), 0);
    gtk_widget_set_tooltip_text(a.device_label,
                                T("上一筆的原始筆壓", "直前のストロークの筆圧",
                                  "Last stroke · raw pressure", "上一笔的原始笔压", "마지막 획 필압"));
    a.status = put(bar, label(""), 1);
    gtk_widget_set_name(a.status, "status");
    gtk_label_set_ellipsize(GTK_LABEL(a.status), PANGO_ELLIPSIZE_MIDDLE);
    a.zoom = put(bar, label(""), 0);
    a.path = g_array_new(FALSE, FALSE, sizeof(Pt));
    sketch_canvas_controls();
    gtk_widget_show_all(a.win);
}
