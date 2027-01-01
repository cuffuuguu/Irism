use super::*;
#[derive(Clone, Debug, Serialize)]
pub struct Menu {
    pub key: String,
    pub title: String,
    pub items: Vec<Item>,
}
#[derive(Clone, Debug, Serialize)]
pub struct Item {
    pub key: String,
    pub title: String,
    pub value: Option<String>,
    pub checked: bool,
    pub enabled: bool,
    pub divider: bool,
    pub shortcut: String,
}
impl Menu {
    pub fn new(key: &str, title: &str) -> Self {
        Self {
            key: key.into(),
            title: title.into(),
            items: vec![],
        }
    }
    pub fn add(&mut self, key: &str, title: &str) -> &mut Item {
        self.items.push(Item {
            key: key.into(),
            title: title.into(),
            checked: false,
            enabled: true,
            value: None,
            divider: false,
            shortcut: String::new(),
        });
        self.items.last_mut().unwrap()
    }
    pub fn field(&mut self, key: &str, title: &str, value: impl ToString) -> &mut Item {
        let item = self.add(key, title);
        item.value = Some(value.to_string());
        item
    }
    pub fn mark(&mut self, key: &str, title: &str, checked: bool) -> &mut Item {
        let item = self.add(key, title);
        item.checked = checked;
        item
    }
}
impl Blend {
    pub fn title(self, l: Lang) -> &'static str {
        use Blend::*;
        match self {
            Normal => l.text("正常", "通常", "Normal"),
            Multiply => l.text("色彩增值", "乗算", "Multiply"),
            Screen => l.text("濾色", "スクリーン", "Screen"),
            Overlay => l.text("覆蓋", "オーバーレイ", "Overlay"),
            Darken => l.text("變暗", "比較（暗）", "Darken"),
            Lighten => l.text("變亮", "比較（明）", "Lighten"),
            SoftLight => l.text("柔光", "ソフトライト", "Soft light"),
            HardLight => l.text("實光", "ハードライト", "Hard light"),
            ColorDodge => l.text("加亮顏色", "覆い焼きカラー", "Colour dodge"),
            ColorBurn => l.text("加深顏色", "焼き込みカラー", "Colour burn"),
            Add => l.text("加法", "加算", "Add"),
            Subtract => l.text("減法", "減算", "Subtract"),
            Difference => l.text("差異化", "差の絶対値", "Difference"),
            Exclusion => l.text("排除", "除外", "Exclusion"),
            LinearBurn => l.text("線性加深", "焼き込み（リニア）", "Linear burn"),
            Hue => l.text("色相", "色相", "Hue"),
            Saturation => l.text("飽和度", "彩度", "Saturation"),
            Color => l.text("顏色", "カラー", "Colour"),
            Luminosity => l.text("明度", "輝度", "Luminosity"),
            HardMix => l.text("實線疊印混合", "ハードミックス", "Hard mix"),
            VividLight => l.text("強烈光源", "ビビッドライト", "Vivid light"),
            LinearLight => l.text("線性光源", "リニアライト", "Linear light"),
            PinLight => l.text("小光源", "ピンライト", "Pin light"),
            LighterColor => l.text("顏色變亮", "カラー比較（明）", "Lighter colour"),
            DarkerColor => l.text("顏色變暗", "カラー比較（暗）", "Darker colour"),
            Divide => l.text("除以", "除算", "Divide"),
            GlowDodge => match l {
                Lang::ZhHans => "颜色减淡（发光）",
                Lang::Ko => "발광 닷지",
                _ => l.text("加亮顏色（發光）", "覆い焼き（発光）", "Glow dodge"),
            },
            AddGlow => match l {
                Lang::ZhHans => "添加（发光）",
                Lang::Ko => "더하기(발광)",
                _ => l.text("加法（發光）", "加算（発光）", "Add (glow)"),
            },
        }
    }
}
pub fn hex_color(rgb: Rgb) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
}
pub fn rgb_hex(input: &str) -> Option<Rgb> {
    let s = input.trim().trim_start_matches('#');
    if s.len() != 6 || !s.bytes().all(|v| v.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(s, 16).ok()?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}
impl Studio {
    pub fn menus(&self) -> Vec<Menu> {
        let l = self.lang();
        let d = self.doc();
        let cur = d.current();
        let mut menus = Vec::new();
        macro_rules! tr {
            ($zh:expr,$ja:expr,$en:expr) => {
                l.text($zh, $ja, $en)
            };
        }
        macro_rules! group {
            ($key:expr,$zh:expr,$ja:expr,$en:expr) => {{
                menus.push(Menu::new($key, tr!($zh, $ja, $en)));
                menus.last_mut().unwrap()
            }};
        }
        let m = group!("file", "檔案", "ファイル", "File");
        m.field(
            "file.new",
            tr!(
                "新增畫布　寬、高、dpi",
                "新規作成",
                "New · width, height, dpi"
            ),
            "2048 2048 300",
        );
        m.add(
            "file.clipboard",
            tr!(
                "從剪貼簿新增",
                "クリップボードから新規作成",
                "New from Clipboard"
            ),
        );
        m.add("file.open", tr!("開啟…", "開く…", "Open…"));
        m.add(
            "menu.recent",
            tr!("最近使用的檔案", "最近使ったファイル", "Open Recent"),
        );
        m.add(
            "file.place",
            tr!(
                "匯入圖片為新圖層…",
                "画像をレイヤーとして読み込む…",
                "Place image as layer…"
            ),
        );
        m.add("file.close", tr!("關閉", "閉じる", "Close")).divider = true;
        m.add("file.save", tr!("儲存", "保存", "Save"));
        m.add("file.saveas", tr!("另存專案…", "別名で保存…", "Save as…"));
        m.add(
            "out.psd",
            tr!("另存為 PSD…", "PSD 形式で複製を保存…", "Save as PSD…"),
        );
        m.add(
            "out.clip",
            tr!("另存為 CLIP…", "CLIP 形式で複製を保存…", "Save as CLIP…"),
        );
        m.add(
            "file.revert",
            tr!("還原至儲存版本…", "最後に保存した状態に戻す…", "Revert to Saved…"),
        );
        m.add(
            "menu.recovery",
            tr!("開啟復原副本", "復元用データを開く", "Open Recovery Copy"),
        );
        m.add("file.export", tr!("匯出交稿副本…", "書き出し…", "Export…"))
            .divider = true;
        m.add("file.info", tr!("作品資訊", "作品情報", "Document info"));
        m.add("help", tr!("操作指南", "操作ガイド", "Quick guide"));
        let m = group!("edit", "編輯", "編集", "Edit");
        m.add("undo", tr!("復原", "取り消し", "Undo")).enabled = self.e.can_undo();
        m.add("redo", tr!("重做", "やり直し", "Redo")).enabled = self.e.can_redo();
        m.add("cut", tr!("剪下", "切り取り", "Cut")).divider = true;
        m.add("copy", tr!("複製", "コピー", "Copy"));
        m.add(
            "copy.merged",
            tr!("複製合併內容", "結合部分をコピー", "Copy merged"),
        );
        m.add("paste", tr!("貼上", "貼り付け", "Paste"));
        m.add(
            "paste.view",
            tr!(
                "貼上至顯示位置",
                "表示位置に貼り付け",
                "Paste at view centre"
            ),
        )
        .shortcut = "Ctrl+Shift+V".into();
        m.add("clear", tr!("清除", "消去", "Clear")).divider = true;
        m.add(
            "fill",
            tr!("填入前景色", "描画色で塗りつぶす", "Fill foreground"),
        );
        m.add(
            "fill.bg",
            tr!("填入背景色", "背景色で塗りつぶす", "Fill background"),
        );
        self.selection_edit_menu(m);
        m.mark(
            "stroke.hold",
            tr!(
                "長按修形（停筆 0.6 秒）",
                "長押しで図形補正（0.6 秒）",
                "Hold to shape (0.6 s)"
            ),
            self.prefs.hold_to_shape,
        )
        .divider = true;
        m.add(
            "stroke.fit",
            tr!(
                "修整上一筆…",
                "直前の線を図形に補正…",
                "Refine last stroke…"
            ),
        );
        m.add("menu.transform", tr!("變形", "変形", "Transform"))
            .divider = true;
        let m = group!("transform", "變形", "変形", "Transform");
        m.add(
            "transform",
            tr!("放大・縮小・旋轉", "拡大・縮小・回転", "Scale / rotate"),
        );
        m.add("transform.scale", tr!("放大・縮小", "拡大・縮小", "Scale"));
        m.add("transform.rotate", tr!("旋轉", "回転", "Rotate"));
        m.add(
            "transform.free",
            tr!("自由變形", "自由変形", "Free transform"),
        )
        .divider = true;
        m.add("transform.skew", tr!("歪斜", "ゆがみ", "Skew"));
        m.add(
            "transform.parallel",
            tr!("平行歪斜", "平行ゆがみ", "Parallel skew"),
        );
        m.add(
            "transform.perspective",
            tr!("遠近歪斜", "遠近ゆがみ", "Perspective"),
        );
        m.add("transform.mesh",tr!("網格變形","メッシュ変形","Mesh transform")).divider=true;
        m.add("flip.x", tr!("左右反轉", "左右反転", "Flip horizontally"))
            .divider = true;
        m.add("flip.y", tr!("上下反轉", "上下反転", "Flip vertically"));
        m.field(
            "transform.values",
            tr!(
                "數值變形　X、Y、寬 %、高 %、角度",
                "数値で変形（X・Y・幅%・高さ%・角度）",
                "Numeric transform · X, Y, W%, H%, angle"
            ),
            "0 0 100 100 0",
        )
        .divider = true;
        m.field(
            "warp",
            tr!(
                "透視　左上起順時針四角 XY",
                "四隅の座標で変形（左上から時計回り）",
                "Distort · XY pairs clockwise from top left"
            ),
            "",
        );
        m.add("transform.apply", tr!("確定", "確定", "Apply"))
            .divider = true;
        m.add("transform.cancel", tr!("取消", "キャンセル", "Cancel"));
        let m = group!("canvas", "畫布", "キャンバス", "Canvas");
        m.field(
            "canvas.size",
            tr!(
                "畫布尺寸　寬、高、位移 X、Y",
                "キャンバス　幅、高さ、移動 X、Y",
                "Canvas · W, H, shift X, Y"
            ),
            format!("{} {} 0 0", d.w, d.h),
        );
        m.field(
            "canvas.scale",
            tr!(
                "重新取樣　寬、高",
                "解像度の変更　幅、高さ",
                "Resample · W, H"
            ),
            format!("{} {}", d.w, d.h),
        );
        m.field(
            "dpi",
            tr!("解析度　dpi", "解像度　dpi", "Resolution · dpi"),
            d.settings.dpi,
        );
        m.add(
            "crop",
            tr!("裁切至選區", "選択範囲で切り抜き", "Crop to selection"),
        )
        .enabled = self.e.selection().is_some();
        m.add(
            "space.srgb",
            tr!("轉換到 sRGB", "sRGB に変換", "Convert to sRGB"),
        )
        .divider = true;
        m.add(
            "space.p3",
            tr!(
                "轉換到 Display P3",
                "Display P3 に変換",
                "Convert to Display P3"
            ),
        );
        m.add(
            "space.adobe",
            tr!(
                "轉換到 Adobe RGB",
                "Adobe RGB に変換",
                "Convert to Adobe RGB"
            ),
        );
        m.add(
            "file.rgb",
            tr!(
                "轉換至 RGB 描述檔…",
                "RGB プロファイルに変換…",
                "Convert to RGB profile…"
            ),
        );
        m.add(
            "file.assign",
            tr!(
                "指定 RGB 描述檔…",
                "RGB プロファイルを指定…",
                "Assign RGB profile…"
            ),
        );
        m.add(
            "file.proof",
            tr!(
                "載入 CMYK 校樣描述檔…",
                "CMYK プルーフを読み込む…",
                "Load CMYK proof profile…"
            ),
        )
        .divider = true;
        m.add(
            "proof.default",
            tr!(
                "還原 Japan Color 2011 Coated",
                "Japan Color 2011 Coated に戻す",
                "Reset to Japan Color 2011 Coated"
            ),
        );
        for (i, (it, label)) in [
            (
                Intent::Relative,
                tr!("相對色度", "相対的な色域を維持", "Relative colorimetric"),
            ),
            (Intent::Perceptual, tr!("感知", "知覚的", "Perceptual")),
            (
                Intent::Absolute,
                tr!("絕對色度", "絶対的な色域を維持", "Absolute colorimetric"),
            ),
            (
                Intent::Saturation,
                tr!("飽和度優先", "彩度", "Saturation intent"),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            m.mark(&format!("intent.{i}"), label, it == d.settings.intent);
        }
        self.layer_menus(&mut menus);
        menus.extend(self.flat_menus());
        let m = group!("select", "選擇範圍", "選択範囲", "Select");
        let saved = self.selection_menu(m);
        for (i, (op, title)) in [
            (Combine::Replace, tr!("新選取", "新規選択", "Replace")),
            (Combine::Add, tr!("加入選區", "追加選択", "Add")),
            (Combine::Subtract, tr!("減去選區", "部分解除", "Subtract")),
            (Combine::Intersect, tr!("交集", "共通部分", "Intersect")),
        ]
        .into_iter()
        .enumerate()
        {
            m.mark(&format!("combine.{i}"), title, self.combine == op)
                .divider = i == 0;
        }
        m.field(
            "tolerance",
            tr!(
                "魔術棒／填色容差 0–255",
                "許容誤差 0–255",
                "Wand / fill tolerance 0–255"
            ),
            self.tolerance,
        )
        .divider = true;
        m.add("menu.sampling", self.sampling_label());
        menus.extend(saved);
        menus.push(self.sampling_menu());
        menus.push(self.bucket_menu());
        menus.push(self.advanced_sampling_menu());
        menus.push(self.edge_sampling_menu());
        filter::filter_menus(l, &mut menus);
        self.view_menus(&mut menus);
        let m = group!("pages", "頁面", "ページ", "Pages");
        m.add(
            "menu.comic",
            tr!("文字與漫畫…", "テキストとマンガ…", "Text & comics…"),
        );
        m.add(
            "page.manager",
            tr!("頁面管理…", "ページ管理…", "Manage pages…"),
        );
        m.add(
            "page.add",
            tr!("插入空白頁", "ページ追加", "Insert blank page"),
        )
        .enabled = d.page_count() < MAX_PAGES;
        m.field(
            "page.long",
            tr!(
                "插入自訂頁或條漫　寬、高 (px)",
                "指定サイズ・縦スクロールを追加　幅、高さ (px)",
                "Insert custom / webtoon page · width, height (px)"
            ),
            "800 12800",
        )
        .enabled = d.page_count() < MAX_PAGES;
        m.add(
            "page.copy",
            tr!("複製目前頁", "ページ複製", "Duplicate page"),
        )
        .enabled = d.page_count() < MAX_PAGES;
        m.field(
            "page.name",
            tr!("命名頁面", "ページ名", "Rename page"),
            d.label(),
        );
        m.field(
            "page.move",
            tr!("移至頁碼", "ページ移動", "Move to page number"),
            d.page_index() + 1,
        );
        m.add(
            "page.delete",
            tr!("刪除此頁", "ページを削除", "Delete page"),
        )
        .enabled = d.page_count() > 1;
        publishing_items(m, l);
        let start = d
            .page_index()
            .saturating_sub(5)
            .min(d.page_count().saturating_sub(12));
        for (i, page) in d.sheets().enumerate().skip(start).take(12) {
            m.mark(
                &format!("page.go.{i}"),
                &format!(
                    "{:02}    {}  ·  {} × {}",
                    i + 1,
                    page.label(),
                    page.width(),
                    page.height()
                ),
                i == d.page_index(),
            )
            .divider = i == start
        }
        let m = group!("settings", "設定", "設定", "Settings");
        m.mark("lang.zh", "繁體中文", l == Lang::Zh);
        m.mark("lang.hans", "简体中文", l == Lang::ZhHans);
        m.mark("lang.ja", "日本語", l == Lang::Ja);
        m.mark("lang.ko", "한국어", l == Lang::Ko);
        m.mark("lang.en", "English", l == Lang::En);
        m.mark("keys.csp", "CSP", !self.prefs.ps).divider = true;
        m.mark("keys.ps", "Photoshop", self.prefs.ps);
        m.add(
            "keys.custom",
            tr!(
                "自訂快捷鍵…",
                "ショートカットを変更…",
                "Customize shortcuts…"
            ),
        );
        m.add(
            "keys.reset",
            tr!("重設快捷鍵", "ショートカットを初期化", "Reset shortcuts"),
        );
        m.field(
            "pressure",
            tr!(
                "裝置壓感曲線　0.25–4",
                "筆圧カーブ　0.25–4",
                "Device pressure curve · 0.25–4"
            ),
            self.prefs.gamma,
        )
        .divider = true;
        m.mark(
            "assist",
            tr!("啟用創作輔助", "制作支援を有効化", "Enable drawing aids"),
            self.prefs.assists,
        );
        let brush_study = tr!(
            "選筆與試筆…",
            "ブラシ選び・試し描き…",
            "Brush suggestions and practice…"
        );
        let colour_study = tr!(
            "光影與試色…",
            "光と色の試し塗り…",
            "Light and colour study…"
        );
        let m = group!("coach", "試筆與試色", "試し描きと色", "Practice");
        m.add("coach.brush", brush_study);
        m.add("coach.colour", colour_study);
        m.mark(
            "assist",
            tr!("允許練習提示", "ヒントを許可", "Allow practice hints"),
            self.prefs.assists,
        )
        .divider = true;
        menus.push(self.comic_menu());
        let m = group!("tools", "工具", "ツール", "Tools");
        m.add(
            "menu.comic",
            tr!("文字與漫畫…", "テキストとマンガ…", "Text & comics…"),
        );
        for t in Tool::ALL {
            m.mark(&format!("tool.{}", t.code()), t.title(l), self.tool == t)
                .divider = matches!(
                t,
                Tool::Bucket | Tool::Rect | Tool::Line | Tool::Pan | Tool::Text
            )
        }
        let m = group!("brush", "筆刷", "ブラシ", "Brush");
        m.add("coach.brush", brush_study);
        m.add(
            "brush.studio",
            match l { Lang::ZhHans => "画笔编辑器…", Lang::Ko => "브러시 편집기…", _ => tr!("筆刷編輯器…", "ブラシエディター…", "Brush editor…") },
        )
        .enabled = self.tool.paints();
        m.mark("brush.overflow", self.overflow_title(), self.prefs.brush_overflow);
        m.field("brush.overflow_tolerance",sample_tools::tr(l,["防溢顏色誤差 0–254","防溢颜色误差 0–254","はみ出し防止の色の誤差 0～254","Overflow tolerance 0–254","넘침 방지 색 오차 0–254"]),self.prefs.brush_tolerance);
        m.field("brush.overflow_expand",sample_tools::tr(l,["防溢擴縮 −16 至 16 px","防溢缩放 −16 至 16 px","はみ出し防止の領域拡縮 −16～16 px","Overflow margin −16 to 16 px","넘침 방지 영역 확대·축소 −16~16 px"]),self.prefs.brush_expand);
        m.add(
            "brush.library",
            tr!("筆刷庫…", "ブラシライブラリ…", "Brush library…"),
        );
        m.add(
            "brush.import",
            tr!("匯入筆刷…", "ブラシを読み込む…", "Import brushes…"),
        );
        for t in Tool::BRUSHES {
            m.mark(
                &format!("tool.{}", t.code()),
                t.title(l),
                self.tool == t && self.imported_id().is_none(),
            );
        }
        m.field(
            "brush.size",
            tr!("尺寸　px", "ブラシサイズ　px", "Diameter · px"),
            self.brush.diameter,
        )
        .divider = true;
        m.mark(
            "brush.adaptive",
            tr!(
                "依局部細節調整筆徑",
                "細部に合わせてブラシサイズを調整",
                "Adapt brush size to local detail"
            ),
            self.prefs.adaptive_diameter,
        )
        .enabled = self.prefs.assists;
        m.field(
            "brush.alpha",
            tr!("筆刷不透明度 %", "不透明度 %", "Brush opacity %"),
            format!("{:.1}", self.brush.opacity as f32 / 2.55),
        );
        let dyns = self.dynamics;
        m.field(
            "brush.stabilize",
            tr!("防手震 %", "手ブレ補正 %", "Stabilizer %"),
            (dyns.stabilizer * 100.).round(),
        );
        m.field(
            "brush.flow",
            tr!("流量 %", "流量 %", "Flow %"),
            (dyns.flow * 100.).round(),
        );
        m.field(
            "brush.hard",
            tr!("硬度 %", "硬さ %", "Hardness %"),
            (dyns.hardness * 100.).round(),
        );
        m.field(
            "brush.space",
            tr!("間距 %", "間隔 %", "Spacing %"),
            (dyns.spacing * 100.).round(),
        );
        m.field(
            "brush.min",
            tr!("最小直徑 %", "最小サイズ %", "Minimum diameter %"),
            (dyns.min_size * 100.).round(),
        );
        m.field(
            "brush.pressure",
            tr!("壓感控制濃度 %", "濃度への筆圧 %", "Pressure to opacity %"),
            (dyns.opacity_pressure * 100.).round(),
        );
        m.field(
            "brush.aspect",
            tr!("扁平度 %、角度", "厚さ %、角度", "Aspect %, angle"),
            format!("{} {}", (dyns.aspect * 100.).round(), dyns.angle),
        );
        m.mark(
            "brush.tilt",
            tr!("感應傾斜", "傾きを使用", "Use tilt"),
            dyns.tilt,
        );
        m.mark(
            "brush.build",
            tr!("重疊加深", "重ね塗り", "Build up"),
            dyns.build_up,
        );
        if self.imported.is_some() {
            m.add(
                "menu.material",
                tr!("筆尖與紋理…", "先端とテクスチャ…", "Tip and texture…"),
            );
        }
        m.add(
            "brush.reset",
            tr!("重設這支筆", "ブラシをリセット", "Reset brush"),
        );
        m.add(
            "menu.favorites",
            tr!("常用筆刷…", "お気に入り…", "Favourites…"),
        );
        if let Some(brush) = &self.imported {
            let m = group!(
                "material",
                "筆尖與紋理",
                "先端とテクスチャ",
                "Tip and texture"
            );
            let c = brush.controls();
            if brush.has_secondary() {
                m.field(
                    "brush.dual",
                    tr!(
                        "副筆尖濃度 %、縮放 %、角度",
                        "副先端の濃度 %、倍率 %、角度",
                        "Secondary tip depth %, scale %, angle"
                    ),
                    format!("{:.1} {:.1} {:.1}", c.dual_depth * 100., c.dual_scale * 100., c.dual_angle),
                );
            }
            m.mark(
                "brush.follow",
                tr!("依筆觸方向旋轉", "描画方向に回転", "Rotate along stroke"),
                c.follow,
            );
            if brush.tip_count() > 0 {
                m.mark(
                    "brush.mirror_x",
                    tr!("水平翻轉筆尖", "先端を左右反転", "Flip tip horizontally"),
                    c.reverse_x,
                );
                m.mark(
                    "brush.mirror_y",
                    tr!("垂直翻轉筆尖", "先端を上下反転", "Flip tip vertically"),
                    c.reverse_y,
                );
            }
            if brush.tip_count() > 1 {
                m.mark(
                    "brush.random",
                    tr!("隨機切換筆尖", "先端をランダムに変更", "Random tip order"),
                    c.random_tips,
                );
            }
            if brush.grain_size().is_some() {
                m.field(
                    "brush.grain",
                    tr!(
                        "紋理濃度 %、縮放 %、角度",
                        "テクスチャ濃度 %、倍率 %、角度",
                        "Texture depth %, scale %, angle"
                    ),
                    format!(
                        "{:.1} {:.1} {:.1}",
                        c.grain_depth * 100.,
                        c.grain_scale * 100.,
                        c.grain_angle
                    ),
                );
                m.mark(
                    "brush.grain_invert",
                    tr!("反轉紋理", "テクスチャを反転", "Invert texture"),
                    c.invert_grain,
                );
            }
        }
        let m = group!("favorites", "常用筆刷", "お気に入り", "Favourites");
        m.add(
            "brush.library",
            tr!("筆刷庫…", "ブラシライブラリ…", "Brush library…"),
        );
        m.add(
            "brush.import",
            tr!("匯入筆刷…", "ブラシを読み込む…", "Import brushes…"),
        );
        m.field(
            "favorite.add",
            tr!("收藏這組參數", "お気に入りに追加", "Save current brush"),
            self.brush_title(),
        )
        .enabled = self.tool.paints();
        if !self.prefs.favorites.is_empty() {
            m.add(
                "menu.remove_favorite",
                tr!("移除收藏…", "お気に入りから削除…", "Remove favourite…"),
            );
        }
        for (i, b) in self.prefs.favorites.iter().enumerate() {
            m.add(
                &format!("favorite.{i}"),
                &format!("{}  ·  {} px", b.name, b.size),
            );
        }
        if !self.prefs.favorites.is_empty() {
            let m = group!(
                "remove_favorite",
                "移除收藏",
                "お気に入りから削除",
                "Remove favourite"
            );
            for (i, b) in self.prefs.favorites.iter().enumerate() {
                m.add(
                    &format!("favorite.remove.{i}"),
                    &format!("{}  ·  {} px", b.name, b.size),
                );
            }
        }
        let m = group!("blend", "混色模式", "合成モード", "Blending");
        if cur.kind == Kind::Group {
            let issue = self.e.pass_through_issue();
            let mut title = through_title(l).to_owned();
            if let Some(reason) = issue {
                title.push_str(" · ");
                title.push_str(reason.title(l));
            }
            m.mark("blend.through", &title, cur.pass_through).enabled = issue.is_none();
        }
        for (i, mode) in Blend::ALL.into_iter().enumerate() {
            m.mark(&format!("blend.{i}"), mode.title(l), !cur.pass_through && cur.blend == mode);
        }
        let m = group!("color", "顏色", "カラー", "Colour");
        m.mark(
            "color.lock",
            tr!(
                "鎖定目前明度（近似）",
                "現在の明度を維持（近似）",
                "Hold current value (approx.)"
            ),
            self.value_lock.is_some(),
        );
        m.add("coach.colour", colour_study);
        m.field(
            "color.fg",
            tr!("前景色 HEX", "描画色 HEX", "Foreground HEX"),
            hex_color(self.brush.rgb),
        );
        m.field(
            "color.bg",
            tr!("背景色 HEX", "背景色 HEX", "Background HEX"),
            hex_color(self.bg),
        );
        m.add(
            "color.swap",
            tr!("交換前後景", "色を入れ替え", "Swap colours"),
        );
        m.add("color.reset", tr!("黑白", "黒と白", "Black / white"));
        m.add("color.save", tr!("加入色票", "色を登録", "Add swatch"));
        // Keep the quick menu bounded. The scrollable palette shows all colours.
        let first = self.prefs.swatches.len().saturating_sub(128);
        for (i, c) in self.prefs.swatches.iter().enumerate().skip(first) {
            m.mark(&format!("swatch.{i}"), &hex_color(*c), self.brush.rgb == *c)
                .divider = i == first
        }
        let m = group!("export", "匯出", "書き出し", "Export");
        m.add(
            "out.png",
            tr!("PNG　透明背景", "PNG　背景透過", "PNG · transparency"),
        );
        m.add("out.white", tr!("PNG　白底", "PNG　白背景", "PNG · white"));
        m.add("out.jpg", "JPEG  ·  RGB");
        m.add("out.webp", "WebP  ·  RGBA");
        m.add("out.tif", "TIFF  ·  RGBA");
        m.add(
            "out.clip",
            tr!("CLIP　可編輯圖層", "CLIP　レイヤー付き", "CLIP · layers"),
        );
        m.add(
            "out.psd",
            tr!("PSD　可編輯圖層", "PSD　レイヤー付き", "PSD · layers"),
        )
        .divider = true;
        m.add(
            "out.psb",
            tr!(
                "PSB　大型分層文件",
                "PSB　ビッグドキュメント",
                "PSB · large document"
            ),
        );
        m.add(
            "out.parts",
            tr!(
                "角色分件 PSD　sRGB",
                "パーツ分け PSD　sRGB",
                "Parts PSD · sRGB"
            ),
        );
        m.add("out.print.tif", "TIFF  ·  CMYK").divider = true;
        m.add("out.print.jpg", "JPEG  ·  CMYK");
        m.add("out.print.psd", "PSD  ·  CMYK");
        m.add("out.print.psb", "PSB  ·  CMYK");
        publishing_items(m, l);
        menus.push(self.cleanup_menu());
        let mut map = BTreeMap::new();
        let keys = "CTRL+N CTRL+O CTRL+S CTRL+SHIFT+S CTRL+SHIFT+E CTRL+Z CTRL+Y CTRL+A CTRL+D CTRL+SHIFT+I CTRL+C CTRL+SHIFT+C CTRL+V CTRL+X CTRL+T CTRL+SHIFT+T CTRL+SHIFT+N CTRL+J CTRL+G CTRL+SHIFT+G CTRL+E CTRL+SHIFT+[ CTRL+SHIFT+] SHIFT+ALT+E CTRL+I CTRL+U CTRL+L CTRL+0 CTRL+1 CTRL+[ CTRL+] CTRL+P DELETE [ ] X D F1 TAB B P E N I M L W K V G U J H R F A ALT+BACKSPACE CTRL+BACKSPACE + -";
        for key in keys
            .split_whitespace()
            .chain(["CTRL+R", "CTRL+`", "CTRL+ALT+0", "CTRL+NUM+", "CTRL+NUM-"])
            .chain(["CTRL+SHIFT+D", "SHIFT+DELETE", "CTRL+SHIFT+H"])
            .chain([
                "CTRL+W",
                "CTRL+Q",
                "SHIFT+TAB",
                "CTRL+SHIFT+V",
                "SHIFT+ALT+S",
                "CTRL+SHIFT+P",
                "CTRL+SHIFT+ALT+E",
                "CTRL+SHIFT+ALT+K",
                "ALT+DELETE",
            ])
            .chain(["T"])
            .chain(self.prefs.keys.keys().map(String::as_str))
        {
            if let Some(cmd) = self.prefs.shortcut(key) {
                map.insert(cmd, key);
            }
        }
        for group in &mut menus {
            for item in &mut group.items {
                item.enabled &= !self.blocked_in_quick_mask(&item.key);
                if let Some(&key) = map.get(&item.key) {
                    item.shortcut = if item.key.starts_with("view.") {
                        key.replace("CTRL+", "Ctrl+")
                            .replace("ALT+", "Alt+")
                            .replace("NUM", "Num")
                    } else {
                        key.into()
                    }
                }
            }
        }
        let custom = menus
            .iter()
            .filter(|m| m.key != "brush" && m.key != "comic")
            .flat_map(|g| g.items.iter())
            .filter(|i| {
                !i.shortcut.is_empty()
                    || i.key.starts_with("tool.")
                    || i.key.starts_with("cleanup.")
            })
            .cloned()
            .collect::<Vec<_>>();
        let m = group!("keys", "快捷鍵", "ショートカット", "Shortcuts");
        for item in custom {
            m.field(&format!("key.{}", item.key), &item.title, &item.shortcut)
                .shortcut = item.shortcut.clone();
        }
        menus
    }
}

fn publishing_items(m: &mut Menu, l: Lang) {
    m.add(
        "publish.pdf",
        l.text("多頁 PDF…", "複数ページ PDF…", "Multipage PDF…"),
    )
    .divider = true;
    m.add(
        "publish.pages",
        l.text(
            "批次匯出分頁圖片…",
            "ページ一括書き出し…",
            "Batch page images…",
        ),
    );
    m.add(
        "publish.comps",
        match l {
            Lang::ZhHans => "图层构图与批量导出…",
            Lang::Ko => "레이어 구성 및 일괄 내보내기…",
            _ => l.text("圖層構圖與批次輸出…", "レイヤーカンプと一括書き出し…", "Layer comps and batch export…"),
        },
    );
    m.add(
        "publish.webtoon",
        l.text("條漫切圖…", "縦スクロールを分割書き出し…", "Slice webtoon…"),
    );
}
