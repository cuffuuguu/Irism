use super::*;
use commands::{command, tool};
use documents::strip::TabButton;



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
                Tip::new(
                    crate::migration::tr(l, if layer.mask_unlinked {
                        ["蒙版未連動", "蒙版未链接", "マスクのリンクなし", "Unlinked mask", "마스크 연결 해제"]
                    } else {
                        ["編輯蒙版", "编辑蒙版", "マスクを編集", "Edit mask", "마스크 편집"]
                    }),
                    crate::migration::tr(l, [
                        "Shift 點擊啟用或停用，Alt 點擊顯示隱藏區域。",
                        "Shift 点击启用或停用，Alt 点击显示隐藏区域。",
                        "Shift＋クリックで有効／無効、Alt＋クリックでマスク範囲を表示。",
                        "Shift-click to toggle the mask. Alt-click to show masked areas.",
                        "Shift 클릭으로 마스크 전환, Alt 클릭으로 마스크 영역 표시.",
                    ]),
                )
            } else {
                Tip::new(
                    layer.name.as_str(),
                    if layer.position_locked && x >= r.left + 94 {
                        crate::migration::tr(l, ["已鎖定位置", "已锁定位置", "位置ロック中", "Position locked", "위치 잠김"])
                    } else if layer.adjustment.is_some() && x < r.left + 94 {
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
                        crate::migration::tr(l, [
                            "拖曳排序，連按兩下改名。按住 Ctrl 或 Shift 多選。",
                            "拖动排序，双击改名。按住 Ctrl 或 Shift 多选。",
                            "ドラッグで並べ替え、ダブルクリックで名前変更。Ctrl または Shift で複数選択。",
                            "Drag to reorder, double-click to rename. Hold Ctrl or Shift to select multiple layers.",
                            "끌어서 순서 변경, 두 번 클릭해 이름 변경. Ctrl 또는 Shift를 누른 채 여러 레이어를 선택하세요.",
                        ])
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
            crate::migration::tr(l, [
                "停駐、浮動或隱藏面板。",
                "停靠、浮动或隐藏面板。",
                "パネルをドッキング、フロート、非表示にします。",
                "Dock, float or hide the panel.",
                "팔레트를 고정하거나 띄우거나 숨깁니다.",
            ]),
        ),
        Click::PanelScroll(p) => Tip::new(
            p.title(l),
            crate::migration::tr(l, [
                "拖曳捲動面板。",
                "拖动以滚动面板。",
                "ドラッグでパネルをスクロール。",
                "Drag to scroll the panel.",
                "끌어서 팔레트를 스크롤합니다.",
            ]),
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
            crate::migration::tr(l, [
                "回到此步驟。",
                "回到此步骤。",
                "この時点に戻す。",
                "Return to this step.",
                "이 단계로 돌아갑니다.",
            ]),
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
            crate::migration::tr(l, [
                "影響整欄面板。",
                "影响整列面板。",
                "この列の全パネルが対象です。",
                "Applies to the whole column.",
                "이 열의 모든 팔레트에 적용됩니다.",
            ]),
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
            crate::migration::tr(l, [
                "拖曳縮圖平移畫布。",
                "拖动缩略图平移画布。",
                "サムネイルをドラッグして表示位置を移動。",
                "Drag the thumbnail to pan.",
                "썸네일을 끌어 캔버스를 이동합니다.",
            ]),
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
        "sampling" => Tip::new(
            sampling::row_name(l,id),
            migration::tr(l, [
                "選擇圖層、同一資料夾，或調整填色與選取的邊界設定。",
                "选择图层、同一文件夹，或调整填色与选区的边界设置。",
                "選択中のレイヤーや同じフォルダーを参照し、塗りつぶしと選択の境界を調整します。",
                "Choose selected layers or the same folder, or adjust fill and selection edges.",
                "선택한 레이어나 같은 폴더를 참조하고 채우기와 선택 영역의 경계를 조정합니다.",
            ]),
        ),
        "help" => Tip::new(
            l.text("說明(H)", "ヘルプ", "Help"),
            match l {
                Lang::Zh => "遷移手冊、操作指南與快捷鍵設定。",
                Lang::ZhHans => "迁移手册、操作指南与快捷键设置。",
                Lang::Ja => "移行ガイド、操作ガイド、ショートカット設定。",
                Lang::En => "Migration guide, quick guide and shortcut settings.",
                Lang::Ko => "이전 가이드, 조작 안내 및 단축키 설정.",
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
            crate::migration::tr(
                l,
                [
                    "滑過或按方向鍵預覽。點選套用，按 Esc 取消。",
                    "悬停或按方向键预览。点击应用，按 Esc 取消。",
                    "カーソルか矢印キーでプレビュー。クリックで適用、Esc でキャンセル。",
                    "Hover or use arrow keys to preview. Click to apply, Esc to cancel.",
                    "마우스를 올리거나 방향키로 미리 봅니다. 클릭으로 적용, Esc로 취소.",
                ],
            ),
        ),
        "flow" => Tip::new(
            migration::tr(l, ["工作區設定", "工作区设置", "ワークスペース設定", "Workspace settings", "작업 공간 설정"]),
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
        Spectrum(tool) => {
            let (name, help) = tool.tip(a);
            Tip::new(name, help)
        }
        Model(model) => Tip::new(
            model.title(),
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
        Palette(action) => {
            let (name, help) = action.tip(a);
            Tip::new(name, help)
        }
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
            crate::migration::tr(l, [
                "試色、混色或取樣。",
                "试色、混色或取样。",
                "試し塗り、混色、色の取得。",
                "Test, mix or sample colours.",
                "색을 시험하거나 섞거나 추출합니다.",
            ]),
        ),
        Load | Remove | View | Pan | Sample | Fit | Zoom(_) | SubView(_) => {
            let (title, hint) = crate::subview::tooltip(l, c);
            Tip::new(title, hint)
        },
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
