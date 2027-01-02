// Recovery folders are private to this profile. Never open an old session's
// recovery file in-place. Restored drafts have no associated document path.
static char *version_folder(void) {
    if (!profile)
        return NULL;
    char *path = g_build_filename(profile, "versions", NULL);
    if (g_mkdir_with_parents(path, 0700) != 0)
        g_clear_pointer(&path, g_free);
    return path;
}
static gboolean save_version(void) {
    char *folder = version_folder();
    if (!folder)
        return FALSE;
    char *uuid = g_uuid_string_random();
    char *base = a.filename ? g_path_get_basename(a.filename) : g_strdup("Irism");
    char *short_name = g_utf8_substring(base, 0, MIN(g_utf8_strlen(base, -1), 32));
    char *path = g_strdup_printf("%s/%s--%s.irsp", folder, short_name, uuid);
    gboolean ok = queue_save(VERSION_COPY, path, TRUE);
    if (!ok)
        note(
            T("無法儲存版本", "保存できません", "Version not saved", "无法保存版本", "버전 저장 실패"));
    g_free(folder);
    g_free(base);
    g_free(short_name);
    g_free(uuid);
    g_free(path);
    return ok;
}
typedef struct {
    char *path;
    gint64 time;
    gboolean draft;
} Past;
static void past_free(gpointer p) {
    Past *v = p;
    g_free(v->path);
    g_free(v);
}
static gint past_compare(gconstpointer x, gconstpointer y) {
    const Past *a1 = *(Past *const *)x, *b1 = *(Past *const *)y;
    if (a1->time != b1->time)
        return a1->time < b1->time ? 1 : -1;
    return g_strcmp0(a1->path, b1->path);
}
static gboolean available_draft(const char *folder, const char *item) {
    if (strlen(item) < 41 ||
        !(g_str_equal(item + 36, ".irsp") || g_str_equal(item + 36, ".irsp.pending") ||
          g_str_equal(item + 36, ".irsp.bak")))
        return FALSE;
    char id[37] = {0};
    memcpy(id, item, 36);
    if (!g_uuid_string_is_valid(id))
        return FALSE;
    char *lock = g_strdup_printf("%s/%s.lock", folder, id);
    int fd = g_open(lock, O_RDONLY | O_NOFOLLOW | O_CLOEXEC, 0);
    gboolean ready = fd >= 0 ? flock(fd, LOCK_EX | LOCK_NB) == 0 : errno == ENOENT;
    if (fd >= 0)
        close(fd);
    g_free(lock);
    return ready;
}
static void collect_past(GPtrArray *entries, const char *folder, gboolean draft) {
    if (!folder)
        return;
    GDir *d = g_dir_open(folder, 0, NULL);
    if (!d)
        return;
    const char *item;
    while ((item = g_dir_read_name(d))) {
        if (!g_utf8_validate(item, -1, NULL))
            continue;
        if (draft ? !available_draft(folder, item) : !ends(item, ".irsp"))
            continue;
        char *path = g_build_filename(folder, item, NULL);
        GStatBuf st;
        if (g_lstat(path, &st) != 0 || !S_ISREG(st.st_mode)) {
            g_free(path);
            continue;
        }
        Past *p = g_new0(Past, 1);
        p->path = path;
        p->time = st.st_mtime;
        p->draft = draft;
        g_ptr_array_add(entries, p);
    }
    g_dir_close(d);
}
static void show_history(void) {
    GPtrArray *list = g_ptr_array_new_with_free_func(past_free);
    collect_past(list, recovery_dir, TRUE);
    char *folder = version_folder();
    collect_past(list, folder, FALSE);
    g_free(folder);
    if (!list->len) {
        note(T("沒有待復原的草稿或歷史版本", "復元可能な原稿はありません",
               "No drafts or versions available", "暂无恢复文件或历史版本",
               "복구할 초안 또는 버전이 없습니다"));
        g_ptr_array_unref(list);
        return;
    }
    g_ptr_array_sort(list, past_compare);
    GtkWidget *d = gtk_dialog_new_with_buttons(
        T("版本與復原", "バージョンと復元", "Versions and recovery", "版本与恢复", "버전 및 복구"),
        GTK_WINDOW(a.win), GTK_DIALOG_MODAL, T("取消", "キャンセル", "Cancel", "取消", "취소"),
        GTK_RESPONSE_CANCEL, T("開啟副本", "コピーを開く", "Open copy", "打开副本", "사본 열기"),
        GTK_RESPONSE_OK, NULL);
    gtk_window_set_default_size(GTK_WINDOW(d), 550, 346);
    GtkWidget *items = gtk_list_box_new();
    scroll(gtk_dialog_get_content_area(GTK_DIALOG(d)), items, 200);
    for (guint i = 0; i < list->len; i++) {
        Past *p = g_ptr_array_index(list, i);
        GDateTime *time = g_date_time_new_from_unix_local(p->time);
        char *date = time ? g_date_time_format(time, "%Y-%m-%d  %H:%M:%S") : g_strdup("");
        char *base = g_path_get_basename(p->path);
        char *split = g_strrstr(base, "--");
        if (split)
            *split = 0;
        char *text = g_strdup_printf(
            "%s   ·   %s", date,
            p->draft
                ? (ends(base, ".bak")
                       ? T("前一份備份", "前のバックアップ", "Previous backup", "上次备份", "이전 백업")
                       : T("未完成的原稿", "復元用の原稿", "Recovery copy", "恢复副本", "복구 사본"))
                : base);
        GtkWidget *entry = label(text);
        gtk_widget_set_tooltip_text(entry, p->path);
        gtk_list_box_insert(GTK_LIST_BOX(items), entry, -1);
        if (time)
            g_date_time_unref(time);
        g_free(date);
        g_free(base);
        g_free(text);
    }
    gtk_list_box_select_row(GTK_LIST_BOX(items), gtk_list_box_get_row_at_index(GTK_LIST_BOX(items), 0));
    gtk_widget_show_all(d);
    if (gtk_dialog_run(GTK_DIALOG(d)) == GTK_RESPONSE_OK) {
        GtkListBoxRow *r = gtk_list_box_get_selected_row(GTK_LIST_BOX(items));
        if (r) {
            Past *p = g_ptr_array_index(list, gtk_list_box_row_get_index(r));
            void *doc = p->draft ? gw_open(p->path, FALSE) : iw_restore(p->path, FALSE);
            if (install(doc, NULL)) {
                a.dirty = TRUE;
                update(FALSE);
                note(T("已開啟復原副本，請另存新檔", "復元したコピーを別名で保存してください",
                       "Restored a copy. Save as a new file.", "已打开恢复副本，请另存为",
                       "복구한 사본을 새 파일로 저장하세요"));
            } else
                note(T("這個版本無法讀取", "読み込めませんでした", "Could not open this version",
                       "无法打开此版本", "버전을 열 수 없습니다"));
        }
    }
    gtk_widget_destroy(d);
    g_ptr_array_unref(list);
}
static void check_recovery(void) {
    if (!profile)
        return;
    GPtrArray *items = g_ptr_array_new_with_free_func(past_free);
    collect_past(items, recovery_dir, TRUE);
    if (items->len)
        note(T("有復原副本。檔案 → 版本與復原", "復元用の原稿があります。ファイル → バージョンと復元",
               "Recovery available · File → Versions and recovery", "可恢复草稿。文件 → 版本与恢复",
               "복구할 초안 있음 · 파일 → 버전 및 복구"));
    g_ptr_array_unref(items);
}
