use super::*;
use commands::{command, tool};
use documents::strip::TabButton;

#[test]
fn workspace_controls_have_help_in_both_layouts() {
    let mut a = App::init(std::env::temp_dir().join(format!("irism-hover-{}", blank().doc().id())));
    a.w = 1920;
    a.h = 1080;
    for lang in [Lang::Zh, Lang::Ja, Lang::En] {
        a.work.prefs.lang = lang;
        for key in CMD_ROW.into_iter().chain(QUICK_COMMANDS) {
            let tip = command(&a, key).unwrap_or_else(|| panic!("Missing {key}"));
            assert!(!tip.title.is_empty() && !tip.body.is_empty(), "{key}");
        }
        for t in Tool::ALL {
            let tip = tool(&a, t);
            assert!(!tip.title.is_empty() && !tip.body.is_empty(), "{t:?}");
        }
        for dark in [false, true] {
            a.work.prefs.painter = dark;
            for t in [
                Tool::Ink,
                Tool::Text,
                Tool::Balloon,
                Tool::Frame,
                Tool::SpeedLines,
            ] {
                a.work.tool = t;
                for (r, click) in a.layout() {
                    assert!(
                        describe(&a, click, r, (r.left + r.right) / 2).is_some(),
                        "Missing help for {t:?} at {}, {}",
                        r.left,
                        r.top
                    );
                }
            }
            let (x, y) = a.center();
            assert!(at(&a, x, y).is_none());
        }
    }
    a.spaces.current.float(Pane::Layers, 120, 80);
    assert!(at(&a, Pane::Layers.virtual_left() + 10, 10).is_some());
}

pub(super) fn at(a: &App, x: i32, y: i32) -> Option<Tip> {
    let l = a.work.lang();
    if a.in_view(x, y) {
        if a.focus {
            return None;
        }
        let work = a.view_area();
        if x >= work.right || y >= work.bottom {
            return a.work.prefs.view.scrollbars.then(|| {
                Tip::new(
                    l.text("畫布捲軸", "スクロールバー", "Canvas scrollbar"),
                    l.text(
                        "拖曳捲軸平移畫布視野。",
                        "ドラッグして表示位置を移動します。",
                        "Drag to pan the canvas view.",
                    ),
                )
            });
        }
        if x < work.left && y < work.top {
            return Some(Tip::new(
                l.text("格線設定", "グリッド設定", "Grid settings"),
                l.text(
                    "設定格線與尺規。",
                    "グリッドと定規を設定します。",
                    "Configure the grid and rulers.",
                ),
            ));
        }
        if x < work.left || y < work.top {
            return Some(Tip::new(
                l.text("尺規", "定規", "Ruler"),
                if a.work.view.lock_guides {
                    l.text(
                        "參考線已鎖定。",
                        "ガイドはロックされています。",
                        "Guides are locked.",
                    )
                } else {
                    l.text(
                        "拖曳至畫布建立參考線。",
                        "キャンバスにドラッグしてガイドを作成します。",
                        "Drag onto the canvas to create a guide.",
                    )
                },
            ));
        }
        return command(a, a.launcher_hit(x, y)?);
    }
    if let Some((_, tab)) = a.document_hit(x, y) {
        return Some(match tab {
            TabButton::Select(i) => Tip::new(
                a.tab_info(i).0,
                l.text(
                    "切換到此畫布。",
                    "このキャンバスに切り替えます。",
                    "Switch to this canvas.",
                ),
            ),
            TabButton::Close(i) => Tip::new(
                a.tab_info(i).0,
                l.text(
                    "關閉此畫布。",
                    "このキャンバスを閉じます。",
                    "Close this canvas.",
                ),
            ),
            TabButton::List => Tip::new(
                l.text("開啟的畫布", "開いているキャンバス", "Open canvases"),
                l.text(
                    "從清單切換畫布。",
                    "一覧からキャンバスを選びます。",
                    "Choose a canvas from the list.",
                ),
            ),
        });
    }
    let (r, click) = a.layout().into_iter().find(|(r, _)| hit(*r, x, y))?;
    describe(a, click, r, x)
}

fn describe(a: &App, click: Click, r: RECT, x: i32) -> Option<Tip> {
    let l = a.work.lang();
    if let Some((title, body)) = a.guide_tip(click) {
        return Some(Tip::new(title, body));
    }
    Some(match click {
        Click::Tool(t) | Click::SubTool(t) => tool(a, t),
        Click::LibraryBrush(id) => {
            let entry=a.shelf.entry(id)?;
            Tip::new(entry.name.as_str(),entry.category().title(l))
        }
        Click::Menu(id) => menu(l, id)?.with_key(a, &format!("menu.{id}")),
        Click::Cmd("mask.edit") if !a.work.doc().current().mask => command(a, "mask.add")?,
        Click::Cmd(id) => command(a, id)?,
        Click::Layer(i) => {
            let layer = a.work.doc().info(i)?;
            if x < r.left + 32 {
                command(a, "layer.visible")?
            } else if layer.mask && x > r.right - 40 {
                command(a, "mask.edit")?
            } else {
                Tip::new(
                    layer.name.as_str(),
                    if layer.adjustment.is_some() && x < r.left + 94 {
                        l.text(
                            "連按兩下編輯色調設定。",
                            "ダブルクリックで色調を編集します。",
                            "Double-click to edit the adjustment.",
                        )
                    } else if matches!(layer.kind, Kind::Lettering | Kind::Scene) {
                        l.text(
                            "連按兩下編輯內容。",
                            "ダブルクリックで内容を編集します。",
                            "Double-click to edit the contents.",
                        )
                    } else {
                        l.text("拖曳排序，連按兩下重新命名。按住 Ctrl 或 Shift 多選。","ドラッグで並べ替え、ダブルクリックで名前変更。Ctrl または Shift で複数選択。","Drag to reorder. Double-click to rename. Use Ctrl or Shift to select multiple layers.")
                    },
                )
            }
        }
        Click::Panel(Pane::Layers) if a.history => Tip::new(
            Pane::Layers.title(l),
            l.text(
                "回到圖層清單。",
                "レイヤー一覧に戻ります。",
                "Return to the layer list.",
            ),
        ),
        Click::Panel(p) => Tip::new(
            p.title(l),
            l.text(
                "拖曳標題可移動面板。",
                "見出しをドラッグしてパネルを移動します。",
                "Drag the header to move this panel.",
            ),
        ),
        Click::PaneMenu(p) => Tip::new(
            p.title(l),
            l.text(
                "開啟面板選單，調整停駐位置或隱藏面板。",
                "パネルメニューで配置や表示を変更します。",
                "Open panel options to dock, float or hide it.",
            ),
        ),
        Click::PanelScroll(p) => Tip::new(
            p.title(l),
            l.text(
                "拖曳捲軸瀏覽面板內容。",
                "スクロールバーをドラッグして内容を表示します。",
                "Drag the scrollbar to browse this panel.",
            ),
        ),
        Click::Color(c) => color(a, c),
        Click::Slider(s) => {
            let mut tip = slider(l, s);
            if a.painter() && x >= r.right - 41 {
                tip.body = l.text(
                    "點選輸入精確數值。",
                    "クリックして数値を入力します。",
                    "Click to enter an exact value.",
                );
            }
            tip
        }
        Click::Size(size) => Tip::new(
            format!("{size} px"),
            l.text(
                "套用此筆刷直徑。",
                "このブラシサイズに変更します。",
                "Use this brush diameter.",
            ),
        ),
        Click::Swatch(i) => swatch(l, *a.work.prefs.swatches.get(i)?),
        Click::SampleColor(c) => swatch(l, c),
        Click::History(i) => Tip::new(
            format!("{} {i}", l.text("步驟", "操作", "Step")),
            l.text(
                "回到此編輯步驟。",
                "この時点の状態に戻します。",
                "Return to this point in the edit history.",
            ),
        ),
        Click::Width(_) => Tip::new(
            l.text("面板寬度", "パネル幅", "Panel width"),
            l.text(
                "左右拖曳調整整欄寬度。",
                "左右にドラッグして列幅を調整します。",
                "Drag sideways to resize the column.",
            ),
        ),
        Click::Height(_, _) => Tip::new(
            l.text("面板高度", "パネルの高さ", "Panel height"),
            l.text(
                "上下拖曳調整相鄰面板高度。",
                "上下にドラッグして高さを調整します。",
                "Drag vertically to resize adjacent panels.",
            ),
        ),
        Click::Collapse(_) => Tip::new(
            l.text("收合或展開", "折りたたみ・展開", "Collapse or expand"),
            l.text(
                "收起或展開這一欄面板。",
                "この列のパネルを折りたたむか展開します。",
                "Hide or show this column of panels.",
            ),
        ),
        Click::Hue => Tip::new(
            l.text("色相", "色相", "Hue"),
            l.text(
                "拖曳選擇色相。",
                "ドラッグして色相を選びます。",
                "Drag to choose a hue.",
            ),
        ),
        Click::Wheel => Tip::new(
            l.text("色環", "カラーサークル", "Colour wheel"),
            l.text(
                "沿著外環拖曳選擇色相。",
                "外周をドラッグして色相を選びます。",
                "Drag around the ring to choose a hue.",
            ),
        ),
        Click::Sv => Tip::new(
            l.text("飽和度與明度", "彩度と明度", "Saturation and brightness"),
            l.text(
                "左右調整飽和度，上下調整明度。",
                "左右で彩度、上下で明度を調整します。",
                "Drag horizontally for saturation and vertically for brightness.",
            ),
        ),
        Click::Navigator => Tip::new(
            l.text("導航器", "ナビゲーター", "Navigator"),
            l.text(
                "在縮圖上拖曳移動畫布視野。",
                "サムネイルをドラッグして表示位置を変えます。",
                "Drag on the thumbnail to pan the canvas.",
            ),
        ),
    })
}

fn swatch(l: Lang, c: Rgb) -> Tip {
    Tip::new(
        hex_color(c),
        l.text(
            "設為前景色。",
            "描画色に設定します。",
            "Use as the foreground colour.",
        ),
    )
}

fn slider(l: Lang, s: Slider) -> Tip {
    match s {
        Slider::Diameter => Tip::new(
            l.text("筆刷尺寸", "ブラシサイズ", "Brush size"),
            l.text(
                "拖曳調整筆刷直徑。",
                "ドラッグしてブラシの太さを変更します。",
                "Drag to adjust the brush diameter.",
            ),
        ),
        Slider::Opacity => Tip::new(
            l.text("不透明度", "不透明度", "Opacity"),
            l.text(
                "調整筆觸的濃淡。",
                "筆跡の濃さを調整します。",
                "Change the opacity of the stroke.",
            ),
        ),
        Slider::Flow => Tip::new(
            l.text("流量", "流量", "Flow"),
            l.text(
                "調整每次落筆的顏料量。",
                "絵の具の量を調整します。",
                "Adjust how much paint the brush deposits.",
            ),
        ),
        Slider::Pressure => Tip::new(
            l.text("濃度筆壓", "筆圧濃度", "Opacity pressure"),
            l.text(
                "設定筆壓對濃度的影響。",
                "筆圧が濃さに与える影響を調整します。",
                "Control how pressure affects opacity.",
            ),
        ),
        Slider::Spacing => Tip::new(
            l.text("筆尖間距", "間隔", "Spacing"),
            l.text(
                "調整筆觸中相鄰筆印的距離。",
                "ブラシ先端の描画間隔を調整します。",
                "Set the distance between brush dabs.",
            ),
        ),
        Slider::Hard => Tip::new(
            l.text("硬度", "硬さ", "Hardness"),
            l.text(
                "調整筆觸邊緣的柔和程度。",
                "ブラシの縁のぼかし具合を調整します。",
                "Adjust the softness of brush edges.",
            ),
        ),
        Slider::Steady => Tip::new(
            l.text("手震修正", "手ブレ補正", "Stabilizer"),
            l.text(
                "提高數值可讓線條更平滑。",
                "値を上げて線を滑らかにします。",
                "Increase to smooth out shaky lines.",
            ),
        ),
        Slider::Layer => Tip::new(
            l.text("圖層不透明度", "レイヤー不透明度", "Layer opacity"),
            l.text(
                "調整目前圖層的透明程度。",
                "現在のレイヤーの不透明度を変更します。",
                "Set the opacity of the current layer.",
            ),
        ),
    }
}

fn menu(l: Lang, id: &str) -> Option<Tip> {
    Some(match id {
        "help" => Tip::new(
            l.text("說明(H)", "ヘルプ", "Help"),
            match l {
                Lang::Zh => "查看遷移手冊、操作指南和快捷鍵設定。",
                Lang::ZhHans => "查看迁移手册、操作指南和快捷键设置。",
                Lang::Ja => "移行ガイド、操作ガイド、ショートカット設定を開きます。",
                Lang::En => "Open the migration guide, quick guide or keyboard shortcuts.",
                Lang::Ko => "이전 가이드와 조작 안내, 단축키 설정을 엽니다.",
            },
        ),
        "file" => Tip::new(
            l.text("檔案", "ファイル", "File"),
            l.text(
                "新增、開啟、儲存或匯出作品。",
                "作品を作成、開く、保存、書き出しします。",
                "Create, open, save or export artwork.",
            ),
        ),
        "edit" => Tip::new(
            l.text("編輯", "編集", "Edit"),
            l.text(
                "復原操作、使用剪貼簿或變形。",
                "取り消し、コピー、変形などを行います。",
                "Undo edits, use the clipboard or transform artwork.",
            ),
        ),
        "canvas" => Tip::new(
            l.text("畫布", "キャンバス", "Canvas"),
            l.text(
                "調整畫布尺寸與方向。",
                "サイズや向きを変更します。",
                "Change the canvas size and orientation.",
            ),
        ),
        "layer" => Tip::new(
            l.text("圖層", "レイヤー", "Layer"),
            l.text(
                "管理圖層、資料夾與遮罩。",
                "レイヤー、フォルダー、マスクを管理します。",
                "Manage layers, folders and masks.",
            ),
        ),
        "select" => Tip::new(
            l.text("選擇範圍", "選択範囲", "Select"),
            l.text(
                "建立或修改選取範圍。",
                "選択範囲を作成、変更します。",
                "Create or modify a selection.",
            ),
        ),
        "filter" => Tip::new(
            l.text("濾鏡", "フィルター", "Filter"),
            l.text(
                "調整色調或套用影像效果。",
                "色調を補正したり効果を加えたりします。",
                "Adjust colours or apply image effects.",
            ),
        ),
        "view" => Tip::new(
            l.text("檢視", "表示", "View"),
            l.text(
                "調整縮放、視角與輔助顯示。",
                "倍率や角度、補助表示を変更します。",
                "Change zoom, rotation and display aids.",
            ),
        ),
        "pages" => Tip::new(
            l.text("頁面", "ページ", "Pages"),
            l.text(
                "切換或整理作品頁面。",
                "ページを切り替えたり整理したりします。",
                "Switch or organise pages.",
            ),
        ),
        "aids" => Tip::new(
            l.text("輔助", "アシスト", "Assist"),
            l.text(
                "開啟繪圖輔助功能。",
                "描画を補助する機能を開きます。",
                "Explore drawing aids.",
            ),
        ),
        "settings" => Tip::new(
            l.text("視窗", "ウィンドウ", "Window"),
            l.text(
                "管理面板與工作區。",
                "パネルとワークスペースを管理します。",
                "Manage panels and workspaces.",
            ),
        ),
        "brush.groups"=>Tip::new(subtools::category_title(l),match l{
            Lang::Zh=>"切換筆種，回到該類最後使用的筆刷。",Lang::ZhHans=>"切换笔种，回到该类最后使用的笔刷。",Lang::Ja=>"種類を切り替えて、前回使ったブラシを選択します。",Lang::En=>"Switch category and restore its last brush.",Lang::Ko=>"종류를 바꾸면 마지막에 사용한 브러시가 선택됩니다.",
        }),
        "brush" => Tip::new(
            l.text("筆刷", "ブラシ", "Brush"),
            l.text(
                "選擇筆刷或調整筆觸參數。",
                "ブラシの種類や描き味を設定します。",
                "Choose a brush or adjust stroke settings.",
            ),
        ),
        "comic" => Tip::new(
            l.text("漫畫工具", "マンガツール", "Comic tools"),
            l.text(
                "設定文字、對話框與分格。",
                "文字、フキダシ、コマ枠を設定します。",
                "Configure text, balloons and panels.",
            ),
        ),
        "favorites" => Tip::new(
            l.text("常用筆刷", "お気に入り", "Favourites"),
            l.text(
                "套用已儲存的筆刷設定。",
                "保存済みのブラシ設定を適用します。",
                "Apply a saved brush preset.",
            ),
        ),
        "tools" => Tip::new(
            l.text("工具", "ツール", "Tools"),
            l.text(
                "從完整工具清單中選擇。",
                "ツール一覧から選択します。",
                "Choose from all available tools.",
            ),
        ),
        "color" => Tip::new(
            l.text("顏色", "カラー", "Colour"),
            l.text(
                "設定前景色、背景色與色票。",
                "描画色、背景色、カラーセットを設定します。",
                "Manage paint colours and swatches.",
            ),
        ),
        "blend" => Tip::new(
            l.text("混色模式", "合成モード", "Blending"),
            l.text(
                "選擇與下方圖層混色的方式。",
                "下のレイヤーとの合成方法を選びます。",
                "Choose how this layer blends with layers below.",
            ),
        ),
        "flow" => Tip::new(
            l.text("工作流程", "ワークフロー", "Workflows"),
            l.text(
                "管理工作區配置與常用操作。",
                "画面配置やよく使う操作を管理します。",
                "Manage workspace layouts and frequently used actions.",
            ),
        ),
        "quick" => Tip::new(
            l.text("快速存取", "クイックアクセス", "Quick access"),
            l.text(
                "顯示自訂的常用命令。",
                "登録したコマンドを表示します。",
                "Show your custom command list.",
            ),
        ),
        _ => return None,
    })
}

fn color(a: &App, c: colors_panel::Control) -> Tip {
    use colors_panel::{Control::*, MixMode};
    let l = a.work.lang();
    match c {
        Model(hsv) => Tip::new(
            if hsv { "HSV" } else { "RGB" },
            l.text(
                "切換色彩滑桿模式。",
                "カラースライダーの種類を切り替えます。",
                "Switch the colour slider model.",
            ),
        ),
        Track(i) => Tip::new(
            colors_panel::channel_name(i),
            l.text(
                "拖曳調整這個色彩通道。",
                "ドラッグで色成分を調整します。",
                "Drag to adjust this colour channel.",
            ),
        ),
        Number(i) => Tip::new(
            format!(
                "{}   0–{}",
                colors_panel::channel_name(i),
                colors_panel::channel_max(i)
            ),
            l.text(
                "輸入精確的通道數值。",
                "色成分の値を入力します。",
                "Enter an exact channel value.",
            ),
        ),
        Hex => Tip::new(
            hex_color(a.work.brush.rgb),
            l.text(
                "輸入 HEX 色碼。",
                "HEX 値を入力します。",
                "Enter a hex colour code.",
            ),
        ),
        Grid(near) => Tip::new(
            if near {
                Pane::Approximate
            } else {
                Pane::Intermediate
            }
            .title(l),
            l.text(
                "點選色塊設定前景色。",
                "色をクリックして描画色にします。",
                "Click a colour to use it for painting.",
            ),
        ),
        Float(p) => Tip::new(
            p.title(l),
            l.text(
                "將面板移到獨立視窗。",
                "独立したウィンドウに移します。",
                "Move this panel into a separate window.",
            ),
        ),
        Anchor(_) => Tip::new(
            l.text("角落顏色", "四隅の色", "Corner colour"),
            l.text(
                "以前景色設定這一角。",
                "この角を描画色にします。",
                "Set this corner to the foreground colour.",
            ),
        ),
        Axes => Tip::new(
            l.text("近似色座標", "近似色の軸", "Colour axes"),
            l.text(
                "切換水平與垂直方向的色彩通道。",
                "縦横の色チャンネルを変更します。",
                "Change the channels on the grid axes.",
            ),
        ),
        Span => Tip::new(
            l.text("近似色範圍", "近似色の範囲", "Colour range"),
            l.text(
                "調整相鄰顏色的差異。",
                "隣り合う色の差を調整します。",
                "Change the variation between nearby colours.",
            ),
        ),
        History => Tip::new(
            l.text("顏色歷史記錄", "カラーヒストリー", "Colour history"),
            l.text(
                "點選曾用顏色作為前景色。",
                "以前使った色を描画色にします。",
                "Reuse a recent paint colour.",
            ),
        ),
        HistoryClear => Tip::new(
            l.text("清除顏色記錄", "履歴を消去", "Clear colour history"),
            l.text(
                "移除所有曾用顏色記錄。",
                "使った色の履歴をすべて消去します。",
                "Remove all recent colours.",
            ),
        ),
        Mode(MixMode::Paint) => Tip::new(
            l.text("上色", "塗る", "Paint"),
            l.text(
                "將前景色塗在混色板上。",
                "描画色を混色パレットに塗ります。",
                "Paint on the mixing pad with the foreground colour.",
            ),
        ),
        Mode(MixMode::Smear) => Tip::new(
            l.text("混色", "混ぜる", "Mix"),
            l.text(
                "拖曳混合板上的顏色。",
                "ドラッグしてパレットの色を混ぜます。",
                "Drag to blend colours on the pad.",
            ),
        ),
        Mode(MixMode::Pick) => Tip::new(
            l.text("取色", "色を拾う", "Pick colour"),
            l.text(
                "從混色板取樣前景色。",
                "混色パレットから色を拾います。",
                "Sample a paint colour from the pad.",
            ),
        ),
        Diameter => Tip::new(
            l.text("混色筆尺寸", "混色ブラシサイズ", "Mixing brush size"),
            l.text(
                "拖曳調整混色筆直徑。",
                "ドラッグで混色ブラシの太さを変更します。",
                "Drag to change the mixing brush diameter.",
            ),
        ),
        MixUndo => Tip::new(
            l.text("復原混色", "混色を取り消す", "Undo mixing"),
            l.text(
                "還原混色板的上一步操作。",
                "パレットの直前の操作を取り消します。",
                "Undo the last change to the pad.",
            ),
        ),
        MixClear => Tip::new(
            l.text("清空混色板", "パレットを消去", "Clear pad"),
            l.text(
                "移除混色板上的顏色。",
                "混色パレットの色を消します。",
                "Remove paint from the mixing pad.",
            ),
        ),
        Pad => Tip::new(
            l.text("混色板", "混色パレット", "Mixing pad"),
            l.text(
                "在這裡試色、混色或取樣。",
                "ここで色を試したり混ぜたりできます。",
                "Test, mix or sample colours here.",
            ),
        ),
        Load => Tip::new(
            l.text("載入參考圖", "参照画像を開く", "Open reference"),
            l.text(
                "選擇一張圖片供繪圖時參考。",
                "作画の参考にする画像を選択します。",
                "Choose an image to use as a reference.",
            ),
        ),
        Remove => Tip::new(
            l.text("移除參考圖", "参照画像を閉じる", "Close reference"),
            l.text(
                "從輔助預覽移除圖片。",
                "サブビューから画像を外します。",
                "Remove the image from the sub view.",
            ),
        ),
        View => Tip::new(
            l.text("輔助預覽", "サブビュー", "Sub view"),
            l.text(
                "載入參考圖後可拖曳或取色。",
                "画像を開いて移動や色の取得ができます。",
                "Load an image to pan or sample colours.",
            ),
        ),
        Pan => Tip::new(
            l.text("平移參考圖", "参照画像を移動", "Pan reference"),
            l.text(
                "拖曳移動參考圖的顯示位置。",
                "ドラッグして表示位置を変えます。",
                "Drag to reposition the reference image.",
            ),
        ),
        Sample => Tip::new(
            l.text("參考圖取色", "参照画像から色を拾う", "Sample reference"),
            l.text(
                "點選參考圖設定前景色。",
                "画像をクリックして描画色を指定します。",
                "Click the reference to set the foreground colour.",
            ),
        ),
        Fit => Tip::new(
            l.text("符合預覽區", "全体表示", "Fit reference"),
            l.text(
                "顯示完整參考圖。",
                "参照画像全体を表示します。",
                "Show the entire reference image.",
            ),
        ),
        Zoom(true) => Tip::new(
            l.text("放大參考圖", "参照画像を拡大", "Zoom in"),
            l.text(
                "放大參考圖細節。",
                "参照画像の細部を拡大します。",
                "Inspect details in the reference image.",
            ),
        ),
        Zoom(false) => Tip::new(
            l.text("縮小參考圖", "参照画像を縮小", "Zoom out"),
            l.text(
                "檢視更大範圍的參考圖。",
                "参照画像を広く表示します。",
                "Show more of the reference image.",
            ),
        ),
        Info => Tip::new(
            l.text("資訊", "情報", "Information"),
            l.text(
                "查看游標位置與色彩資訊。",
                "カーソル位置や色の情報を確認します。",
                "Inspect cursor coordinates and colour values.",
            ),
        ),
    }
}
