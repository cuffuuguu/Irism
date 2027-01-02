#include "colour-pad.inc"
#include "layouts.inc"
static char *artist_read(int kind) {
    size_t n = iw_artist_data(a.doc, kind, NULL, 0);
    if (!n || n > 4 * 1024 * 1024)
        return NULL;
    guint8 *buf = g_malloc0(n + 1);
    if (iw_artist_data(a.doc, kind, buf, n + 1) != n || !g_utf8_validate((char *)buf, n, NULL)) {
        g_free(buf);
        return NULL;
    }
    return (char *)buf;
}
static void artist_persist(void) {
    if (!a.doc || !preferences || !profile)
        return;
    char *state = artist_read(2);
    if (state) {
        g_key_file_set_string(preferences, "artist", "library", state);
        g_free(state);
        store_settings();
    }
}
static void artist_recall(void) {
    if (!preferences || !a.doc)
        return;
    char *state = g_key_file_get_string(preferences, "artist", "library", NULL);
    if (state && strlen(state) <= 4 * 1024 * 1024 && !I(2140))
        iw_artist_restore(a.doc, (const guint8 *)state, strlen(state));
    g_free(state);
    if (g_key_file_has_key(preferences, "artist", "budget", NULL))
        iw_action(a.doc, 2150, preference("artist", "budget", 2048, 512, 32768));
}
typedef struct {
    void *snapshot;
    char *target, *indices;
} CompJob;
static void comp_free(gpointer data) {
    CompJob *job = data;
    g_free(job->target);
    g_free(job->indices);
    g_free(job);
}
static void comp_worker(GTask *task, gpointer obj, gpointer payload, GCancellable *cancel) {
    (void)obj;
    (void)cancel;
    CompJob *job = payload;
    g_task_return_boolean(task, iw_artist_export(job->snapshot, job->target, job->indices));
}
static void exported(GObject *obj, GAsyncResult *result, gpointer unused) {
    (void)obj;
    (void)unused;
    exporting = FALSE;
    CompJob *job = g_task_get_task_data(G_TASK(result));
    gboolean ok = g_task_propagate_boolean(G_TASK(result), NULL);
    note(ok ? job->target
            : T("輸出失敗，請另選新檔名", "書き出せません。別のファイル名を選択してください",
                "Export failed. Try a new file name", "导出失败，请另选新文件名",
                "내보내지 못했습니다. 새 파일 이름을 선택하세요"));
}
static void comp_export(const char *indices) {
    if (exporting) {
        note(T("輸出中…", "書き出し中…", "Exporting…", "导出中…", "내보내는 중…"));
        return;
    }
    char *path = choose(TRUE, "Irism-PNG.zip", "*.zip");
    if (!path)
        return;
    if (!ends(path, ".zip")) {
        char *next = g_strconcat(path, ".zip", NULL);
        g_free(path);
        path = next;
    }
    if (g_file_test(path, G_FILE_TEST_EXISTS)) {
        note(T("請另選新檔名", "別のファイル名を選択してください", "Choose a new file name",
               "请另选新文件名", "새 파일 이름을 선택하세요"));
        g_free(path);
        return;
    }
    void *copy = gw_snapshot(a.doc);
    if (!copy) {
        g_free(path);
        note(inapplicable());
        return;
    }
    CompJob *job = g_new0(CompJob, 1);
    job->snapshot = copy;
    job->target = path;
    job->indices = g_strdup(indices);
    GTask *task = g_task_new(NULL, NULL, exported, NULL);
    g_task_set_task_data(task, job, comp_free);
    exporting = TRUE;
    g_task_run_in_thread(task, comp_worker);
    g_object_unref(task);
    note(T("輸出中…", "書き出し中…", "Exporting…", "导出中…", "내보내는 중…"));
}
static void catalog_click(GtkWidget *w, gpointer data) {
    gtk_dialog_response(GTK_DIALOG(data), GPOINTER_TO_INT(g_object_get_data(G_OBJECT(w), "answer")));
}
static GtkWidget *catalog_button(GtkWidget *d, GtkWidget *line, const char *name, int id) {
    GtkWidget *w = put(line, gtk_button_new_with_label(name), 1);
    g_object_set_data(G_OBJECT(w), "answer", GINT_TO_POINTER(id));
    g_signal_connect(w, "clicked", G_CALLBACK(catalog_click), d);
    return w;
}
static void catalog_panel(gboolean macro) {
    const char *title = macro ? macro_title() : comp_title();
    GtkWidget *d = editor_dialog(title, 540, 440),
              *box = put(gtk_dialog_get_content_area(GTK_DIALOG(d)), col(8), 1);
    GtkWidget *choice = put(box, gtk_combo_box_text_new(), 0);
    GtkWidget *name = put(box, gtk_entry_new(), 0);
    gtk_entry_set_placeholder_text(GTK_ENTRY(name), T("名稱", "名前", "Name", "名称", "이름"));
    gtk_entry_set_max_length(GTK_ENTRY(name), 48);
    GtkWidget *line = put(box, row(5), 0);
    GtkWidget *add = catalog_button(
        d, line,
        T("記錄目前顯示", "現在の表示を記録", "Save visibility", "记录当前显示", "현재 표시 저장"), 1);
    GtkWidget *play = catalog_button(d, line,
                                     macro ? T("播放", "再生", "Play", "播放", "실행")
                                           : T("套用", "適用", "Apply", "应用", "적용"),
                                     2);
    GtkWidget *remove = catalog_button(d, line, T("刪除", "削除", "Delete", "删除", "삭제"), 3);
    GtkWidget *more =
        macro
            ? catalog_button(
                  d, line, T("放棄錄製", "記録を破棄", "Discard recording", "放弃录制", "기록 취소"), 5)
            : catalog_button(d, line, T("更名", "名前変更", "Rename", "重命名", "이름 변경"), 4);
    GtkWidget *batch = NULL;
    if (!macro) {
        batch = put(box, row(5), 0);
        catalog_button(d, batch,
                       T("匯出所選 PNG", "選択した PNG を出力", "Selected PNG", "导出所选 PNG",
                         "선택 PNG 내보내기"),
                       6);
        catalog_button(
            d, batch,
            T("全部匯出 PNG", "すべて PNG で出力", "All PNGs", "全部导出 PNG", "모두 PNG로 내보내기"),
            7);
    }
    GtkWidget *status = put(box, label(""), 0), *error = put(box, label(""), 0);
    gtk_widget_show_all(d);
    int index = 0;
    for (;;) {
        gboolean recording = macro && I(2140);
        char *json = artist_read(macro ? 1 : 0);
        Json *rows = json ? json_tokener_parse(json) : NULL;
        gtk_combo_box_text_remove_all(GTK_COMBO_BOX_TEXT(choice));
        int count = array_size(rows);
        for (int i = 0; i < count; i++)
            gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(choice),
                                           json_object_get_string(element(rows, i)));
        gtk_combo_box_set_active(GTK_COMBO_BOX(choice), count ? CLAMP(index, 0, count - 1) : -1);
        if (rows)
            json_object_put(rows);
        g_free(json);
        gtk_widget_set_sensitive(play, count && !recording);
        gtk_widget_set_sensitive(remove, count && !recording);
        gtk_widget_set_sensitive(more, macro ? recording : count > 0);
        if (batch)
            gtk_widget_set_sensitive(batch, count > 0 && !exporting);
        if (macro) {
            gtk_button_set_label(
                GTK_BUTTON(add),
                recording
                    ? T("結束並儲存", "停止して保存", "Stop and save", "结束并保存", "중지 및 저장")
                    : T("開始錄製", "記録開始", "Record", "开始录制", "기록 시작"));
            char *text =
                g_strdup_printf("%s %d    %s %d", T("步驟", "手順", "Steps", "步骤", "단계"), I(2141),
                                T("略過", "スキップ", "Skipped", "跳过", "건너뜀"), I(2145));
            gtk_label_set_text(GTK_LABEL(status), text);
            g_free(text);
        }
        int answer = gtk_dialog_run(GTK_DIALOG(d));
        if (answer < 1)
            break;
        index = gtk_combo_box_get_active(GTK_COMBO_BOX(choice));
        gboolean ok = FALSE;
        if (answer >= 6) {
            char *which = answer == 6 ? g_strdup_printf("%d", index) : g_strdup("");
            gtk_widget_destroy(d);
            comp_export(which);
            g_free(which);
            return;
        }
        if (answer == 3 && !ask(title,
                                T("刪除所選項目？", "選択項目を削除しますか？", "Delete this item?",
                                  "删除所选项目？", "이 항목을 삭제할까요?"),
                                T("刪除", "削除", "Delete", "删除", "삭제")))
            continue;
        if (macro) {
            if (answer == 1 && !recording) {
                if (iw_action(a.doc, 2140, 0)) {
                    note(T("錄製中 · 再開啟自動動作以儲存", "記録中 · オートアクションから保存",
                           "Recording · reopen Auto actions to save", "录制中 · 再次打开自动动作以保存",
                           "기록 중 · 오토 액션을 다시 열어 저장하세요"));
                    break;
                }
            } else if (answer == 1)
                ok = iw_command(a.doc, 2141, 0, nc_text(name));
            else if (answer == 2)
                ok = iw_action(a.doc, 2143, index);
            else if (answer == 3)
                ok = iw_action(a.doc, 2144, index);
            else if (answer == 5)
                ok = iw_action(a.doc, 2142, 0);
            if (ok && answer != 2)
                artist_persist();
        } else
            ok = iw_command(a.doc, 2129 + answer, MAX(0, index), nc_text(name));
        gtk_label_set_text(GTK_LABEL(error), ok ? "" : inapplicable());
        if (!ok)
            continue;
        if (answer == 1) {
            index = I(macro ? 2142 : 2130) - 1;
            gtk_entry_set_text(GTK_ENTRY(name), "");
        }
        if (answer == 2 || !macro)
            update(TRUE);
    }
    gtk_widget_destroy(d);
}
static char *pick_folder(const char *title) {
    GtkWidget *d = gtk_file_chooser_dialog_new(
        title, GTK_WINDOW(a.win), GTK_FILE_CHOOSER_ACTION_SELECT_FOLDER, L("取消"), GTK_RESPONSE_CANCEL,
        T("選取", "選択", "Select", "选择", "선택"), GTK_RESPONSE_ACCEPT, NULL);
    char *path = gtk_dialog_run(GTK_DIALOG(d)) == GTK_RESPONSE_ACCEPT
                     ? gtk_file_chooser_get_filename(GTK_FILE_CHOOSER(d))
                     : NULL;
    gtk_widget_destroy(d);
    return path;
}
static const char *runtime_title(void) {
    return T("參考庫與記憶體", "参照ライブラリとメモリ", "Reference library & memory", "参考库与内存",
             "참조 라이브러리와 메모리");
}
static void runtime_prefs(void) {
    GtkWidget *d = apply_dialog(runtime_title());
    GtkWidget *box = put(gtk_dialog_get_content_area(GTK_DIALOG(d)), col(8), 1);
    GtkWidget *memory =
        number_input(box, T("預算 (MiB)", "上限 (MiB)", "Budget (MiB)", "预算 (MiB)", "제한 (MiB)"),
                     512, 32768, I(2150));
    GtkWidget *status = put(box, label(""), 0);
    GtkWidget *state = put(box, label(""), 0);
    gtk_label_set_ellipsize(GTK_LABEL(state), PANGO_ELLIPSIZE_MIDDLE);
    gtk_label_set_max_width_chars(GTK_LABEL(state), 56);
    GtkWidget *row1 = put(box, row(6), 0);
    catalog_button(d, row1, T("釋放快取", "キャッシュを解放", "Trim caches", "释放缓存", "캐시 비우기"),
                   1);
    catalog_button(d, row1,
                   T("載入參考庫…", "ライブラリを読み込む…", "Load library…", "加载参考库…",
                     "라이브러리 불러오기…"),
                   2);
    GtkWidget *off = catalog_button(d, row1, T("卸載", "解除", "Unload", "卸载", "해제"), 3);
    GtkWidget *download = catalog_button(d, box, atlas_size(), 4);
    gtk_widget_set_sensitive(download, profile != NULL);
    guint progress = g_timeout_add(450, atlas_progress, download);
    gtk_widget_show_all(d);
    for (;;) {
        atlas_progress(download);
        gtk_widget_set_sensitive(off, I(2160) != 0);
        char *used = g_strdup_printf(
            "%s %d MiB", T("預估用量", "推定使用量", "Estimated use", "估计用量", "예상 사용량"),
            I(2151));
        gtk_label_set_text(GTK_LABEL(status), used);
        g_free(used);
        char *data = artist_read(4);
        gtk_label_set_text(GTK_LABEL(state), data ? data : "—");
        gtk_widget_set_tooltip_text(state, data);
        g_free(data);
        int answer = gtk_dialog_run(GTK_DIALOG(d));
        if (answer == GTK_RESPONSE_OK) {
            gtk_spin_button_update(GTK_SPIN_BUTTON(memory));
            int budget = gtk_spin_button_get_value_as_int(GTK_SPIN_BUTTON(memory));
            if (iw_action(a.doc, 2150, budget)) {
                g_key_file_set_integer(preferences, "artist", "budget", budget);
                store_settings();
                break;
            }
            gtk_label_set_text(GTK_LABEL(status), inapplicable());
            continue;
        }
        if (answer < 1)
            break;
        if (answer == 1) {
            iw_action(a.doc, 2152, 0);
            invalidate_frame();
            redraw();
        }
        if (answer == 2) {
            char *path = pick_folder(runtime_title());
            if (path && !atlas_attach(path)) {
                GtkWidget *error = gtk_message_dialog_new(
                    GTK_WINDOW(d), GTK_DIALOG_MODAL, GTK_MESSAGE_WARNING, GTK_BUTTONS_CLOSE, "%s",
                    T("找不到有效參考庫", "有効なライブラリがありません",
                      "No valid library in this folder", "未找到有效参考库",
                      "유효한 라이브러리가 없습니다"));
                gtk_dialog_run(GTK_DIALOG(error));
                gtk_widget_destroy(error);
            }
            g_free(path);
        }
        if (answer == 3 && iw_command(a.doc, 2160, 1, "")) {
            g_key_file_remove_key(preferences, "artist", "atlas", NULL);
            store_settings();
        }
        if (answer == 4)
            atlas_toggle();
    }
    g_source_remove(progress);
    gtk_widget_destroy(d);
}
static void artist_command(int op) {
    switch (op) {
    case DESK_LAYOUT:
        layout_open();
        break;
    case QUICK_ACCESS:
        quick_access();
        break;
    case GLAZE_LAYER:
        edit_glaze();
        break;
    case TONE_INTERMEDIATE:
    case TONE_SIMILAR:
    case MIX_PAD:
        open_pad(op - TONE_INTERMEDIATE);
        break;
    case LAYER_COMPS:
    case MACROS:
        catalog_panel(op == MACROS);
        break;
    case RUNTIME_PREFS:
        runtime_prefs();
        break;
    }
}
