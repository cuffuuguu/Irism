// Use the shared UTF-16 layout planner for line breaks and alignment. Pango
// on this display supplies font fallback, shaping and a straight alpha mask.
static int32_t measure_text(void *context, const uint16_t *src, uint32_t length, int32_t *advance) {
    PangoLayout *layout = context;
    glong bytes = 0;
    char *utf = g_utf16_to_utf8(src, length, NULL, &bytes, NULL);
    if (!utf)
        return -1;
    pango_layout_set_text(layout, utf, bytes);
    int width = 0;
    pango_layout_get_pixel_size(layout, &width, NULL);
    if (advance) {
        PangoLayoutLine *line = pango_layout_get_line_readonly(layout, 0);
        if (!line) {
            g_free(utf);
            return -1;
        }
        glong count = g_utf8_strlen(utf, bytes);
        int *units = g_new0(int, count + 1);
        // Runs are in visual order, their offsets in source order (including RTL).
        for (GSList *n = line->runs; n; n = n->next) {
            PangoGlyphItem *run = n->data;
            int offset = g_utf8_pointer_to_offset(utf, utf + run->item->offset);
            if (offset >= 0 && offset + run->item->num_chars <= count)
                pango_glyph_item_get_logical_widths(run, utf, units + offset);
        }
        gint64 pos = 0;
        glong index = 0;
        for (uint32_t j = 0; j < length; j++) {
            if (index >= count) {
                g_free(units);
                g_free(utf);
                return -1;
            }
            if (src[j] >= 0xd800 && src[j] <= 0xdbff) {
                advance[j] = (int)(pos / PANGO_SCALE);
                continue;
            }
            pos += units[index++];
            advance[j] = (int)((pos + PANGO_SCALE - 1) / PANGO_SCALE);
        }
        g_free(units);
        if (length)
            advance[length - 1] = width;
    }
    g_free(utf);
    return width;
}
static gboolean insert_text(const char *value, const char *family, int size, int leading, int wrap,
                            int align, gboolean bold, gboolean italic, gboolean edit) {
    if (!value || !*value || strlen(value) > 32768 || !family || !*family)
        return FALSE;
    glong length = 0;
    gunichar2 *src = g_utf8_to_utf16(value, -1, NULL, &length, NULL);
    if (!src || length < 1 || length > 8192) {
        g_free(src);
        return FALSE;
    }
    PangoLayout *layout = gtk_widget_create_pango_layout(a.paper, "");
    pango_layout_set_single_paragraph_mode(layout, TRUE);
    PangoFontDescription *desc = pango_font_description_new();
    pango_font_description_set_family(desc, family);
    pango_font_description_set_absolute_size(desc, (double)size * PANGO_SCALE);
    pango_font_description_set_weight(desc, bold ? PANGO_WEIGHT_BOLD : PANGO_WEIGHT_NORMAL);
    pango_font_description_set_style(desc, italic ? PANGO_STYLE_ITALIC : PANGO_STYLE_NORMAL);
    pango_layout_set_font_description(layout, desc);
    PangoContext *ctx = pango_layout_get_context(layout);
    PangoFontMetrics *m = pango_context_get_metrics(ctx, desc, pango_context_get_language(ctx));
    int asc = PANGO_PIXELS_CEIL(pango_font_metrics_get_ascent(m));
    int descender = PANGO_PIXELS_CEIL(pango_font_metrics_get_descent(m));
    int32_t spec[] = {size, leading, wrap, align, asc, asc + descender, edit ? I(479) : 0};
    int32_t *plan = g_new0(int32_t, IW_TYPE_WORDS);
    size_t used = iw_type_plan(src, length, spec, layout, measure_text, plan, IW_TYPE_WORDS);
    gboolean ok = FALSE;
    g_free(src);
    pango_font_metrics_unref(m);
    pango_font_description_free(desc);
    if (used >= 3 && plan[0] > 0 && plan[1] > 0 && plan[0] <= 16777216 / plan[1]) {
        int w = plan[0], h = plan[1];
        size_t n = (size_t)w * h;
        cairo_surface_t *mask = cairo_image_surface_create(CAIRO_FORMAT_A8, w, h);
        cairo_t *draw = cairo_create(mask);
        cairo_set_source_rgba(draw, 1, 1, 1, 1);
        size_t j = 3;
        for (int k = 0; k < plan[2] && j + 3 <= used; k++) {
            int x = plan[j++], y = plan[j++], len = plan[j++];
            if (len < 1 || (size_t)len > used - j)
                break;
            gunichar2 *units = g_new(gunichar2, len);
            for (int z = 0; z < len; z++)
                units[z] = plan[j++];
            char *text = g_utf16_to_utf8(units, len, NULL, NULL, NULL);
            g_free(units);
            if (!text)
                break;
            pango_layout_set_text(layout, text, -1);
            g_free(text);
            cairo_move_to(draw, x, y - (double)pango_layout_get_baseline(layout) / PANGO_SCALE);
            pango_cairo_show_layout(draw, layout);
        }
        cairo_surface_flush(mask);
        if (j == used && cairo_status(draw) == CAIRO_STATUS_SUCCESS) {
            guint8 *data = cairo_image_surface_get_data(mask);
            int stride = cairo_image_surface_get_stride(mask);
            guint8 *buffer = g_try_malloc0_n(n, 4);
            if (buffer && data) {
                for (int y = 0; y < h; y++)
                    for (int x = 0; x < w; x++)
                        buffer[((size_t)y * w + x) * 4 + 3] = data[y * stride + x];
                char style[60];
                g_snprintf(style, sizeof style, "%d %d %d", wrap, align, italic ? 1 : 0);
                ok = iw_command(a.doc, 470, size, family) && iw_action(a.doc, 471, bold ? 1 : 0) &&
                     iw_action(a.doc, edit ? 474 : 473, 0) && iw_command(a.doc, 475, leading, style) &&
                     iw_place_rgba(a.doc, buffer, n * 4, w, h, G_MININT32, G_MININT32, value);
            }
            g_free(buffer);
        }
        cairo_destroy(draw);
        cairo_surface_destroy(mask);
    }
    g_object_unref(layout);
    g_free(plan);
    if (ok)
        finish_tool_change();
    return ok;
}
static void text_editor(gboolean edit) {
    if (edit && !I(472)) {
        note(L("請選取可編輯的文字圖層，並確認圖層未鎖定。"));
        return;
    }
    GtkWidget *dialog = apply_dialog(edit ? L("編輯目前文字…") : L("新增文字…"));
    gtk_window_set_default_size(GTK_WINDOW(dialog), 470, 334);
    GtkWidget *box = gtk_dialog_get_content_area(GTK_DIALOG(dialog));
    GtkWidget *top = put(box, row(3), 0);
    gunichar2 name[512] = {0};
    size_t n = edit ? iw_type_family(a.doc, name, 512) : 0;
    char *fam = n && n < 512 ? g_utf16_to_utf8(name, n, NULL, NULL, NULL) : NULL;
    GtkWidget *font = put(top, gtk_font_button_new(), 1);
    char *initial = g_strdup_printf("%s 12", fam && *fam ? fam : "Sans");
    g_free(fam);
    gtk_font_chooser_set_font(GTK_FONT_CHOOSER(font), initial);
    g_free(initial);
    gtk_font_button_set_show_size(GTK_FONT_BUTTON(font), FALSE);
    gtk_font_button_set_show_style(GTK_FONT_BUTTON(font), FALSE);
    gtk_font_chooser_set_level(GTK_FONT_CHOOSER(font), GTK_FONT_CHOOSER_LEVEL_FAMILY);
    GtkWidget *size = put(top, gtk_spin_button_new_with_range(4, 1024, 1), 0);
    gtk_spin_button_set_value(GTK_SPIN_BUTTON(size), edit ? I(473) : MAX(16, I(470)));
    put(top, label("px"), 0);
    GtkWidget *bold = put(top, gtk_check_button_new_with_label(L("粗體")), 0),
              *italic = put(top, gtk_check_button_new_with_label(L("斜體")), 0);
    gtk_toggle_button_set_active(GTK_TOGGLE_BUTTON(bold), edit ? I(474) : I(471));
    gtk_toggle_button_set_active(GTK_TOGGLE_BUTTON(italic), edit ? I(478) : 0);
    GtkWidget *view = gtk_text_view_new();
    gtk_text_view_set_wrap_mode(GTK_TEXT_VIEW(view), GTK_WRAP_WORD_CHAR);
    gtk_text_view_set_left_margin(GTK_TEXT_VIEW(view), 10);
    gtk_text_view_set_top_margin(GTK_TEXT_VIEW(view), 8);
    scroll(box, view, 132);
    GtkTextBuffer *buffer = gtk_text_view_get_buffer(GTK_TEXT_VIEW(view));
    if (edit) {
        size_t bytes = iw_text_content(a.doc, NULL, 0);
        char *old = g_malloc0(bytes + 1);
        if (iw_text_content(a.doc, (guint8 *)old, bytes + 1) != bytes) {
            g_free(old);
            gtk_widget_destroy(dialog);
            return;
        }
        gtk_text_buffer_set_text(buffer, old, -1);
        g_free(old);
    }
    GtkWidget *bottom = put(box, row(6), 0);
    put(bottom, label(L("行距 %")), 0);
    GtkWidget *leading = put(bottom, gtk_spin_button_new_with_range(50, 400, 5), 0);
    gtk_spin_button_set_value(GTK_SPIN_BUTTON(leading), edit ? I(475) : 125);
    put(bottom, label(T("換行寬度", "折り返し幅", "Wrap px", "换行宽度", "줄 너비")), 0);
    GtkWidget *wrap = put(bottom, gtk_spin_button_new_with_range(0, 32000, 1), 0);
    gtk_spin_button_set_value(GTK_SPIN_BUTTON(wrap), edit ? I(476) : 0);
    GtkWidget *align = put(bottom, gtk_combo_box_text_new(), 1);
    gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(align), L("左對齊"));
    gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(align),
                                   T("置中", "中央揃え", "Center", "居中", "가운데"));
    gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(align), L("右對齊"));
    gtk_combo_box_set_active(GTK_COMBO_BOX(align), edit ? I(477) : 0);
    GtkWidget *warning = put(box, label(""), 0);
    gtk_label_set_line_wrap(GTK_LABEL(warning), TRUE);
    gtk_widget_show_all(dialog);
    gtk_widget_grab_focus(view);
    while (gtk_dialog_run(GTK_DIALOG(dialog)) == GTK_RESPONSE_OK) {
        GtkTextIter x, y;
        gtk_text_buffer_get_bounds(buffer, &x, &y);
        char *text = gtk_text_buffer_get_text(buffer, &x, &y, TRUE);
        PangoFontDescription *desc = gtk_font_chooser_get_font_desc(GTK_FONT_CHOOSER(font));
        gboolean ok =
            desc && insert_text(text, pango_font_description_get_family(desc),
                                gtk_spin_button_get_value_as_int(GTK_SPIN_BUTTON(size)),
                                gtk_spin_button_get_value_as_int(GTK_SPIN_BUTTON(leading)),
                                gtk_spin_button_get_value_as_int(GTK_SPIN_BUTTON(wrap)),
                                gtk_combo_box_get_active(GTK_COMBO_BOX(align)),
                                gtk_toggle_button_get_active(GTK_TOGGLE_BUTTON(bold)),
                                gtk_toggle_button_get_active(GTK_TOGGLE_BUTTON(italic)), edit);
        if (desc)
            pango_font_description_free(desc);
        g_free(text);
        if (ok)
            break;
        gtk_label_set_text(GTK_LABEL(warning), edit ? L("請選取可編輯的文字圖層，並確認圖層未鎖定。")
                                                    : L("字圖過大，請減小字級或分成多層。"));
    }
    gtk_widget_destroy(dialog);
}
