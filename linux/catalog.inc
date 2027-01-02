// All catalogs are emitted by the Rust workspace. Indexes, numeric ranges
// and gating rules are the same as in the AppKit and Android inspectors.
#include <json-c/json.h>
typedef struct json_object Json;
typedef size_t (*ReadCatalog)(uint32_t, uint8_t *, size_t);
static Json *settings_catalog, *brush_catalog, *filter_catalog, *flow_catalog, *pose_catalog;
static Json *field(Json *r, const char *k) {
    Json *value = NULL;
    return r && json_object_object_get_ex(r, k, &value) ? value : NULL;
}
static int number(Json *r, const char *k, int fallback) {
    Json *i = field(r, k);
    return i ? json_object_get_int(i) : fallback;
}
static const char *word(Json *r, const char *k) {
    Json *v = field(r, k);
    return v ? json_object_get_string(v) : "";
}
static size_t array_size(Json *array) {
    return array && json_object_is_type(array, json_type_array) ? json_object_array_length(array) : 0;
}
static Json *element(Json *array, size_t i) {
    return i < array_size(array) ? json_object_array_get_idx(array, i) : NULL;
}
static Json *read_catalog(ReadCatalog fn, int locale) {
    size_t n = fn(locale, NULL, 0);
    if (n == 0 || n > 8 * 1024 * 1024)
        return NULL;
    guint8 *data = g_malloc0(n + 1);
    Json *root = fn(locale, data, n + 1) == n ? json_tokener_parse((char *)data) : NULL;
    g_free(data);
    return root;
}
static gboolean load_catalogs(void) {
    settings_catalog = read_catalog(iw_schema, lang);
    brush_catalog = read_catalog(iw_brush_schema, lang);
    filter_catalog = read_catalog(iw_filter_schema, lang);
    flow_catalog = read_catalog(iw_workflow, lang);
    pose_catalog = read_catalog(iw_pose_schema, lang);
    return array_size(settings_catalog) && array_size(brush_catalog) && array_size(filter_catalog) &&
           array_size(field(flow_catalog, "workflows")) == 1 &&
           array_size(field(flow_catalog, "actions")) > 0 && field(pose_catalog, "options");
}
static void free_catalogs(void) {
    json_object_put(settings_catalog);
    json_object_put(brush_catalog);
    json_object_put(filter_catalog);
    json_object_put(flow_catalog);
    json_object_put(pose_catalog);
}
static Json *row_for(Json *catalog, int op, int arg) {
    for (size_t i = 0; i < array_size(catalog); i++) {
        Json *r = element(catalog, i);
        if (number(r, "op", 0) == op && number(r, "arg", 0) == arg)
            return r;
    }
    return NULL;
}
static Json *filter_for(int op) {
    for (size_t i = 0; i < array_size(filter_catalog); i++) {
        Json *r = row_for(field(element(filter_catalog, i), "items"), op, 0);
        if (r)
            return r;
    }
    return NULL;
}
static GtkWidget *option_list(GtkWidget *parent, Json *options) {
    GtkWidget *w = put(parent, gtk_combo_box_text_new(), 1);
    for (size_t i = 0; i < array_size(options); i++)
        gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(w),
                                       json_object_get_string(element(options, i)));
    return w;
}
static gboolean same(const char *a, const char *b) { return g_strcmp0(a, b) == 0; }
static void finish_tool_change(void) {
    a.frozen = TRUE;
    gtk_range_set_value(GTK_RANGE(a.tolerance), I(41));
    gtk_range_set_value(GTK_RANGE(a.steady), I(43) == 101 ? -1 : I(43));
    gtk_range_set_value(GTK_RANGE(a.flow), I(44) == 101 ? -1 : I(44));
    gtk_combo_box_set_active(GTK_COMBO_BOX(a.sample), I(42));
    gtk_combo_box_set_active(GTK_COMBO_BOX(a.combine), I(40));
    gtk_combo_box_set_active(GTK_COMBO_BOX(a.pressure_mode), a.curve);
    a.frozen = FALSE;
    a.full = TRUE;
    update(TRUE);
    gtk_widget_grab_focus(a.paper);
}
static const char *inapplicable(void) {
    return T("目前圖層或選取範圍不適用", "対象のレイヤーや選択範囲を確認してください",
             "Check the current layer or selection.", "请检查当前图层或选区",
             "현재 레이어 또는 선택 영역을 확인하세요");
}
static GtkWidget *editor_dialog(const char *title, int width, int height) {
    GtkWidget *d = gtk_dialog_new_with_buttons(
        title, GTK_WINDOW(a.win), GTK_DIALOG_MODAL | GTK_DIALOG_DESTROY_WITH_PARENT,
        T("完成", "完了", "Done", "完成", "완료"), GTK_RESPONSE_CLOSE, NULL);
    gtk_window_set_default_size(GTK_WINDOW(d), width, height);
    gtk_container_set_border_width(GTK_CONTAINER(gtk_dialog_get_content_area(GTK_DIALOG(d))), 10);
    return d;
}
static GtkWidget *editor_page(GtkWidget *pages, const char *title) {
    GtkWidget *container = gtk_scrolled_window_new(NULL, NULL);
    gtk_scrolled_window_set_policy(GTK_SCROLLED_WINDOW(container), GTK_POLICY_NEVER,
                                   GTK_POLICY_AUTOMATIC);
    gtk_scrolled_window_set_min_content_height(GTK_SCROLLED_WINDOW(container), 130);
    GtkWidget *inner = col(6);
    gtk_container_set_border_width(GTK_CONTAINER(inner), 8);
    gtk_container_add(GTK_CONTAINER(container), inner);
    gtk_notebook_append_page(GTK_NOTEBOOK(pages), container, gtk_label_new(title));
    return inner;
}
