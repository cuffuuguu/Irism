// Read the distributed files beside this executable. Neither path selection
// nor the worker uses the active drawing or any network services.
static char *model_directory(const char *name) {
    char *exe = g_file_read_link("/proc/self/exe", NULL);
    if (!exe)
        return NULL;
    char *parent = g_path_get_dirname(exe), *dir = g_build_filename(parent, name, NULL);
    g_free(exe);
    g_free(parent);
    return dir;
}
static gboolean verified_weights(const char *dir) {
    Json *weights = field(pose_catalog, "weights");
    if (!array_size(weights))
        return FALSE;
    for (size_t i = 0; i < array_size(weights); i++) {
        Json *pair = element(weights, i);
        if (array_size(pair) != 2)
            return FALSE;
        const char *name = json_object_get_string(element(pair, 0)),
                   *expected = json_object_get_string(element(pair, 1));
        if (!name || strchr(name, '/') || !expected)
            return FALSE;
        char *file = g_build_filename(dir, name, NULL);
        FILE *src = g_fopen(file, "rb");
        g_free(file);
        if (!src)
            return FALSE;
        GChecksum *sha = g_checksum_new(G_CHECKSUM_SHA256);
        guint8 *buf = g_malloc(1 << 20);
        size_t got;
        while ((got = fread(buf, 1, 1 << 20, src)))
            g_checksum_update(sha, buf, got);
        gboolean ok = !ferror(src) && !strcmp(g_checksum_get_string(sha), expected);
        g_free(buf);
        fclose(src);
        g_checksum_free(sha);
        if (!ok)
            return FALSE;
    }
    return TRUE;
}
typedef struct {
    GtkWidget *dialog;
    char *prompt, *path;
    void *inference;
    guint8 *pixels;
    guint w, h;
    float joints[40];
    gboolean detection, completed;
} PoseJob;
static void free_pose(PoseJob *job) {
    if (job->inference)
        iw_take_pose(NULL, job->inference);
    g_free(job->prompt);
    g_free(job->path);
    g_free(job->pixels);
    g_free(job);
}
static void predict(GTask *task, gpointer ignored, gpointer data, GCancellable *cancel) {
    (void)ignored;
    (void)cancel;
    PoseJob *job = data;
    char *dir = model_directory(job->path ? "photo" : "pose");
    if (job->path) {
        job->pixels = g_try_malloc_n(1440 * 1440, 4);
        guint32 wh = job->pixels ? iw_photo_decode(job->path, job->pixels, 1440 * 1440 * 4) : 0;
        job->w = wh >> 16;
        job->h = wh & 65535;
        if (wh && dir)
            job->detection =
                iw_photo_detect(dir, job->pixels, job->w * job->h * 4, job->w, job->h, job->joints);
    } else if (dir && verified_weights(dir)) {
        job->inference = iw_infer(dir, job->prompt, g_random_int());
    }
    g_free(dir);
    g_task_return_boolean(task, TRUE);
}
static void predicted(GObject *source, GAsyncResult *res, gpointer data) {
    (void)source;
    (void)res;
    PoseJob *job = data;
    if (!job->dialog) {
        free_pose(job);
        return;
    }
    job->completed = TRUE;
    gtk_dialog_response(GTK_DIALOG(job->dialog), GTK_RESPONSE_OK);
}
static gboolean run_prediction(PoseJob *job) {
    GtkWidget *dialog = job->dialog = gtk_dialog_new_with_buttons(
        L("正在計算姿勢"), GTK_WINDOW(a.win), GTK_DIALOG_MODAL,
        T("取消", "キャンセル", "Cancel", "取消", "취소"), GTK_RESPONSE_CANCEL, NULL);
    GtkWidget *box = gtk_dialog_get_content_area(GTK_DIALOG(dialog));
    gtk_container_set_border_width(GTK_CONTAINER(box), 16);
    GtkWidget *spinner = put(box, gtk_spinner_new(), 0);
    gtk_widget_set_size_request(spinner, 270, 31);
    gtk_spinner_start(GTK_SPINNER(spinner));
    put(box, label(L("正在計算姿勢")), 0);
    gtk_widget_show_all(dialog);
    GTask *task = g_task_new(NULL, NULL, predicted, job);
    g_task_set_task_data(task, job, NULL);
    g_task_run_in_thread(task, predict);
    g_object_unref(task);
    int code = gtk_dialog_run(GTK_DIALOG(dialog));
    job->dialog = NULL;
    gtk_widget_destroy(dialog);
    if (code == GTK_RESPONSE_OK && job->completed)
        return TRUE;
    if (job->completed)
        free_pose(job);
    return FALSE;
}
static gboolean suggest(const char *prompt, int count, gboolean model) {
    if (!a.doc || !prompt || !*prompt || !iw_command(a.doc, 439, count, prompt))
        return FALSE;
    void *session = a.doc;
    int ticket = I(439);
    if (model) {
        PoseJob *job = g_new0(PoseJob, 1);
        job->prompt = g_strdup(prompt);
        if (!run_prediction(job)) {
            if (a.doc == session)
                iw_action(a.doc, 440, ticket);
            return FALSE;
        }
        if (a.doc != session || I(439) != ticket) {
            free_pose(job);
            return FALSE;
        }
        if (job->inference) {
            iw_take_pose(a.doc, job->inference);
            job->inference = NULL;
        }
        free_pose(job);
    }
    return iw_action(a.doc, 441, ticket);
}
static Json *options_for(int op) {
    char key[16];
    g_snprintf(key, sizeof key, "%d", op);
    return field(field(pose_catalog, "options"), key);
}
static GtkWidget *drop_options(GtkWidget *box, int op, int active) {
    GtkWidget *sel = put(box, gtk_combo_box_text_new(), 0);
    Json *choices = options_for(op);
    for (size_t i = 0; i < array_size(choices); i++)
        gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(sel),
                                       json_object_get_string(element(choices, i)));
    gtk_combo_box_set_active(GTK_COMBO_BOX(sel), active);
    return sel;
}
static void render_inside(cairo_t *cr, GdkPixbuf *b, double x, double y, double w, double h) {
    if (!b || w <= 0 || h <= 0)
        return;
    cairo_save(cr);
    double scale = MIN(w / gdk_pixbuf_get_width(b), h / gdk_pixbuf_get_height(b));
    cairo_translate(cr, x + (w - scale * gdk_pixbuf_get_width(b)) / 2,
                    y + (h - scale * gdk_pixbuf_get_height(b)) / 2);
    cairo_scale(cr, scale, scale);
    gdk_cairo_set_source_pixbuf(cr, b, 0, 0);
    cairo_pattern_set_filter(cairo_get_source(cr), CAIRO_FILTER_BILINEAR);
    cairo_paint(cr);
    cairo_restore(cr);
}
typedef struct {
    GtkWidget *sheet, *grid, *phrase, *tone, *name, *status;
    GdkPixbuf *cards[4];
    int n, selected, ratios[4];
    GtkWidget *tools, *undo, *redo, *tool, *color, *size, *recipe, *dark, *light, *copy, *clear,
        *enlarge;
    gboolean adjusting, large, painting;
    GArray *stroke;
} Comparison;
static void reset_cards(Comparison *p) {
    for (int n = 0; n < 4; n++)
        g_clear_object(&p->cards[n]);
}
static gboolean load_cards(Comparison *p) {
    reset_cards(p);
    p->n = I(430);
    p->selected = I(442);
    if (p->n < 1 || p->n > 4)
        return FALSE;
    double fit = 512. / MAX(a.w, a.h);
    int w = CLAMP(lround(a.w * fit), 1, 512), h = CLAMP(lround(a.h * fit), 1, 512);
    for (int i = 0; i < p->n; i++) {
        p->ratios[i] = I(450 + i);
        GdkPixbuf *b = p->cards[i] = gdk_pixbuf_new(GDK_COLORSPACE_RGB, TRUE, 8, w, h);
        if (!b || !iw_preview(a.doc, i, gdk_pixbuf_get_pixels(b), w * h * 4, w, h)) {
            reset_cards(p);
            return FALSE;
        }
    }
    if (p->grid)
        gtk_widget_queue_draw(p->grid);
    return TRUE;
}
static void select_card(Comparison *p, int i) {
    if (i < 0 || i >= p->n || !iw_action(a.doc, 442, i))
        return;
    p->selected = i;
    if (p->grid)
        gtk_widget_queue_draw(p->grid);
}
typedef struct {
    double x, y, w, h;
} StudyRect;
static StudyRect study_rect(Comparison *p, int i) {
    int cols = p->large ? 1 : p->n == 4 ? 2 : p->n;
    int rows = !p->large && p->n == 4 ? 2 : 1;
    int w = gtk_widget_get_allocated_width(p->grid) / cols;
    int h = gtk_widget_get_allocated_height(p->grid) / rows;
    double scale = MIN((w - 24.) / a.w, (h - 56.) / a.h);
    double width = a.w * scale, height = a.h * scale;
    return (StudyRect){(p->large ? 0 : i % cols * w) + (w - width) / 2,
                       (p->large ? 0 : i / cols * h) + (h - height) / 2, width, height};
}
static void study_sync(Comparison *p) {
    p->adjusting = TRUE;
    gtk_combo_box_set_active(GTK_COMBO_BOX(p->tone), I(435));
    gtk_spin_button_set_value(GTK_SPIN_BUTTON(p->dark), I(443));
    gtk_spin_button_set_value(GTK_SPIN_BUTTON(p->light), I(444));
    gtk_widget_set_sensitive(p->undo, I(446) != 0);
    gtk_widget_set_sensitive(p->redo, I(447) != 0);
    gtk_widget_set_sensitive(p->copy, p->n > 1);
    gtk_widget_set_sensitive(p->clear, I(448) != 0);
    gtk_widget_set_visible(p->tools, I(435) == 2);
    p->adjusting = FALSE;
}
static void study_action(GtkWidget *widget, gpointer data) {
    Comparison *p = data;
    int op = GPOINTER_TO_INT(g_object_get_data(G_OBJECT(widget), "op"));
    if (p->adjusting || p->painting)
        return;
    int arg = 0;
    if (op == 0) {
        p->large = !p->large;
        gtk_widget_queue_draw(p->grid);
        return;
    }
    if (op == 443 || op == 444)
        arg = gtk_spin_button_get_value_as_int(GTK_SPIN_BUTTON(widget));
    if (op == 445)
        arg = gtk_combo_box_get_active(GTK_COMBO_BOX(p->recipe));
    if (op == 449)
        arg = (p->selected + 1) % p->n;
    if (iw_action(a.doc, op, arg))
        load_cards(p);
    study_sync(p);
}
static GtkWidget *study_button(Comparison *p, GtkWidget *parent, const char *title, int op) {
    GtkWidget *b =
        put(parent, op ? gtk_button_new_with_label(title) : gtk_toggle_button_new_with_label(title), 0);
    g_object_set_data(G_OBJECT(b), "op", GINT_TO_POINTER(op));
    g_signal_connect(b, "clicked", G_CALLBACK(study_action), p);
    return b;
}
static GtkWidget *study_choices(GtkWidget *row, const char *const *labels, int n) {
    GtkWidget *b = put(row, gtk_combo_box_text_new(), 0);
    for (int i = 0; i < n; i++)
        gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(b), labels[i]);
    gtk_combo_box_set_active(GTK_COMBO_BOX(b), 0);
    return b;
}
static void study_tools(Comparison *p, GtkWidget *head, GtkWidget *box) {
    p->enlarge = study_button(p, head, T("放大此案", "拡大", "Enlarge", "放大此方案", "확대"), 0);
    p->undo = study_button(p, head, L("復原"), 446);
    p->redo = study_button(p, head, L("重做"), 447);
    GtkWidget *tools = p->tools = put(box, col(4), 0), *line = put(tools, row(5), 0);
    p->color = study_choices(line,
                             (const char *[]){T("暗", "暗", "Dark", "暗", "암부"),
                                              T("中", "中", "Mid", "中", "중간"),
                                              T("亮", "明", "Light", "亮", "명부")},
                             3);
    p->tool =
        study_choices(line,
                      (const char *[]){L("筆刷"), L("套索"), L("填色"),
                                       T("還原區域", "部分復元", "Restore", "还原区域", "부분 복원")},
                      4);
    p->size = put(line, gtk_scale_new_with_range(GTK_ORIENTATION_HORIZONTAL, 1, 128, 1), 1);
    gtk_range_set_value(GTK_RANGE(p->size), 24);
    p->copy = study_button(
        p, line,
        T("複製至下一案", "次の案にコピー", "Copy to next", "复制至下一方案", "다음 안으로 복사"), 449);
    p->clear = study_button(
        p, line, T("清除加筆", "加筆を消去", "Clear edits", "清除加笔", "추가 획 지우기"), 448);
    line = put(tools, row(6), 0);
    put(line, label(T("暗部上限", "暗部", "Shadows", "暗部上限", "어두운 영역")), 0);
    p->dark = put(line, gtk_spin_button_new_with_range(1, 254, 1), 0);
    put(line, label(T("亮部起點", "明部", "Highlights", "亮部起点", "밝은 영역")), 0);
    p->light = put(line, gtk_spin_button_new_with_range(2, 255, 1), 0);
    for (int i = 0; i < 2; i++) {
        GtkWidget *b = i ? p->light : p->dark;
        g_object_set_data(G_OBJECT(b), "op", GINT_TO_POINTER(443 + i));
        g_signal_connect(b, "value-changed", G_CALLBACK(study_action), p);
    }
    put(line, label(""), 1);
    p->recipe =
        study_choices(line,
                      (const char *[]){T("自適應分界", "自動", "Auto", "自适应分界", "자동"),
                                       T("取色", "カラー", "Sample colors", "取色", "색상 추출"),
                                       T("暗調", "暗調", "Low key", "暗调", "로 키"),
                                       T("亮調", "明調", "High key", "亮调", "하이 키")},
                      4);
    study_button(p, line, T("套用", "適用", "Apply", "应用", "적용"), 445);
}
static gboolean draw_cards(GtkWidget *w, cairo_t *cr, gpointer data) {
    Comparison *p = data;
    if (!p->n)
        return FALSE;
    int cols = p->large ? 1 : p->n == 4 ? 2 : p->n;
    int width = gtk_widget_get_allocated_width(w) / cols,
        height = gtk_widget_get_allocated_height(w) / (!p->large && p->n == 4 ? 2 : 1);
    cairo_set_source_rgb(cr, .115, .12, .13);
    cairo_paint(cr);
    for (int i = 0; i < p->n; i++) {
        if (p->large && i != p->selected)
            continue;
        int x = p->large ? 0 : (i % cols) * width, y = p->large ? 0 : (i / cols) * height;
        StudyRect r = study_rect(p, i);
        cairo_set_source_rgb(cr, .16, .17, .18);
        cairo_rectangle(cr, x + 5, y + 5, width - 10, height - 10);
        cairo_fill(cr);
        render_inside(cr, p->cards[i], r.x, r.y, r.w, r.h);
        if (i == p->selected)
            cairo_set_source_rgb(cr, .5, .85, .91);
        else
            cairo_set_source_rgb(cr, .38, .40, .42);
        cairo_set_line_width(cr, i == p->selected ? 2 : 1);
        cairo_rectangle(cr, x + 5, y + 5, width - 10, height - 10);
        cairo_stroke(cr);
        cairo_set_font_size(cr, 14);
        cairo_move_to(cr, x + 14, y + 22);
        char letter[] = {'A' + i, 0};
        cairo_show_text(cr, letter);
        char s[58];
        int v = p->ratios[i];
        g_snprintf(s, sizeof s, "  %d%%   /   %d%%   /   %d%%", v & 255, (v >> 8) & 255,
                   (v >> 16) & 255);
        cairo_set_font_size(cr, 12);
        cairo_move_to(cr, x + 35, y + 22);
        cairo_set_source_rgb(cr, .81, .82, .85);
        cairo_show_text(cr, s);
        int start = x + 13;
        for (int j = 0; j < 3; j++) {
            int width_j = (width - 26) * ((v >> (j * 8)) & 255) / 100;
            double grey = (j + 1) * .26;
            cairo_set_source_rgb(cr, grey, grey, grey);
            cairo_rectangle(cr, start, y + height - 20, width_j, 6);
            cairo_fill(cr);
            start += width_j;
        }
        if (i == p->selected && p->painting && p->stroke->len >= 2) {
            cairo_save(cr);
            cairo_rectangle(cr, r.x, r.y, r.w, r.h);
            cairo_clip(cr);
            int tool = gtk_combo_box_get_active(GTK_COMBO_BOX(p->tool));
            double grey = (gtk_combo_box_get_active(GTK_COMBO_BOX(p->color)) + 1) * .25;
            cairo_set_source_rgba(cr, grey, grey, grey, .85);
            cairo_set_line_cap(cr, CAIRO_LINE_CAP_ROUND);
            cairo_set_line_join(cr, CAIRO_LINE_JOIN_ROUND);
            cairo_set_line_width(cr, tool == 1 ? 1.5 : MAX(1., range(p->size) * r.w / MAX(1, I(454))));
            float *pts = (float *)p->stroke->data;
            cairo_move_to(cr, r.x + r.w * pts[0], r.y + r.h * pts[1]);
            for (guint q = 0; q + 1 < p->stroke->len; q += 2)
                cairo_line_to(cr, r.x + r.w * pts[q], r.y + r.h * pts[q + 1]);
            cairo_stroke(cr);
            cairo_restore(cr);
        }
    }
    return TRUE;
}
static void add_point(Comparison *p, double x, double y) {
    if (p->stroke->len >= 8192 * 2)
        return;
    StudyRect r = study_rect(p, p->selected);
    float pt[2] = {CLAMP((x - r.x) / r.w, 0, 1), CLAMP((y - r.y) / r.h, 0, 1)};
    g_array_append_vals(p->stroke, pt, 2);
    gtk_widget_queue_draw(p->grid);
}
static gboolean card_click(GtkWidget *w, GdkEventButton *e, gpointer data) {
    Comparison *p = data;
    if (e->button != 1)
        return FALSE;
    if (e->type == GDK_BUTTON_RELEASE) {
        if (!p->painting)
            return FALSE;
        p->painting = FALSE;
        add_point(p, e->x, e->y);
        if (iw_value_mark(a.doc, gtk_combo_box_get_active(GTK_COMBO_BOX(p->tool)),
                          gtk_combo_box_get_active(GTK_COMBO_BOX(p->color)), range(p->size),
                          (float *)p->stroke->data, p->stroke->len / 2))
            load_cards(p);
        study_sync(p);
        return TRUE;
    }
    int cols = p->n == 4 ? 2 : p->n;
    int x = e->x * cols / gtk_widget_get_allocated_width(w);
    int y = e->y * (p->n == 4 ? 2 : 1) / gtk_widget_get_allocated_height(w);
    if (!p->large)
        select_card(p, y * cols + x);
    if (e->type == GDK_2BUTTON_PRESS && I(435) != 2) {
        gtk_button_clicked(GTK_BUTTON(p->enlarge));
        return TRUE;
    }
    study_sync(p);
    StudyRect r = study_rect(p, p->selected);
    if (I(435) == 2 && e->x >= r.x && e->x < r.x + r.w && e->y >= r.y && e->y < r.y + r.h) {
        p->painting = TRUE;
        g_array_set_size(p->stroke, 0);
        add_point(p, e->x, e->y);
    }
    return TRUE;
}
static gboolean card_motion(GtkWidget *w, GdkEventMotion *e, gpointer data) {
    (void)w;
    Comparison *p = data;
    if (!p->painting)
        return FALSE;
    add_point(p, e->x, e->y);
    return TRUE;
}
static gboolean study_keys(GtkWidget *w, GdkEventKey *e, gpointer data) {
    Comparison *p = data;
    guint k = gdk_keyval_to_lower(e->keyval);
    if (GTK_IS_ENTRY(gtk_window_get_focus(GTK_WINDOW(w))))
        return FALSE;
    if (p->painting) {
        if (k == GDK_KEY_Escape) {
            p->painting = FALSE;
            gtk_widget_queue_draw(p->grid);
        }
        return TRUE;
    }
    if (k >= GDK_KEY_a && k <= GDK_KEY_d) {
        select_card(p, k - GDK_KEY_a);
        study_sync(p);
        return TRUE;
    }
    if (k >= GDK_KEY_1 && k <= GDK_KEY_3) {
        gtk_combo_box_set_active(GTK_COMBO_BOX(p->tone), 2);
        gtk_combo_box_set_active(GTK_COMBO_BOX(p->color), k - GDK_KEY_1);
        return TRUE;
    }
    if (k == GDK_KEY_f) {
        gtk_button_clicked(GTK_BUTTON(p->enlarge));
        return TRUE;
    }
    if ((e->state & GDK_CONTROL_MASK) && (k == GDK_KEY_z || k == GDK_KEY_y)) {
        gtk_button_clicked(GTK_BUTTON(k == GDK_KEY_y || e->state & GDK_SHIFT_MASK ? p->redo : p->undo));
        return TRUE;
    }
    return FALSE;
}
static void tone_changed(GtkComboBox *w, gpointer data) {
    Comparison *p = data;
    if (p->adjusting)
        return;
    int tone = gtk_combo_box_get_active(w);
    if (iw_action(a.doc, 435, tone) && !load_cards(p))
        gtk_label_set_text(GTK_LABEL(p->status), L("無法繪製構圖預覽"));
    study_sync(p);
}
static void phrase_commit(GtkWidget *w, gpointer data) {
    (void)w;
    gtk_dialog_response(GTK_DIALOG(data), 436);
}
static gboolean allow_study_reset(void) {
    return !I(448) || ask(L("替換目前的明暗小稿？"), L("未插入畫布的加筆會遺失。"), L("繼續"));
}
static void compare_cards(void) {
    Comparison p = {0};
    if (!load_cards(&p)) {
        note(L("無法繪製構圖預覽"));
        return;
    }
    gboolean standalone = I(456) != 0;
    p.sheet = gtk_dialog_new_with_buttons(
        standalone ? L("構圖與明暗小稿") : L("比較候選…"), GTK_WINDOW(a.win), GTK_DIALOG_MODAL,
        T("關閉", "閉じる", "Close", "关闭", "닫기"), GTK_RESPONSE_CLOSE, NULL);
    if (!standalone)
        gtk_dialog_add_button(GTK_DIALOG(p.sheet), L("固定姿勢與鏡位換光"), 432);
    gtk_dialog_add_button(GTK_DIALOG(p.sheet), L("插入三階明暗稿"), 433);
    if (!standalone)
        gtk_dialog_add_button(GTK_DIALOG(p.sheet), L("插入 3D 參考層"), 431);
    gtk_window_set_default_size(GTK_WINDOW(p.sheet), 882, 585);
    GtkWidget *content = gtk_dialog_get_content_area(GTK_DIALOG(p.sheet));
    gtk_container_set_border_width(GTK_CONTAINER(content), 12);
    GtkWidget *head = put(content, row(7), 0);
    p.name =
        put(head,
            label(standalone ? T("明暗小稿", "明暗ラフ", "Value studies", "明暗小稿", "명암 스케치")
                  : I(438) ? "MiniLM  ·  DDIM"
                           : T("本機規則", "ルール方式", "Local rules", "本地规则", "로컬 규칙")),
            0);
    put(head, label(""), 1);
    p.tone = drop_options(head, 435, I(435));
    p.stroke = g_array_new(FALSE, FALSE, sizeof(float));
    p.grid = put(content, gtk_drawing_area_new(), 1);
    gtk_widget_set_size_request(p.grid, 340, 220);
    gtk_widget_add_events(p.grid,
                          GDK_BUTTON_PRESS_MASK | GDK_BUTTON_RELEASE_MASK | GDK_POINTER_MOTION_MASK);
    g_signal_connect(p.grid, "motion-notify-event", G_CALLBACK(card_motion), &p);
    g_signal_connect(p.grid, "button-release-event", G_CALLBACK(card_click), &p);
    g_signal_connect(p.sheet, "key-press-event", G_CALLBACK(study_keys), &p);
    study_tools(&p, head, content);
    g_signal_connect(p.grid, "draw", G_CALLBACK(draw_cards), &p);
    g_signal_connect(p.grid, "button-press-event", G_CALLBACK(card_click), &p);
    p.status = put(content, label(""), 0);
    g_signal_connect(p.tone, "changed", G_CALLBACK(tone_changed), &p);
    GtkWidget *line = put(content, row(6), 0);
    p.phrase = put(line, gtk_entry_new(), 1);
    gtk_entry_set_max_length(GTK_ENTRY(p.phrase), 256);
    gtk_entry_set_placeholder_text(GTK_ENTRY(p.phrase), L("調整候選，例如「只改成逆光」"));
    GtkWidget *change = put(line, gtk_button_new_with_label(L("依文字調整候選")), 0);
    g_signal_connect(change, "clicked", G_CALLBACK(phrase_commit), p.sheet);
    gtk_dialog_add_action_widget(GTK_DIALOG(p.sheet), gtk_button_new_with_label(L("清空構圖候選")),
                                 434);
    gtk_widget_show_all(p.sheet);
    if (standalone)
        gtk_widget_hide(line);
    study_sync(&p);
    gtk_widget_grab_focus(p.enlarge);
    g_signal_connect(p.phrase, "activate", G_CALLBACK(phrase_commit), p.sheet);
    int inserted = 0;
    while (TRUE) {
        int op = gtk_dialog_run(GTK_DIALOG(p.sheet));
        if ((op == 434 || op == 436 || op == 432) && !allow_study_reset())
            continue;
        if (op == 434) {
            iw_action(a.doc, 434, 0);
            break;
        }
        if (op != 431 && op != 433 && op != 432 && op != 436)
            break;
        if (!iw_command(a.doc, op, p.selected,
                        op == 436 ? gtk_entry_get_text(GTK_ENTRY(p.phrase)) : "")) {
            gtk_label_set_text(GTK_LABEL(p.status), inapplicable());
            continue;
        }
        if (op == 431 || op == 433) {
            inserted = op;
            break;
        }
        if (!load_cards(&p))
            break;
        study_sync(&p);
        gtk_label_set_text(GTK_LABEL(p.status), "");
    }
    gtk_widget_destroy(p.sheet);
    g_array_free(p.stroke, TRUE);
    reset_cards(&p);
    if (inserted)
        sketch_inserted(inserted == 431);
}
static void compose_dialog(void) {
    GtkWidget *d = apply_dialog(L("文字構圖…"));
    GtkWidget *box = gtk_dialog_get_content_area(GTK_DIALOG(d));
    gtk_window_set_default_size(GTK_WINDOW(d), 506, -1);
    GtkWidget *prompt = put(box, gtk_entry_new(), 0);
    gtk_entry_set_max_length(GTK_ENTRY(prompt), 256);
    gtk_entry_set_activates_default(GTK_ENTRY(prompt), TRUE);
    gtk_entry_set_placeholder_text(GTK_ENTRY(prompt),
                                   T("低角度，朝鏡頭比 V", "ローアングル、カメラに向かってピース",
                                     "Low angle, peace sign toward camera", "低角度，朝镜头比 V",
                                     "로우 앵글, 카메라를 향해 브이"));
    GtkWidget *bar = put(box, row(8), 0);
    GtkWidget *model = put(bar, gtk_check_button_new_with_label("MiniLM  ·  DDIM"), 1);
    gtk_toggle_button_set_active(GTK_TOGGLE_BUTTON(model), TRUE);
    GtkWidget *n = put(bar, gtk_combo_box_text_new(), 0);
    gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(n), "A  B  C");
    gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(n), "A  B  C  D");
    gtk_combo_box_set_active(GTK_COMBO_BOX(n), 0);
    gtk_widget_show_all(d);
    gtk_widget_grab_focus(prompt);
    int code = gtk_dialog_run(GTK_DIALOG(d));
    char *text = g_strdup(gtk_entry_get_text(GTK_ENTRY(prompt)));
    int count = 3 + gtk_combo_box_get_active(GTK_COMBO_BOX(n));
    gboolean use = gtk_toggle_button_get_active(GTK_TOGGLE_BUTTON(model));
    gtk_widget_destroy(d);
    if (code == GTK_RESPONSE_OK && *g_strstrip(text)) {
        if (allow_study_reset() && suggest(text, count, use))
            compare_cards();
        else if (I(439))
            note(inapplicable());
    }
    g_free(text);
}
