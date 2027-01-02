// Independent canvas tools: drawing does not require a pose or a prompt.
// Inline and advanced views share one scene controller and inspector.
static struct {
    GtkWidget *prompt, *writing, *reference, *actions, *entry, *edit, *adjust, *generate, *amount, *add,
        *photo, *resume, *light;
    GtkWidget *actor_side, *strip, *modes[4], *done, *cancel;
    FigurePanel editor;
    gboolean active, expanded;
} sketch;
static struct {
    GtkWidget *bar, *paint, *brush, *diameter, *strength, *undo, *redo;
} clean;

static gboolean sketch_active(void) { return sketch.active; }
static void sketch_changed_document(void) {
    sketch.expanded = FALSE;
    if (sketch.entry)
        gtk_entry_set_text(GTK_ENTRY(sketch.entry), "");
}
static void sketch_state(GtkWidget *w, gboolean on) {
    GtkStyleContext *style = gtk_widget_get_style_context(w);
    if (on)
        gtk_style_context_add_class(style, "on");
    else
        gtk_style_context_remove_class(style, "on");
}
static void clean_refresh(void) {
    if (!clean.bar || !a.doc)
        return;
    gboolean show = !workspace_hidden && !sketch_active() && a.tool == SMART_CLEAN;
    gtk_widget_set_visible(clean.bar, show);
    gtk_widget_set_sensitive(clean.paint, !sketch_active() && I(393) != 0);
    sketch_state(clean.paint, show);
    if (!show)
        return;
    gboolean frozen = a.frozen;
    a.frozen = TRUE;
    gtk_range_set_value(GTK_RANGE(clean.diameter), I(379));
    gtk_range_set_value(GTK_RANGE(clean.strength), I(392));
    a.frozen = frozen;
    gtk_widget_set_sensitive(clean.undo, W(7));
    gtk_widget_set_sensitive(clean.redo, W(8));
}
static void clean_resize(int direction) {
    if (a.drag || !clean.diameter)
        return;
    int old = I(379);
    gtk_range_set_value(GTK_RANGE(clean.diameter), direction < 0 ? floor(old * .8) : ceil(old * 1.25));
}
static void sketch_refresh(void) {
    if (!sketch.actions || !a.doc || !sketch.strip)
        return;
    clean_refresh();
    gboolean active = sketch_active();
    gtk_widget_set_visible(sketch.actions, active || !workspace_hidden);
    gtk_widget_set_visible(sketch.prompt, active || (sketch.expanded && !workspace_hidden));
    gtk_widget_set_sensitive(sketch.writing, !active);
    sketch_state(sketch.writing, active || sketch.expanded);
    gtk_widget_set_visible(sketch.edit, !active && I(1661));
    gtk_widget_set_sensitive(sketch.adjust, active || I(1661));
    gtk_widget_set_sensitive(sketch.photo, !active);
    gtk_widget_set_visible(sketch.resume, I(430) > 0);
    gtk_widget_set_visible(sketch.strip, active);
    gtk_widget_set_visible(sketch.actor_side, active);
    gtk_widget_set_visible(left_side, !workspace_hidden && !active);
    gtk_widget_set_sensitive(book, !active);
    gtk_widget_set_sensitive(a.layer_box, !active);
    gtk_widget_set_sensitive(a.color, !active);
    gtk_widget_set_sensitive(ink_pair, !active);
    gtk_widget_set_sensitive(workspace_menu, !active);
    if (active) {
        gtk_widget_set_sensitive(a.undo, I(704) != 0);
        gtk_widget_set_sensitive(a.redo, I(705) != 0);
    }
}
static void sketch_mode(void) {
    if (!sketch_active())
        return;
    for (int k = 0; k < 4; k++)
        sketch_state(sketch.modes[k], k == I(709));
    gtk_widget_set_sensitive(a.undo, I(704) != 0);
    gtk_widget_set_sensitive(a.redo, I(705) != 0);
}
static void sketch_release(void) {
    FigurePanel *f = &sketch.editor;
    if (f->quiet)
        g_source_remove(f->quiet);
    f->quiet = 0;
    f->drag = FALSE;
    g_clear_object(&f->render);
    sketch.active = FALSE;
}
static void finish_rig_ui(gboolean paint) {
    sketch_release();
    sketch_refresh();
    if (paint) {
        if (a.tool != BRUSH || a.tip == 2 || (a.tip > 2 && a.tip < 6))
            select_row(13);
        clear_ink = FALSE;
        set_tool(BRUSH);
    }
    note("");
    finish_tool_change();
}
static gboolean sketch_finish(gboolean apply) {
    if (!sketch_active())
        return TRUE;
    if (a.drag)
        return FALSE;
    if (!iw_action(a.doc, apply ? 1662 : 703, 0)) {
        note(inapplicable());
        return FALSE;
    }
    finish_rig_ui(apply);
    return TRUE;
}
static gboolean begin_rig(gboolean edit) {
    if (!a.doc || a.drag || a.choosing)
        return FALSE;
    FigurePanel *f = &sketch.editor;
    if (sketch_active()) {
        if (!edit && iw_action(a.doc, 707, 0)) {
            figure_labels(f);
            figure_update(f, FALSE);
            return TRUE;
        }
        return edit;
    }
    if (!iw_action(a.doc, edit ? 1661 : 1660, 0)) {
        note(edit ? T("請選擇可編輯的 3D 人偶層。", "編集可能な3D人形レイヤーを選んでください。",
                      "Select an editable figure layer.", "请选择可编辑的 3D 人偶图层。",
                      "편집할 수 있는 인형 레이어를 선택하세요.")
                  : inapplicable());
        return FALSE;
    }
    sketch.active = TRUE;
    f->sync = TRUE;
    f->limb = 0;
    f->drag = FALSE;
    gtk_combo_box_set_active(GTK_COMBO_BOX(f->category), 0);
    iw_action(a.doc, 709, 0);
    iw_action(a.doc, 726, 1);
    figure_fill(f);
    sketch_refresh();
    note("");
    gtk_widget_grab_focus(a.paper);
    return TRUE;
}
static void sketch_inserted(gboolean reference) {
    // An accepted proposal replaces the uncommitted preview only after
    // the core has successfully written the requested layer.
    if (sketch_active() && !I(1660))
        finish_rig_ui(FALSE);
    else
        finish_tool_change();
    if (reference)
        begin_rig(TRUE);
}
static void sketch_select_layer(void) {
    if (!sketch_active() && I(1662) && I(1600) == 1)
        begin_rig(TRUE);
}
static gboolean sketch_paint(cairo_t *cr) {
    FigurePanel *f = &sketch.editor;
    int size = f->quiet
                   ? 512
                   : CLAMP((int)ceil(MAX(a.w, a.h) * a.scale * gtk_widget_get_scale_factor(a.paper)),
                           768, 1536);
    double ratio = (double)size / MAX(a.w, a.h);
    int w = MAX(1, lround(a.w * ratio)), h = MAX(1, lround(a.h * ratio));
    if (!f->render || gdk_pixbuf_get_width(f->render) != w || gdk_pixbuf_get_height(f->render) != h) {
        g_clear_object(&f->render);
        f->render = gdk_pixbuf_new(GDK_COLORSPACE_RGB, TRUE, 8, w, h);
        f->dirty = TRUE;
    }
    if (!f->render)
        return FALSE;
    if (f->dirty) {
        if (!iw_figure_canvas(a.doc, gdk_pixbuf_get_pixels(f->render), (size_t)w * h * 4, w, h)) {
            g_clear_object(&f->render);
            return FALSE;
        }
        f->dirty = FALSE;
    }
    cairo_scale(cr, (double)a.w / w, (double)a.h / h);
    gdk_cairo_set_source_pixbuf(cr, f->render, 0, 0);
    cairo_pattern_set_filter(cairo_get_source(cr), CAIRO_FILTER_BILINEAR);
    cairo_pattern_set_extend(cairo_get_source(cr), CAIRO_EXTEND_PAD);
    cairo_paint(cr);
    return TRUE;
}
static gboolean sketch_step(int phase, Pt p) {
    if (!sketch_active())
        return FALSE;
    FigurePanel *f = &sketch.editor;
    gboolean ok = iw_figure_drag(a.doc, phase, CLAMP(p.x / a.w, 0., 1.), CLAMP(p.y / a.h, 0., 1.));
    f->drag = ok && phase < 2;
    if (ok && phase == 0 && I(709) == 0) {
        int joint = I(730), category = joint == 3 ? 3 : 0;
        Json *limbs = field(pose_catalog, "limbJoints");
        for (int j = 0; j < 4; j++) {
            int first = json_object_get_int(element(limbs, j));
            if (joint == first || joint == first + 1) {
                category = 2;
                f->limb = j;
                break;
            }
        }
        f->sync = TRUE;
        gtk_combo_box_set_active(GTK_COMBO_BOX(f->category), category);
        figure_fill(f);
    } else if (phase != 1)
        figure_labels(f);
    if (phase != 1 || ok)
        figure_update(f, phase == 1);
    return ok;
}
static gboolean sketch_command(int op) {
    FigurePanel *f = &sketch.editor;
    if (op == 2 || op == 3) {
        if (iw_action(a.doc, op == 2 ? 704 : 705, 0)) {
            figure_labels(f);
            figure_update(f, FALSE);
        }
        return TRUE;
    }
    if (op == FIT || op == ZOOM_IN || op == ZOOM_OUT || op == RESET_ANGLE || op == 3100 || op == 3200 ||
        op == INLINE_RIG || op == REFERENCE_IMAGE || op == VALUE_STUDIES || op == COMPARE ||
        op == COMPOSE)
        return FALSE;
    if (op >= 3000 || op == SAVE || op == SAVE_AS) {
        return !sketch_finish(TRUE);
    }
    note(T("先套用或取消人偶編輯。", "人形の編集を確定またはキャンセルしてください。",
           "Apply or cancel figure edits first.", "先应用或取消人偶编辑。",
           "인형 편집을 적용하거나 취소하세요."));
    return TRUE;
}
static void sketch_commit(GtkWidget *w, gpointer data) {
    (void)w;
    sketch_finish(GPOINTER_TO_INT(data) != 0);
}
static void sketch_choose_mode(GtkWidget *w, gpointer data) {
    (void)w;
    int mode = GPOINTER_TO_INT(data);
    if (a.drag || !sketch_active())
        return;
    FigurePanel *f = &sketch.editor;
    int section = mode == 0 ? 0 : mode == 3 ? 5 : 4;
    f->sync = TRUE;
    gtk_combo_box_set_active(GTK_COMBO_BOX(f->category), section);
    iw_action(a.doc, 709, mode);
    figure_fill(f);
    gtk_widget_grab_focus(a.paper);
}
static GtkWidget *canvas_button(GtkWidget *parent, const char *title, GCallback fn, int value) {
    GtkWidget *w = put(parent, gtk_button_new_with_label(title), 0);
    g_signal_connect(w, "clicked", fn, GINT_TO_POINTER(value));
    gtk_widget_set_can_focus(w, FALSE);
    return w;
}
static void sketch_canvas_controls(void) {
    FigurePanel *f = &sketch.editor;
    GtkWidget *frame = sketch.strip = gtk_frame_new(NULL);
    gtk_overlay_add_overlay(GTK_OVERLAY(a.overlay), frame);
    gtk_widget_set_halign(frame, GTK_ALIGN_CENTER);
    gtk_widget_set_valign(frame, GTK_ALIGN_END);
    gtk_widget_set_margin_bottom(frame, 8);
    gtk_widget_set_name(frame, "rig-tools");
    GtkWidget *strip = col(2);
    gtk_container_add(GTK_CONTAINER(frame), strip);
    GtkWidget *modes = put(strip, row(2), 0);
    const char *names[] = {L("關節"), L("環繞鏡頭"), L("平移鏡頭"), L("光源")};
    for (int k = 0; k < 4; k++)
        sketch.modes[k] = canvas_button(modes, names[k], G_CALLBACK(sketch_choose_mode), k);
    GtkWidget *footer = put(strip, row(2), 0);
    button(footer, "edit-undo-symbolic", L("復原"), 2, 0);
    button(footer, "edit-redo-symbolic", L("重做"), 3, 0);
    put(footer, label(""), 1);
    sketch.cancel = canvas_button(footer, L("取消"), G_CALLBACK(sketch_commit), 0);
    sketch.done = canvas_button(
        footer, T("套用並繪圖", "確定して描く", "Apply and draw", "应用并绘图", "적용 후 그리기"),
        G_CALLBACK(sketch_commit), 1);
    gtk_widget_set_name(sketch.done, "rig-apply");
    GtkWidget *side = sketch.actor_side = put(a.body, col(4), 0);
    gtk_box_reorder_child(GTK_BOX(a.body), side, 2);
    gtk_widget_set_size_request(side, 275, -1);
    GtkWidget *line = put(side, row(3), 0);
    put(line, label(L("人偶")), 1);
    f->sheet = a.win;
    f->view = a.paper;
    f->message = a.status;
    f->prompt = sketch.entry;
    fselect(f, line, 706, NULL, 0);
    fpush(f, line, "＋", 707, 0);
    fpush(f, line, "−", 708, 0);
    f->category = study_choices(side,
                                (const char *[]){L("姿勢"), L("體型"), L("手腳"), L("捏臉"), L("鏡頭"),
                                                 L("光源"), L("顯示"), L("衣著"), L("物件")},
                                9);
    f->body = col(4);
    f->controls = scroll(side, f->body, 140);
    f->base_count = f->count;
    g_signal_connect(f->category, "changed", G_CALLBACK(select_section), f);
    // These controls are shown by sketch_refresh only.
    gtk_widget_show_all(frame);
    gtk_widget_show_all(side);
    gtk_widget_set_no_show_all(frame, TRUE);
    gtk_widget_set_no_show_all(side, TRUE);
    gtk_widget_hide(frame);
    gtk_widget_hide(side);
}
static gboolean adjust_rig(const char *phrase) {
    if (!phrase || !*phrase || (!sketch_active() && !begin_rig(TRUE)))
        return FALSE;
    FigurePanel *f = &sketch.editor;
    gboolean ok = iw_command(a.doc, 727, 0, phrase);
    figure_labels(f);
    figure_update(f, FALSE);
    note(ok ? ""
            : T("無法套用這項調整，人偶未更動。", "この指示は適用できません。人形は変更していません。",
                "Could not apply the adjustment. Figure unchanged.", "无法应用这项调整，人偶未更改。",
                "조정을 적용할 수 없어 인형을 변경하지 않았습니다."));
    return ok;
}
static void submit_phrase(GtkWidget *w, gpointer data) {
    (void)w;
    if (a.drag || a.choosing || !a.doc)
        return;
    gboolean fresh = GPOINTER_TO_INT(data) != 0;
    char *text = g_strdup(gtk_entry_get_text(GTK_ENTRY(sketch.entry)));
    g_strstrip(text);
    if (!*text) {
        gtk_widget_grab_focus(sketch.entry);
        note(T("請輸入構圖或調整內容。", "構図や変更内容を入力してください。",
               "Enter a scene or an adjustment.", "请输入构图或调整内容。",
               "장면이나 변경 내용을 입력하세요."));
    } else if (fresh) {
        int count = 3 + gtk_combo_box_get_active(GTK_COMBO_BOX(sketch.amount));
        if (allow_study_reset() && suggest(text, count, TRUE)) {
            sketch_refresh();
            compare_cards();
            sketch_refresh();
        }
    } else if (adjust_rig(text)) {
        gtk_entry_set_text(GTK_ENTRY(sketch.entry), "");
        gtk_widget_grab_focus(a.paper);
    }
    g_free(text);
}
static void toggle_prompt(GtkWidget *w, gpointer unused) {
    (void)w;
    (void)unused;
    if (sketch_active())
        return;
    sketch.expanded = !sketch.expanded;
    sketch_refresh();
    gtk_widget_grab_focus(sketch.expanded ? sketch.entry : a.paper);
}
static void edit_current(GtkWidget *w, gpointer unused) {
    (void)w;
    (void)unused;
    begin_rig(TRUE);
}
static void clean_bar(GtkWidget *root) {
    GtkWidget *bar = clean.bar = put(root, row(6), 0);
    gtk_widget_set_name(bar, "canvas-actions");
    clean.brush = button(bar, NULL, L("畫筆"), 3000, 0);
    clean.diameter = slider(bar, T("筆徑", "ブラシ径", "Size", "笔径", "크기"), 379, 1, 256, 8);
    clean.strength = slider(bar, T("強度", "強さ", "Strength", "强度", "강도"), 392, 1, 100, 65);
    gtk_widget_set_size_request(clean.diameter, 136, -1);
    gtk_widget_set_size_request(clean.strength, 136, -1);
    put(bar, label(""), 1);
    clean.undo = button(bar, NULL, T("復原", "取り消し", "Undo", "撤销", "실행 취소"), 2, 0);
    clean.redo = button(bar, NULL, T("重做", "やり直し", "Redo", "重做", "다시 실행"), 3, 0);
}
static void sketch_bar(GtkWidget *root) {
    GtkWidget *bar = sketch.actions = put(root, row(3), 0);
    gtk_widget_set_name(bar, "canvas-actions");
    sketch.add =
        button(bar, NULL, T("＋ 3D 人偶", "＋ 3D人形", "＋ 3D figure", "＋ 3D 人偶", "＋ 3D 인형"),
               INLINE_RIG, 0);
    sketch.edit =
        canvas_button(bar, T("編輯人偶", "人形を編集", "Edit figure", "编辑人偶", "인형 편집"),
                      G_CALLBACK(edit_current), 0);
    sketch.photo =
        button(bar, NULL, T("照片姿勢", "写真からポーズ", "Photo pose", "照片姿势", "사진 포즈"),
               PHOTO_TO_POSE, 0);
    sketch.light =
        button(bar, NULL, T("明暗小稿", "明暗ラフ", "Value study", "明暗小稿", "명암 스케치"),
               VALUE_STUDIES, 0);
    sketch.reference =
        button(bar, NULL, T("參考圖片", "参考画像", "Reference", "参考图片", "참고 이미지"),
               REFERENCE_IMAGE, 0);
    sketch.writing = canvas_button(
        bar, T("文字構圖", "文章で構図", "Text to composition", "文字构图", "글로 구도 잡기"),
        G_CALLBACK(toggle_prompt), 0);
    put(bar, label(""), 1);
    clean.paint =
        button(bar, NULL, T("智慧清稿", "スマート清書", "Smart cleanup", "智能清稿", "스마트 선 정리"),
               3000 + SMART_CLEAN, 0);
    bar = sketch.prompt = put(root, row(5), 0);
    gtk_widget_set_name(bar, "canvas-actions");
    GtkWidget *input = sketch.entry = put(bar, gtk_entry_new(), 1);
    gtk_entry_set_max_length(GTK_ENTRY(input), 256);
    gtk_entry_set_width_chars(GTK_ENTRY(input), 9);
    gtk_entry_set_placeholder_text(GTK_ENTRY(input),
                                   T("描述畫面或調整內容…", "構図や変更したい部分を入力…",
                                     "Describe a scene or a change…", "描述画面或调整内容…",
                                     "장면이나 변경 사항을 입력하세요…"));
    sketch.adjust = canvas_button(
        bar, T("調整目前人偶", "今の人形を調整", "Adjust figure", "调整当前人偶", "현재 인형 조정"),
        G_CALLBACK(submit_phrase), 0);
    gtk_widget_set_tooltip_text(sketch.adjust, T("只修改目前的人偶", "現在の人形だけを変更",
                                                 "Adjust the current figure only", "只修改当前人偶",
                                                 "현재 인형만 변경"));
    const char *counts[] = {L("三張"), L("四張")};
    sketch.amount = study_choices(bar, counts, 2);
    sketch.generate = canvas_button(bar, T("重新生成", "再生成", "Regenerate", "重新生成", "다시 생성"),
                                    G_CALLBACK(submit_phrase), 1);
    gtk_widget_set_tooltip_text(sketch.generate, T("從頭產生構圖候選，選取後再插入。",
                                                   "新しい構図を比較してから追加します。",
                                                   "Compare new compositions before inserting one.",
                                                   "从头生成构图候选，选取后再插入。",
                                                   "새 구도를 비교한 뒤 선택하여 삽입합니다."));
    sketch.resume = button(bar, NULL, T("比較", "比較", "Compare", "比较", "비교"), COMPARE, 0);
    clean_bar(root);
}
static void value_studies(void) {
    const char *name = T("明暗小稿", "明暗ラフ", "Value studies", "明暗小稿", "명암 스케치");
    GtkWidget *dialog = gtk_dialog_new_with_buttons(
        name, GTK_WINDOW(a.win), GTK_DIALOG_MODAL, L("取消"), GTK_RESPONSE_CANCEL,
        T("從目前畫面", "現在のキャンバスから", "From canvas", "从当前画面", "현재 캔버스에서"), 1,
        T("從空白開始", "白紙から", "Start blank", "从空白开始", "빈 화면에서"), 2, NULL);
    if (I(456))
        gtk_dialog_add_button(GTK_DIALOG(dialog),
                              T("繼續編輯", "編集を続ける", "Resume", "继续编辑", "계속 편집"), 3);
    int choice = gtk_dialog_run(GTK_DIALOG(dialog));
    gtk_widget_destroy(dialog);
    if (choice < 1)
        return;
    if (choice != 3) {
        if (!allow_study_reset())
            return;
        if (!iw_action(a.doc, 456, choice - 1)) {
            note(inapplicable());
            return;
        }
    }
    compare_cards();
    sketch_refresh();
}
static gboolean ref_draw(GtkWidget *w, cairo_t *cr, gpointer data) {
    render_inside(cr, GDK_PIXBUF(data), 0, 0, gtk_widget_get_allocated_width(w),
                  gtk_widget_get_allocated_height(w));
    return TRUE;
}
static void free_reference(guchar *data, gpointer u) {
    (void)u;
    g_free(data);
}
static void reference_image(void) {
    char *file = choose(FALSE, NULL, "*.png *.jpg *.jpeg *.webp *.tif *.tiff");
    if (!file)
        return;
    guint8 *pixels = g_try_malloc0_n(1440 * 1440, 4);
    guint size = pixels ? iw_photo_decode(file, pixels, 1440 * 1440 * 4) : 0;
    if (!size) {
        g_free(pixels);
        g_free(file);
        note(L("無法讀取照片"));
        return;
    }
    int w = size >> 16, h = size & 65535;
    GdkPixbuf *image = gdk_pixbuf_new_from_data(pixels, GDK_COLORSPACE_RGB, TRUE, 8, w, h, w * 4,
                                                free_reference, NULL);
    char *name = g_path_get_basename(file);
    g_free(file);
    GtkWidget *win = gtk_window_new(GTK_WINDOW_TOPLEVEL);
    gtk_window_set_destroy_with_parent(GTK_WINDOW(win), TRUE);
    gtk_window_set_transient_for(GTK_WINDOW(win), GTK_WINDOW(a.win));
    gtk_window_set_title(GTK_WINDOW(win), name);
    g_free(name);
    gtk_window_set_default_size(GTK_WINDOW(win), CLAMP(w, 220, 540), CLAMP(h, 180, 540));
    GtkWidget *view = gtk_drawing_area_new();
    gtk_container_add(GTK_CONTAINER(win), view);
    g_object_set_data_full(G_OBJECT(view), "reference", image, g_object_unref);
    g_signal_connect(view, "draw", G_CALLBACK(ref_draw), image);
    gtk_widget_show_all(win);
}
