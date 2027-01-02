// Each tab owns an independent Rust session. Only the selected tab holds a
// display buffer. A worker receives an immutable snapshot, never an editor.
#include <sys/file.h>
#include <fcntl.h>
#include <unistd.h>
typedef struct {
    void *copy;
    char *path;
    char *written;
    size_t capacity;
    IrismFileRevision stamp;
    int op;
    uint64_t revision, ticket;
    unsigned result;
    GThread *worker;
    gint completed;
} SaveJob;

typedef struct Tab {
    void *doc, *recovery;
    char *file, *source, *journal;
    int fd;
    IrismFileRevision stamp;
    size_t revision;
    gboolean dirty, pristine, failed;
    GtkWidget *label;
    double scale, angle, dx, dy, diameter, opacity;
    int tool, tip, curve;
    guint other_ink;
    gboolean secondary_ink, clear_ink;
    guint shelf_version;
    char tip_label[512];
    gboolean mirror;
    SaveJob *checkpoint, *writing;
} Tab;
static GPtrArray *tabs;
static Tab *current;
static gboolean switching;
static GtkWidget *book;
static guint checkpoint_source;
static char *recovery_dir;
static gboolean save_as(int op);
static gboolean allow_replace(void);
static gboolean open_path(const char *);
static gboolean install(void *, const char *);
static void update_tab(void);

static unsigned exchange_format(int op) {
    switch (op) {
    case PSD:
        return 1;
    case PSB:
        return 2;
    case CLIP:
        return 3;
    case ALPHA_PNG:
        return 4;
    case JPEG:
        return 5;
    case WEBP:
        return 6;
    case TIFF:
        return 7;
    case VERSION_COPY:
        return 8;
    case CMYK_TIFF:
        return 9;
    case CMYK_JPEG:
        return 10;
    default:
        return 0;
    }
}
static gpointer encode_snapshot(gpointer data) {
    SaveJob *j = data;
    if (j->ticket)
        j->result = iw_recovery_write(j->copy, j->path);
    else if (j->op == SAVE || j->op == SAVE_AS)
        j->result = iw_save_checked(j->copy, j->path, &j->stamp, (uint8_t *)j->written, j->capacity);
    else if (j->op == PNG)
        j->result = gw_write_and_release(j->copy, j->path, TRUE);
    else
        j->result = iw_export(j->copy, j->path, exchange_format(j->op));
    j->copy = NULL;
    g_atomic_int_set(&j->completed, TRUE);
    return NULL;
}
static void schedule_job(SaveJob *j, gboolean background) {
    if (background)
        j->worker = g_thread_try_new("irism-snapshot", encode_snapshot, j, NULL);
    if (!j->worker)
        encode_snapshot(j);
}
static gboolean ready(SaveJob *j, gboolean wait) {
    if (!j || (!wait && !g_atomic_int_get(&j->completed)))
        return FALSE;
    if (j->worker)
        g_thread_join(j->worker);
    j->worker = NULL;
    return TRUE;
}
static void free_job(SaveJob *j) {
    g_free(j->path);
    g_free(j->written);
    g_free(j);
}

static void tab_caption(Tab *tab) {
    if (!tab || !tab->label)
        return;
    const char *file = tab == current ? a.filename : tab->file;
    gboolean dirty = tab == current ? a.dirty : tab->dirty;
    if (!file)
        file = tab->source;
    char *base = file ? g_path_get_basename(file)
                      : g_strdup(T("未命名", "無題", "Untitled", "未命名", "제목 없음"));
    char *caption = g_strdup_printf("%s%s%s", dirty ? "● " : "", base,
                                    tab->writing  ? "  …"
                                    : tab->failed ? "  !"
                                                  : "");
    gtk_label_set_text(GTK_LABEL(tab->label), caption);
    gtk_widget_set_tooltip_text(tab->label, file ? file : base);
    g_free(base);
    g_free(caption);
}
static void update_tab(void) {
    if (current) {
        if (a.dirty || a.filename)
            current->pristine = FALSE;
        tab_caption(current);
    }
}

static gboolean finish_save(Tab *t, gboolean wait) {
    SaveJob *j = t->writing;
    if (!j)
        return TRUE;
    if (!ready(j, wait))
        return FALSE;
    t->writing = NULL;
    gboolean saved = j->result == 1 || j->result == 2;
    if (saved && (j->op == SAVE || j->op == SAVE_AS)) {
        char **file = t == current ? &a.filename : &t->file;
        g_free(*file);
        *file = g_strdup(j->written);
        t->stamp = j->stamp;
        t->pristine = FALSE;
        gboolean changed = gw_info(t->doc, 4) != j->revision;
        if (t == current) {
            a.dirty = changed;
            a.revision = gw_info(a.doc, 4);
            update(FALSE);
        } else
            t->dirty = changed;
    }
    if (!saved)
        note(j->result == 3 ? T("磁碟空間不足", "ディスク容量が不足しています", "Disk full",
                                "磁盘空间不足", "디스크 공간 부족")
                            : T("儲存失敗，請另存新檔。", "保存できません。別名で保存してください。",
                                "Save failed. Try Save As.", "保存失败，请另存为。",
                                "저장 실패. 다른 이름으로 저장하세요."));
    else if (j->result == 2) {
        char *message =
            g_strdup_printf("%s  %s",
                            T("原檔有變動，已另存副本", "変更を検出したため別名で保存しました",
                              "Original changed · saved a separate copy", "原件有变动，已另存副本",
                              "원본이 변경되어 사본으로 저장했습니다"),
                            j->written);
        note(message);
        g_free(message);
    } else
        note(j->path);
    tab_caption(t);
    free_job(j);
    return saved;
}
static gboolean queue_save(int op, const char *path, gboolean background) {
    if (!current || a.drag || a.choosing || !path || !*path || !g_utf8_validate(path, -1, NULL))
        return FALSE;
    if (current->writing && (!finish_save(current, !background) || current->writing))
        return FALSE;
    unsigned format = exchange_format(op);
    if (format && !iw_can_write(a.doc, format))
        return FALSE;
    void *copy = gw_snapshot(a.doc);
    if (!copy)
        return FALSE;
    SaveJob *j = g_new0(SaveJob, 1);
    j->copy = copy;
    j->op = op;
    j->path = g_strdup(path);
    j->revision = gw_info(a.doc, 4);
    j->capacity = strlen(path) + 80;
    j->written = g_malloc0(j->capacity);
    if (!g_strcmp0(a.filename, path))
        j->stamp = current->stamp;
    current->writing = j;
    schedule_job(j, background);
    tab_caption(current);
    return background || finish_save(current, TRUE);
}

// Use a fresh, locked slot for every document. Files from another live
// instance are never offered for recovery or removed.
static void open_journal(Tab *t) {
    t->fd = -1;
    if (!recovery_dir)
        return;
    char *id = g_uuid_string_random();
    char *lock = g_strdup_printf("%s/%s.lock", recovery_dir, id);
    t->fd = g_open(lock, O_RDWR | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC, 0600);
    if (t->fd >= 0 && flock(t->fd, LOCK_EX | LOCK_NB) == 0) {
        t->journal = g_strdup_printf("%s/%s.irsp", recovery_dir, id);
        t->recovery = iw_recovery_new(t->doc, TRUE);
    } else {
        if (t->fd >= 0) {
            close(t->fd);
            t->fd = -1;
        }
        t->failed = TRUE;
    }
    g_free(lock);
    g_free(id);
}
static void poll_journal(Tab *t, gboolean wait) {
    SaveJob *j = t->checkpoint;
    if (!ready(j, wait))
        return;
    t->checkpoint = NULL;
    gboolean ok = iw_recovery_finish(t->recovery, j->ticket, j->result) && j->result == 1;
    if (!ok && !t->failed)
        note(T("自動儲存失敗，請另存新檔。", "自動保存に失敗しました。別名で保存してください。",
               "Autosave failed. Save a copy.", "自动保存失败，请另存为。",
               "자동 저장 실패. 사본을 저장하세요."));
    t->failed = !ok;
    tab_caption(t);
    free_job(j);
}
static gboolean checkpoint(Tab *t, gboolean force) {
    if (!t || !t->recovery)
        return FALSE;
    poll_journal(t, FALSE);
    if (t->checkpoint)
        return FALSE;
    if (!force && iw_recovery_delay(t->recovery, t->doc) != 0)
        return FALSE;
    uint64_t ticket = iw_recovery_begin(t->recovery, t->doc, force);
    if (!ticket)
        return FALSE;
    SaveJob *j = g_new0(SaveJob, 1);
    j->ticket = ticket;
    j->path = g_strdup(t->journal);
    j->copy = gw_snapshot(t->doc);
    t->checkpoint = j;
    schedule_job(j, TRUE);
    return TRUE;
}
static gboolean work_tick(gpointer u) {
    (void)u;
    for (guint i = 0; i < tabs->len; i++) {
        Tab *t = g_ptr_array_index(tabs, i);
        if (t->writing && !(t == current && (a.drag || a.choosing)))
            finish_save(t, FALSE);
        poll_journal(t, FALSE);
        if (t == current ? a.dirty : t->dirty)
            checkpoint(t, FALSE);
    }
    return G_SOURCE_CONTINUE;
}
static void tab_dispose(Tab *t) {
    if (!t)
        return;
    finish_save(t, TRUE);
    if (t->checkpoint) {
        ready(t->checkpoint, TRUE);
        free_job(t->checkpoint);
        t->checkpoint = NULL;
    }
    if (t->recovery)
        iw_recovery_drop(t->recovery);
    if (t->journal && t->fd >= 0) {
        // Only these names in this instance's own random, exclusive slot.
        for (const char **e = (const char *[]){".pending", ".bak", "", NULL}; *e; e++) {
            char *p = g_strconcat(t->journal, *e, NULL);
            if (g_file_test(p, G_FILE_TEST_IS_REGULAR))
                g_unlink(p);
            g_free(p);
        }
        char *lock = g_strdup(t->journal);
        strcpy(lock + strlen(lock) - 5, ".lock");
        g_unlink(lock);
        g_free(lock);
    }
    if (t->fd >= 0)
        close(t->fd);
    g_free(t->journal);
    g_free(t->source);
    g_free(t->file);
    gw_drop(t->doc);
    g_free(t);
}
static gboolean adjust_display(void) {
    size_t w = gw_info(a.doc, 0), h = gw_info(a.doc, 1);
    if (a.pixels && w == (size_t)a.w && h == (size_t)a.h)
        return TRUE;
    if (!w || !h || w > 96000000 / h)
        return FALSE;
    GdkPixbuf *next = gdk_pixbuf_new(GDK_COLORSPACE_RGB, TRUE, 8, w, h);
    if (!next)
        return FALSE;
    invalidate_frame();
    g_clear_object(&a.pixels);
    a.pixels = next;
    a.w = w;
    a.h = h;
    a.full = TRUE;
    return TRUE;
}
static void park(void) {
    Tab *t = current;
    if (!t)
        return;
    t->file = g_steal_pointer(&a.filename);
    t->dirty = a.dirty;
    t->revision = a.revision;
    t->scale = a.scale;
    t->angle = a.angle;
    t->dx = a.dx;
    t->dy = a.dy;
    t->mirror = a.mirror;
    t->diameter = range(a.size);
    t->opacity = range(a.opacity);
    t->tool = a.tool;
    t->tip = a.tip;
    t->curve = a.curve;
    t->other_ink = other_ink;
    t->secondary_ink = secondary_ink;
    t->clear_ink = clear_ink;
    char temp[512] = {0};
    g_strlcpy(t->tip_label, brush_name(t->tip, temp, sizeof temp), sizeof t->tip_label);
    if (a.dirty)
        checkpoint(t, TRUE);
}
static gboolean use_document(Tab *t) {
    if (!t || a.drag || a.choosing)
        return FALSE;
    if (t == current)
        return TRUE;
    if (sketch_active())
        return FALSE;
    void *old = a.doc;
    a.doc = t->doc;
    if (!adjust_display()) {
        a.doc = old;
        return FALSE;
    }
    a.doc = old;
    if (a.doc) {
        artist_persist();
        remember_inks();
    }
    park();
    if (old)
        iw_transfer_clipboard(old, t->doc);
    current = t;
    a.doc = t->doc;
    sketch_changed_document();
    a.filename = g_steal_pointer(&t->file);
    a.full = TRUE;
    a.dirty = t->dirty;
    a.revision = t->revision;
    a.scale = t->scale;
    a.angle = t->angle;
    a.dx = t->dx;
    a.dy = t->dy;
    a.mirror = t->mirror;
    // A library edit is shared between documents, but the current tab's
    // nib, size and opacity remain local. Never rebound a missing import.
    if (profile && t->shelf_version != shelf_version && iw_command(a.doc, 1310, 0, profile)) {
        t->shelf_version = shelf_version;
        if (t->tip >= 20 && t->tip < 148) {
            char other[512] = {0};
            if (!tip_valid(t->tip) || g_strcmp0(brush_name(t->tip, other, sizeof other), t->tip_label))
                t->tip = 10;
        }
    }
    a.tip = t->tip;
    a.curve = t->curve;
    other_ink = t->other_ink;
    secondary_ink = t->secondary_ink;
    clear_ink = t->clear_ink;
    if (t->diameter <= 0)
        recall_inks();
    artist_recall();
    a.frozen = TRUE;
    gtk_range_set_value(GTK_RANGE(a.tolerance), I(41));
    gtk_range_set_value(GTK_RANGE(a.steady), I(43) == 101 ? -1 : I(43));
    gtk_range_set_value(GTK_RANGE(a.flow), I(44) == 101 ? -1 : I(44));
    gtk_combo_box_set_active(GTK_COMBO_BOX(a.combine), I(40));
    gtk_combo_box_set_active(GTK_COMBO_BOX(a.sample), I(42));
    gtk_combo_box_set_active(GTK_COMBO_BOX(a.pressure_mode), a.curve);
    a.frozen = FALSE;
    refresh_brushes();
    select_tip(t->tip);
    set_tool(t->tool);
    refresh_shelf();
    if (t->diameter > 0)
        gtk_range_set_value(GTK_RANGE(a.size), t->diameter);
    gtk_range_set_value(GTK_RANGE(a.opacity), t->opacity);
    if (!a.scale)
        fit();
    update(TRUE);
    gtk_widget_grab_focus(a.paper);
    return TRUE;
}
static guint tab_index(Tab *t) {
    guint index = 0;
    g_assert_true(g_ptr_array_find(tabs, t, &index));
    return index;
}
static void show_tab(GtkNotebook *nb, GtkWidget *page, guint index, gpointer data) {
    (void)nb;
    (void)page;
    (void)data;
    if (switching || index >= tabs->len)
        return;
    cancel_input();
    use_document(g_ptr_array_index(tabs, index));
}
static void forget_tab(guint index) {
    Tab *old = g_ptr_array_index(tabs, index);
    g_assert(old != current);
    switching = TRUE;
    gtk_notebook_remove_page(GTK_NOTEBOOK(book), index);
    g_ptr_array_remove_index(tabs, index);
    switching = FALSE;
    old->label = NULL;
    tab_dispose(old);
}
static void create_doc(void);
static void close_tab(void) {
    if (!current || a.drag || a.choosing || !allow_replace())
        return;
    guint old = tab_index(current);
    if (tabs->len == 1) {
        current->pristine = FALSE;
        if (!install(gw_canvas_create("2048", "2048", 0, 300, 1, 0xffffff), NULL))
            return;
        current->pristine = TRUE;
    } else {
        gtk_notebook_set_current_page(GTK_NOTEBOOK(book), old ? old - 1 : 1);
    }
    if (tab_index(current) != old)
        forget_tab(old);
}
static void close_clicked(GtkButton *button, gpointer data) {
    (void)button;
    if (a.drag || a.choosing)
        return;
    Tab *t = data;
    gtk_notebook_set_current_page(GTK_NOTEBOOK(book), tab_index(t));
    if (t == current)
        close_tab();
}
static gboolean add_document(void *doc, const char *file, const char *source, IrismFileRevision stamp) {
    if (!doc)
        return FALSE;
    if (!gw_info(doc, 0) || !gw_info(doc, 1) || gw_info(doc, 0) > 96000000 / gw_info(doc, 1)) {
        gw_drop(doc);
        return FALSE;
    }
    Tab *t = g_new0(Tab, 1);
    t->doc = doc;
    t->shelf_version = shelf_version;
    t->file = g_strdup(file);
    t->source = g_strdup(source);
    t->stamp = stamp;
    t->revision = gw_info(doc, 4);
    t->tip = 13;
    t->other_ink = 0xffffff;
    t->opacity = 100;
    t->fd = -1;
    if (profile)
        iw_command(doc, 1310, 0, profile);
    Tab *initial = current && current->pristine && !a.dirty && !current->writing ? current : NULL;
    if (!use_document(t)) {
        tab_dispose(t);
        return FALSE;
    }
    GtkWidget *line = row(3), *page = col(0);
    t->label = put(line, label(""), 1);
    gtk_label_set_width_chars(GTK_LABEL(t->label), 11);
    gtk_label_set_max_width_chars(GTK_LABEL(t->label), 20);
    gtk_label_set_ellipsize(GTK_LABEL(t->label), PANGO_ELLIPSIZE_MIDDLE);
    GtkWidget *close =
        put(line, gtk_button_new_from_icon_name("window-close-symbolic", GTK_ICON_SIZE_MENU), 0);
    gtk_widget_set_can_focus(close, FALSE);
    g_signal_connect(close, "clicked", G_CALLBACK(close_clicked), t);
    gtk_widget_show_all(line);
    gtk_widget_show(page);
    g_ptr_array_add(tabs, t);
    switching = TRUE;
    int index = gtk_notebook_append_page(GTK_NOTEBOOK(book), page, line);
    gtk_notebook_set_current_page(GTK_NOTEBOOK(book), index);
    switching = FALSE;
    open_journal(t);
    tab_caption(t);
    if (initial)
        forget_tab(tab_index(initial));
    note(file ? file : T("就緒", "準備完了", "Ready", "就绪", "준비"));
    return TRUE;
}
static gboolean allow_quit(void) {
    if (!current)
        return TRUE;
    guint old = tab_index(current);
    for (guint j = 0; j < tabs->len; j++) {
        Tab *t = g_ptr_array_index(tabs, j);
        finish_save(t, TRUE);
        if (t == current ? a.dirty : t->dirty) {
            gtk_notebook_set_current_page(GTK_NOTEBOOK(book), j);
            if (t != current || !allow_replace())
                return FALSE;
        }
    }
    gtk_notebook_set_current_page(GTK_NOTEBOOK(book), old);
    return TRUE;
}
static void stop_documents(void) {
    if (checkpoint_source)
        g_source_remove(checkpoint_source);
    // Destruction follows allow_quit, which has already drained manual saves.
    if (current)
        current->file = g_steal_pointer(&a.filename);
    current = NULL;
    for (guint j = 0; j < tabs->len; j++) {
        Tab *t = g_ptr_array_index(tabs, j);
        t->label = NULL;
        tab_dispose(t);
    }
    g_ptr_array_unref(tabs);
    g_free(recovery_dir);
}
static void document_bar(GtkWidget *area) {
    tabs = g_ptr_array_new();
    book = put(area, gtk_notebook_new(), 0);
    gtk_notebook_set_scrollable(GTK_NOTEBOOK(book), TRUE);
    gtk_notebook_set_show_border(GTK_NOTEBOOK(book), FALSE);
    g_signal_connect(book, "switch-page", G_CALLBACK(show_tab), NULL);
    checkpoint_source = g_timeout_add(250, work_tick, NULL);
    if (profile) {
        recovery_dir = g_build_filename(profile, "recovery", NULL);
        if (g_mkdir_with_parents(recovery_dir, 0700) != 0)
            g_clear_pointer(&recovery_dir, g_free);
    }
}
