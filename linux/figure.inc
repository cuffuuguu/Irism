// Desktop mannequin editor. Rust owns the scene, all ranges, drag math,
// joint locks and the local history. The document changes only on Apply.
typedef struct FigurePanel FigurePanel;
typedef struct {
    FigurePanel *editor;
    GtkWidget *input;
    int op, arg;
} FigureControl;
struct FigurePanel {
    GtkWidget *sheet, *heading, *category, *body, *view, *message, *controls, *person, *prompt;
    GtkWidget *motion_grid, *motion_prev, *motion_next, *motion_number;
    GtkWidget *motion_items[4], *motion_images[4], *motion_captions[4];
    int motion_page;
    GdkPixbuf *render;
    FigureControl map[176];
    int count, base_count, limb;
    gboolean sync, drag, dirty;
    guint quiet;
};
static void figure_fill(FigurePanel *f);
static int figure_value(int op) { return (int32_t)iw_info(a.doc, op); }
static gboolean quality_pass(gpointer data) {
    FigurePanel *f = data;
    f->quiet = 0;
    f->dirty = TRUE;
    gtk_widget_queue_draw(f->view);
    return G_SOURCE_REMOVE;
}
static void figure_update(FigurePanel *f, gboolean moving) {
    if (f->view == a.paper)
        sketch_mode();
    if (f->quiet)
        g_source_remove(f->quiet);
    f->quiet = moving ? g_timeout_add(115, quality_pass, f) : 0;
    f->dirty = TRUE;
    gtk_widget_queue_draw(f->view);
}
static void figure_labels(FigurePanel *f) {
    f->sync = TRUE;
    for (int i = 0; i < f->count; i++) {
        FigureControl *c = &f->map[i];
        int op = c->op;
        GtkWidget *w = c->input;
        int value = op ? figure_value(op) : f->limb;
        gboolean enable = TRUE;
        if (GTK_IS_COMBO_BOX(w)) {
            int count = op == 706 ? I(707) : op == 851 ? I(852) : -1;
            if (count >= 0) {
                GtkTreeModel *model = gtk_combo_box_get_model(GTK_COMBO_BOX(w));
                if (gtk_tree_model_iter_n_children(model, NULL) != count) {
                    gtk_combo_box_text_remove_all(GTK_COMBO_BOX_TEXT(w));
                    for (int n = 0; n < count; n++) {
                        char index[24];
                        g_snprintf(index, sizeof index, "%d", n + 1);
                        gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(w), index);
                    }
                }
                if (!count)
                    value = -1;
            }
            if (op == 827)
                value = value == 0 ? 0 : value - 7;
            gtk_combo_box_set_active(GTK_COMBO_BOX(w), value);
        } else if (GTK_IS_TOGGLE_BUTTON(w)) {
            if (op == 750)
                value = (value >> c->arg) & 1;
            gtk_toggle_button_set_active(GTK_TOGGLE_BUTTON(w), value != 0);
        } else if (GTK_IS_SPIN_BUTTON(w))
            gtk_spin_button_set_value(GTK_SPIN_BUTTON(w), value / (op == 740 || op == 712 ? 100. : 1.));
        if (op == 704 || op == 705)
            enable = value != 0;
        if (op == 745)
            enable = I(736) != 0;
        if ((op >= 710 && op <= 715))
            enable = !I(724);
        if (op >= 716 && op <= 719)
            enable = !I(725);
        if (op >= 730 && op < 750 && op != 730)
            enable = !I(754);
        if (op >= 860 && op <= 874)
            enable = I(852) > 0 && !I(755);
        if (op == 854 || op == 851)
            enable = I(852) > 0 && !I(755);
        if (op == 855)
            enable = I(857) && !I(755);
        if (op == 850)
            enable = !I(755) && (!c->arg || I(852) > 0);
        if (op == 853)
            enable = !I(755);
        if (op == 708)
            enable = I(707) > (I(852) ? 0 : 1);
        gtk_widget_set_sensitive(GTK_IS_SPIN_BUTTON(w) ? gtk_widget_get_parent(w) : w, enable);
    }
    if (f->motion_grid)
        gtk_widget_set_sensitive(f->motion_grid, I(707) > 0 && !I(754));
    f->sync = FALSE;
}
// Render only the four visible thumbnails. Both figure hosts use the same
// catalogue, editor session and per-window pixel cache.
static const char *motion_label(void) {
    return T("動作庫", "ポーズ集", "Pose library", "动作库", "포즈 모음");
}
static GdkPixbuf *motion_image(guint index, int scale) {
    char key[48];
    scale = CLAMP(scale, 1, 2);
    g_snprintf(key, sizeof key, "motion-%u-%d", index, scale);
    GdkPixbuf *pix = g_object_get_data(G_OBJECT(a.win), key);
    if (pix)
        return pix;
    int w = 96 * scale, h = 112 * scale;
    pix = gdk_pixbuf_new(GDK_COLORSPACE_RGB, TRUE, 8, w, h);
    if (!pix)
        return NULL;
    if (!iw_motion_preview(index, gdk_pixbuf_get_pixels(pix), (size_t)w * h * 4, w, h)) {
        g_object_unref(pix);
        return NULL;
    }
    g_object_set_data_full(G_OBJECT(a.win), key, pix, g_object_unref);
    return pix;
}
static gboolean motion_draw(GtkWidget *w, cairo_t *cr, gpointer unused) {
    (void)unused;
    guint i = GPOINTER_TO_UINT(g_object_get_data(G_OBJECT(w), "motion-index"));
    GdkPixbuf *pix = motion_image(i, gtk_widget_get_scale_factor(w));
    if (pix)
        render_inside(cr, pix, 0, 0, gtk_widget_get_allocated_width(w),
                      gtk_widget_get_allocated_height(w));
    return TRUE;
}
static void motion_apply(GtkWidget *w, gpointer data) {
    FigurePanel *f = data;
    int index = GPOINTER_TO_INT(g_object_get_data(G_OBJECT(w), "motion-index"));
    if (f->sync || f->drag || a.drag || I(754) || !I(707))
        return;
    gboolean ok = iw_command(a.doc, 728, index, NULL);
    gtk_label_set_text(GTK_LABEL(f->message), ok ? "" : inapplicable());
    figure_labels(f);
    figure_update(f, FALSE);
    gtk_widget_grab_focus(f->view);
}
static void motion_page(FigurePanel *f, int page) {
    Json *actions = options_for(728);
    int n = array_size(actions);
    int pages = MAX(1, (n + 3) / 4);
    f->motion_page = CLAMP(page, 0, pages - 1);
    char text[40];
    g_snprintf(text, sizeof text, "%d / %d", f->motion_page + 1, pages);
    gtk_label_set_text(GTK_LABEL(f->motion_number), text);
    gtk_widget_set_sensitive(f->motion_prev, f->motion_page > 0);
    gtk_widget_set_sensitive(f->motion_next, f->motion_page + 1 < pages);
    for (int slot = 0; slot < 4; slot++) {
        int i = f->motion_page * 4 + slot;
        GtkWidget *button = f->motion_items[slot];
        gtk_widget_set_no_show_all(button, i >= n);
        gtk_widget_set_visible(button, i < n);
        if (i >= n)
            continue;
        const char *name = json_object_get_string(element(actions, i));
        gtk_label_set_text(GTK_LABEL(f->motion_captions[slot]), name);
        atk_object_set_name(gtk_widget_get_accessible(button), name);
        gtk_widget_set_tooltip_text(button, name);
        g_object_set_data(G_OBJECT(button), "motion-index", GINT_TO_POINTER(i));
        g_object_set_data(G_OBJECT(f->motion_images[slot]), "motion-index", GINT_TO_POINTER(i));
        gtk_widget_queue_draw(f->motion_images[slot]);
    }
}
static void motion_turn(GtkWidget *w, gpointer data) {
    FigurePanel *f = data;
    motion_page(f, f->motion_page + (w == f->motion_next ? 1 : -1));
}
static void motion_grid(FigurePanel *f) {
    if (!array_size(options_for(728)))
        return;
    GtkWidget *line = put(f->body, row(4), 0);
    put(line, label(motion_label()), 1);
    f->motion_prev = put(line, gtk_button_new_with_label("‹"), 0);
    f->motion_number = put(line, label(""), 0);
    f->motion_next = put(line, gtk_button_new_with_label("›"), 0);
    g_signal_connect(f->motion_prev, "clicked", G_CALLBACK(motion_turn), f);
    g_signal_connect(f->motion_next, "clicked", G_CALLBACK(motion_turn), f);
    GtkWidget *grid = f->motion_grid = put(f->body, gtk_grid_new(), 0);
    gtk_grid_set_column_homogeneous(GTK_GRID(grid), TRUE);
    gtk_grid_set_column_spacing(GTK_GRID(grid), 4);
    gtk_grid_set_row_spacing(GTK_GRID(grid), 4);
    for (int slot = 0; slot < 4; slot++) {
        GtkWidget *button = f->motion_items[slot] = gtk_button_new();
        gtk_widget_set_hexpand(button, TRUE);
        gtk_grid_attach(GTK_GRID(grid), button, slot % 2, slot / 2, 1, 1);
        GtkWidget *box = col(1);
        gtk_container_add(GTK_CONTAINER(button), box);
        GtkWidget *preview = f->motion_images[slot] = put(box, gtk_drawing_area_new(), 0);
        gtk_widget_set_size_request(preview, 96, 112);
        GtkWidget *name = f->motion_captions[slot] = put(box, label(""), 0);
        gtk_label_set_xalign(GTK_LABEL(name), .5);
        gtk_label_set_max_width_chars(GTK_LABEL(name), 11);
        gtk_label_set_ellipsize(GTK_LABEL(name), PANGO_ELLIPSIZE_END);
        g_signal_connect(preview, "draw", G_CALLBACK(motion_draw), NULL);
        g_signal_connect(button, "clicked", G_CALLBACK(motion_apply), f);
    }
    motion_page(f, f->motion_page);
}
static void figure_input(GtkWidget *w, gpointer data) {
    FigureControl *c = data;
    FigurePanel *f = c->editor;
    if (f->sync || f->drag)
        return;
    int op = c->op, arg = c->arg;
    if (GTK_IS_COMBO_BOX(w)) {
        arg = gtk_combo_box_get_active(GTK_COMBO_BOX(w));
        if (arg < 0)
            return;
        if (op == 827)
            arg = json_object_get_int(element(field(pose_catalog, "pleats"), arg));
    } else if (GTK_IS_TOGGLE_BUTTON(w) && op != 750)
        arg = gtk_toggle_button_get_active(GTK_TOGGLE_BUTTON(w)) ? 1 : 0;
    else if (GTK_IS_SPIN_BUTTON(w)) {
        arg = lround(gtk_spin_button_get_value(GTK_SPIN_BUTTON(w)) *
                     (op == 740 || op == 712 ? 100. : 1.));
        if ((op >= 731 && op <= 733) || (op >= 760 && op <= 783))
            arg -= figure_value(op);
    }
    gboolean ok;
    if (op == 0) {
        f->limb = arg;
        int joint = json_object_get_int(element(field(pose_catalog, "limbJoints"), arg));
        iw_action(a.doc, 730, joint);
        figure_fill(f);
        return;
    } else if (op == 850) {
        GtkWidget *file = gtk_file_chooser_dialog_new(
            L("匯入模型"), GTK_WINDOW(f->sheet), GTK_FILE_CHOOSER_ACTION_OPEN, L("取消"),
            GTK_RESPONSE_CANCEL, L("開啟"), GTK_RESPONSE_OK, NULL);
        GtkFileFilter *filter = gtk_file_filter_new();
        gtk_file_filter_set_name(filter, "OBJ / GLB   ·   8 MiB");
        gtk_file_filter_add_pattern(filter, "*.[Oo][Bb][Jj]");
        gtk_file_filter_add_pattern(filter, "*.[Gg][Ll][Bb]");
        gtk_file_chooser_add_filter(GTK_FILE_CHOOSER(file), filter);
        char *path = gtk_dialog_run(GTK_DIALOG(file)) == GTK_RESPONSE_OK
                         ? gtk_file_chooser_get_filename(GTK_FILE_CHOOSER(file))
                         : NULL;
        gtk_widget_destroy(file);
        if (!path)
            return;
        ok = iw_command(a.doc, 850, arg, path);
        g_free(path);
    } else if (op == 727) {
        ok = iw_command(a.doc, 727, 0, gtk_entry_get_text(GTK_ENTRY(f->prompt)));
        if (ok)
            gtk_entry_set_text(GTK_ENTRY(f->prompt), "");
    } else
        ok = iw_action(a.doc, op, arg);
    if (op == 853 && ok && I(723))
        iw_action(a.doc, 723, 0);
    gtk_label_set_text(GTK_LABEL(f->message), ok ? "" : inapplicable());
    figure_labels(f);
    figure_update(f, GTK_IS_SPIN_BUTTON(w));
}
static void figure_bind(FigurePanel *f, GtkWidget *w, int op, int arg, const char *signal) {
    g_assert_cmpint(f->count, <, 176);
    FigureControl *c = &f->map[f->count++];
    *c = (FigureControl){f, w, op, arg};
    g_signal_connect(w, signal, G_CALLBACK(figure_input), c);
}
static void fpush(FigurePanel *f, GtkWidget *box, const char *name, int op, int arg) {
    GtkWidget *b = put(box, gtk_button_new_with_label(name), 0);
    figure_bind(f, b, op, arg, "clicked");
}
static void ftoggle(FigurePanel *f, const char *name, int op, int arg) {
    GtkWidget *b = put(f->body, gtk_check_button_new_with_label(name), 0);
    figure_bind(f, b, op, arg, "toggled");
}
static GtkWidget *flabel(GtkWidget *p, const char *name) {
    GtkWidget *line = put(p, row(4), 0);
    GtkWidget *text = put(line, label(name), 1);
    gtk_label_set_xalign(GTK_LABEL(text), 0);
    gtk_label_set_ellipsize(GTK_LABEL(text), PANGO_ELLIPSIZE_END);
    gtk_widget_set_tooltip_text(text, name);
    return line;
}
static void fselect(FigurePanel *f, GtkWidget *line, int op, const char *const *labels, int count) {
    GtkWidget *combo = put(line, gtk_combo_box_text_new(), 0);
    if (labels) {
        for (int i = 0; i < count; i++)
            gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(combo), labels[i]);
    } else {
        Json *options = op == 827 ? field(pose_catalog, "pleats") : options_for(op);
        for (size_t i = 0; i < array_size(options); i++)
            gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(combo),
                                           json_object_get_string(element(options, i)));
    }
    figure_bind(f, combo, op, 0, "changed");
}
static void fpick(FigurePanel *f, const char *name, int op) {
    fselect(f, flabel(f->body, name), op, NULL, 0);
}
static void fnumber(FigurePanel *f, const char *name, int op, int low, int high) {
    if (low == high) {
        char key[12];
        g_snprintf(key, sizeof key, "%d", op);
        Json *limits = field(field(pose_catalog, "ranges"), key);
        if (array_size(limits) != 2)
            return;
        low = json_object_get_int(element(limits, 0));
        high = json_object_get_int(element(limits, 1));
    }
    GtkWidget *line = flabel(f->body, name);
    double divisor = op == 740 || op == 712 ? 100. : 1.;
    GtkAdjustment *adj = gtk_adjustment_new(CLAMP(figure_value(op), low, high) / divisor, low / divisor,
                                            high / divisor, 1 / divisor, 5 / divisor, 0);
    GtkWidget *bar = put(line, gtk_scale_new(GTK_ORIENTATION_HORIZONTAL, adj), 0);
    gtk_widget_set_size_request(bar, 94, 18);
    gtk_scale_set_digits(GTK_SCALE(bar), divisor > 1 ? 2 : 0);
    gtk_scale_set_draw_value(GTK_SCALE(bar), FALSE);
    GtkWidget *number = put(line, gtk_spin_button_new(adj, 1 / divisor, divisor > 1 ? 2 : 0), 0);
    gtk_entry_set_width_chars(GTK_ENTRY(number), 4);
    gtk_spin_button_set_numeric(GTK_SPIN_BUTTON(number), TRUE);
    figure_bind(f, number, op, 0, "value-changed");
}
static void fslide(FigurePanel *f, const char *label, int op) { fnumber(f, label, op, 0, 0); }
static void figure_fill(FigurePanel *f) {
    f->sync = TRUE;
    int category = gtk_combo_box_get_active(GTK_COMBO_BOX(f->category));
    f->count = f->base_count;
    f->motion_grid = NULL;
    clear(f->body);
    const char *axes[] = {"X", "Y", "Z"};
    const char *hands[] = {L("右手"), L("左手"), L("右腳"), L("左腳")};
    if (category == 0) {
        motion_grid(f);
        fpick(f, L("全身"), 734);
        fpick(f, L("手臂"), 735);
        fpick(f, L("V 字手勢"), 748);
        fslide(f, L("轉身"), 747);
        fslide(f, L("轉頭"), 739);
        ftoggle(f, L("顯示關節點"), 726, 0);
        fpick(f, L("關節"), 730);
        for (int j = 0; j < 3; j++)
            fnumber(f, axes[j], 731 + j, -5000, 5000);
        ftoggle(f, L("鎖定姿勢"), 754, 0);
    } else if (category == 1) {
        fpick(f, L("身體"), 736);
        fpick(f, L("風格"), 737);
        const char *names[] = {L("頭身"), L("肩寬"), L("臀寬"),     L("腿長"),
                               L("體格"), L("胸部"), L("整體大小"), L("轉身")};
        for (int i = 0; i < 8; i++)
            fslide(f, names[i], 740 + i);
    } else if (category == 2) {
        fselect(f, flabel(f->body, L("手腳微調")), 0, hands, 4);
        fpush(f, f->body, L("只保留此部位可動"), 751, f->limb);
        fpush(f, f->body, L("解除手腳鎖定"), 752, 0);
        int base = 760 + f->limb * 6;
        for (int i = 0; i < 3; i++)
            fnumber(f, axes[i], base + i, -5000, 5000);
        fnumber(f, L("俯仰"), base + 3, -180, 180);
        fnumber(f, L("偏航"), base + 4, -180, 180);
        fnumber(f, L("翻轉"), base + 5, -180, 180);
        fpick(f, L("V 字手勢"), 748);
        fpick(f, L("握持"), 749);
        caption(f->body, L("鎖定手腳"));
        for (int i = 0; i < 4; i++)
            ftoggle(f, hands[i], 750, i);
    } else if (category == 3) {
        ftoggle(f, L("簡化五官"), 738, 0);
        fpush(f, f->body, L("重設臉型"), 816, 0);
        fslide(f, L("轉頭"), 739);
        const char *names[] = {L("臉寬"),     L("臉長"),     L("臉頰"),     L("下顎"),
                               L("下巴"),     L("眼睛高度"), L("眼距"),     L("眼寬"),
                               L("眼睛開合"), L("眼角傾斜"), L("鼻樑高度"), L("鼻寬"),
                               L("嘴寬"),     L("嘴巴位置"), L("鼻子位置"), L("眉毛")};
        for (int j = 0; j < 16; j++)
            fslide(f, names[j], 800 + j);
    } else if (category == 4) {
        const char *names[] = {L("水平角"), L("俯仰"), L("距離"), L("視角"), L("翻轉")};
        ftoggle(f, L("鎖定鏡頭"), 724, 0);
        for (int j = 0; j < 5; j++)
            fslide(f, names[j], 710 + j);
        fpush(f, f->body, L("重置鏡頭"), 715, 0);
        ftoggle(f, L("格線"), 720, 0);
        ftoggle(f, L("結構線"), 721, 0);
        ftoggle(f, L("顯示關節點"), 726, 0);
    } else if (category == 5) {
        ftoggle(f, L("鎖定光源"), 725, 0);
        fpick(f, L("環境"), 719);
        fslide(f, L("光源強度"), 716);
        fslide(f, L("環境光"), 717);
        fslide(f, L("冷暖"), 718);
        ftoggle(f, L("灰階"), 722, 0);
        ftoggle(f, L("僅顯示人偶"), 723, 0);
    } else if (category == 6) {
        ftoggle(f, L("格線"), 720, 0);
        ftoggle(f, L("結構線"), 721, 0);
        ftoggle(f, L("灰階"), 722, 0);
        ftoggle(f, L("僅顯示人偶"), 723, 0);
        ftoggle(f, L("顯示關節點"), 726, 0);
        ftoggle(f, L("鎖定姿勢"), 754, 0);
        ftoggle(f, L("鎖定物件"), 755, 0);
        ftoggle(f, L("鎖定鏡頭"), 724, 0);
        ftoggle(f, L("鎖定光源"), 725, 0);
    } else if (category == 7) {
        fpick(f, L("上裝"), 820);
        fpick(f, L("下裝"), 821);
        const char *common[] = {L("鬆量"), L("長度"), L("硬挺"), L("厚度"), L("風力")};
        for (int j = 0; j < 5; j++)
            fslide(f, common[j], 822 + j);
        fpick(f, L("褶數"), 827);
        fpush(f, f->body, L("重設衣著"), 828, 0);
        const char *names[] = {L("領口"), L("肩部"), L("袖長"),     L("袖寬"), L("袖口"), L("腰部"),
                               L("衣長"), L("下擺"), L("下裝長度"), L("裙襬"), L("褲寬")};
        for (int j = 0; j < 11; j++)
            fslide(f, names[j], 830 + j);
    } else {
        const char *names[] = {L("立方體"), L("球體"), L("圓柱"), L("平面"),   L("牆"),
                               L("長椅"),   L("椅子"), L("桌子"), L("候車亭"), L("窗戶"),
                               L("階梯"),   L("平台"), L("雨傘"), L("書本"),   L("杯子")};
        ftoggle(f, L("鎖定物件"), 755, 0);
        fpush(f, f->body, L("匯入模型"), 850, 0);
        fselect(f, flabel(f->body, L("新增物件")), 853, names, 15);
        fpick(f, L("選擇物件"), 851);
        ftoggle(f, L("僅人偶"), 723, 0);
        fpush(f, f->body, L("替換模型"), 850, 1);
        fpush(f, f->body, L("移除模型"), 855, 0);
        fpush(f, f->body, L("移除物件"), 854, 0);
        caption(f->body, L("位置"));
        for (int j = 0; j < 3; j++)
            fnumber(f, axes[j], 860 + j, -4000, 4000);
        fnumber(f, L("水平角"), 863, -180, 180);
        fnumber(f, L("俯仰"), 864, -180, 180);
        fnumber(f, L("傾斜"), 865, -180, 180);
        fnumber(f, L("等比縮放"), 869, 2, 1600);
        for (int j = 0; j < 3; j++)
            fnumber(f, axes[j], 866 + j, 2, 1600);
        fnumber(f, "R", 872, 0, 255);
        fnumber(f, "G", 873, 0, 255);
        fnumber(f, "B", 874, 0, 255);
    }
    gtk_widget_show_all(f->body);
    GtkAdjustment *scroll = gtk_scrolled_window_get_vadjustment(GTK_SCROLLED_WINDOW(f->controls));
    gtk_adjustment_set_value(scroll, 0);
    figure_labels(f);
    figure_update(f, FALSE);
}

static void select_section(GtkComboBox *b, gpointer data) {
    FigurePanel *f = data;
    if (f->sync)
        return;
    int k = gtk_combo_box_get_active(b);
    if (k <= 5 || k == 8)
        iw_action(a.doc, 709, k == 4 || k == 8 ? 1 : k == 5 ? 3 : 0);
    figure_fill(f);
}
static gboolean figure_draw(GtkWidget *view, cairo_t *cr, gpointer user) {
    FigurePanel *f = user;
    int width = gtk_widget_get_allocated_width(view), height = gtk_widget_get_allocated_height(view);
    double scale = MIN(1., (f->quiet ? 352. : 768.) / MAX(width, height));
    int w = CLAMP(lround(width * scale), 96, 768), h = CLAMP(lround(height * scale), 96, 768);
    if (!f->render || w != gdk_pixbuf_get_width(f->render) || h != gdk_pixbuf_get_height(f->render)) {
        g_clear_object(&f->render);
        f->render = gdk_pixbuf_new(GDK_COLORSPACE_RGB, TRUE, 8, w, h);
        f->dirty = TRUE;
    }
    cairo_set_source_rgb(cr, .12, .13, .14);
    cairo_paint(cr);
    if (f->dirty && f->render) {
        if (!iw_figure_preview(a.doc, gdk_pixbuf_get_pixels(f->render), w * h * 4, w, h)) {
            g_clear_object(&f->render);
            return TRUE;
        }
        f->dirty = FALSE;
    }
    if (f->render)
        render_inside(cr, f->render, 0, 0, width, height);
    return TRUE;
}
static gboolean figure_point(GtkWidget *view, GdkEvent *event, gpointer data) {
    FigurePanel *f = data;
    if (event->type == GDK_SCROLL) {
        GdkEventScroll *e = (GdkEventScroll *)event;
        double dy = e->direction == GDK_SCROLL_SMOOTH ? e->delta_y
                    : e->direction == GDK_SCROLL_DOWN ? 1
                    : e->direction == GDK_SCROLL_UP   ? -1
                                                      : 0;
        if (!f->drag && dy && iw_action(a.doc, 712, CLAMP(lround(I(712) * exp(dy * .095)), 32, 4500))) {
            figure_labels(f);
            figure_update(f, TRUE);
        }
        return TRUE;
    }
    double x, y;
    if (!gdk_event_get_coords(event, &x, &y))
        return FALSE;
    int phase;
    if (event->type == GDK_BUTTON_PRESS && event->button.button == 1)
        phase = 0;
    else if (event->type == GDK_MOTION_NOTIFY && f->drag)
        phase = 1;
    else if (event->type == GDK_BUTTON_RELEASE && event->button.button == 1 && f->drag)
        phase = 2;
    else
        return FALSE;
    x /= MAX(1, gtk_widget_get_allocated_width(view));
    y /= MAX(1, gtk_widget_get_allocated_height(view));
    gboolean ok = iw_figure_drag(a.doc, phase, CLAMP(x, 0., 1.), CLAMP(y, 0., 1.));
    f->drag = ok && phase != 2;
    if (ok) {
        if (phase != 1)
            figure_labels(f);
        figure_update(f, phase == 1);
    }
    return TRUE;
}
static gboolean figure_key(GtkWidget *w, GdkEventKey *e, gpointer data) {
    FigurePanel *f = data;
    if (f->drag && e->keyval == GDK_KEY_Escape) {
        iw_figure_drag(a.doc, 3, 0, 0);
        f->drag = FALSE;
        figure_labels(f);
        figure_update(f, FALSE);
        return TRUE;
    }
    if (GTK_IS_ENTRY(gtk_window_get_focus(GTK_WINDOW(w))))
        return FALSE;
    guint key = gdk_keyval_to_lower(e->keyval);
    if ((e->state & GDK_CONTROL_MASK) && (key == GDK_KEY_z || key == GDK_KEY_y)) {
        iw_action(a.doc, key == GDK_KEY_y || (e->state & GDK_SHIFT_MASK) ? 705 : 704, 0);
        figure_labels(f);
        figure_update(f, FALSE);
        return TRUE;
    }
    return FALSE;
}
static void setup_figure(FigurePanel *f) {
    f->sheet = apply_dialog(
        T("3D 人偶編輯器", "3Dデッサン人形", "3D figure editor", "3D 人偶编辑器", "3D 인형 편집기"));
    gtk_window_set_default_size(GTK_WINDOW(f->sheet), 1000, 690);
    GtkWidget *content = gtk_dialog_get_content_area(GTK_DIALOG(f->sheet));
    GtkWidget *top = put(content, row(6), 0);
    fselect(f, top, 709, (const char *[]){L("關節"), L("環繞鏡頭"), L("平移鏡頭"), L("光源")}, 4);
    fpush(f, top, L("復原"), 704, 0);
    fpush(f, top, L("重做"), 705, 0);
    put(top, label(""), 1);
    put(top, label(L("人偶")), 0);
    fselect(f, top, 706, NULL, 0);
    fpush(f, top, "＋", 707, 0);
    fpush(f, top, "−", 708, 0);
    GtkWidget *workspace = put(content, row(8), 1);
    f->view = put(workspace, gtk_drawing_area_new(), 1);
    gtk_widget_set_size_request(f->view, 230, 288);
    gtk_widget_add_events(f->view, GDK_BUTTON_PRESS_MASK | GDK_BUTTON_RELEASE_MASK |
                                       GDK_POINTER_MOTION_MASK | GDK_SCROLL_MASK |
                                       GDK_SMOOTH_SCROLL_MASK);
    g_signal_connect(f->view, "draw", G_CALLBACK(figure_draw), f);
    g_signal_connect(f->view, "event", G_CALLBACK(figure_point), f);
    g_signal_connect(f->sheet, "key-press-event", G_CALLBACK(figure_key), f);
    GtkWidget *side = put(workspace, col(3), 0);
    gtk_widget_set_size_request(side, 308, -1);
    f->category = study_choices(side,
                                (const char *[]){motion_label(), L("體型"), L("手腳"), L("捏臉"),
                                                 L("鏡頭"), L("光源"), L("顯示"), L("衣著"), L("物件")},
                                9);
    f->body = col(5);
    f->controls = put(side, gtk_scrolled_window_new(NULL, NULL), 1);
    gtk_scrolled_window_set_policy(GTK_SCROLLED_WINDOW(f->controls), GTK_POLICY_NEVER,
                                   GTK_POLICY_AUTOMATIC);
    gtk_container_add(GTK_CONTAINER(f->controls), f->body);
    GtkWidget *bottom = put(content, row(6), 0);
    f->prompt = put(bottom, gtk_entry_new(), 1);
    gtk_entry_set_max_length(GTK_ENTRY(f->prompt), 256);
    gtk_entry_set_placeholder_text(GTK_ENTRY(f->prompt), L("調整候選，例如「只改成逆光」"));
    fpush(f, bottom, T("文字微調", "文章で微調整", "Adjust by text", "文字微调", "텍스트로 조정"), 727,
          0);
    figure_bind(f, f->prompt, 727, 0, "activate");
    f->message = put(content, label(""), 0);
    f->base_count = f->count;
    g_signal_connect(f->category, "changed", G_CALLBACK(select_section), f);
    figure_fill(f);
}
static void free_figure(FigurePanel *f) {
    if (f->quiet)
        g_source_remove(f->quiet);
    gtk_widget_destroy(f->sheet);
    g_clear_object(&f->render);
}
static void edit_figure(gboolean existing) {
    if (a.drag || a.choosing || !iw_action(a.doc, existing ? 701 : 700, 0)) {
        note(inapplicable());
        return;
    }
    FigurePanel f = {0};
    setup_figure(&f);
    gtk_widget_show_all(f.sheet);
    gboolean applied = FALSE;
    for (;;) {
        int response = gtk_dialog_run(GTK_DIALOG(f.sheet));
        if (f.drag) {
            iw_figure_drag(a.doc, 3, 0, 0);
            f.drag = FALSE;
        }
        if (response != GTK_RESPONSE_OK) {
            iw_action(a.doc, 703, 0);
            break;
        }
        if (iw_action(a.doc, 702, 0)) {
            applied = TRUE;
            break;
        }
        gtk_label_set_text(GTK_LABEL(f.message), inapplicable());
    }
    free_figure(&f);
    if (applied)
        finish_tool_change();
}
