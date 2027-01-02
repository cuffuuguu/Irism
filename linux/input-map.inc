// Device-independent GTK accelerator map. Only listen on the Irism window;
// a tablet sending a key chord follows exactly the keyboard route.
enum {
    KEY_ROT_L = 6001,
    KEY_ROT_R,
    KEY_SMALLER,
    KEY_LARGER,
    KEY_BEFORE,
    KEY_AFTER,
    KEY_TAB,
    KEY_PREVIOUS_TAB,
    KEY_WHEEL_UP,
    KEY_WHEEL_DOWN,
    KEY_SWAP,
    KEY_TRANSPARENT
};
typedef struct {
    const char *key, *label;
    guint code, mods;
    int op;
} Assignment;
#define CTRL GDK_CONTROL_MASK
#define SHIFT GDK_SHIFT_MASK
#define ALT GDK_MOD1_MASK
static const Assignment presets[] = {
    {"undo", "復原", GDK_KEY_z, CTRL, 2},
    {"redo", "重做", GDK_KEY_y, CTRL, 3},
    {"redo2", "重做", GDK_KEY_z, CTRL | SHIFT, 3},
    {"fit", "符合視窗", GDK_KEY_0, CTRL, FIT},
    {"zoomIn", "放大", GDK_KEY_equal, CTRL, KEY_WHEEL_UP},
    {"zoomOut", "縮小", GDK_KEY_minus, CTRL, KEY_WHEEL_DOWN},
    {"rotateLeft", "逆時針旋轉", GDK_KEY_F14, ALT, KEY_ROT_L},
    {"rotateRight", "順時針旋轉", GDK_KEY_F13, ALT, KEY_ROT_R},
    {"angle", "重置旋轉", 0, 0, RESET_ANGLE},
    {"pan", "平移", GDK_KEY_h, 0, 3000 + HAND},
    {"rotate", "旋轉", GDK_KEY_r, 0, 3000 + ROTATE},
    {"pick", "取色", GDK_KEY_i, 0, 3000 + PICK},
    {"small", "縮小筆刷", GDK_KEY_bracketleft, 0, KEY_SMALLER},
    {"big", "放大筆刷", GDK_KEY_bracketright, 0, KEY_LARGER},
    {"pen", "畫筆", GDK_KEY_p, 0, 4010},
    {"brush", "筆刷", GDK_KEY_b, 0, 4010},
    {"erase", "橡皮擦", GDK_KEY_e, 0, 4002},
    {"previous", "上一支筆刷", 0, 0, KEY_BEFORE},
    {"next", "下一支筆刷", 0, 0, KEY_AFTER},
    {"bucket", "填色", GDK_KEY_g, 0, 3000 + FILL},
    {"lasso", "套索", GDK_KEY_l, 0, 3000 + LASSO},
    {"wand", "魔術棒", GDK_KEY_w, 0, 3000 + WAND},
    {"box", "矩形", GDK_KEY_m, 0, 3000 + RECT},
    {"move", "移動", GDK_KEY_v, 0, 3000 + MOVE},
    {"transform", "變形", GDK_KEY_t, CTRL, GEOMETRY_BASE + 3},
    {"new", "新增畫布", GDK_KEY_n, CTRL, NEW},
    {"open", "開啟", GDK_KEY_o, CTRL, OPEN},
    {"save", "儲存", GDK_KEY_s, CTRL, SAVE},
    {"saveAs", "另存新檔", GDK_KEY_s, CTRL | SHIFT, SAVE_AS},
    {"close", "關閉目前文件", GDK_KEY_w, CTRL, CLOSE_TAB},
    {"copy", "複製", GDK_KEY_c, CTRL, 230},
    {"merged", "複製合併", GDK_KEY_c, CTRL | SHIFT, 231},
    {"cut", "剪下", GDK_KEY_x, CTRL, 232},
    {"paste", "貼上為新層", GDK_KEY_v, CTRL, 233},
    {"clear", "清除", GDK_KEY_Delete, 0, 6},
    {"all", "全選", GDK_KEY_a, CTRL, 21},
    {"deselect", "取消選取", GDK_KEY_d, CTRL, 20},
    {"invert", "反轉選取", GDK_KEY_i, CTRL | SHIFT, 22},
    {"newLayer", "新增圖層", GDK_KEY_n, CTRL | SHIFT, 10},
    {"show", "顯示所有面板", GDK_KEY_Tab, 0, SHOW_DOCK},
    {"switch", "下一份文件", GDK_KEY_Tab, CTRL, KEY_TAB},
    {"back", "上一份文件", GDK_KEY_Tab, CTRL | SHIFT, KEY_PREVIOUS_TAB},
    {"find", "搜尋指令", GDK_KEY_slash, CTRL, FIND_COMMAND},
    {"text", "新增文字", GDK_KEY_t, 0, NEW_TEXT},
    {"favourites", "常用筆刷", 0, 0, BRUSH_FAVOURITES},
    {"flip", "左右翻轉", GDK_KEY_f, 0, 3100},
    {"one", "原寸", GDK_KEY_1, CTRL, 3200},
    {"pencil", "鉛筆", GDK_KEY_n, 0, 4013},
    {"switchInk", "前景色／背景色", GDK_KEY_x, 0, KEY_SWAP},
    {"clearInk", "透明色", GDK_KEY_c, 0, KEY_TRANSPARENT},
    {"duplicate", "複製圖層", GDK_KEY_j, CTRL, 11},
    {"folder", "空白資料夾", GDK_KEY_g, CTRL, 203},
    {"reselect", "重新選取", GDK_KEY_d, CTRL | SHIFT, 220},
    {"free", "自由變形", GDK_KEY_t, CTRL | SHIFT, GEOMETRY_BASE + 3},
    {"vector", "新增向量圖層", 0, 0, 260},
    {"figure", "人偶", 0, 0, ACTOR},
    {"pose", "文字構圖…", 0, 0, COMPOSE}};
typedef struct {
    Assignment keys[G_N_ELEMENTS(presets)];
    guint32 special[128];
    int number, left, right;
    int zoom, rotation, pan;
    gboolean invertZoom, invertTurn, invertPan, custom;
    float xy[32];
} DeviceSettings;
static DeviceSettings device;
static void defaults_for_device(DeviceSettings *d) {
    *d = (DeviceSettings){
        .zoom = 100, .rotation = 100, .pan = 100, .number = 3, .xy = {.1f, .1f, .5f, .5f, .95f, .95f}};
    memcpy(d->keys, presets, sizeof presets);
}
static int find_binding(DeviceSettings *d, guint code, guint mods, int skip) {
    if (!code)
        return -1;
    for (guint i = 0; i < G_N_ELEMENTS(presets); i++) {
        if ((int)i == skip)
            continue;
        if (d->keys[i].code == code && d->keys[i].mods == mods)
            return i;
    }
    return -1;
}
static guint norm_key(guint key, guint *mods) {
    *mods &= (CTRL | ALT | SHIFT | GDK_SUPER_MASK);
    guint k = gdk_keyval_to_lower(key);
    switch (k) {
    case GDK_KEY_ISO_Left_Tab:
        *mods |= SHIFT;
        return GDK_KEY_Tab;
    case GDK_KEY_KP_Add:
    case GDK_KEY_plus:
        *mods &= ~SHIFT;
        return GDK_KEY_equal;
    case GDK_KEY_KP_Subtract:
        return GDK_KEY_minus;
    case GDK_KEY_KP_0:
        return GDK_KEY_0;
    default:
        return k;
    }
}
static gboolean side_erase;
static int restore_combine = -1;
static void end_modifier(void) {
    if (restore_combine >= 0) {
        iw_action(a.doc, 40, restore_combine);
        restore_combine = -1;
    }
    side_erase = FALSE;
}

static guint held_action, held_key;
static guint special_mods(guint mods) {
    return ((mods & GDK_CONTROL_MASK) ? 1 : 0) | ((mods & GDK_SHIFT_MASK) ? 2 : 0) |
           ((mods & GDK_MOD1_MASK) ? 4 : 0);
}
static guint button_kind(GdkInputSource src) {
    return src == GDK_SOURCE_PEN || src == GDK_SOURCE_ERASER ? 1 : 2;
}
static gboolean scroll_pair(GdkEventScroll *e, double *x, double *y) {
    if (!gdk_event_get_scroll_deltas((GdkEvent *)e, x, y)) {
        *x = (e->direction == GDK_SCROLL_RIGHT) - (e->direction == GDK_SCROLL_LEFT);
        *y = (e->direction == GDK_SCROLL_DOWN) - (e->direction == GDK_SCROLL_UP);
    }
    return isfinite(*x) && isfinite(*y) && (fabs(*x) > .0001 || fabs(*y) > .0001);
}
static void perform_special(int action, float amount, Pt point) {
    switch (action) {
    case 4:
        command(2);
        break;
    case 5:
        command(3);
        break;
    case 7:
        command(FIND_COMMAND);
        break;
    case 8:
        zoom_at(point, exp(CLAMP(amount, -8, 8) * .15));
        break;
    case 9:
        a.angle += CLAMP(amount, -16, 16) * .0872664626;
        view_status();
        break;
    case 10:
        a.dx -= amount * 38.;
        redraw();
        break;
    case 11:
        a.dy -= amount * 38.;
        redraw();
        break;
    }
}
static guint learned_event(guint kind, guint code, guint mods, guint flags, float delta,
                           float *amount) {
    if (mods & GDK_SUPER_MASK)
        return 0;
    int action = iw_pen_event(device.special, kind, code, special_mods(mods), flags, delta, amount);
    return action >= 1 && action <= 11 ? action : 0;
}
