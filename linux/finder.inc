// Search the enabled menu items, including filter presets and custom actions.
// The same GtkMenuItem activation path handles normal and filtered selection.
typedef struct {
    GtkWidget *list, *dialog, *input;
    char *query;
} Finder;
static void scan_items(GtkWidget *parent, GtkWidget *results, const char *group) {
    GList *rows = gtk_container_get_children(GTK_CONTAINER(parent));
    for (GList *n = rows; n; n = n->next) {
        GtkWidget *it = n->data;
        if (!GTK_IS_MENU_ITEM(it) || GTK_IS_SEPARATOR_MENU_ITEM(it))
            continue;
        const char *name = gtk_menu_item_get_label(GTK_MENU_ITEM(it));
        GtkWidget *sub = gtk_menu_item_get_submenu(GTK_MENU_ITEM(it));
        if (!name || !*name || !gtk_widget_get_sensitive(it))
            continue;
        if (sub) {
            scan_items(sub, results, name);
            continue;
        }
        const char *action = g_object_get_data(G_OBJECT(it), "host-action");
        if (action && GPOINTER_TO_INT(action) == FIND_COMMAND)
            continue;
        GtkWidget *r = gtk_list_box_row_new();
        char *title = g_strdup_printf("%s     ›     %s", group, name);
        GtkWidget *text = label(title);
        gtk_label_set_xalign(GTK_LABEL(text), 0);
        gtk_label_set_ellipsize(GTK_LABEL(text), PANGO_ELLIPSIZE_END);
        gtk_container_add(GTK_CONTAINER(r), text);
        g_object_set_data_full(G_OBJECT(r), "query", g_utf8_casefold(title, -1), g_free);
        g_object_set_data(G_OBJECT(r), "row", it);
        gtk_container_add(GTK_CONTAINER(results), r);
        g_free(title);
    }
    g_list_free(rows);
}
static gboolean filter_action(GtkListBoxRow *row, gpointer data) {
    Finder *f = data;
    const char *text = g_object_get_data(G_OBJECT(row), "query");
    if (!f->query || !*f->query)
        return TRUE;
    gboolean ok = TRUE;
    char **tokens = g_strsplit_set(f->query, " \t", -1);
    for (int i = 0; tokens[i]; i++)
        if (*tokens[i] && !strstr(text, tokens[i])) {
            ok = FALSE;
            break;
        }
    g_strfreev(tokens);
    return ok;
}
static void select_match(Finder *f, int step) {
    GtkListBox *list = GTK_LIST_BOX(f->list);
    GtkListBoxRow *chosen = step ? gtk_list_box_get_selected_row(list) : NULL;
    int i = chosen ? gtk_list_box_row_get_index(chosen) + step : 0;
    if (!step)
        step = 1;
    while (i >= 0) {
        GtkListBoxRow *r = gtk_list_box_get_row_at_index(list, i);
        if (!r)
            break;
        if (gtk_widget_get_child_visible(GTK_WIDGET(r))) {
            gtk_list_box_select_row(list, r);
            return;
        }
        i += step;
    }
    if (!chosen)
        gtk_list_box_unselect_all(list);
}
static void filter_changed(GtkEntry *entry, gpointer data) {
    Finder *f = data;
    g_free(f->query);
    f->query = g_utf8_casefold(gtk_entry_get_text(entry), -1);
    gtk_list_box_invalidate_filter(GTK_LIST_BOX(f->list));
    select_match(f, 0);
}
static gboolean search_key(GtkWidget *w, GdkEventKey *e, gpointer data) {
    (void)w;
    Finder *f = data;
    if (e->keyval == GDK_KEY_Down || e->keyval == GDK_KEY_Up) {
        select_match(f, e->keyval == GDK_KEY_Up ? -1 : 1);
        return TRUE;
    }
    return FALSE;
}
static void choose_command(GtkListBox *w, GtkListBoxRow *r, gpointer data) {
    (void)w;
    (void)r;
    gtk_dialog_response(GTK_DIALOG(data), GTK_RESPONSE_OK);
}
static void find_command(void) {
    Finder f = {0};
    f.dialog = apply_dialog(L("搜尋指令"));
    gtk_window_set_default_size(GTK_WINDOW(f.dialog), 460, 450);
    GtkWidget *box = gtk_dialog_get_content_area(GTK_DIALOG(f.dialog));
    gtk_container_set_border_width(GTK_CONTAINER(box), 12);
    f.input = put(box, gtk_search_entry_new(), 0);
    gtk_entry_set_placeholder_text(GTK_ENTRY(f.input), L("搜尋指令"));
    f.list = gtk_list_box_new();
    scroll(box, f.list, 295);
    scan_items(workspace_menu, f.list, "");
    gtk_list_box_set_filter_func(GTK_LIST_BOX(f.list), filter_action, &f, NULL);
    g_signal_connect(f.input, "changed", G_CALLBACK(filter_changed), &f);
    g_signal_connect(f.input, "key-press-event", G_CALLBACK(search_key), &f);
    g_signal_connect(f.list, "row-activated", G_CALLBACK(choose_command), f.dialog);
    gtk_entry_set_activates_default(GTK_ENTRY(f.input), TRUE);
    gtk_dialog_set_default_response(GTK_DIALOG(f.dialog), GTK_RESPONSE_OK);
    gtk_widget_show_all(f.dialog);
    gtk_widget_grab_focus(f.input);
    select_match(&f, 0);
    GtkWidget *target = NULL;
    if (gtk_dialog_run(GTK_DIALOG(f.dialog)) == GTK_RESPONSE_OK) {
        GtkListBoxRow *r = gtk_list_box_get_selected_row(GTK_LIST_BOX(f.list));
        if (r && gtk_widget_get_child_visible(GTK_WIDGET(r)))
            target = g_object_get_data(G_OBJECT(r), "row");
    }
    gtk_widget_destroy(f.dialog);
    g_free(f.query);
    if (target)
        gtk_menu_item_activate(GTK_MENU_ITEM(target));
}
static void show_workspace(gboolean show) {
    workspace_hidden = !show;
    GtkWidget *panels[] = {left_rail, left_side, a.layer_box, gtk_widget_get_parent(a.nav), top_tools};
    for (guint k = 0; k < G_N_ELEMENTS(panels); k++)
        if (panels[k])
            gtk_widget_set_visible(panels[k], show);
    sketch_refresh();
}
static void host_command(int op) {
    switch (op) {
    case INLINE_RIG:
    case EDIT_RIG:
        begin_rig(op == EDIT_RIG);
        break;
    case VALUE_STUDIES:
        value_studies();
        break;
    case REFERENCE_IMAGE:
        reference_image();
        break;
    case NEW_TEXT:
    case EDIT_TEXT:
        text_editor(op == EDIT_TEXT);
        break;
    case PHOTO_TO_POSE:
        photo_pose();
        break;
    case ACTOR:
    case NEW_MESH:
        edit_figure(op == NEW_MESH);
        break;
    case COMPOSE:
        compose_dialog();
        break;
    case COMPARE:
        compare_cards();
        break;
    case CONFIGURE_INPUT:
        setup_device(0);
        break;
    case FIND_COMMAND:
        find_command();
        break;
    case BRUSH_FAVOURITES:
        favourites();
        break;
    case FAVOURITE_SAVE:
        add_favourite();
        break;
    case FAVOURITE_EXPORT: {
        char *name = g_strdup_printf("%s-%d.irbrushset", L("常用筆刷"), I(1300) + 1);
        char *path = choose(TRUE, name, "*.irbrushset");
        g_free(name);
        if (path && !iw_command(a.doc, 1308, 0, path))
            note(L("目前無法執行此操作"));
        g_free(path);
        break;
    }
    case SHOW_DOCK:
        show_workspace(workspace_hidden);
        break;
    default:
        if (op >= RESET_FIRST && op <= RESET_FIRST + 4)
            reset_library(op - RESET_FIRST, TRUE);
    }
}
