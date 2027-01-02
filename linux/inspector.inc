typedef struct Inspector Inspector;
typedef struct {
    Inspector *parent;
    Json *def;
    int op, slot, lo, hi, step, offset, scale, neutral;
    GtkWidget *line, *input, *range, *reset, *status;
} Setting;
struct Inspector {
    GtkWidget *dialog, *pages, *preview, *warning, *slot, *extra[2], *load, *remove, *preset_bar;
    gboolean brush, sync, moving;
    int preview_id, first;
    GPtrArray *rows;
};
static gboolean usable_brush_field(Json *def) {
    const char *
        requires
    = word(def, "requires");
    if (same(requires, "any"))
        return TRUE;
    if (same(requires, "paint"))
        return a.tip < 2 || a.tip >= 10;
    if (a.tip < 10)
        return FALSE;
    unsigned caps = I(940 + a.tip);
    return caps & (same(requires, "material") ? 1
                   : same(requires, "dual")   ? 8
                   : same(requires, "grain")  ? 16
                   : same(requires, "ribbon") ? 32
                                              : 0);
}
static void editor_sync(Inspector *p) {
    p->sync = TRUE;
    for (guint i = 0; i < p->rows->len; i++) {
        Setting *s = g_ptr_array_index(p->rows, i);
        int state = p->brush ? 1 : iw_panel_state(a.doc, s->slot);
        gtk_widget_set_visible(s->line, state & 1);
        if (!(state & 1))
            continue;
        gboolean can_use = p->brush ? usable_brush_field(s->def) : !(state & 1024);
        gtk_widget_set_sensitive(s->line, can_use);
        const char *kind = word(s->def, "kind");
        if (same(kind, "command") || same(kind, "text"))
            continue;
        int raw = I(s->op);
        gboolean def = p->brush && raw == s->neutral;
        if (s->status)
            gtk_widget_set_visible(s->status, def);
        if (s->reset)
            gtk_widget_set_sensitive(s->reset, !def);
        if (def)
            raw = s->lo;
        if (same(kind, "choice")) {
            gtk_combo_box_set_active(GTK_COMBO_BOX(s->input), def ? -1 : raw - s->lo);
        } else if (same(kind, "toggle")) {
            gtk_toggle_button_set_inconsistent(GTK_TOGGLE_BUTTON(s->input), def);
            gtk_toggle_button_set_active(GTK_TOGGLE_BUTTON(s->input), !def && raw != 0);
        } else if (s->range) {
            double value = (raw + s->offset) / (double)s->scale;
            gtk_range_set_value(GTK_RANGE(s->range), value);
        } else
            gtk_spin_button_set_value(GTK_SPIN_BUTTON(s->input), raw);
    }
    if (p->brush) {
        for (int j = 0; j < 2; j++) {
            int id = I(945 + j);
            char key[16];
            g_snprintf(key, sizeof key, "%d", id);
            if (!gtk_combo_box_set_active_id(GTK_COMBO_BOX(p->extra[j]), key))
                gtk_combo_box_set_active(GTK_COMBO_BOX(p->extra[j]), 0);
            gtk_widget_set_sensitive(p->extra[j], a.tip >= 10 && (I(940 + a.tip) & 1));
        }
        int slot = gtk_combo_box_get_active(GTK_COMBO_BOX(p->slot));
        gboolean used = slot >= 0 && ((I(943) >> slot) & 1);
        gtk_widget_set_sensitive(p->load, used);
        gtk_widget_set_sensitive(p->remove, used);
    }
    if (p->preview) {
        gtk_widget_set_visible(p->preview, p->brush || p->preview_id != 1100 || I(1100) != 0);
        gtk_widget_queue_draw(p->preview);
    }
    if (!p->brush) {
        gboolean drafting = (iw_panel_state(a.doc, 0) & 32) != 0;
        gtk_widget_set_visible(
            gtk_dialog_get_widget_for_response(GTK_DIALOG(p->dialog), GTK_RESPONSE_CLOSE), !drafting);
    }
    p->sync = FALSE;
}
static void field_changed(Setting *s, int raw, const char *text) {
    Inspector *p = s->parent;
    if (p->sync || p->moving)
        return;
    unsigned result =
        p->brush ? iw_action(a.doc, s->op, raw) : iw_panel_dispatch(a.doc, s->slot, raw, text);
    gtk_label_set_text(GTK_LABEL(p->warning), result ? "" : inapplicable());
    if (result & 4)
        set_tool(FILL);
    if (result & 2)
        refresh_colors();
    if (result & 256 || (result && s->op == 1422)) {
        gtk_dialog_response(GTK_DIALOG(p->dialog), GTK_RESPONSE_OK);
        return;
    }
    if (result && !p->brush && !(iw_panel_state(a.doc, 0) & 32)) {
        // Rulers and non-destructive fill settings affect the current canvas.
        a.full = TRUE;
        invalidate_frame();
        redraw();
    }
    editor_sync(p);
}
static void field_event(GtkWidget *widget, gpointer data) {
    Setting *s = data;
    if (s->parent->sync)
        return;
    int value = number(s->def, "arg", 0);
    const char *text = NULL;
    if (widget == s->reset)
        value = number(s->def, "reset", -1);
    else if (GTK_IS_COMBO_BOX(widget)) {
        int pos = gtk_combo_box_get_active(GTK_COMBO_BOX(widget));
        if (pos < 0)
            return;
        value = s->lo + pos;
    } else if (GTK_IS_TOGGLE_BUTTON(widget))
        value = gtk_toggle_button_get_active(GTK_TOGGLE_BUTTON(widget)) ? 1 : 0;
    else if (GTK_IS_SPIN_BUTTON(widget)) {
        double raw = gtk_spin_button_get_value(GTK_SPIN_BUTTON(widget)) * s->scale - s->offset;
        value = CLAMP(s->lo + lround((raw - s->lo) / s->step) * s->step, s->lo, s->hi);
    } else if (GTK_IS_ENTRY(s->input))
        text = gtk_entry_get_text(GTK_ENTRY(s->input));
    field_changed(s, value, text);
}
static Setting *control(Inspector *p, GtkWidget *parent, Json *def) {
    Setting *s = g_new0(Setting, 1);
    s->parent = p;
    s->def = def;
    g_ptr_array_add(p->rows, s);
    s->op = number(def, "op", 0);
    s->slot = number(def, "slot", 0);
    s->lo = number(def, "min", 0);
    s->hi = number(def, "max", 1);
    s->step = MAX(1, number(def, "step", 1));
    s->scale = MAX(1, number(def, "scale", 1));
    s->offset = number(def, "offset", 0);
    s->neutral = number(def, "defaultInfo", -1000000);
    const char *name = word(def, "title"), *kind = word(def, "kind");
    GtkWidget *line = s->line = put(parent, row(5), 0), *target = NULL;
    const char *signal = "clicked";
    if (same(kind, "command")) {
        target = s->input = put(line, gtk_button_new_with_label(name), 1);
        if (s->op == 1111 || s->op == 1421)
            gtk_widget_set_name(target, "primary");
    } else if (same(kind, "toggle")) {
        target = s->input = put(line, gtk_check_button_new_with_label(name), 1);
        signal = "toggled";
    } else {
        GtkWidget *title = put(line, label(name), 0);
        gtk_widget_set_tooltip_text(title, name);
        gtk_label_set_ellipsize(GTK_LABEL(title), PANGO_ELLIPSIZE_END);
        gtk_label_set_max_width_chars(GTK_LABEL(title), 22);
        if (same(kind, "choice")) {
            target = s->input = option_list(line, field(def, "options"));
            signal = "changed";
        } else if (same(kind, "text")) {
            s->input = put(line, gtk_entry_new(), 1);
            gtk_entry_set_max_length(GTK_ENTRY(s->input), 200);
            gtk_entry_set_width_chars(GTK_ENTRY(s->input), 12);
            target = put(line, gtk_button_new_with_label("↵"), 0);
            g_signal_connect(s->input, "activate", G_CALLBACK(field_event), s);
        } else {
            double step = s->step / (double)s->scale;
            GtkAdjustment *adj = gtk_adjustment_new(
                (s->lo + s->offset) / (double)s->scale, (s->lo + s->offset) / (double)s->scale,
                (s->hi + s->offset) / (double)s->scale, step, step * 5, 0);
            if ((s->hi - s->lo) / s->step <= 2500) {
                s->range = put(line, gtk_scale_new(GTK_ORIENTATION_HORIZONTAL, adj), 1);
                gtk_scale_set_draw_value(GTK_SCALE(s->range), FALSE);
                gtk_scale_set_digits(GTK_SCALE(s->range), s->scale == 1 ? 0 : 2);
                gtk_range_set_round_digits(GTK_RANGE(s->range), s->scale == 1 ? 0 : 2);
                gtk_widget_set_size_request(s->range, 76, -1);
            }
            target = s->input = put(line,
                                    gtk_spin_button_new(adj, step,
                                                        s->scale == 1    ? 0
                                                        : s->scale == 10 ? 1
                                                                         : 2),
                                    !s->range);
            gtk_entry_set_width_chars(GTK_ENTRY(target), s->hi > 9999 ? 6 : 4);
            gtk_spin_button_set_snap_to_ticks(GTK_SPIN_BUTTON(target), TRUE);
            if (*word(def, "unit"))
                put(line, label(word(def, "unit")), 0);
            signal = "value-changed";
        }
    }
    if (p->brush) {
        s->reset = put(line, gtk_button_new_with_label("↺"), 0);
        s->status = put(line, label(T("預設", "標準", "Auto", "默认", "기본")), 0);
        gtk_widget_set_name(s->status, "muted");
        gtk_widget_set_tooltip_text(s->reset, T("回到筆刷預設", "ブラシの初期値", "Use brush default",
                                                "使用画笔默认值", "브러시 기본값"));
        g_signal_connect(s->reset, "clicked", G_CALLBACK(field_event), s);
    }
    atk_object_set_name(gtk_widget_get_accessible(s->input), name);
    g_signal_connect(target, signal, G_CALLBACK(field_event), s);
    return s;
}
static gboolean panel_image(GtkWidget *widget, cairo_t *cr, gpointer data) {
    Inspector *p = data;
    int w = gtk_widget_get_allocated_width(widget), h = gtk_widget_get_allocated_height(widget);
    double ratio = MIN(1., 768. / MAX(w, h));
    int width = p->brush ? 224 : MAX(96, (int)round(w * ratio)),
        height = p->brush ? 48 : MAX(96, (int)round(h * ratio));
    GdkPixbuf *pixels = gdk_pixbuf_new(GDK_COLORSPACE_RGB, TRUE, 8, width, height);
    size_t count = (size_t)width * height * 4;
    gboolean ok = p->brush
                      ? iw_brush_preview(a.doc, a.tip, range(a.size), lround(range(a.opacity) * 2.55),
                                         gdk_pixbuf_get_pixels(pixels), count)
                      : iw_panel_preview(a.doc, p->preview_id, gdk_pixbuf_get_pixels(pixels), count,
                                         width, height);
    if (ok) {
        cairo_scale(cr, (double)w / width, (double)h / height);
        gdk_cairo_set_source_pixbuf(cr, pixels, 0, 0);
        cairo_paint(cr);
    }
    g_object_unref(pixels);
    return TRUE;
}
static gboolean panel_pointer(GtkWidget *w, GdkEvent *e, gpointer data) {
    Inspector *p = data;
    if (p->brush)
        return FALSE;
    int phase = e->type == GDK_BUTTON_PRESS     ? 0
                : e->type == GDK_MOTION_NOTIFY  ? 1
                : e->type == GDK_BUTTON_RELEASE ? 2
                                                : -1;
    if (phase < 0 || (phase != 0 && !p->moving))
        return FALSE;
    double x, y;
    if (!gdk_event_get_coords(e, &x, &y))
        return FALSE;
    gboolean ok = iw_panel_drag(a.doc, p->preview_id, phase, x / gtk_widget_get_allocated_width(w),
                                y / gtk_widget_get_allocated_height(w));
    if (!phase)
        p->moving = ok;
    if (phase == 2) {
        if (!ok)
            iw_panel_drag(a.doc, p->preview_id, 3, 0, 0);
        p->moving = FALSE;
    }
    if (ok) {
        editor_sync(p);
        if (p->preview_id == 1400)
            refresh_colors();
    }
    return ok;
}
static void preset_click(GtkWidget *w, gpointer data) {
    Inspector *p = data;
    if (p->sync)
        return;
    int slot = gtk_combo_box_get_active(GTK_COMBO_BOX(p->slot));
    int op = GPOINTER_TO_INT(g_object_get_data(G_OBJECT(w), "op"));
    if (op == 0) {
        editor_sync(p);
        return;
    }
    if (op == 945 || op == 946) {
        const char *id = gtk_combo_box_get_active_id(GTK_COMBO_BOX(w));
        slot = id ? atoi(id) : -1;
    } else if (op == 420 || op == 942 || (op == 940 && ((I(943) >> slot) & 1))) {
        if (!ask(T("確認變更", "変更を確認", "Confirm change", "确认更改", "변경 확인"),
                 gtk_button_get_label(GTK_BUTTON(w)), T("確認", "OK", "OK", "确认", "확인")))
            return;
    }
    gboolean ok = iw_action(a.doc, op, op == 420 ? 0 : slot);
    const char *status = ok ? "" : inapplicable();
    if (ok && (op == 940 || op == 942) && !persist_shelf())
        status = T("無法儲存筆刷", "保存できません", "Brush not saved", "无法保存画笔", "저장 실패");
    gtk_label_set_text(GTK_LABEL(p->warning), status);
    editor_sync(p);
}
static void material_control(Inspector *p, GtkWidget *parent, int j) {
    GtkWidget *line = put(parent, row(5), 0);
    put(line,
        label(j ? T("紙張紋理", "紙質", "Paper texture", "纸张纹理", "용지 질감")
                : T("副筆尖", "サブブラシ", "Second tip", "副笔尖", "보조 브러시")),
        0);
    GtkWidget *w = p->extra[j] = put(line, gtk_combo_box_text_new(), 1);
    gtk_combo_box_text_append(GTK_COMBO_BOX_TEXT(w), "-1", T("無", "なし", "None", "无", "없음"));
    for (int i = 10; i <= 153; i++) {
        if (i >= 20 + I(17) && i < 148)
            continue;
        if (!(I(940 + i) & (j ? 2 : 1)))
            continue;
        char key[12], s[512] = {0};
        g_snprintf(key, sizeof key, "%d", i);
        gtk_combo_box_text_append(GTK_COMBO_BOX_TEXT(w), key, brush_name(i, s, sizeof s));
    }
    g_object_set_data(G_OBJECT(w), "op", GINT_TO_POINTER(945 + j));
    g_signal_connect(w, "changed", G_CALLBACK(preset_click), p);
}
static void brush_presets(Inspector *p, GtkWidget *box) {
    GtkWidget *line = put(box, row(5), 0);
    GtkWidget *slot = p->slot = put(line, gtk_combo_box_text_new(), 1);
    for (int i = 0; i < 8; i++) {
        char title[70];
        g_snprintf(title, sizeof title, "%s %d", T("預設組", "プリセット", "Preset", "预设", "프리셋"),
                   i + 1);
        gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(slot), title);
    }
    gtk_combo_box_set_active(GTK_COMBO_BOX(slot), 0);
    g_signal_connect(slot, "changed", G_CALLBACK(preset_click), p);
    const int op[] = {940, 941, 942, 420};
    const char *titles[] = {T("儲存", "保存", "Save", "保存", "저장"),
                            T("套用", "適用", "Apply", "应用", "적용"),
                            T("刪除", "削除", "Remove", "删除", "삭제"),
                            T("回到預設", "初期化", "Reset brush", "恢复预设", "초기화")};
    for (int j = 0; j < 4; j++) {
        GtkWidget *w = put(line, gtk_button_new_with_label(titles[j]), 0);
        if (j == 1)
            p->load = w;
        if (j == 2)
            p->remove = w;
        g_object_set_data(G_OBJECT(w), "op", GINT_TO_POINTER(op[j]));
        g_signal_connect(w, "clicked", G_CALLBACK(preset_click), p);
    }
}
static int inspector_section(int op) {
    if (op >= 1100 && op < 1200)
        return PANEL_GEOMETRY;
    if (op == 42 || (op >= 1200 && op < 1300))
        return PANEL_FILL;
    if (op >= 1400 && op < 1500)
        return PANEL_COLOR;
    if (op >= 1500 && op < 1600)
        return PANEL_RULER;
    return 0;
}
static const char *inspector_name(int id) {
    switch (id) {
    case PANEL_GEOMETRY:
        return T("畫布與變形", "キャンバスと変形", "Canvas and transform", "画布与变形",
                 "캔버스 및 변형");
    case PANEL_FILL:
        return T("填色與參照", "塗りつぶしと参照", "Fill and reference", "填充与参考",
                 "채우기 및 참조");
    case PANEL_COLOR:
        return T("色環與曲線", "カラーサークルとトーンカーブ", "Color and curves", "色环与曲线",
                 "색상 및 곡선");
    case PANEL_RULER:
        return T("對稱與透視尺", "対称定規とパース定規", "Symmetry and perspective", "对称与透视尺",
                 "대칭 및 투시자");
    default:
        return T("筆刷編輯器", "ブラシエディター", "Brush editor", "画笔编辑器", "브러시 편집기");
    }
}
static gboolean create_inspector(Inspector *p, int id, int launch, int arg) {
    if (!(iw_panel_state(a.doc, 0) & 128))
        return FALSE;
    if (launch) {
        Json *desc = row_for(settings_catalog, launch, arg);
        if (!desc || !iw_panel_dispatch(a.doc, number(desc, "slot", 0), arg, NULL))
            return FALSE;
    }
    p->sync = TRUE;
    p->brush = id == PANEL_BRUSH;
    p->preview_id = id == PANEL_GEOMETRY ? 1100 : id == PANEL_COLOR ? 1400 : 0;
    p->rows = g_ptr_array_new_with_free_func(g_free);
    p->dialog = editor_dialog(inspector_name(id), p->preview_id ? 955 : p->brush ? 650 : 556, 566);
    GtkWidget *body = gtk_dialog_get_content_area(GTK_DIALOG(p->dialog));
    GtkWidget *group = put(body, p->brush ? col(8) : row(10), 1);
    if (p->brush || p->preview_id) {
        p->preview = put(group, gtk_drawing_area_new(), !p->brush);
        gtk_widget_set_size_request(p->preview, p->brush ? 224 : 315, p->brush ? 84 : 260);
        g_signal_connect(p->preview, "draw", G_CALLBACK(panel_image), p);
        if (!p->brush) {
            gtk_widget_add_events(p->preview, GDK_BUTTON_PRESS_MASK | GDK_BUTTON_RELEASE_MASK |
                                                  GDK_BUTTON1_MOTION_MASK);
            g_signal_connect(p->preview, "event", G_CALLBACK(panel_pointer), p);
        }
    }
    GtkWidget *options = put(group, col(6), p->brush || !p->preview_id);
    if (p->preview_id)
        gtk_widget_set_size_request(options, 354, -1);
    if (p->brush)
        brush_presets(p, options);
    p->pages = put(options, gtk_notebook_new(), 1);
    gtk_notebook_set_scrollable(GTK_NOTEBOOK(p->pages), TRUE);
    if (p->brush)
        gtk_notebook_set_tab_pos(GTK_NOTEBOOK(p->pages), GTK_POS_LEFT);
    Json *catalog = p->brush ? brush_catalog : settings_catalog;
    const char *prior = NULL;
    GtkWidget *section = NULL;
    for (size_t i = 0; i < array_size(catalog); i++) {
        Json *r = element(catalog, i);
        int op = number(r, "op", 0);
        if (!p->brush && inspector_section(op) != id)
            continue;
        const char *name = word(r, "group");
        if (!same(prior, name)) {
            section = editor_page(p->pages, name);
            prior = name;
            if (p->brush && number(r, "page", -1) == 0) {
                GtkWidget *new_row = put(section, row(6), 0);
                put(new_row,
                    label(T("筆刷尺寸", "ブラシサイズ", "Brush size", "画笔大小", "브러시 크기")), 0);
                put(new_row, gtk_spin_button_new(gtk_range_get_adjustment(GTK_RANGE(a.size)), 1, 0), 1);
                put(new_row, label(T("不透明度", "不透明度", "Opacity", "不透明度", "불투명도")), 0);
                put(new_row, gtk_spin_button_new(gtk_range_get_adjustment(GTK_RANGE(a.opacity)), 1, 0),
                    1);
            }
        }
        if (p->brush && (op == 913 || op == 925))
            material_control(p, section, op == 925);
        control(p, section, r);
    }
    if (gtk_notebook_get_n_pages(GTK_NOTEBOOK(p->pages)) == 1)
        gtk_notebook_set_show_tabs(GTK_NOTEBOOK(p->pages), FALSE);
    p->warning = put(body, label(""), 0);
    gtk_widget_set_name(p->warning, "warning");
    gtk_widget_show_all(p->dialog);
    if (p->brush) {
        g_signal_connect_swapped(a.size, "value-changed", G_CALLBACK(gtk_widget_queue_draw),
                                 p->preview);
        g_signal_connect_swapped(a.opacity, "value-changed", G_CALLBACK(gtk_widget_queue_draw),
                                 p->preview);
        iw_action(a.doc, 948, a.curve);
    }
    editor_sync(p);
    return TRUE;
}
static void close_inspector(Inspector *p) {
    if (p->brush) {
        g_signal_handlers_disconnect_by_data(a.size, p->preview);
        g_signal_handlers_disconnect_by_data(a.opacity, p->preview);
    }
    p->sync = TRUE;
    gtk_widget_destroy(p->dialog);
    g_ptr_array_unref(p->rows);
    finish_tool_change();
}
static void editor(int id, int launch, int arg) {
    Inspector p = {0};
    if (!create_inspector(&p, id, launch, arg)) {
        note(inapplicable());
        return;
    }
    for (;;) {
        gtk_dialog_run(GTK_DIALOG(p.dialog));
        if (p.brush || iw_panel_leave(a.doc, FALSE))
            break;
        if (ask(T("放棄變更？", "変更を破棄しますか？", "Discard changes?", "放弃更改？",
                  "변경 사항을 버릴까요?"),
                inspector_name(id), T("放棄", "破棄", "Discard", "放弃", "버리기")) &&
            iw_panel_leave(a.doc, TRUE))
            break;
        p.moving = FALSE;
        editor_sync(&p);
    }
    close_inspector(&p);
}
static void open_panel_command(int op) {
    if (op >= GEOMETRY_BASE && op <= GEOMETRY_BASE + 6)
        editor(PANEL_GEOMETRY, 1100, op - GEOMETRY_BASE);
    else if (op == OPEN_CURVE || op == EDIT_CURVE)
        editor(PANEL_COLOR, 1420, op == EDIT_CURVE);
    else
        editor(op, 0, 0);
}
static void geometry_menu(GtkWidget *bar) {
    GtkWidget *m = menu(bar, T("畫布", "キャンバス", "Canvas", "画布", "캔버스"));
    for (int i = 1; i <= 6; i++)
        menu_item(m, word(row_for(settings_catalog, 1100, i), "title"), GEOMETRY_BASE + i);
    menu_item(m, inspector_name(PANEL_RULER), PANEL_RULER);
}
