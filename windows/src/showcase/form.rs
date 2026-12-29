use super::*;

pub(super) fn template(l: Lang) -> Form {
    let mut f = Form::new(
        l.text(
            "展示副本  ·  浮水印與質感",
            "公開用コピー  ·  透かしと質感",
            "Public copy  ·  Watermark and texture",
        ),
        503,
        319,
    );
    let combo = |f: &mut Form, id, x, y, w| {
        f.control(
            0x85,
            id,
            WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
            [x, y, w, 114],
            "",
        )
    };
    let check = |f: &mut Form, id, x, y, w, title: &str| {
        f.control(
            0x80,
            id,
            WS_TABSTOP | BS_AUTOCHECKBOX as u32,
            [x, y, w, 14],
            title,
        )
    };
    // SS_OWNERDRAW | SS_NOTIFY makes the full proof a detail picker.
    f.control(0x82, PREVIEW, 0x010d, [10, 9, 245, 211], "");
    check(
        &mut f,
        ORIGINAL,
        10,
        225,
        84,
        l.text("比較原圖", "原画と比較", "Show original"),
    );
    check(
        &mut f,
        DETAIL,
        99,
        225,
        76,
        l.text("原寸局部", "等倍表示", "Actual pixels"),
    );
    f.label(SIZE_HINT, [176, 227, 84, 13], "");
    f.label(-1,[10,246,245,31],l.text(
        "縮圖預覽僅供參考。勾選原寸查看輸出顆粒。只會另存目前頁的透明 PNG，保留原稿。",
        "縮小表示は目安です。粒子は等倍で確認してください。現在のページだけを透過 PNG に新規保存し、原画を保持します。",
        "Check texture at actual pixels. The reduced preview is approximate. Only this page is saved as a new transparent PNG. Your artwork stays unchanged."));
    f.label(STATUS, [10, 279, 245, 34], "");
    f.label(
        -1,
        [266, 11, 55, 13],
        l.text("浮水印", "透かし", "Watermark"),
    );
    combo(&mut f, MODE, 325, 8, 90);
    f.button(
        IMPORT,
        [420, 7, 73, 19],
        l.text("選擇 PNG…", "PNG 選択…", "Load PNG…"),
    );
    f.edit(
        TEXT,
        [266, 30, 149, 17],
        l.text("未經許可請勿轉載", "無断転載禁止", "Do not repost"),
    );
    combo(&mut f, INK, 420, 30, 73);
    f.label(-1, [266, 55, 55, 13], l.text("位置", "配置", "Placement"));
    combo(&mut f, POSITION, 325, 52, 90);
    f.label(-1, [420, 55, 34, 13], l.text("角度 °", "角度 °", "Tilt °"));
    f.edit(ANGLE, [454, 52, 39, 17], "-30");
    f.label(-1, [266, 77, 55, 13], l.text("寬度 %", "幅 %", "Width %"));
    f.edit(WIDTH, [325, 74, 40, 17], "24");
    f.label(
        -1,
        [375, 77, 76, 13],
        l.text("不透明度 %", "不透明度 %", "Opacity %"),
    );
    f.edit(OPACITY, [454, 74, 39, 17], "60");
    check(
        &mut f,
        ALPHA,
        266,
        96,
        227,
        l.text(
            "只印在畫面內容上，保留原透明度",
            "描画部分だけに追加し、透明度を保持",
            "Keep original alpha and mark painted areas only",
        ),
    );
    f.label(
        -1,
        [266, 121, 55, 13],
        l.text("表面質感", "質感", "Texture"),
    );
    combo(&mut f, GRAIN, 325, 118, 168);
    f.label(
        -1,
        [266, 143, 55, 13],
        l.text("強度 %", "強さ %", "Strength %"),
    );
    f.edit(STRENGTH, [325, 140, 40, 17], "45");
    f.label(
        -1,
        [375, 143, 76, 13],
        l.text("顆粒大小 %", "粒の大きさ %", "Grain size %"),
    );
    f.edit(SCALE, [454, 140, 39, 17], "100");
    f.label(
        -1,
        [266, 166, 55, 13],
        l.text("輸出長邊", "長辺", "Long edge"),
    );
    combo(&mut f, EDGE, 325, 163, 168);
    f.label(
        -1,
        [266, 189, 112, 13],
        l.text(
            "隱形作者 ID（選填）",
            "不可視の作者 ID（任意）",
            "Invisible author ID (optional)",
        ),
    );
    f.edit(AUTHOR, [381, 186, 112, 17], "");
    check(
        &mut f,
        TRACE,
        266,
        208,
        227,
        l.text(
            "增強追溯  ·  微調亮度，需 512 × 512 以上",
            "追跡強化  ·  明度を微調整、512 × 512 以上",
            "Extra tracing  ·  adjusts brightness, min. 512 × 512",
        ),
    );
    check(
        &mut f,
        NOTICE,
        266,
        225,
        227,
        l.text(
            "附加禁止 AI 訓練聲明",
            "AI 学習禁止の声明を添付",
            "Include a no-AI-training notice",
        ),
    );
    f.label(-1,[266,244,227,42],l.text(
        "ID 可公開讀取與偽造，請勿填個資。裁切、壓縮或編輯可能使追溯失效。浮水印和聲明無法證明著作權或保證阻止 AI 學習。",
        "ID は公開され偽造できます。個人情報は避けてください。切り抜きや圧縮で失われる場合があります。透かしや声明は権利の証明や AI 学習の防止を保証しません。",
        "IDs are public and can be copied. Avoid personal data. Cropping or compression may erase them. Marks and notices cannot prove ownership or guarantee protection against AI training."));
    f.button(
        IDOK,
        [325, 290, 95, 20],
        l.text("另存 PNG…", "PNG を保存…", "Save new PNG…"),
    );
    f.button(
        IDCANCEL,
        [426, 290, 67, 20],
        l.text("取消", "キャンセル", "Cancel"),
    );
    f
}

pub(super) unsafe fn init(h: HWND, l: Lang) {
    let combo = |id, items: &[&str], default| {
        for item in items {
            SendDlgItemMessageW(h, id, CB_ADDSTRING, 0, wide(item).as_ptr() as isize);
        }
        SendDlgItemMessageW(h, id, CB_SETCURSEL, default, 0);
    };
    combo(
        MODE,
        &[
            l.text("簽名文字", "署名テキスト", "Signature"),
            l.text("個人 PNG", "ロゴ PNG", "PNG logo"),
            l.text("不加浮水印", "透かしなし", "No mark"),
        ],
        0,
    );
    combo(
        INK,
        &[
            l.text("白字暗影", "白＋影", "White + shade"),
            l.text("墨黑", "墨黒", "Ink"),
            l.text("純白", "白", "White"),
            l.text("手寫體", "手書き風", "Script"),
        ],
        0,
    );
    combo(
        POSITION,
        &[
            l.text("右下", "右下", "Bottom right"),
            l.text("左下", "左下", "Bottom left"),
            l.text("右上", "右上", "Top right"),
            l.text("左上", "左上", "Top left"),
            l.text("置中", "中央", "Centre"),
            l.text("平鋪", "タイル", "Tile"),
        ],
        0,
    );
    combo(
        GRAIN,
        &[
            l.text("關閉", "オフ", "Off"),
            l.text("彩色顆粒", "カラーノイズ", "Colour grain"),
            l.text("紙張纖維", "紙の繊維", "Paper fibres"),
            l.text("彩印網點", "カラー網点", "Colour halftone"),
        ],
        0,
    );
    combo(
        EDGE,
        &[
            l.text("原始尺寸", "原寸", "Original size"),
            "4096 px",
            "2560 px",
            "2048 px",
            "1600 px",
            "1080 px",
            "800 px",
        ],
        3,
    );
    for (id, n) in [
        (TEXT, 72),
        (AUTHOR, 33),
        (WIDTH, 3),
        (OPACITY, 3),
        (STRENGTH, 3),
        (SCALE, 3),
        (ANGLE, 4),
    ] {
        SendDlgItemMessageW(h, id, EM_SETLIMITTEXT, n, 0);
    }
}
