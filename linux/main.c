#include "canvas.inc"
#include "catalog.inc"
#include "spectrum.inc"
#include "input.inc"
#include "documents.inc"
#include "files.inc"
#include "dock.inc"
#include "workspace.inc"

static gboolean fitted(gpointer unused) {
    (void)unused;
    fit();
    return G_SOURCE_REMOVE;
}
static gboolean startup_probe(gpointer unused) {
    (void)unused;
    g_assert_true(gtk_widget_get_mapped(a.win));
    g_assert_true(gtk_widget_get_realized(a.paper));
    g_assert_nonnull(a.pixels);
    g_assert_false(a.full);
    g_assert_nonnull(gtk_list_box_get_selected_row(GTK_LIST_BOX(a.brushes)));
    g_print("READY %s %dx%d\n", G_OBJECT_TYPE_NAME(gtk_widget_get_display(a.win)), a.w, a.h);
    gtk_widget_destroy(a.win);
    return G_SOURCE_REMOVE;
}
#ifdef IRISM_CHECK
#include "check.inc"
#endif
int main(int argc, char **argv) {
    gboolean test = FALSE, probe = FALSE, skip_setup = FALSE;
    const char *file = NULL;
    const char *locale = g_getenv("LANG");
    lang = 2;
    for (int j = 1; j < argc; j++) {
        if (g_str_has_prefix(argv[j], "--lang="))
            locale = argv[j] + 7;
        else if (!strcmp(argv[j], "--skip-setup"))
            skip_setup = TRUE;
        else if (!strcmp(argv[j], "--smoke-test"))
            probe = TRUE;
#ifdef IRISM_CHECK
        else if (!strcmp(argv[j], "--lose-document") || !strcmp(argv[j], "--recover-document")) {
            interrupted = !strcmp(argv[j], "--lose-document") ? 1 : 2;
            test = TRUE;
        } else if (!strcmp(argv[j], "--test"))
            test = TRUE;
#endif
        else if (argv[j][0] != '-' && !file)
            file = argv[j];
        else {
            g_printerr("Usage: Irism [--lang=zh-TW|ja|en|zh-CN|ko] [--skip-setup] [file]\n");
            return 2;
        }
    }
    if (locale) {
        if (g_str_has_prefix(locale, "ja"))
            lang = 1;
        if (g_str_has_prefix(locale, "ko"))
            lang = 4;
        if (g_str_has_prefix(locale, "zh"))
            lang = (strstr(locale, "CN") || strstr(locale, "Hans")) ? 3 : 0;
    }
    if (!gtk_init_check(NULL, NULL)) {
        g_printerr("Irism requires a Wayland or X11 display.\n");
        return 1;
    }
    g_object_set(gtk_settings_get_default(), "gtk-application-prefer-dark-theme", TRUE, NULL);
    if (!test && !probe) {
        profile = g_build_filename(g_get_user_data_dir(), "irism-linux", NULL);
        if (g_mkdir_with_parents(profile, 0700))
            g_clear_pointer(&profile, g_free);
    }
#ifdef IRISM_CHECK
    if (interrupted) {
        if (interrupted == 1 && g_mkdir("irism-private-test", 0700) != 0)
            return 3;
        profile = g_canonicalize_filename("irism-private-test", NULL);
        if (!g_file_test(profile, G_FILE_TEST_IS_DIR))
            return 3;
    }
#endif
    a.samples = gw_create(32, 32, 1);
    if (!a.samples)
        return 1;
    gw_wheel_set(a.samples, 0, 0x000000);
    if (!load_catalogs()) {
        g_printerr("Workspace catalog error\n");
        return 1;
    }
    read_settings();
    read_device();
    ui();
    if (!install(gw_canvas_create(test ? "1440" : "2048", test ? "1080" : "2048", 0, 300, 1, 0xffffff),
                 NULL))
        return 1;
    current->pristine = TRUE;
    layout_init();
    if (!test && !probe)
        atlas_restore();
    if (file)
        open_path(file);
    check_recovery();
    gtk_widget_grab_focus(a.paper);
    g_idle_add(fitted, NULL);
    if (profile && !test && !probe && !file && !skip_setup && !preference("device", "done", 0, 0, 1))
        g_idle_add(begin_setup, NULL);
    if (profile && !test && !probe)
        g_timeout_add_seconds(6, auto_update, NULL);
    if (probe)
        g_timeout_add(980, startup_probe, NULL);
#ifdef IRISM_CHECK
    if (test)
        g_timeout_add(360, interrupted ? recovery_check : check, NULL);
#endif
    gtk_main();
    atlas_exiting = TRUE;
    atlas_stop();
    updates_stopping = TRUE;
    cancel_update(NULL, NULL);
    sketch_release();
    if (a.mask)
        cairo_surface_destroy(a.mask);
    invalidate_frame();
    g_clear_object(&a.pixels);
    gw_drop(a.samples);
    stop_documents();
    g_key_file_unref(preferences);
    free_catalogs();
    g_free(a.notice);
    g_free(profile);
    g_array_free(a.path, TRUE);
    return 0;
}
