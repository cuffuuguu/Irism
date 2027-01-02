#include <errno.h>
// Release metadata and archives come only from the fixed public distribution endpoint.
// The background worker owns no GTK objects, documents or preference paths.
#define RELEASES_URL "https://api.github.com/repos/cuffuuguu/Irism/releases?per_page=20"
typedef struct {
    gboolean manual;
    char *url, *target, *sha, *installed;
    guint64 size;
    Json *offer;
} LinuxUpdate;
static GCancellable *checking;
static GtkWidget *check_now, *stop_check;
static gboolean updates_stopping;
static void update_free(gpointer data) {
    LinuxUpdate *u = data;
    if (u->offer)
        json_object_put(u->offer);
    g_free(u->url);
    g_free(u->sha);
    g_free(u->target);
    g_free(u->installed);
    g_free(u);
}
static gboolean parse_offer(LinuxUpdate *u, const guint8 *data, gsize len) {
    size_t size = iw_release_check(data, len, 3, "0.2.1", NULL, 0);
    if (!size || size > 32768)
        return FALSE;
    guint8 *out = g_malloc0(size + 1);
    if (iw_release_check(data, len, 3, "0.2.1", out, size + 1) == size)
        u->offer = json_tokener_parse((char *)out);
    g_free(out);
    if (!u->offer || !json_object_is_type(u->offer, json_type_object))
        return FALSE;
    if (!json_object_object_length(u->offer))
        return TRUE;
    const char *name = word(u->offer, "name");
    const char *url = word(u->offer, "url");
    const char *sha = word(u->offer, "sha256");
    gint64 bytes = json_object_get_int64(field(u->offer, "size"));
    return bytes > 0 && bytes <= 2147483648LL && *word(u->offer, "version") &&
           g_str_has_prefix(url, "https://github.com/cuffuuguu/Irism/releases/download/") &&
           g_str_has_prefix(name, "Irism-") && !strchr(name, '/') && !strchr(name, '\\') &&
           g_str_has_suffix(name, ".tar.gz") && strlen(sha) == 64;
}
static void abort_transfer(GCancellable *cancel, gpointer process) {
    (void)cancel;
    g_subprocess_force_exit(G_SUBPROCESS(process));
}
// Extract the exact verified file descriptor into a private, fresh directory.
// No destination is reused. Neither installation nor cancellation touches the running copy.
static char *install_sibling(const char *download, int fd) {
    if (lseek(fd, 0, SEEK_SET) != 0)
        return NULL;
    char *parent = g_path_get_dirname(download);
    char *folder = g_build_filename(parent, "Irism-update-XXXXXX", NULL);
    g_free(parent);
    if (!g_mkdtemp_full(folder, 0700)) {
        g_free(folder);
        return NULL;
    }
    int stream = dup(fd);
    if (stream < 0) {
        g_rmdir(folder);
        g_free(folder);
        return NULL;
    }
    GSubprocessLauncher *launcher = g_subprocess_launcher_new(G_SUBPROCESS_FLAGS_STDERR_SILENCE);
    g_subprocess_launcher_set_cwd(launcher, folder);
    g_subprocess_launcher_take_stdin_fd(launcher, stream);
    g_subprocess_launcher_unsetenv(launcher, "TAR_OPTIONS");
    g_subprocess_launcher_unsetenv(launcher, "GZIP");
    g_subprocess_launcher_setenv(launcher, "PATH", "/usr/bin:/bin", TRUE);
    GSubprocess *proc = g_subprocess_launcher_spawn(launcher, NULL, "/usr/bin/tar", "--extract", "--gzip",
        "--strip-components=1", "--no-same-owner", "--no-same-permissions", "--keep-old-files", "--file=-", NULL);
    g_object_unref(launcher);
    gboolean ok = proc && g_subprocess_wait_check(proc, NULL, NULL);
    g_clear_object(&proc);
    const char *required[] = {"Irism", "start.sh", "SHA256SUMS"};
    for (guint i = 0; ok && i < G_N_ELEMENTS(required); ++i) {
        char *path = g_build_filename(folder, required[i], NULL);
        ok = g_file_test(path,G_FILE_TEST_IS_REGULAR) && !g_file_test(path,G_FILE_TEST_IS_SYMLINK);
        g_free(path);
    }
    if (!ok) {
        // Do not delete anything another process might have created in this folder.
        g_rmdir(folder);
        g_free(folder);
        return NULL;
    }
    return folder;
}
static gboolean stream_release(LinuxUpdate *u, GInputStream *stream, GCancellable *cancel) {
    guint64 limit = u->target ? u->size : 8388608;
    GByteArray *json = u->target ? NULL : g_byte_array_new();
    GChecksum *hash = g_checksum_new(G_CHECKSUM_SHA256);
    guint8 block[65536];
    guint64 total = 0;
    int fd = -1;
    char *tmp = NULL;
    gboolean ok = FALSE;
    if (u->target) {
        tmp = g_strconcat(u->target, ".part-XXXXXX", NULL);
        fd = g_mkstemp_full(tmp, O_RDWR | O_CLOEXEC, 0600);
        if (fd < 0) {
            g_clear_pointer(&tmp, g_free);
            goto done;
        }
    }
    for (;;) {
        gssize n = g_input_stream_read(stream, block, sizeof block, cancel, NULL);
        if (n < 0 || total + (guint64)n > limit)
            goto done;
        if (!n)
            break;
        total += n;
        if (json)
            g_byte_array_append(json, block, n);
        else {
            g_checksum_update(hash, block, n);
            gssize off = 0;
            while (off < n) {
                ssize_t written = write(fd, block + off, n - off);
                if (written < 0 && errno == EINTR)
                    continue;
                if (written <= 0)
                    goto done;
                off += written;
            }
        }
    }
    if (g_cancellable_is_cancelled(cancel))
        goto done;
    if (json)
        ok = parse_offer(u, json->data, json->len);
    else if (total == u->size && !g_ascii_strcasecmp(u->sha, g_checksum_get_string(hash)) &&
             fsync(fd) == 0) {
        if (!g_cancellable_is_cancelled(cancel)) {
            ok = link(tmp, u->target) == 0;
            if (ok && u->url)
                u->installed = install_sibling(u->target, fd);
        }
    }
done:
    if (fd >= 0)
        close(fd);
    if (tmp) {
        g_unlink(tmp);
        g_free(tmp);
    }
    if (json)
        g_byte_array_unref(json);
    g_checksum_free(hash);
    return ok;
}
static void update_worker(GTask *task, gpointer object, gpointer data, GCancellable *cancel) {
    (void)object;
    LinuxUpdate *u = data;
    GSubprocess *proc = g_subprocess_new(
        G_SUBPROCESS_FLAGS_STDOUT_PIPE | G_SUBPROCESS_FLAGS_STDERR_SILENCE, NULL, "/usr/bin/curl",
        "--disable", "--fail", "--silent", "--location", "--max-redirs", "5", "--proto", "=https",
        "--proto-redir", "=https", "--connect-timeout", "10", "--max-time", u->target ? "3600" : "45",
        "--speed-time", "45", "--speed-limit", "1", "--user-agent", "Irism-Linux-Updater", "--",
        u->target ? u->url : RELEASES_URL, NULL);
    if (!proc) {
        g_task_return_boolean(task, FALSE);
        return;
    }
    gulong handler = g_cancellable_connect(cancel, G_CALLBACK(abort_transfer), proc, NULL);
    gboolean ok = stream_release(u, g_subprocess_get_stdout_pipe(proc), cancel);
    if (!ok)
        g_subprocess_force_exit(proc);
    gboolean exited = g_subprocess_wait_check(proc, NULL, NULL);
    g_cancellable_disconnect(cancel, handler);
    g_object_unref(proc);
    g_task_return_boolean(task, ok && exited);
}
static void start_update(LinuxUpdate *);
static gboolean show_offer(gpointer data) {
    LinuxUpdate *u = data;
    if (updates_stopping)
        return G_SOURCE_REMOVE;
    if (a.drag || a.choosing || !gtk_window_is_active(GTK_WINDOW(a.win)))
        return G_SOURCE_CONTINUE;
    if (checking)
        return G_SOURCE_REMOVE;
    Json *offer = u->offer;
    char *summary = g_strdup_printf("%s  ·  %.1f MiB", word(offer, "name"),
                                    (double)json_object_get_int64(field(offer, "size")) / 1048576.);
    gboolean yes = ask(T("下載並安裝到新資料夾？", "新版をダウンロードして別フォルダーにインストールしますか？",
                         "Download and install in a new folder?", "下载并安装到新文件夹？", "다운로드 후 새 폴더에 설치할까요?"),
                       summary, T("下載", "ダウンロード", "Download", "下载", "다운로드"));
    g_free(summary);
    if (!yes)
        return G_SOURCE_REMOVE;
    char *target = choose(TRUE, word(offer, "name"), "*.tar.gz");
    if (!target)
        return G_SOURCE_REMOVE;
    if (g_file_test(target, G_FILE_TEST_EXISTS)) {
        g_free(target);
        note(T("同名檔案已存在", "同名のファイルがあります", "A file with this name exists",
               "同名文件已存在", "같은 이름의 파일이 있습니다"));
        return G_SOURCE_REMOVE;
    }
    LinuxUpdate *next = g_new0(LinuxUpdate, 1);
    next->url = g_strdup(word(offer, "url"));
    next->sha = g_strdup(word(offer, "sha256"));
    next->size = json_object_get_int64(field(offer, "size"));
    next->target = target;
    next->manual = TRUE;
    start_update(next);
    return G_SOURCE_REMOVE;
}
static void update_complete(GObject *object, GAsyncResult *result, gpointer unused) {
    (void)object;
    (void)unused;
    GTask *task = G_TASK(result);
    LinuxUpdate *u = g_task_get_task_data(task);
    gboolean ok = g_task_propagate_boolean(task, NULL);
    gboolean cancelled = g_cancellable_is_cancelled(g_task_get_cancellable(task));
    g_clear_object(&checking);
    if (updates_stopping)
        return;
    gtk_widget_set_sensitive(check_now, TRUE);
    gtk_widget_set_sensitive(stop_check, FALSE);
    if (cancelled) {
        note(T("已取消", "キャンセルしました", "Cancelled", "已取消", "취소됨"));
        return;
    }
    if (!ok) {
        if (u->manual)
            note(T("更新失敗。請檢查 curl、網路及儲存位置",
                   "更新できません。curl、接続、保存先を確認してください",
                   "Update failed. Check curl, connection and destination.",
                   "更新失败。请检查 curl、网络和保存位置",
                   "업데이트 실패. curl, 연결과 저장 위치를 확인하세요."));
        return;
    }
    if (u->target) {
        if (u->installed)
            note(T("更新已安裝在新資料夾。請從該處執行 sh ./start.sh。",
                   "別フォルダーに更新をインストールしました。そこで sh ./start.sh を実行してください。",
                   "Update installed in a separate folder. Run sh ./start.sh there.",
                   "更新已安装在新文件夹。请在该文件夹运行 sh ./start.sh。",
                   "새 폴더에 설치했습니다. 해당 폴더에서 sh ./start.sh를 실행하세요."));
        else note(T("已驗證。解至新資料夾，執行 sh ./start.sh。",
               "検証済みです。別のフォルダーに展開し sh ./start.sh を実行してください。",
               "Verified. Extract into a new folder and run sh ./start.sh.",
               "已验证。解压到新文件夹，执行 sh ./start.sh。",
               "확인 완료. 새 폴더에 풀고 sh ./start.sh를 실행하세요."));
        char *dir = u->installed ? g_strdup(u->installed) : g_path_get_dirname(u->target);
        char *uri = g_filename_to_uri(dir, NULL, NULL);
        if (uri)
            gtk_show_uri_on_window(GTK_WINDOW(a.win), uri, GDK_CURRENT_TIME, NULL);
        g_free(uri);
        g_free(dir);
    } else if (u->offer && field(u->offer, "version")) {
        LinuxUpdate *copy = g_new0(LinuxUpdate, 1);
        copy->offer = json_object_get(u->offer);
        g_timeout_add_seconds_full(G_PRIORITY_DEFAULT, 1, show_offer, copy, update_free);
    } else if (u->manual)
        note(T("已是最新版", "最新バージョンです", "Up to date", "已是最新版", "최신 버전입니다"));
}
static void start_update(LinuxUpdate *u) {
    if (checking || updates_stopping) {
        update_free(u);
        return;
    }
    checking = g_cancellable_new();
    gtk_widget_set_sensitive(check_now, FALSE);
    gtk_widget_set_sensitive(stop_check, TRUE);
    if (u->manual)
        note(u->target ? T("下載中…", "ダウンロード中…", "Downloading…", "下载中…", "다운로드 중…")
                       : T("正在檢查更新…", "更新を確認中…", "Checking for updates…", "正在检查更新…",
                           "업데이트 확인 중…"));
    GTask *task = g_task_new(NULL, checking, update_complete, NULL);
    g_task_set_task_data(task, u, update_free);
    g_task_run_in_thread(task, update_worker);
    g_object_unref(task);
}
static void manual_update(GtkWidget *w, gpointer user) {
    (void)w;
    (void)user;
    LinuxUpdate *u = g_new0(LinuxUpdate, 1);
    u->manual = TRUE;
    start_update(u);
}
static void cancel_update(GtkWidget *w, gpointer user) {
    (void)w;
    (void)user;
    if (checking)
        g_cancellable_cancel(checking);
}
static void update_preference(GtkCheckMenuItem *w, gpointer user) {
    (void)user;
    gboolean enabled = gtk_check_menu_item_get_active(w);
    g_key_file_set_integer(preferences, "updates", "check", enabled);
    store_settings();
}
static gboolean auto_update(gpointer user) {
    (void)user;
    if (updates_stopping || !preference("updates", "check", 1, 0, 1) || checking)
        return G_SOURCE_REMOVE;
    if (a.drag || a.choosing || !gtk_window_is_active(GTK_WINDOW(a.win)))
        return G_SOURCE_CONTINUE;
    start_update(g_new0(LinuxUpdate, 1));
    return G_SOURCE_REMOVE;
}
static void update_menu(GtkWidget *bar) {
    GtkWidget *m = menu(bar, T("說明", "ヘルプ", "Help", "帮助", "도움말"));
    check_now = gtk_menu_item_new_with_label(
        T("檢查更新…", "アップデートを確認…", "Check for updates…", "检查更新…", "업데이트 확인…"));
    gtk_menu_shell_append(GTK_MENU_SHELL(m), check_now);
    g_signal_connect(check_now, "activate", G_CALLBACK(manual_update), NULL);
    GtkWidget *auto_check =
        gtk_check_menu_item_new_with_label(T("啟動時檢查更新", "起動時に更新を確認", "Check on startup",
                                             "启动时检查更新", "시작할 때 확인"));
    gtk_check_menu_item_set_active(GTK_CHECK_MENU_ITEM(auto_check),
                                   preference("updates", "check", 1, 0, 1));
    gtk_menu_shell_append(GTK_MENU_SHELL(m), auto_check);
    g_signal_connect(auto_check, "toggled", G_CALLBACK(update_preference), NULL);
    stop_check = gtk_menu_item_new_with_label(
        T("取消下載", "ダウンロードを中止", "Cancel transfer", "取消下载", "전송 취소"));
    gtk_menu_shell_append(GTK_MENU_SHELL(m), stop_check);
    gtk_widget_set_sensitive(stop_check, FALSE);
    g_signal_connect(stop_check, "activate", G_CALLBACK(cancel_update), NULL);
}
