// Explicit opt-in only. No request is made by loading settings or opening the panel.
static GCancellable *atlas_cancel;
static gint atlas_verified;
static gboolean atlas_exiting;
static const char *atlas_size(void) {
    return T("下載參考庫 · 8.43 GB", "参照ライブラリをダウンロード · 8.43 GB",
             "Download references · 8.43 GB", "下载参考库 · 8.43 GB",
             "참조 라이브러리 다운로드 · 8.43 GB");
}
static bool atlas_sha(void *ctx, const uint8_t *data, size_t n, uint8_t *out) {
    (void)ctx;
    GChecksum *sum = g_checksum_new(G_CHECKSUM_SHA256);
    if (!sum)
        return false;
    g_checksum_update(sum, data, n);
    gsize size = 32;
    g_checksum_get_digest(sum, out, &size);
    g_checksum_free(sum);
    return size == 32;
}
static gboolean atlas_range(const uint64_t span[4], GCancellable *cancel, guint8 *bytes) {
    guint64 volume = span[0], start = span[1], len = span[2];
    if (!volume || volume > 5 || !len || len > 16 * 1024 * 1024 || start >= 1700000000 ||
        start + len > 1700000000)
        return FALSE;
    char range[64], url[192];
    g_snprintf(range, sizeof range, "%" G_GUINT64_FORMAT "-%" G_GUINT64_FORMAT, start, start + len - 1);
    g_snprintf(
        url, sizeof url,
        "https://github.com/cuffuuguu/Irism/releases/download/reference-data1/Irism-reference-data1-%02d.bin",
        (int)volume);
    GSubprocess *proc = g_subprocess_new(
        G_SUBPROCESS_FLAGS_STDOUT_PIPE | G_SUBPROCESS_FLAGS_STDERR_SILENCE, NULL, "/usr/bin/curl",
        "--disable", "--fail", "--silent", "--location", "--max-redirs", "5", "--proto", "=https",
        "--proto-redir", "=https", "--connect-timeout", "12", "--max-time", "300", "--speed-time", "45",
        "--speed-limit", "1", "--range", range, "--user-agent", "Irism-Linux-References", "--", url,
        NULL);
    if (!proc)
        return FALSE;
    gulong handler = g_cancellable_connect(cancel, G_CALLBACK(abort_transfer), proc, NULL);
    GInputStream *stream = g_subprocess_get_stdout_pipe(proc);
    guint8 extra;
    gsize received = 0;
    gboolean ok = g_input_stream_read_all(stream, bytes, len, &received, cancel, NULL) &&
                  received == len && g_input_stream_read(stream, &extra, 1, cancel, NULL) == 0;
    if (!ok)
        g_subprocess_force_exit(proc);
    gboolean exited = g_subprocess_wait_check(proc, NULL, NULL);
    g_cancellable_disconnect(cancel, handler);
    g_object_unref(proc);
    return ok && exited && !g_cancellable_is_cancelled(cancel);
}
static void atlas_worker(GTask *task, gpointer object, gpointer data, GCancellable *cancel) {
    (void)object;
    void *job = iw_atlas_open(data);
    gboolean ok = FALSE;
    guint8 *buf = g_try_malloc(16 * 1024 * 1024);
    uint64_t span[4] = {0};
    if (job && buf && iw_atlas_set_sha256(job, atlas_sha, NULL)) {
        gboolean space_checked = FALSE;
        while (!g_cancellable_is_cancelled(cancel)) {
            int status = iw_atlas_next(job, span);
            if (status < 0)
                break;
            g_atomic_int_set(&atlas_verified, (gint)(span[3] / 1000000));
            if (status == 0) {
                ok = TRUE;
                break;
            }
            if (status == 2)
                continue;
            if (!space_checked) {
                GFile *folder = g_file_new_for_path(data);
                GFileInfo *info = g_file_query_filesystem_info(folder, G_FILE_ATTRIBUTE_FILESYSTEM_FREE,
                                                               cancel, NULL);
                g_object_unref(folder);
                if (info) {
                    gboolean enough =
                        !g_file_info_has_attribute(info, G_FILE_ATTRIBUTE_FILESYSTEM_FREE) ||
                        g_file_info_get_attribute_uint64(info, G_FILE_ATTRIBUTE_FILESYSTEM_FREE) >=
                            8432880846ULL - span[3] + 134217728;
                    g_object_unref(info);
                    if (!enough)
                        break;
                }
                space_checked = TRUE;
            }
            if (status != 1 || !atlas_range(span, cancel, buf) || !iw_atlas_write(job, buf, span[2]))
                break;
        }
    }
    if (job)
        iw_atlas_close(job);
    g_free(buf);
    g_task_return_boolean(task, ok);
}
static gboolean atlas_attach(const char *folder) {
    if (!folder || !iw_command(a.doc, 2160, 0, folder))
        return FALSE;
    g_key_file_set_string(preferences, "artist", "atlas", folder);
    store_settings();
    return TRUE;
}
static gboolean attach_when_idle(gpointer data) {
    if (atlas_exiting || !a.doc)
        return G_SOURCE_REMOVE;
    if (a.drag || a.choosing || sketch_active())
        return G_SOURCE_CONTINUE;
    note(atlas_attach(data) ? T("參考庫已就緒", "参照ライブラリを読み込みました", "References ready",
                                "参考库已就绪", "참조 라이브러리 준비 완료")
                            : inapplicable());
    return G_SOURCE_REMOVE;
}
static void atlas_finish(GObject *obj, GAsyncResult *result, gpointer user) {
    (void)obj;
    (void)user;
    GTask *task = G_TASK(result);
    gboolean ok = g_task_propagate_boolean(task, NULL);
    gboolean stopped = g_cancellable_is_cancelled(g_task_get_cancellable(task));
    g_clear_object(&atlas_cancel);
    if (atlas_exiting)
        return;
    if (ok)
        g_timeout_add_full(G_PRIORITY_DEFAULT, 150, attach_when_idle,
                           g_strdup(g_task_get_task_data(task)), g_free);
    else
        note(stopped
                 ? T("已暫停，下次可續傳", "一時停止しました。再開できます",
                     "Paused. You can resume later.", "已暂停，可继续下载",
                     "일시 정지됨. 나중에 이어받을 수 있습니다")
                 : T("下載中止。請檢查磁碟空間、網路或 curl。",
                     "空き容量、接続、curl を確認してください",
                     "Download stopped. Check storage, network and curl.",
                     "下载中止，请检查存储空间、网络或 curl。", "공간, 연결 및 curl을 확인하세요."));
}
static void atlas_stop(void) {
    if (atlas_cancel)
        g_cancellable_cancel(atlas_cancel);
}
static void atlas_toggle(void) {
    if (atlas_cancel) {
        atlas_stop();
        return;
    }
    if (!profile || atlas_exiting)
        return;
    if (!ask(atlas_size(),
             T("從 GitHub 下載光影與姿勢資料，供離線構圖。可暫停續傳。",
               "構図用の光とポーズのデータを GitHub から取得します。中断と再開が可能です。",
               "Download pose and lighting references from GitHub for offline composition. You can "
               "pause and resume.",
               "从 GitHub 下载光影和姿势数据，供离线构图。可暂停续传。",
               "오프라인 구도용 조명과 포즈 자료를 GitHub에서 내려받습니다. 일시 정지 및 이어받기가 "
               "가능합니다."),
             T("下載／續傳", "ダウンロード・再開", "Download / resume", "下载／续传",
               "다운로드 / 이어받기")))
        return;
    atlas_cancel = g_cancellable_new();
    g_atomic_int_set(&atlas_verified, 0);
    GTask *task = g_task_new(NULL, atlas_cancel, atlas_finish, NULL);
    g_task_set_task_data(task, g_build_filename(profile, "data1", NULL), g_free);
    g_task_run_in_thread(task, atlas_worker);
    g_object_unref(task);
}
static gboolean atlas_progress(gpointer user) {
    GtkWidget *btn = user;
    char *text = atlas_cancel ? g_strdup_printf("%s   %d / 8433 MB",
                                                T("暫停", "一時停止", "Pause", "暂停", "일시 정지"),
                                                g_atomic_int_get(&atlas_verified))
                              : g_strdup(atlas_size());
    gtk_button_set_label(GTK_BUTTON(btn), text);
    g_free(text);
    return G_SOURCE_CONTINUE;
}
static void atlas_restore(void) {
    if (!profile || !preferences || !a.doc)
        return;
    char *path = g_key_file_get_string(preferences, "artist", "atlas", NULL);
    if (path && g_path_is_absolute(path))
        iw_command(a.doc, 2160, 0, path);
    g_free(path);
}
