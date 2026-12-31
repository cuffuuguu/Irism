use super::*;

pub(crate) fn tooltip(l: Lang, key: Control) -> (&'static str, &'static str) {
    use Action::*;
    let (name, detail) = match key {
        Control::Load => (
            [
                "加入參考圖",
                "添加参考图",
                "参考画像を追加",
                "Add references",
                "참조 이미지 추가",
            ],
            [
                "可一次選取多張，或拖入面板。參考圖不會加入畫稿。",
                "可一次选择多张，或拖入面板。参考图不会加入画稿。",
                "複数選択やドロップで追加できます。原稿には入りません。",
                "Select multiple files or drop them here. References stay outside the document.",
                "여러 파일을 선택하거나 여기에 놓으세요. 원고에는 추가되지 않습니다.",
            ],
        ),
        Control::Remove => (
            [
                "移除本張",
                "移除此图",
                "この画像を外す",
                "Remove current reference",
                "현재 참조 이미지 제거",
            ],
            [
                "只從參考面板移除，保留原檔。",
                "只从参考面板移除，保留原文件。",
                "サブビューからのみ外します。元のファイルは残ります。",
                "Remove from this panel. The original file is kept.",
                "패널에서만 제거합니다. 원본은 유지됩니다.",
            ],
        ),
        Control::View => (
            ["參考圖", "参考图", "サブビュー", "Sub view", "서브 뷰"],
            [
                "滾輪縮放。用手掌拖移，用吸管取色。",
                "滚轮缩放。用手掌拖动，用吸管取色。",
                "ホイールで拡大縮小。手のひらで移動、スポイトで色を取得します。",
                "Scroll to zoom. Use the hand to pan or the eyedropper to pick a colour.",
                "휠로 확대하거나 축소합니다. 손으로 이동하고 스포이트로 색을 추출하세요.",
            ],
        ),
        Control::Pan => (
            ["平移", "平移", "手のひら", "Pan", "이동"],
            [
                "拖曳參考圖，不移動畫布。",
                "拖动参考图，不移动画布。",
                "原稿を動かさずに参考画像をドラッグします。",
                "Drag the reference independently of your canvas.",
                "캔버스를 움직이지 않고 참조 이미지만 드래그합니다.",
            ],
        ),
        Control::Sample => (
            ["取色", "取色", "スポイト", "Eyedropper", "스포이트"],
            [
                "點選設定前景色，放開時加入色彩歷史。",
                "点选设置前景色，松开时加入颜色历史。",
                "タップで描画色を取得し、離すと履歴に追加します。",
                "Pick the drawing colour. Release to add it to colour history.",
                "그릴 색을 선택하고 놓으면 색 기록에 추가됩니다.",
            ],
        ),
        Control::Fit => (
            ["符合視窗", "适合窗口", "全体表示", "Fit image", "전체 보기"],
            [
                "顯示整張參考圖，保留旋轉與翻轉。",
                "显示整张参考图，保留旋转与翻转。",
                "回転と反転を保ったまま全体を表示します。",
                "Show the whole reference and retain its rotation and flips.",
                "회전과 반전을 유지하며 전체 이미지를 표시합니다.",
            ],
        ),
        Control::Zoom(true) => (
            ["放大", "放大", "ズームイン", "Zoom in", "확대"],
            [
                "放大參考圖細節。",
                "放大参考图细节。",
                "参考画像を拡大します。",
                "Inspect details on the reference.",
                "참조 이미지의 세부를 확대합니다.",
            ],
        ),
        Control::Zoom(false) => (
            ["縮小", "缩小", "ズームアウト", "Zoom out", "축소"],
            [
                "縮小參考圖以檢視構圖。",
                "缩小参考图以查看构图。",
                "参考画像を縮小して構図を確認します。",
                "Zoom out to check the composition.",
                "축소하여 구도를 확인합니다.",
            ],
        ),
        Control::SubView(Prev) => (
            [
                "上一張",
                "上一张",
                "前の画像",
                "Previous image",
                "이전 이미지",
            ],
            [
                "回到上一張，保留各圖視角。",
                "返回上一张，保留各图视角。",
                "各画像の表示状態を保って前の画像へ。",
                "Return to the previous image with its own view.",
                "각 보기 상태를 유지하며 이전 이미지로 이동합니다.",
            ],
        ),
        Control::SubView(Next) => (
            ["下一張", "下一张", "次の画像", "Next image", "다음 이미지"],
            [
                "切換下一張，保留各圖視角。",
                "切换下一张，保留各图视角。",
                "各画像の表示状態を保って次の画像へ。",
                "Switch to the next image with its own view.",
                "각 보기 상태를 유지하며 다음 이미지로 이동합니다.",
            ],
        ),
        Control::SubView(List) => (
            [
                "參考圖清單",
                "参考图列表",
                "画像一覧",
                "Image list",
                "이미지 목록",
            ],
            [
                "切換、排列或重設檢視。清單只保留到關閉程式。",
                "切换、排序或重置视图。列表只保留到关闭程序。",
                "画像の選択・並べ替えと表示のリセット。終了時に一覧は消えます。",
                "Switch, reorder or reset the view. The list clears when Irism closes.",
                "이미지를 전환하고 순서와 보기를 조정합니다. 종료하면 목록이 지워집니다.",
            ],
        ),
        Control::SubView(Earlier) => (
            [
                "向前移一張",
                "向前移一张",
                "一つ前へ移動",
                "Move earlier",
                "앞으로 이동",
            ],
            [""; 5],
        ),
        Control::SubView(Later) => (
            [
                "向後移一張",
                "向后移一张",
                "一つ後ろへ移動",
                "Move later",
                "뒤로 이동",
            ],
            [""; 5],
        ),
        Control::SubView(Left) => (
            [
                "向左旋轉 5°",
                "向左旋转 5°",
                "左に 5° 回転",
                "Rotate left 5°",
                "왼쪽으로 5° 회전",
            ],
            [
                "逆時針旋轉參考圖。",
                "逆时针旋转参考图。",
                "参考画像を反時計回りに回転します。",
                "Turn the reference counterclockwise.",
                "참조 이미지를 시계 반대 방향으로 회전합니다.",
            ],
        ),
        Control::SubView(Right) => (
            [
                "向右旋轉 5°",
                "向右旋转 5°",
                "右に 5° 回転",
                "Rotate right 5°",
                "오른쪽으로 5° 회전",
            ],
            [
                "順時針旋轉參考圖。",
                "顺时针旋转参考图。",
                "参考画像を時計回りに回転します。",
                "Turn the reference clockwise.",
                "참조 이미지를 시계 방향으로 회전합니다.",
            ],
        ),
        Control::SubView(Upright) => (
            [
                "角度歸零",
                "角度归零",
                "回転をリセット",
                "Reset rotation",
                "회전 초기화",
            ],
            [
                "只重設旋轉角度。",
                "只重置旋转角度。",
                "回転角度だけを戻します。",
                "Restore the original angle while keeping flips and zoom.",
                "반전과 확대를 유지하고 각도만 복원합니다.",
            ],
        ),
        Control::SubView(FlipX) => (
            [
                "水平翻轉",
                "水平翻转",
                "左右反転",
                "Flip horizontally",
                "좌우 반전",
            ],
            [
                "左右鏡射參考圖，再按一次還原。",
                "左右镜像参考图，再按一次还原。",
                "左右を反転します。再度押すと戻ります。",
                "Mirror the reference left to right. Press again to restore.",
                "좌우를 바꿉니다. 다시 누르면 복원됩니다.",
            ],
        ),
        Control::SubView(FlipY) => (
            [
                "垂直翻轉",
                "垂直翻转",
                "上下反転",
                "Flip vertically",
                "상하 반전",
            ],
            [
                "上下鏡射參考圖，再按一次還原。",
                "上下镜像参考图，再按一次还原。",
                "上下を反転します。再度押すと戻ります。",
                "Mirror the reference top to bottom. Press again to restore.",
                "상하를 바꿉니다. 다시 누르면 복원됩니다.",
            ],
        ),
        Control::SubView(Reset) => (
            [
                "重設本張檢視",
                "重置此图视图",
                "この画像の表示をリセット",
                "Reset this view",
                "현재 보기 초기화",
            ],
            [""; 5],
        ),
        Control::SubView(Cancel) => (
            [
                "取消載入",
                "取消加载",
                "読み込みをキャンセル",
                "Cancel import",
                "불러오기 취소",
            ],
            [
                "放棄這批參考圖，保留先前的圖片。",
                "放弃本批参考图，保留之前的图片。",
                "今回の読み込みを中止し、元の一覧を保ちます。",
                "Discard this batch and keep the earlier references.",
                "새로 추가 중인 묶음을 취소하고 기존 목록을 유지합니다.",
            ],
        ),
        _ => return ("", ""),
    };
    (tr(l, name), tr(l, detail))
}
