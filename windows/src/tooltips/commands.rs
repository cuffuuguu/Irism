use super::*;

// Resolve against the same current profile as the key handler, including
// unbound keys and replacements. Only evaluated after the hover delay.
fn shortcut(p: &Preferences, id: &str) -> Option<String> {
    let chords = "CTRL+N CTRL+O CTRL+S CTRL+SHIFT+E CTRL+SHIFT+ALT+E CTRL+Z CTRL+Y CTRL+SHIFT+Z CTRL+X CTRL+C CTRL+V DELETE ALT+BACKSPACE ALT+DELETE CTRL+D CTRL+SHIFT+I CTRL+T CTRL+0 CTRL+1 CTRL+ALT+0 + - CTRL++ CTRL+- CTRL+NUM+ CTRL+NUM- TAB CTRL+SHIFT+N CTRL+J CTRL+G CTRL+E CTRL+[ CTRL+] F1 F3 F6 F7 B P E N T I M L W K V G U J H R F A X";
    p.keys
        .keys()
        .map(String::as_str)
        .chain(chords.split_ascii_whitespace())
        .find(|key| p.shortcut(key).as_deref() == Some(id))
        .map(|key| {
            key.replace("CTRL+", "Ctrl+")
                .replace("SHIFT+", "Shift+")
                .replace("ALT+", "Alt+")
                .replace("NUM", "Num")
                .replace("TAB", "Tab")
                .replace("DELETE", "Delete")
                .replace("BACKSPACE", "Backspace")
        })
}

impl Tip {
    pub(super) fn with_key(mut self, a: &App, id: &str) -> Self {
        if let Some(chord) = shortcut(&a.work.prefs, id) {
            self.title.push_str("   ·   ");
            self.title.push_str(&chord);
        }
        self
    }
}

pub(super) fn tool(a: &App, t: Tool) -> Tip {
    use Tool::*;
    let l = a.work.lang();
    let body = match t {
        Ink => migration::tr(l, [
            "繪製清晰的墨線。點一下，再按住 Shift 點下一點，以兩端筆壓畫直線。",
            "绘制清晰的墨线。点击一点，再按住 Shift 点击下一点，保持两端笔压画直线。",
            "くっきりした線を描きます。始点を打ち、Shift を押しながら次の点を打つと、両端の筆圧で直線を描きます。",
            "Draw crisp ink lines. Tap, then Shift-click the next point to connect them with pressure at both ends.",
            "선명한 잉크 선을 그립니다. 한 점을 찍고 Shift 키를 누른 채 다음 점을 찍으면 양쪽 필압을 반영한 직선이 그려집니다.",
        ]),
        Pencil => l.text(
            "畫出帶有顆粒的草稿線條。",
            "粒子感のある線で下描きします。",
            "Sketch with a grainy pencil stroke.",
        ),
        Erase => l.text(
            "擦除目前圖層的內容。",
            "現在のレイヤーの描画を消します。",
            "Erase on the current layer.",
        ),
        Airbrush => l.text(
            "噴塗柔和的漸層。",
            "柔らかなグラデーションを吹き付けます。",
            "Spray a soft wash of colour.",
        ),
        Flat => migration::tr(l, [
            "用平筆、圓頭、榛形或鬃毛筆堆色與揉色。",
            "用平笔、圆头、榛形或鬃毛笔堆色与揉色。",
            "平筆・丸筆・フィルバート・豚毛筆で色を重ねたり、なじませたりします。",
            "Build up or blend colour with flat, round, filbert or bristle tips.",
            "평붓, 둥근붓, 필버트, 돼지털 붓으로 색을 쌓거나 섞습니다.",
        ]),
        Water => l.text(
            "讓筆色與畫布上的顏色混合。",
            "下の色と混ぜながら塗ります。",
            "Blend paint with existing colour.",
        ),
        Smudge => l.text(
            "拖曳推開畫布上的顏色。",
            "ドラッグして色を引き延ばします。",
            "Drag to pull colour along the stroke.",
        ),
        Blur => l.text(
            "柔化筆觸經過的邊緣。",
            "なぞった部分の境界をぼかします。",
            "Soften edges under the brush.",
        ),
        Chalk => l.text(
            "畫出粉彩質感的筆觸。",
            "チョークの質感で描きます。",
            "Draw textured chalk strokes.",
        ),
        Glaze => l.text(
            "疊加薄透的色彩。",
            "淡い色を重ねます。",
            "Build colour in translucent layers.",
        ),
        Marker => l.text(
            "畫出麥克筆筆觸。",
            "マーカーで塗ります。",
            "Paint with a marker stroke.",
        ),
        Spray => l.text(
            "噴灑分散的色點。",
            "細かな色の粒を散らします。",
            "Scatter fine dots of colour.",
        ),
        Bucket => migration::tr(l,[
            "點選或拖過多個區域填色。一般填色時按住 Shift 可暫時切換單層與多層取樣。",
            "点击或拖过多个区域填色。普通填色时按住 Shift 可临时切换单层和多层取样。",
            "クリックまたはドラッグで塗りつぶします。通常の塗りつぶしでは、Shift を押すと複数参照が一時的に切り替わります。",
            "Click or drag across areas to fill. Hold Shift during regular fill to switch between single and multiple layers for one stroke.",
            "클릭하거나 드래그해 여러 영역을 채웁니다. 일반 채우기에서 Shift를 누르면 단일 및 복수 참조를 일시 전환합니다.",
        ]),
        Gradient => l.text(
            "拖曳設定漸層方向與長度。",
            "ドラッグでグラデーションの向きと長さを指定します。",
            "Drag to set the direction and length of a gradient.",
        ),
        Radial => l.text(
            "從中心向外拖曳設定漸層半徑。",
            "中心からドラッグして半径を指定します。",
            "Drag outwards to set the gradient radius.",
        ),
        Pick => l.text(
            "點選畫布取樣顏色。",
            "クリックした位置の色を取得し、描画色に設定します。",
            "Sample a colour from the canvas.",
        ),
        Rect => l.text(
            "拖曳選取矩形區域。",
            "ドラッグして矩形を選択します。",
            "Drag to select a rectangle.",
        ),
        Ellipse => l.text(
            "拖曳選取橢圓區域。",
            "ドラッグして楕円を選択します。",
            "Drag to select an ellipse.",
        ),
        Lasso => l.text(
            "沿著要選取的範圍描繪輪廓。",
            "選択したい範囲を囲みます。",
            "Trace an outline to select an area.",
        ),
        Wand => migration::tr(l,[
            "點選相近顏色。Shift 加選、Alt 減選，Ctrl 暫時切換單層與多層取樣。",
            "点击相似颜色。Shift 加选、Alt 减选，Ctrl 临时切换单层和多层取样。",
            "Shift で選択範囲に追加、Alt で一部を解除。Ctrl を押すと複数参照が一時的に切り替わります。",
            "Click to select similar colours. Shift adds, Alt subtracts, Ctrl temporarily switches between single and multiple layers.",
            "비슷한 색을 선택합니다. Shift로 추가, Alt로 제거, Ctrl로 단일 및 복수 참조를 일시 전환합니다.",
        ]),
        Move => l.text(
            "拖曳移動選取內容或圖層。",
            "選択範囲の内容やレイヤーを移動します。",
            "Drag to move a selection or layer.",
        ),
        Line => l.text(
            "拖曳指定直線的起點和終點。",
            "始点から終点までドラッグします。",
            "Drag between two points to draw a line.",
        ),
        Box => l.text(
            "沿對角線拖曳繪製矩形。",
            "対角にドラッグして長方形を描きます。",
            "Drag between opposite corners to draw a rectangle.",
        ),
        Oval => l.text(
            "拖曳繪製橢圓形。",
            "ドラッグして楕円を描きます。",
            "Drag to draw an ellipse.",
        ),
        Pan => l.text(
            "拖曳平移畫布視野。",
            "ドラッグして表示位置を移動します。",
            "Drag to pan the canvas view.",
        ),
        Rotate => l.text(
            "拖曳旋轉畫布視角。",
            "ドラッグして表示を回転します。",
            "Drag to rotate the canvas view.",
        ),
        _ => t.comic_hint(l),
    };
    Tip::new(t.title(l), body).with_key(a, &format!("tool.{}", t.code()))
}

pub(super) fn command(a: &App, id: &str) -> Option<Tip> {
    let l = a.work.lang();
    if brush_palette::ACTIONS.contains(&id) {
        return Some(Tip::new(brush_palette::action_name(l,id),"").with_key(a,id));
    }
    if let Some((name, hint)) = selection_tools::controls::hint(l, id) {
        return Some(Tip::new(name, hint).with_key(a, id));
    }
    if let Some(mode) = selection_tools::mode(id) {
        return Some(Tip::new(mode.title(l), mode.hint(l)).with_key(a, id));
    }
    if let Some(edge @ (SelectionEdge::Smooth | SelectionEdge::Border)) = SelectionEdge::command(id) {
        return Some(Tip::new(edge.title(l), selection_tools::edge_hint(edge, l)).with_key(a, id));
    }
    if let Some(mode) = subtools::bucket::mode(id) {
        return Some(Tip::new(mode.title(l), subtools::bucket::hint(mode, l)).with_key(a, id));
    }
    if let Some((title, body)) = sampling::hint(a, id) {
        return Some(Tip::new(title, body).with_key(a,id));
    }
    let tip = match id {
        "file.new" => Tip::new(
            l.text("新增畫布", "新規作成", "New canvas"),
            l.text(
                "指定寬度、高度與解析度。",
                "幅、高さ、解像度を指定します。",
                "Set the width, height and resolution.",
            ),
        ),
        "file.open" => Tip::new(
            l.text("開啟", "開く", "Open"),
            l.text(
                "選擇要編輯的專案或圖片。",
                "作品や画像を選択します。",
                "Choose a project or image to edit.",
            ),
        ),
        "file.save" => Tip::new(
            l.text("儲存", "保存", "Save"),
            l.text(
                "儲存目前作品的變更。",
                "編集中の作品を保存します。",
                "Save changes to this project.",
            ),
        ),
        "file.export" => Tip::new(
            l.text("匯出", "書き出し", "Export"),
            l.text(
                "選擇格式並輸出作品副本。",
                "形式を選んで作品のコピーを書き出します。",
                "Choose a format and export a copy.",
            ),
        ),
        "undo" => Tip::new(
            l.text("復原", "取り消し", "Undo"),
            l.text(
                "還原上一步操作。",
                "直前の操作を取り消します。",
                "Reverse the last edit.",
            ),
        ),
        "redo" => Tip::new(
            l.text("重做", "やり直し", "Redo"),
            l.text(
                "重新執行剛復原的操作。",
                "取り消した操作をやり直します。",
                "Repeat the edit you just undid.",
            ),
        ),
        "cut" => Tip::new(
            l.text("剪下", "切り取り", "Cut"),
            l.text(
                "將內容移到剪貼簿。",
                "内容をクリップボードに移します。",
                "Move content to the clipboard.",
            ),
        ),
        "copy" => Tip::new(
            l.text("複製", "コピー", "Copy"),
            l.text(
                "複製內容到剪貼簿。",
                "内容をクリップボードにコピーします。",
                "Copy content to the clipboard.",
            ),
        ),
        "paste" => Tip::new(
            l.text("貼上", "貼り付け", "Paste"),
            l.text(
                "插入剪貼簿的圖片。",
                "クリップボードの画像を貼り付けます。",
                "Insert the image from the clipboard.",
            ),
        ),
        "clear" => Tip::new(
            l.text("清除", "消去", "Clear"),
            l.text(
                "清除選取範圍或目前圖層的內容。",
                "選択範囲または現在のレイヤーを消去します。",
                "Clear the selection or current layer.",
            ),
        ),
        "fill" => Tip::new(
            l.text("填入前景色", "描画色で塗りつぶす", "Fill foreground"),
            l.text(
                "以前景色填滿選取範圍或圖層。",
                "描画色で選択範囲やレイヤーを塗りつぶします。",
                "Fill the selection or layer with the foreground colour.",
            ),
        ),
        "sel.none" => Tip::new(
            l.text("取消選取", "選択を解除", "Deselect"),
            l.text(
                "移除目前的選取範圍。",
                "現在の選択範囲を解除します。",
                "Remove the selection boundary.",
            ),
        ),
        "sel.invert" => Tip::new(
            l.text("反轉選取", "選択範囲を反転", "Invert selection"),
            l.text(
                "改為選取範圍外的區域。",
                "選択範囲の外側を選択します。",
                "Select the area outside the selection.",
            ),
        ),
        "sel.grow" => Tip::new(
            crate::migration::tr(l, ["擴大選區", "扩大选区", "選択範囲を拡張", "Expand selection", "선택 범위 확대"]),
            crate::migration::tr(l, [
                "輸入向外擴大的像素數。",
                "输入向外扩大的像素数。",
                "外側に広げるピクセル数を指定します。",
                "Enter the number of pixels to expand outwards.",
                "바깥쪽으로 늘릴 픽셀 수를 입력합니다.",
            ]),
        ),
        "sel.shrink" => Tip::new(
            crate::migration::tr(l, ["縮小選區", "缩小选区", "選択範囲を縮小", "Shrink selection", "선택 범위 축소"]),
            crate::migration::tr(l, [
                "輸入向內縮小的像素數。",
                "输入向内缩小的像素数。",
                "内側に縮めるピクセル数を指定します。",
                "Enter the number of pixels to shrink inwards.",
                "안쪽으로 줄일 픽셀 수를 입력합니다.",
            ]),
        ),
        "sel.feather" => Tip::new(
            crate::migration::tr(l, ["邊界模糊", "边界模糊", "境界をぼかす", "Feather", "경계 흐리기"]),
            crate::migration::tr(l, [
                "柔化選區邊緣。",
                "柔化选区边缘。",
                "選択範囲の境界を滑らかにします。",
                "Soften the selection edges.",
                "선택 영역 가장자리를 부드럽게 합니다.",
            ]),
        ),
        "sel.quick" => Tip::new(
            l.text("快速蒙版", "クイックマスク", "Quick mask"),
            crate::migration::tr(l, [
                "用畫筆加選，橡皮擦減選。",
                "用画笔加选，橡皮擦减选。",
                "ペンで追加、消しゴムで削除。",
                "Paint to add, erase to subtract.",
                "브러시로 추가하고 지우개로 뺍니다.",
            ]),
        ),
        "sel.save" => Tip::new(
            l.text("儲存選擇範圍", "選択範囲をストック", "Save selection"),
            crate::migration::tr(l, [
                "存成可重用的選區圖層。",
                "保存为可重复使用的选区图层。",
                "再利用できる選択範囲レイヤーとして保存。",
                "Save as a reusable selection layer.",
                "다시 사용할 수 있는 선택 영역 레이어로 저장합니다.",
            ]),
        ),
        "transform" => Tip::new(
            l.text("變形", "変形", "Transform"),
            l.text(
                "移動、縮放或旋轉內容。",
                "内容を移動、拡大縮小、回転します。",
                "Move, resize or rotate content.",
            ),
        ),
        "view.fit" => Tip::new(
            l.text("符合視窗", "全体表示", "Fit canvas"),
            l.text(
                "縮放至可看見整張畫布。",
                "キャンバス全体を表示します。",
                "Zoom to show the whole canvas.",
            ),
        ),
        "view.actual" => Tip::new(
            l.text("實際大小", "等倍表示", "Actual size"),
            l.text(
                "以 100% 顯示作品。",
                "作品を 100% で表示します。",
                "View the artwork at 100%.",
            ),
        ),
        "view.flip" => Tip::new(
            l.text("水平翻轉檢視", "左右反転表示", "Flip view"),
            l.text(
                "以鏡像檢查構圖。",
                "左右反転して構図を確認します。",
                "Mirror the view to check the composition.",
            ),
        ),
        "view.reset" => Tip::new(
            l.text("重設檢視", "表示をリセット", "Reset view"),
            l.text(
                "恢復預設的畫布視角。",
                "標準の表示に戻します。",
                "Restore the default canvas view.",
            ),
        ),
        "view.angle" => Tip::new(
            l.text("旋轉角度", "回転角度", "View angle"),
            l.text(
                "輸入畫布的顯示角度。",
                "表示角度を入力します。",
                "Enter the view rotation in degrees.",
            ),
        ),
        "view.in" => Tip::new(
            l.text("放大", "拡大", "Zoom in"),
            l.text(
                "放大檢視畫面細節。",
                "細部を拡大して表示します。",
                "Magnify the view to inspect details.",
            ),
        ),
        "view.out" => Tip::new(
            l.text("縮小", "縮小", "Zoom out"),
            l.text(
                "檢視更大範圍的畫布。",
                "より広い範囲を表示します。",
                "Show more of the canvas.",
            ),
        ),
        "view.focus" => Tip::new(
            l.text("專注模式", "集中モード", "Focus mode"),
            l.text(
                "隱藏或顯示工作面板。",
                "パネルの表示を切り替えます。",
                "Hide or show workspace panels.",
            ),
        ),
        "help" => Tip::new(
            l.text("操作指南", "操作ガイド", "Quick guide"),
            l.text(
                "查看繪圖操作與快捷鍵。",
                "操作方法とショートカットを確認します。",
                "Review drawing controls and shortcuts.",
            ),
        ),
        "layer.clip" => Tip::new(
            l.text(
                "剪裁至下方圖層",
                "下のレイヤーでクリッピング",
                "Clip to layer below",
            ),
            l.text(
                "以下方圖層的形狀限制顯示範圍。",
                "下のレイヤーの形に合わせて表示します。",
                "Limit visibility to the shape of the layer below.",
            ),
        ),
        "layer.alpha" => Tip::new(
            l.text("鎖定透明像素", "透明ピクセルをロック", "Lock transparency"),
            l.text(
                "保留透明度，僅在已有顏色處繪圖。",
                "透明度を保ったまま色を変更します。",
                "Recolour painted pixels while preserving transparency.",
            ),
        ),
        "layer.lock" => Tip::new(
            l.text("鎖定圖層", "レイヤーをロック", "Lock layer"),
            l.text(
                "禁止或允許編輯目前圖層。",
                "現在のレイヤーの編集を制限または許可します。",
                "Prevent or allow edits to the current layer.",
            ),
        ),
        "layer.visible" => Tip::new(
            l.text("圖層可見性", "レイヤー表示", "Layer visibility"),
            l.text(
                "顯示或隱藏這個圖層。",
                "このレイヤーの表示を切り替えます。",
                "Show or hide this layer.",
            ),
        ),
        "vector.38140" => Tip::new(
            crate::migration::tr(l, ["新增向量圖層","新建矢量图层","新規ベクターレイヤー","New vector layer","벡터 레이어 추가"]),
            crate::migration::tr(l, ["畫線後可調整控制點與線寬。","画线后可调整控制点和线宽。","描いた後で制御点や線幅を調整できます。","Edit points and line width after drawing.","그린 후 제어점과 선 굵기를 조정합니다."]),
        ),
        "menu.vector" => Tip::new(
            crate::migration::tr(l, ["向量線與控制點","矢量线与控制点","ベクター線と制御点","Vector strokes and control points","벡터 선과 제어점"]),
            crate::migration::tr(l, ["繪製、修正或擦除向量線。","绘制、修正或擦除矢量线。","ベクター線の描画・修正・消去。","Draw, correct or erase vector strokes.","벡터 선을 그리고 수정하거나 지웁니다."]),
        ),
        "layer.add" => Tip::new(
            l.text("新增圖層", "新規レイヤー", "New layer"),
            l.text(
                "建立空白繪圖圖層。",
                "空の描画レイヤーを作成します。",
                "Create an empty paint layer.",
            ),
        ),
        "layer.duplicate" => Tip::new(
            l.text("複製圖層", "レイヤーを複製", "Duplicate layer"),
            l.text(
                "建立所選圖層的副本。",
                "選んだレイヤーを複製します。",
                "Make a copy of the selected layer.",
            ),
        ),
        "layer.group" => Tip::new(
            l.text("圖層資料夾", "レイヤーフォルダー", "Layer folder"),
            l.text(
                "用資料夾整理圖層。",
                "フォルダーでレイヤーを整理します。",
                "Organise layers in a folder.",
            ),
        ),
        "layer.remove" => Tip::new(
            l.text("刪除圖層", "レイヤーを削除", "Delete layer"),
            l.text(
                "移除所選圖層。",
                "選択したレイヤーを削除します。",
                "Remove the selected layers.",
            ),
        ),
        "layer.down" => Tip::new(
            l.text("下移圖層", "下へ移動", "Move layer down"),
            l.text(
                "將圖層往下移一層。",
                "重ね順を一つ下げます。",
                "Lower the layer by one position.",
            ),
        ),
        "layer.up" => Tip::new(
            l.text("上移圖層", "上へ移動", "Move layer up"),
            l.text(
                "將圖層往上移一層。",
                "重ね順を一つ上げます。",
                "Raise the layer by one position.",
            ),
        ),
        "layer.merge" => Tip::new(
            l.text("向下合併", "下のレイヤーと結合", "Merge down"),
            l.text(
                "與下方圖層合為一層。",
                "下のレイヤーと一つにまとめます。",
                "Combine with the layer below.",
            ),
        ),
        "mask.edit" => Tip::new(
            l.text("編輯遮罩", "マスクを編集", "Edit mask"),
            l.text(
                "切換繪圖目標為遮罩或圖層。",
                "描画先をマスクとレイヤーで切り替えます。",
                "Switch between painting on the mask and the layer.",
            ),
        ),
        "mask.add" => Tip::new(
            l.text("新增遮罩", "マスクを作成", "Add mask"),
            l.text(
                "用遮罩控制圖層的可見範圍。",
                "マスクでレイヤーの表示範囲を調整します。",
                "Control which parts of the layer are visible.",
            ),
        ),
        "dock.history" => Tip::new(
            l.text("歷史記錄", "ヒストリー", "History"),
            l.text(
                "查看編輯步驟並回到指定狀態。",
                "編集履歴を確認し、指定した状態に戻します。",
                "Browse edits and return to a previous state.",
            ),
        ),
        "menu.layer" => Tip::new(
            l.text("圖層選單", "レイヤーメニュー", "Layer menu"),
            l.text(
                "查看完整圖層操作。",
                "レイヤーの操作一覧を開きます。",
                "Show all layer commands.",
            ),
        ),
        "color.swap" => Tip::new(
            l.text("交換前後景色", "描画色と背景色を交換", "Swap colours"),
            l.text(
                "將背景色換成目前的前景色。",
                "描画色と背景色を入れ替えます。",
                "Exchange the foreground and background colours.",
            ),
        ),
        "wheel.foreground" => Tip::new(
            migration::tr(l, ["前景色", "前景色", "メインカラー", "Foreground colour", "전경색"]),
            migration::tr(l, ["使用前景色或編輯色碼。", "使用前景色或编辑色码。", "メインカラーを使うか、色コードを編集します。", "Use the foreground colour or edit its hex code.", "전경색을 사용하거나 색상 코드를 편집합니다."]),
        ),
        "wheel.background" => Tip::new(
            migration::tr(l, ["背景色", "背景色", "サブカラー", "Background colour", "배경색"]),
            migration::tr(l, ["交換前景色與背景色。", "交换前景色和背景色。", "メインカラーとサブカラーを入れ替えます。", "Swap foreground and background colours.", "전경색과 배경색을 바꿉니다."]),
        ),
        "color.fg" => Tip::new(
            l.text("前景色", "描画色", "Foreground colour"),
            l.text(
                "輸入 HEX 色碼設定繪圖顏色。",
                "描画色を HEX で指定します。",
                "Enter a hex code for the paint colour.",
            ),
        ),
        "color.bg" => Tip::new(
            l.text("背景色", "背景色", "Background colour"),
            l.text(
                "輸入 HEX 色碼設定背景色。",
                "背景色を HEX で指定します。",
                "Enter a hex code for the background colour.",
            ),
        ),
        "color.save" => Tip::new(
            l.text("加入色票", "色を登録", "Add swatch"),
            l.text(
                "將前景色存入個人色票。",
                "描画色を自分のカラーセットに追加します。",
                "Save the foreground colour in your swatches.",
            ),
        ),
        "palette.switch" => Tip::new(
            l.text("切換色票", "カラーセット切替", "Switch palette"),
            l.text(
                "切換標準與個人色票。",
                "標準と自分のカラーセットを切り替えます。",
                "Switch between standard and personal swatches.",
            ),
        ),
        "transparent" | "wheel.transparent" => Tip::new(
            l.text("透明色", "透明色", "Transparent colour"),
            l.text(
                "用目前的筆刷擦除。",
                "現在のブラシで消します。",
                "Erase with the current brush.",
            ),
        ),
        "brush.overflow" => Tip::new(a.work.overflow_title(), match l {
            Lang::Zh => "用金旗標記其他線稿層。從空白處下筆，只畫在起筆這側，抬筆換側。",
            Lang::ZhHans => "用金旗标记其他线稿层。从空白处落笔，只画在起笔这一侧，抬笔换侧。",
            Lang::Ja => "別の線画レイヤーに金の旗を付け、空白から描き始めます。反対側を塗るときはペンを離します。",
            Lang::Ko => "다른 선화 레이어에 금색 깃발을 표시하고 빈 곳에서 시작하세요. 펜을 떼면 반대쪽에 그릴 수 있습니다.",
            Lang::En => "Flag another layer as line art. Start in a blank area and lift the pen to change sides.",
        }),
        "brush.library" => Tip::new(
            subtools::search_title(l),
            match l { Lang::Zh=>"輸入名稱或尺寸（例如 50px），跨分類搜尋並雙擊選用。",Lang::ZhHans=>"输入名称或尺寸（例如 50px），跨分类搜索并双击使用。",Lang::Ja=>"名前やサイズ（例 50px）で全種類から検索し、ダブルクリックで選択。",Lang::Ko=>"이름 또는 크기(예 50px)로 전체 검색 후 두 번 클릭해 선택하세요.",Lang::En=>"Search all categories by name or size (e.g. 50px). Double-click to use." },
        ),
        "favorite.add" => Tip::new(
            l.text("加入常用筆刷", "お気に入りに追加", "Add favourite"),
            l.text(
                "儲存目前的筆刷設定。",
                "現在のブラシ設定を保存します。",
                "Save the current brush settings.",
            ),
        ),
        "device" => Tip::new(
            l.text("繪圖板輸入", "ペン入力", "Pen input"),
            l.text(
                "切換手寫筆輸入方式。按住 Shift 點選可自動偵測。",
                "ペン入力を切り替えます。Shift＋クリックで自動検出します。",
                "Switch pen input. Shift-click for automatic detection.",
            ),
        ),
        key if key.starts_with("comic.") => {
            let body = match key {
                "comic.detail" => l.text(
                    "編輯目前工具的詳細設定。",
                    "ツールの詳細を編集します。",
                    "Edit the current tool settings.",
                ),
                "comic.size" => l.text(
                    "設定文字大小。",
                    "文字サイズを指定します。",
                    "Set the text size.",
                ),
                "comic.vertical" => l.text(
                    "切換直排與橫排。",
                    "縦書きと横書きを切り替えます。",
                    "Switch between vertical and horizontal text.",
                ),
                "comic.bold" => l.text("切換粗體字。", "太字を切り替えます。", "Toggle bold text."),
                "comic.stroke" => l.text(
                    "調整文字外框寬度。",
                    "文字のフチ幅を調整します。",
                    "Set the text outline width.",
                ),
                "comic.align" => l.text(
                    "切換文字對齊方式。",
                    "文字揃えを切り替えます。",
                    "Change text alignment.",
                ),
                "comic.fill" => l.text(
                    "切換對話框填色。",
                    "フキダシの塗りを切り替えます。",
                    "Toggle the balloon fill.",
                ),
                "comic.shape" => l.text(
                    "切換對話框形狀。",
                    "フキダシの形を切り替えます。",
                    "Change the balloon shape.",
                ),
                "comic.base" => l.text(
                    "調整對話框尾巴的寬度。",
                    "しっぽの幅を調整します。",
                    "Adjust the balloon tail width.",
                ),
                "comic.gutter" => l.text(
                    "調整畫格間距。",
                    "コマ間隔を調整します。",
                    "Adjust the gap between panels.",
                ),
                "comic.count" => l.text(
                    "設定效果線數量。",
                    "効果線の本数を指定します。",
                    "Set the number of effect lines.",
                ),
                "comic.style" => l.text(
                    "設定新增物件的預設樣式。",
                    "新しいオブジェクトの設定を変更します。",
                    "Choose defaults for new objects.",
                ),
                _ => return None,
            };
            Tip::new(a.comic_label(key).trim(), body)
        }
        _ => return None,
    };
    Some(tip.with_key(a, id))
}
