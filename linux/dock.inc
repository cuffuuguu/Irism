static void select_ink(gboolean secondary, gboolean transparent) {
    if (!a.doc || a.drag || a.choosing || sketch_active())
        return;
    if (secondary_ink != secondary) {
        guint prior = gw_wheel_value(a.doc, 1);
        if (prior != other_ink && !gw_wheel_set(a.doc, 5, other_ink))
            return;
        other_ink = prior;
        secondary_ink = secondary;
    }
    clear_ink = transparent;
    gtk_widget_grab_focus(a.paper);
    refresh_colors();
}
static void run_binding(int op) {
    switch (op) {
    case KEY_SWAP:
        select_ink(!secondary_ink, FALSE);
        return;
    case KEY_TRANSPARENT:
        select_ink(secondary_ink, !clear_ink);
        redraw();
        return;
    case KEY_WHEEL_UP:
    case KEY_WHEEL_DOWN:
        zoom_at(center(), exp((op == KEY_WHEEL_UP ? 1 : -1) * .15 * device.zoom / 100.));
        return;
    case KEY_ROT_L:
    case KEY_ROT_R:
        a.angle += (op == KEY_ROT_L ? -1 : 1) * (device.invertTurn ? -1 : 1) * .0872664626 *
                   device.rotation / 100.;
        view_status();
        redraw();
        return;
    case KEY_SMALLER:
    case KEY_LARGER:
        if (a.tool == SMART_CLEAN) {
            clean_resize(op == KEY_SMALLER ? -1 : 1);
            return;
        }
        gtk_range_set_value(GTK_RANGE(a.size), range(a.size) * (op == KEY_SMALLER ? .8 : 1.25));
        return;
    case KEY_BEFORE:
    case KEY_AFTER: {
        GtkListBoxRow *selection = gtk_list_box_get_selected_row(GTK_LIST_BOX(a.brushes));
        int step = op == KEY_BEFORE ? -1 : 1;
        int i = selection ? gtk_list_box_row_get_index(selection) + step : 0;
        for (; i >= 0; i += step) {
            GtkListBoxRow *next = gtk_list_box_get_row_at_index(GTK_LIST_BOX(a.brushes), i);
            if (!next)
                break;
            if (gtk_widget_get_child_visible(GTK_WIDGET(next))) {
                gtk_list_box_select_row(GTK_LIST_BOX(a.brushes), next);
                break;
            }
        }
        return;
    }
    case KEY_TAB:
    case KEY_PREVIOUS_TAB:
        if (!sketch_active() && tabs->len > 1)
            gtk_notebook_set_current_page(GTK_NOTEBOOK(book),
                                          (tab_index(current) + tabs->len + (op == KEY_TAB ? 1 : -1)) %
                                              tabs->len);
        return;
    default:
        command(op);
    }
}
static gboolean keys(GtkWidget *window, GdkEventKey *e, gpointer userdata) {
    (void)window;
    (void)userdata;
    guint mods = e->state, k = norm_key(e->keyval, &mods);
    if (e->type == GDK_KEY_RELEASE && held_key && k == held_key) {
        held_action = held_key = 0;
        return TRUE;
    }
    GtkWidget *focus = gtk_window_get_focus(GTK_WINDOW(a.win));
    if (GTK_IS_ENTRY(focus) || GTK_IS_TEXT_VIEW(focus)) {
        a.space = FALSE;
        if (k == GDK_KEY_Escape) {
            if (focus == a.search)
                gtk_entry_set_text(GTK_ENTRY(a.search), "");
            gtk_widget_grab_focus(a.paper);
            refresh_colors();
            return TRUE;
        }
        return FALSE;
    }
    if (k == GDK_KEY_space) {
        a.space = e->type == GDK_KEY_PRESS;
        return TRUE;
    }
    if (e->type != GDK_KEY_PRESS)
        return FALSE;
    if (k == GDK_KEY_Escape) {
        if (!a.drag && sketch_active())
            return sketch_finish(FALSE);
        cancel_input();
        return TRUE;
    }
    if (a.drag || a.choosing)
        return FALSE;
    float amount = 0;
    guint assigned = learned_event(3, k, mods, held_key == k ? 4 : 0, 1, &amount);
    if (assigned) {
        if (assigned <= 3) {
            held_key = k;
            held_action = assigned;
        } else
            perform_special(assigned, amount, center());
        return TRUE;
    }
    int found = find_binding(&device, k, mods, -1);
    if (found >= 0) {
        run_binding(device.keys[found].op);
        return TRUE;
    }
    if (mods == 0 && (k == GDK_KEY_equal || k == GDK_KEY_minus)) {
        run_binding(k == GDK_KEY_equal ? KEY_WHEEL_UP : KEY_WHEEL_DOWN);
        return TRUE;
    }
    return FALSE;
}
#undef CTRL
#undef SHIFT
#undef ALT

static gboolean focus_lost(GtkWidget *win, GdkEventFocus *e, gpointer user) {
    (void)win;
    (void)e;
    (void)user;
    a.space = FALSE;
    held_action = held_key = 0;
    if (a.drag || a.choosing)
        cancel_input();
    return FALSE;
}
static gboolean closing(GtkWidget *win, GdkEvent *e, gpointer user) {
    (void)win;
    (void)e;
    (void)user;
    cancel_input();
    if (sketch_active()) {
        sketch_command(CLOSE_TAB);
        return TRUE;
    }
    if (exporting) {
        note(T("輸出中…", "書き出し中…", "Exporting…", "导出中…", "내보내는 중…"));
        return TRUE;
    }
    artist_persist();
    remember_inks();
    return !allow_quit();
}
static void value_changed(GtkRange *r, gpointer data) {
    int id = GPOINTER_TO_INT(data);
    if (a.frozen || a.drag || !id)
        return;
    int v = lround(gtk_range_get_value(r));
    if (id == 15)
        v = lround(v * 2.55);
    if ((id == 43 || id == 44) && v < 0)
        v = -1;
    iw_action(a.doc, id, v);
    if (id == 15)
        update(FALSE);
}
static char *display_number(GtkScale *w, double v, gpointer u) {
    (void)w;
    (void)u;
    return v < 0 ? g_strdup(T("預設", "標準", "Auto", "默认", "기본")) : g_strdup_printf("%.0f", v);
}
static GtkWidget *slider(GtkWidget *parent, const char *s, int id, int low, int high, int initial) {
    GtkWidget *line = put(parent, row(5), 0);
    put(line, label(s), 0);
    GtkWidget *scale = put(line, gtk_scale_new_with_range(GTK_ORIENTATION_HORIZONTAL, low, high, 1), 1);
    g_signal_connect(scale, "format-value", G_CALLBACK(display_number), NULL);
    gtk_scale_set_value_pos(GTK_SCALE(scale), GTK_POS_RIGHT);
    gtk_range_set_value(GTK_RANGE(scale), initial);
    gtk_widget_set_can_focus(scale, FALSE);
    g_signal_connect(scale, "value-changed", G_CALLBACK(value_changed), GINT_TO_POINTER(id));
    return scale;
}
static void combo_changed(GtkComboBox *w, gpointer data) {
    if (a.frozen || a.drag)
        return;
    int id = GPOINTER_TO_INT(data), v = gtk_combo_box_get_active(w);
    if (v < 0)
        return;
    if (id == 0)
        a.curve = v;
    else if (id == 100)
        gw_wheel_set(a.doc, 2, v);
    else
        iw_action(a.doc, id, v);
    if (id == 30)
        update(FALSE);
    if (id == 100)
        refresh_colors();
}
static GtkWidget *combo(GtkWidget *parent, int id, const char *const *values, int n) {
    GtkWidget *w = put(parent, gtk_combo_box_text_new(), 0);
    for (int i = 0; i < n; i++)
        gtk_combo_box_text_append_text(GTK_COMBO_BOX_TEXT(w), values[i]);
    gtk_combo_box_set_active(GTK_COMBO_BOX(w), 0);
    gtk_widget_set_can_focus(w, FALSE);
    g_signal_connect(w, "changed", G_CALLBACK(combo_changed), GINT_TO_POINTER(id));
    return w;
}
static void menu_item(GtkWidget *menu, const char *text, int op) {
    GtkWidget *item = gtk_menu_item_new_with_label(text);
    gtk_menu_shell_append(GTK_MENU_SHELL(menu), item);
    g_object_set_data(G_OBJECT(item), "host-action", GINT_TO_POINTER(op));
    g_signal_connect(item, "activate", G_CALLBACK(click), GINT_TO_POINTER(op));
}
static GtkWidget *menu(GtkWidget *bar, const char *title) {
    GtkWidget *item = gtk_menu_item_new_with_label(title), *m = gtk_menu_new();
    gtk_menu_shell_append(GTK_MENU_SHELL(bar), item);
    gtk_menu_item_set_submenu(GTK_MENU_ITEM(item), m);
    return m;
}
#include "inspector.inc"
#include "actions.inc"
#include "flow.inc"
#include "tones.inc"
#include "lettering.inc"
#include "composition.inc"
#include "figure.inc"
#include "sketch.inc"
#include "learn.inc"
#include "finder.inc"
#include "updates.inc"
#include "atlas-transfer.inc"
#include "artist.inc"

static void top(GtkWidget *root) {
    GtkWidget *bar = put(root, gtk_menu_bar_new(), 0),
              *m = menu(bar, T("檔案", "ファイル", "File", "文件", "파일"));
    workspace_menu = bar;
    const char *create = T("新增畫布", "新規作成", "New", "新建", "새로 만들기"),
               *open = T("開啟", "開く", "Open", "打开", "열기"),
               *save = T("儲存", "保存", "Save", "保存", "저장");
    menu_item(m, L("開始學習…"), CONFIGURE_INPUT);
    menu_item(m, runtime_title(), RUNTIME_PREFS);
    menu_item(m, create, NEW);
    menu_item(m, open, OPEN);
    menu_item(m, save, SAVE);
    menu_item(m, T("另存新檔", "別名で保存", "Save As", "另存为", "다른 이름으로 저장"), SAVE_AS);
    menu_item(m,
              T("置入圖片為新圖層…", "画像を新規レイヤーに読み込む…", "Place image as new layer…",
                "置入图片为新图层…", "이미지를 새 레이어로 가져오기…"),
              PLACE);
    menu_item(m, T("匯入筆刷", "ブラシを読み込む", "Import brushes", "导入画笔", "브러시 가져오기"),
              IMPORT_BRUSH);
    menu_item(m, "→ PNG", PNG);
    menu_item(m, T("透明 PNG", "透過 PNG", "Transparent PNG", "透明 PNG", "투명 PNG"), ALPHA_PNG);
    menu_item(m, "→ JPEG", JPEG);
    menu_item(m, "→ WebP", WEBP);
    menu_item(m, "→ TIFF", TIFF);
    menu_item(m, L("匯出 CMYK TIFF…"), CMYK_TIFF);
    menu_item(m, L("匯出 CMYK JPEG…"), CMYK_JPEG);
    menu_item(m, "→ PSD", PSD);
    menu_item(m, "→ PSB", PSB);
    menu_item(m, "→ CLIP", CLIP);
    menu_item(m,
              T("儲存目前版本", "バージョンを保存", "Save version", "保存当前版本", "현재 버전 저장"),
              VERSION_COPY);
    menu_item(
        m,
        T("版本與復原…", "バージョンと復元…", "Versions and recovery…", "版本与恢复…", "버전 및 복구…"),
        HISTORY);
    menu_item(m, T("關閉分頁", "タブを閉じる", "Close tab", "关闭标签页", "탭 닫기"), CLOSE_TAB);
    m = menu(bar, T("編輯", "編集", "Edit", "编辑", "편집"));
    const char *undo = T("復原", "取り消し", "Undo", "撤销", "실행 취소"),
               *redo = T("重做", "やり直し", "Redo", "重做", "다시 실행");
    menu_item(m, undo, 2);
    menu_item(m, redo, 3);
    menu_item(m, T("清除", "消去", "Clear", "清除", "지우기"), 6);
    menu_item(m, T("剪下", "切り取り", "Cut", "剪切", "잘라내기"), 232);
    menu_item(m, T("複製", "コピー", "Copy", "复制", "복사"), 230);
    menu_item(m, T("貼上", "貼り付け", "Paste", "粘贴", "붙여넣기"), 233);
    menu_item(m, L("搜尋指令"), FIND_COMMAND);
    menu_item(m, inspector_name(PANEL_BRUSH), PANEL_BRUSH);
    GtkWidget *library = sub_menu(m, L("管理常用筆刷"));
    for (int i = 0; i < 5; i++)
        menu_item(library, reset_name(i), RESET_FIRST + i);
    menu_item(m, inspector_name(PANEL_FILL), PANEL_FILL);
    geometry_menu(bar);
    group_menu(m, "transform");
    m = menu(bar, T("圖層", "レイヤー", "Layer", "图层", "레이어"));
    menu_item(m, T("新增圖層", "新規レイヤー", "New layer", "新建图层", "새 레이어"), 10);
    menu_item(m, T("複製圖層", "レイヤーを複製", "Duplicate", "复制图层", "레이어 복제"), 11);
    menu_item(m, T("刪除圖層", "レイヤーを削除", "Delete", "删除图层", "레이어 삭제"), 12);
    menu_item(
        m,
        T("新增向量圖層", "新規ベクターレイヤー", "New vector layer", "新建矢量图层", "새 벡터 레이어"),
        260);
    menu_item(m, T("向下合併", "下のレイヤーと結合", "Merge down", "向下合并", "아래 레이어와 결합"),
              206);
    menu_item(m, T("建立蒙版", "マスクを作成", "Create mask", "创建蒙版", "마스크 만들기"), 210);
    menu_item(m, T("建立底色", "下塗りを作成", "Create flats", "创建底色", "밑색 만들기"), 380);
    menu_item(m, glaze_title(), GLAZE_LAYER);
    menu_item(m, comp_title(), LAYER_COMPS);
    group_menu(m, "multi");
    group_menu(m, "batch");
    group_menu(m, "style");
    group_menu(m, "layers");
    group_menu(m, "masks");
    group_menu(m, "vectors");
    m = menu(bar, T("選擇範圍", "選択範囲", "Selection", "选择范围", "선택 영역"));
    menu_item(m, T("全選", "すべてを選択", "Select all", "全选", "모두 선택"), 21);
    menu_item(m, T("取消選取", "選択を解除", "Deselect", "取消选择", "선택 해제"), 20);
    menu_item(m, T("反轉選取", "選択範囲を反転", "Invert", "反选", "선택 반전"), 22);
    menu_item(m, T("填滿", "塗りつぶし", "Fill", "填充", "채우기"), 25);
    group_menu(m, "selection");
    group_menu(m, "edit");
    m = menu(bar, T("色彩", "カラー", "Color", "色彩", "색상"));
    menu_item(m, inspector_name(PANEL_COLOR), PANEL_COLOR);
    menu_item(m, word(row_for(settings_catalog, 1420, 0), "title"), OPEN_CURVE);
    menu_item(m, word(row_for(settings_catalog, 1420, 1), "title"), EDIT_CURVE);
    for (int i = 0; i < 3; i++)
        menu_item(m, pad_title(i), TONE_INTERMEDIATE + i);
    group_menu(m, "light");
    group_menu(m, "profile");
    filter_menus(bar);
    Json *pageGroup = tool_group("pages");
    append_items(menu(bar, word(pageGroup, "title")), pageGroup);
    m = menu(bar, T("輔助", "アシスト", "Assist", "辅助", "보조"));
    menu_item(m,
              T("在畫布上新增人偶", "キャンバスに人形を追加", "Add figure on canvas",
                "在画布上添加人偶", "캔버스에 인형 추가"),
              INLINE_RIG);
    menu_item(m,
              T("在畫布上調整人偶", "キャンバスで人形を編集", "Edit figure on canvas",
                "在画布上调整人偶", "캔버스에서 인형 편집"),
              EDIT_RIG);
    menu_item(m, L("構圖與明暗小稿"), VALUE_STUDIES);
    menu_item(m, T("參考圖片…", "参考画像…", "Reference image…", "参考图片…", "참고 이미지…"),
              REFERENCE_IMAGE);
    menu_item(m, L("文字構圖…"), COMPOSE);
    menu_item(
        m,
        T("新增 3D 人偶…", "3Dデッサン人形を追加…", "New 3D figure…", "新增 3D 人偶…", "3D 인형 추가…"),
        ACTOR);
    menu_item(m,
              T("編輯 3D 人偶…", "3Dデッサン人形を編集…", "Edit 3D figure…", "编辑 3D 人偶…",
                "3D 인형 편집…"),
              NEW_MESH);
    menu_item(m, L("比較候選…"), COMPARE);
    group_menu(m, "shapes");
    group_menu(m, "comic");
    menu_item(m, L("新增文字…"), NEW_TEXT);
    menu_item(m, L("編輯目前文字…"), EDIT_TEXT);
    group_menu(m, "lettering");
    menu_item(m, T("智慧清稿", "スマート清書", "Smart cleanup", "智能清稿", "스마트 선 정리"),
              3000 + SMART_CLEAN);
    group_menu(m, "flats");
    menu_item(m, macro_title(), MACROS);
    m = menu(bar, T("檢視", "表示", "View", "视图", "보기"));
    menu_item(m, T("符合視窗", "全体表示", "Fit", "适应窗口", "화면 맞춤"), FIT);
    menu_item(m, T("左右翻轉", "左右反転", "Mirror view", "左右翻转", "좌우 반전"), 3100);
    menu_item(m, T("重置旋轉", "回転をリセット", "Reset rotation", "重置旋转", "회전 초기화"),
              RESET_ANGLE);
    menu_item(m,
              T("顯示／隱藏面板", "パレットを表示・非表示", "Toggle panels", "显示或隐藏面板",
                "패널 표시 전환"),
              SHOW_DOCK);
    menu_item(m, second_name(), SHOW_SECOND);
    menu_item(m, layout_title(), DESK_LAYOUT);
    menu_item(m, access_title(), QUICK_ACCESS);
    update_menu(bar);
    GtkWidget *tools = put(root, row(2), 0);
    top_tools = tools;
    button(tools, "document-new-symbolic", create, NEW, 0);
    button(tools, "document-open-symbolic", open, OPEN, 0);
    button(tools, "document-save-symbolic", save, SAVE, 0);
    a.undo = button(tools, "edit-undo-symbolic", undo, 2, 0);
    a.redo = button(tools, "edit-redo-symbolic", redo, 3, 0);
    button(tools, "edit-cut-symbolic", T("剪下", "切り取り", "Cut", "剪切", "잘라내기"), 232, 0);
    button(tools, "edit-copy-symbolic", T("複製", "コピー", "Copy", "复制", "복사"), 230, 0);
    button(tools, "edit-paste-symbolic", T("貼上", "貼り付け", "Paste", "粘贴", "붙여넣기"), 233, 0);
    button(tools, NULL, T("適合視窗", "全体表示", "Fit", "适应窗口", "맞춤"), FIT, 0);
    button(tools, NULL, "−", ZOOM_OUT, 0);
    button(tools, NULL, "+", ZOOM_IN, 0);
    button(tools, NULL, "0°", RESET_ANGLE, 0);
    button(tools, NULL, T("左右翻轉", "左右反転", "Mirror", "水平翻转", "반전"), 3100, 0);
    put(tools, label(""), 1);
    quick_button = button(tools, NULL, access_title(), QUICK_ACCESS, 0);
    button(tools, "system-search-symbolic", L("搜尋指令"), FIND_COMMAND, 0);
    sketch_bar(root);
}
static void left(GtkWidget *body) {
    GtkWidget *rail = put(body, col(2), 0);
    gtk_widget_set_name(rail, "rail");
    const char *names[] = {T("筆刷", "ブラシ", "Brush", "画笔", "브러시"),
                           T("矩形", "長方形", "Rect", "矩形", "사각형"),
                           T("橢圓", "楕円", "Ellipse", "椭圆", "타원"),
                           T("套索", "投げなわ", "Lasso", "套索", "올가미"),
                           T("魔術棒", "自動選択", "Wand", "魔棒", "자동 선택"),
                           T("填色", "塗りつぶし", "Fill", "填充", "채우기"),
                           T("移動", "移動", "Move", "移动", "이동"),
                           T("取色", "スポイト", "Pick", "吸管", "스포이트"),
                           T("平移", "手のひら", "Pan", "平移", "이동 보기"),
                           T("旋轉", "回転", "Rotate", "旋转", "회전")};
    for (guint k = 0; k < G_N_ELEMENTS(rail_order); k++) {
        int id = rail_order[k];
        int tip = id == 10 ? 2 : id == 11 ? 1 : id == 12 ? 17 : id == 16 ? 3 : 0;
        char text[128] = {0};
        const char *title = id < 10 ? names[id] : brush_name(tip, text, sizeof text);
        int tool = id == 8 ? HAND : id == 9 ? ROTATE : id;
        GtkWidget *w = button(rail, NULL, title, id < 10 ? 3000 + tool : 4000 + tip, 0);
        if (id < 10)
            a.tools[tool] = w;
        else if (id == 16)
            glaze_rail = w;
        gtk_button_set_label(GTK_BUTTON(w), NULL);
        gtk_button_set_image(GTK_BUTTON(w), mark(id, 22));
        gtk_button_set_always_show_image(GTK_BUTTON(w), TRUE);
        atk_object_set_name(gtk_widget_get_accessible(w), title);
    }
    a.color = put(rail, gtk_color_button_new(), 0);
    g_signal_connect(a.color, "color-set", G_CALLBACK(color_set), NULL);
    GtkWidget *side = put(body, col(2), 0);
    left_side = side;
    left_rail = rail;
    gtk_widget_set_size_request(side, 190, -1);
    caption(side, T("輔助工具", "サブツール", "Sub tools", "子工具", "보조 도구"));
    a.search = put(side, gtk_search_entry_new(), 0);
    gtk_entry_set_width_chars(GTK_ENTRY(a.search), 11);
    gtk_entry_set_placeholder_text(GTK_ENTRY(a.search), T("搜尋筆刷", "ブラシを検索", "Search brushes",
                                                          "搜索画笔", "브러시 검색"));
    a.brushes = gtk_list_box_new();
    gtk_list_box_set_filter_func(GTK_LIST_BOX(a.brushes), filter_brush, NULL, NULL);
    g_signal_connect_swapped(a.search, "search-changed", G_CALLBACK(gtk_list_box_invalidate_filter),
                             a.brushes);
    scroll(side, a.brushes, 110);
    g_signal_connect(a.brushes, "row-selected", G_CALLBACK(brush_selected), NULL);
    gtk_list_box_set_activate_on_single_click(GTK_LIST_BOX(a.brushes), FALSE);
    g_signal_connect(a.brushes, "row-activated", G_CALLBACK(preview_brush), NULL);
    g_signal_connect(a.brushes, "button-press-event", G_CALLBACK(brush_menu), NULL);
    GtkWidget *bar = put(side, row(1), 0);
    button(bar, NULL, T("＋ 新增", "＋ 作成", "＋ New", "＋ 新建", "＋ 추가"), NEW_TIP, 1);
    button(bar, NULL, T("匯入筆刷", "読み込み", "Import", "导入画笔", "가져오기"), IMPORT_BRUSH, 1);
    button(bar, "preferences-system-symbolic", inspector_name(PANEL_BRUSH), PANEL_BRUSH, 0);
    GtkWidget *favorites = put(side, row(1), 0);
    favourite_button = button(favorites, NULL, L("常用筆刷"), BRUSH_FAVOURITES, 1);
    button(favorites, NULL, "＋", FAVOURITE_SAVE, 0);
    caption(side, T("工具屬性", "ツールプロパティ", "Tool properties", "工具属性", "도구 속성"));
    a.context = put(side, col(4), 0);
    a.props = put(side, col(0), 0);
    a.size = slider(a.props, T("尺寸", "サイズ", "Size", "大小", "크기"), 0, 1, 512, 15);
    a.opacity =
        slider(a.props, T("不透明度", "不透明度", "Opacity", "不透明度", "불투명도"), 0, 1, 100, 100);
    a.steady =
        slider(a.props, T("手震修正", "手ブレ補正", "Stabilizer", "防抖", "손떨림"), 43, -1, 100, -1);
    a.flow = slider(a.props, T("流量", "流量", "Flow", "流量", "흐름"), 44, -1, 100, -1);
    const char *curves[] = {
        T("筆壓・線性", "筆圧・標準", "Pressure · Linear", "笔压 · 线性", "필압 · 기본"),
        T("輕柔", "柔らかめ", "Soft", "轻柔", "부드럽게"), T("用力", "硬め", "Firm", "用力", "강하게"),
        T("固定", "固定", "Fixed", "固定", "고정")};
    a.pressure_mode = combo(a.props, 0, curves, 4);
    caption(a.props, T("筆刷尺寸", "ブラシサイズ", "Brush size", "画笔大小", "브러시 크기"));
    const int sizes[] = {1, 3, 5, 8, 12, 16, 24, 32, 48, 64, 96, 128};
    for (int line = 0; line < 2; line++) {
        GtkWidget *group = put(a.props, row(1), 0);
        for (int k = 0; k < 6; k++) {
            int size = sizes[line * 6 + k];
            char value[8];
            g_snprintf(value, sizeof value, "%d", size);
            button(group, NULL, value, 5000 + size, 1);
        }
    }
    a.selection = put(side, col(3), 0);
    const char *comb[] = {T("重選", "新規選択", "Replace", "重新选择", "새 선택"),
                          T("加選", "追加選択", "Add", "加选", "추가"),
                          T("減選", "部分解除", "Subtract", "减选", "빼기"),
                          T("交集", "共通部分", "Intersect", "交集", "교집합")};
    const char *sources[] = {
        T("目前圖層", "編集レイヤー", "Active layer", "当前图层", "현재 레이어"),
        T("所有可見圖層", "表示レイヤー", "Visible layers", "全部可见图层", "표시 레이어"),
        T("參照圖層", "参照レイヤー", "Reference layers", "参考图层", "참조 레이어"),
        T("所選圖層", "選択中のレイヤー", "Selected layers", "选中的图层", "선택 레이어"),
        L("目前資料夾")};
    button(a.selection, NULL, inspector_name(PANEL_FILL), PANEL_FILL, 0);
    a.combine = combo(a.selection, 40, comb, 4);
    a.sample = combo(a.selection, 42, sources, 5);
    a.tolerance =
        slider(a.selection, T("容許度", "色の誤差", "Tolerance", "容差", "허용치"), 41, 0, 255, 20);
    button(a.selection, NULL, T("取消選取", "選択を解除", "Deselect", "取消选择", "선택 해제"), 20, 0);
}
