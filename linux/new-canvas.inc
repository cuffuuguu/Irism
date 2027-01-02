// Modal drawing setup. Nothing touches the current document until installation succeeds.
typedef struct {
    GtkWidget *dialog, *preset, *width, *height, *units, *dpi, *pages, *layers, *paper, *preview,
        *message, *flip;
    guint unit, pw, ph, resolution, page_count, layer_count;
    gboolean updating;
} NewCanvas;

static const char *nc_text(GtkWidget *w) { return gtk_entry_get_text(GTK_ENTRY(w)); }
static guint nc_number(GtkWidget *w, guint limit) {
    const char *text = nc_text(w);
    if (!*text || strspn(text, "0123456789") != strlen(text))
        return 0;
    guint64 n = g_ascii_strtoull(text, NULL, 10);
    return n <= limit ? n : 0;
}
static void nc_value(GtkWidget *w, double n) {
    char text[G_ASCII_DTOSTR_BUF_SIZE];
    g_ascii_formatd(text, sizeof text, "%.9f", n);
    char *p = text + strlen(text) - 1;
    while (p > text && *p == '0')
        *p-- = 0;
    if (*p == '.')
        *p = 0;
    gtk_entry_set_text(GTK_ENTRY(w), text);
}
static gboolean nc_check(NewCanvas *c) {
    c->resolution = nc_number(c->dpi, 9600);
    c->page_count = nc_number(c->pages, 256);
    c->layer_count = nc_number(c->layers, 2048);
    guint status = gw_canvas_check(nc_text(c->width), nc_text(c->height), c->unit, c->resolution,
                                   c->page_count, &c->pw, &c->ph);
    if (!status && c->pw && c->ph > 96000000 / c->pw)
        status = 5;
    if (!status && !c->layer_count)
        status = 8;
    char text[128];
    const char *msg;
    switch (status) {
    case 0:
        g_snprintf(text, sizeof text, "%u × %u px   ·   %u dpi", c->pw, c->ph, c->resolution);
        msg = text;
        break;
    case 1:
    case 2:
        msg = T("請確認寬度與高度", "幅と高さを確認してください", "Check the width and height",
                "请确认宽度与高度", "너비와 높이를 확인하세요");
        break;
    case 3:
        msg = "1–9600 dpi";
        break;
    case 4:
        msg = T("頁數 1–256", "ページ数 1–256", "Pages 1–256", "页数 1–256", "페이지 1–256");
        break;
    case 8:
        msg = T("圖層 1–2048", "レイヤー 1–2048", "Layers 1–2048", "图层 1–2048", "레이어 1–2048");
        break;
    default:
        msg = T("畫布過大", "キャンバスが大きすぎます", "Canvas too large", "画布过大",
                "캔버스가 너무 큽니다");
    }
    if (status)
        c->pw = c->ph = 0;
    gtk_label_set_text(GTK_LABEL(c->message), msg);
    gtk_dialog_set_response_sensitive(GTK_DIALOG(c->dialog), GTK_RESPONSE_OK, status == 0);
    gtk_widget_queue_draw(c->preview);
    return !status;
}
static void nc_changed(GtkWidget *w, gpointer user) {
    NewCanvas *c = user;
    if (c->updating)
        return;
    c->updating = TRUE;
    if (w == c->preset) {
        int index = gtk_combo_box_get_active(GTK_COMBO_BOX(w));
        if (index > 0) {
            c->unit = gw_canvas_preset(index, 2);
            gtk_combo_box_set_active(GTK_COMBO_BOX(c->units), c->unit);
            nc_value(c->width, gw_canvas_preset(index, 0));
            nc_value(c->height, gw_canvas_preset(index, 1));
            guint dpi = gw_canvas_preset(index, 3);
            if (dpi)
                nc_value(c->dpi, dpi);
        }
    } else if (w == c->units) {
        guint to = gtk_combo_box_get_active(GTK_COMBO_BOX(w));
        guint dpi = nc_number(c->dpi, 9600);
        double x = gw_canvas_convert(nc_text(c->width), c->unit, to, dpi);
        double y = gw_canvas_convert(nc_text(c->height), c->unit, to, dpi);
        if (x > 0 && y > 0) {
            nc_value(c->width, x);
            nc_value(c->height, y);
            c->unit = to;
            gtk_combo_box_set_active(GTK_COMBO_BOX(c->preset), 0);
        } else
            gtk_combo_box_set_active(GTK_COMBO_BOX(w), c->unit);
    } else if (w == c->flip) {
        char *value = g_strdup(nc_text(c->width));
        gtk_entry_set_text(GTK_ENTRY(c->width), nc_text(c->height));
        gtk_entry_set_text(GTK_ENTRY(c->height), value);
        g_free(value);
        gtk_combo_box_set_active(GTK_COMBO_BOX(c->preset), 0);
    } else if (w == c->width || w == c->height || w == c->dpi)
        gtk_combo_box_set_active(GTK_COMBO_BOX(c->preset), 0);
    c->updating = FALSE;
    nc_check(c);
}
static gboolean nc_draw(GtkWidget *w, cairo_t *cr, gpointer data) {
    NewCanvas *c = data;
    cairo_set_source_rgb(cr, .12, .13, .14);
    cairo_paint(cr);
    if (!c->pw || !c->ph)
        return TRUE;
    double width = gtk_widget_get_allocated_width(w), height = gtk_widget_get_allocated_height(w);
    double scale = MIN((width - 40.) / c->pw, (height - 40.) / c->ph);
    double dx = MAX(1., round(scale * c->pw)), dy = MAX(1., round(scale * c->ph));
    GdkRGBA paper;
    gtk_color_chooser_get_rgba(GTK_COLOR_CHOOSER(c->paper), &paper);
    for (int i = MIN(c->page_count, 3u) - 1; i >= 0; i--) {
        cairo_rectangle(cr, floor((width - dx) / 2) + 4 * i, floor((height - dy) / 2) + 4 * i, dx, dy);
        gdk_cairo_set_source_rgba(cr, &paper);
        cairo_fill_preserve(cr);
        cairo_set_source_rgba(cr, .4, .45, .48, .7);
        cairo_set_line_width(cr, 1);
        cairo_stroke(cr);
    }
    return TRUE;
}
static GtkWidget *nc_field(GtkWidget *grid, int row_id, const char *title, GtkWidget *input) {
    gtk_grid_attach(GTK_GRID(grid), label(title), 0, row_id, 1, 1);
    gtk_grid_attach(GTK_GRID(grid), input, 1, row_id, 1, 1);
    gtk_widget_set_hexpand(input, TRUE);
    atk_object_set_name(gtk_widget_get_accessible(input), title);
    return input;
}
static void nc_panel(NewCanvas *c) {
    c->dialog = gtk_dialog_new_with_buttons(
        T("新增畫布", "新規キャンバス", "New canvas", "新建画布", "새 캔버스"), GTK_WINDOW(a.win),
        GTK_DIALOG_MODAL, T("取消", "キャンセル", "Cancel", "取消", "취소"), GTK_RESPONSE_CANCEL,
        T("建立", "作成", "Create", "创建", "만들기"), GTK_RESPONSE_OK, NULL);
    gtk_dialog_set_default_response(GTK_DIALOG(c->dialog), GTK_RESPONSE_OK);
    GtkWidget *line = put(gtk_dialog_get_content_area(GTK_DIALOG(c->dialog)), row(20), 1);
    gtk_container_set_border_width(GTK_CONTAINER(line), 18);
    GtkWidget *grid = put(line, gtk_grid_new(), 0);
    gtk_grid_set_row_spacing(GTK_GRID(grid), 8);
    gtk_grid_set_column_spacing(GTK_GRID(grid), 9);
    c->preset = nc_field(grid, 0, T("預設", "プリセット", "Preset", "预设", "프리셋"),
                         gtk_combo_box_text_new());
    const char *names[] = {T("自訂", "カスタム", "Custom", "自定义", "사용자 지정"),
                           "2048 × 2048",
                           "1920 × 1080",
                           "1080 × 1920",
                           "A3",
                           "A4",
                           "A5",
                           "A6",
                           "JIS B4",
                           "JIS B5",
                           "JIS B6",
                           T("A5 正方形", "A5 正方形", "A5 square", "A5 正方形", "A5 정사각형"),
                           T("B5 正方形", "B5 正方形", "B5 square", "B5 正方形", "B5 정사각형"),
                           T("明信片", "はがき", "Postcard", "明信片", "엽서")};
    for (guint i = 0; i < G_N_ELEMENTS(names); i++)
        gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(c->preset), names[i]);
    c->width = nc_field(grid, 1, T("寬度", "幅", "Width", "宽度", "너비"), gtk_entry_new());
    c->height = nc_field(grid, 2, T("高度", "高さ", "Height", "高度", "높이"), gtk_entry_new());
    c->flip = gtk_button_new_with_label("⇅");
    gtk_widget_set_tooltip_text(c->flip, T("交換寬高", "幅と高さを入れ替え", "Swap dimensions",
                                           "交换宽高", "너비와 높이 바꾸기"));
    gtk_grid_attach(GTK_GRID(grid), c->flip, 2, 1, 1, 2);
    c->units = nc_field(grid, 3, T("單位", "単位", "Units", "单位", "단위"), gtk_combo_box_text_new());
    const char *units[] = {"px", "mm", "cm", "in"};
    for (int j = 0; j < 4; j++)
        gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(c->units), units[j]);
    GtkWidget *dpi = nc_field(grid, 4, T("解析度", "解像度", "Resolution", "分辨率", "해상도"),
                              gtk_combo_box_text_new_with_entry());
    const char *resolutions[] = {"72", "96", "144", "150", "300", "350", "600", "1200"};
    for (guint i = 0; i < G_N_ELEMENTS(resolutions); i++)
        gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(dpi), resolutions[i]);
    c->dpi = gtk_bin_get_child(GTK_BIN(dpi));
    gtk_grid_attach(GTK_GRID(grid), label("dpi"), 2, 4, 1, 1);
    nc_value(c->dpi, 300);
    c->pages = nc_field(grid, 5, T("頁數", "ページ数", "Pages", "页数", "페이지 수"),
                        gtk_spin_button_new_with_range(1, 256, 1));
    c->layers = nc_field(
        grid, 6,
        T("首頁圖層", "先頭ページのレイヤー", "First-page layers", "首页图层", "첫 페이지 레이어"),
        gtk_spin_button_new_with_range(1, 2048, 1));
    nc_value(c->pages, 1);
    nc_value(c->layers, 1);
    GdkRGBA white = unpack(0xffffff);
    c->paper = nc_field(grid, 7, T("紙色", "用紙色", "Paper colour", "纸色", "용지 색상"),
                        gtk_color_button_new_with_rgba(&white));
    GtkWidget *preview = put(line, col(8), 1);
    c->preview = put(preview, gtk_drawing_area_new(), 1);
    gtk_widget_set_size_request(c->preview, 215, 190);
    c->message = put(preview, label(""), 0);
    gtk_label_set_xalign(GTK_LABEL(c->message), .5);
    GtkWidget *inputs[] = {c->width, c->height, c->dpi, c->pages, c->layers, c->preset, c->units};
    for (guint i = 0; i < G_N_ELEMENTS(inputs); i++) {
        if (GTK_IS_ENTRY(inputs[i])) {
            gtk_entry_set_activates_default(GTK_ENTRY(inputs[i]), TRUE);
            gtk_entry_set_width_chars(GTK_ENTRY(inputs[i]), 13);
            gtk_entry_set_max_length(GTK_ENTRY(inputs[i]), 24);
        }
        g_signal_connect(inputs[i], "changed", G_CALLBACK(nc_changed), c);
    }
    g_signal_connect(c->flip, "clicked", G_CALLBACK(nc_changed), c);
    g_signal_connect(c->paper, "color-set", G_CALLBACK(nc_changed), c);
    g_signal_connect(c->preview, "draw", G_CALLBACK(nc_draw), c);
    gtk_combo_box_set_active(GTK_COMBO_BOX(c->preset), 1);
    gtk_widget_show_all(c->dialog);
}
static void *nc_make(NewCanvas *c) {
    if (!nc_check(c))
        return NULL;
    GdkRGBA paper;
    gtk_color_chooser_get_rgba(GTK_COLOR_CHOOSER(c->paper), &paper);
    return gw_canvas_create_layers(nc_text(c->width), nc_text(c->height), c->unit, c->resolution,
                                   c->page_count, rgb(paper), c->layer_count);
}
static void create_doc(void) {
    NewCanvas c = {0};
    nc_panel(&c);
    while (gtk_dialog_run(GTK_DIALOG(c.dialog)) == GTK_RESPONSE_OK) {
        if (!nc_check(&c))
            continue;
        if (install(nc_make(&c), NULL))
            break;
        gtk_label_set_text(GTK_LABEL(c.message),
                           T("無法建立畫布", "作成できません", "Could not create canvas",
                             "无法创建画布", "캔버스를 만들 수 없음"));
    }
    c.updating = TRUE;
    gtk_widget_destroy(c.dialog);
}
