use super::*;

impl Tool {
    pub const COMICS: [Tool; 8] = [
        Tool::Text,
        Tool::Balloon,
        Tool::Tail,
        Tool::Frame,
        Tool::Split,
        Tool::PanelMask,
        Tool::FocusLines,
        Tool::SpeedLines,
    ];
    pub fn comic(self) -> bool {
        Self::COMICS.contains(&self)
    }
    pub fn comic_hint(self, l: Lang) -> &'static str {
        match self {
            Tool::Text => l.text(
                "點選輸入或編輯文字，拖曳設定換行寬度。",
                "クリックで入力・編集、ドラッグで折り返し幅を設定。",
                "Click to type or edit. Drag to set the wrapping width.",
            ),
            Tool::Balloon => l.text(
                "拖曳建立對話框，點選現有對話框即可調整。",
                "ドラッグでフキダシを作成。クリックで編集。",
                "Drag to draw a balloon. Click an existing one to edit.",
            ),
            Tool::Tail => l.text(
                "從對話框內拖曳到說話者，重新拖曳可調整。",
                "フキダシの中から話者へドラッグしてしっぽを調整。",
                "Drag from inside a balloon towards the speaker to set its tail.",
            ),
            Tool::Frame => l.text(
                "拖曳建立分格，點選畫格可調整。",
                "ドラッグでコマ枠を作成。クリックで編集。",
                "Drag to draw a frame. Click a panel to edit.",
            ),
            Tool::Split => l.text(
                "沿著分割方向拖曳，可斜切一格。",
                "分割したいコマを斜めまたは縦横にドラッグ。",
                "Drag across one panel to divide it at any angle.",
            ),
            Tool::PanelMask => l.text(
                "點選畫格，建立有遮罩的繪圖資料夾。",
                "コマをクリックしてマスク付きのフォルダーを作成。",
                "Click a panel to create a masked folder and paint layer.",
            ),
            Tool::FocusLines => l.text(
                "從焦點向外拖曳設定留白半徑。",
                "中心から外へドラッグして空白の半径を指定。",
                "Drag from the focal point to set the clear radius.",
            ),
            Tool::SpeedLines => l.text(
                "沿著動態方向拖曳設定速度線。",
                "動きの方向にドラッグして流線を描く。",
                "Drag in the direction of motion to draw speed lines.",
            ),
            _ => "",
        }
    }
}

impl Studio {
    pub(crate) fn comic_menu(&self) -> Menu {
        let l = self.lang();
        let mut m = Menu::new(
            "comic",
            l.text("文字與漫畫", "テキストとマンガ", "Text & comics"),
        );
        for tool in Tool::COMICS {
            m.mark(
                &format!("tool.{}", tool.code()),
                tool.title(l),
                self.tool == tool,
            )
            .divider = matches!(tool, Tool::Frame | Tool::FocusLines);
        }
        let doc = self.doc();
        let obj = doc.lettering(doc.active()).map(Lettering::object);
        let item = m.add(
            "comic.edit",
            l.text("編輯物件…", "オブジェクトを編集…", "Edit object…"),
        );
        item.divider = true;
        item.enabled = obj.is_some();
        m.add(
            "comic.style",
            l.text(
                "新物件設定…",
                "新規オブジェクト設定…",
                "New object settings…",
            ),
        )
        .enabled = self.tool.comic();
        m.add(
            "comic.colour",
            l.text("套用前景色", "描画色を適用", "Apply foreground colour"),
        )
        .enabled = obj.is_some();
        m.add(
            "comic.notail",
            l.text("移除尾巴", "しっぽを削除", "Remove tail"),
        )
        .enabled = matches!(obj,Some(ComicObject::Balloon(b)) if b.tail.is_some());
        m.add(
            "comic.unsplit",
            l.text("合併上次分割", "最後の分割を解除", "Remove last split"),
        )
        .enabled = matches!(obj,Some(ComicObject::Frame(f)) if f.panel_count()>1);
        m.add(
            "comic.mask",
            l.text(
                "以下方圖層建立畫格遮罩",
                "下のレイヤーにコママスクを追加",
                "Mask layer below to panels",
            ),
        )
        .enabled = matches!(obj, Some(ComicObject::Frame(_)));
        m.add(
            "comic.raster",
            l.text("將物件點陣化", "ラスタライズ", "Rasterize object"),
        )
        .enabled = obj.is_some();
        m
    }
}
