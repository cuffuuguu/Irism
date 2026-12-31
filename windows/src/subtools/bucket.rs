//! Fixed fill modes share command IDs across the dock and compact toolbar.
use super::*;
use crate::migration::tr;

pub(crate) fn buttons(area: RECT, out: &mut Vec<Element>) {
    let width = area.right - area.left;
    let height = area.bottom - area.top;
    let n = BucketMode::ALL.len() as i32;
    if width < n * 10 || height < 15 {
        return;
    }
    let stacked = height >= n * 21;
    for (i, mode) in BucketMode::ALL.into_iter().enumerate() {
        let i = i as i32;
        let r = if stacked {
            let step = (height / n).min(40);
            rect(area.left, area.top + i * step, width, step - 1)
        } else {
            let left = width * i / n;
            let right = width * (i + 1) / n;
            rect(area.left + left, area.top, right - left - 1, height.min(36))
        };
        out.push((r, Click::Cmd(mode.command())));
    }
}

pub(crate) fn selected(a: &App, key: &str) -> bool {
    a.work.tool == Tool::Bucket && !a.work.smart_flats() && a.work.bucket_mode().command() == key
}

pub(crate) fn mode(key: &str) -> Option<BucketMode> {
    BucketMode::ALL.into_iter().find(|m| m.command() == key)
}

pub(crate) fn compact(mode: BucketMode, l: Lang) -> &'static str {
    tr(
        l,
        match mode {
            BucketMode::Current => [
                "編輯圖層",
                "编辑图层",
                "編集のみ",
                "Current layer",
                "현재 레이어",
            ],
            BucketMode::Other => [
                "其他圖層",
                "其他图层",
                "他レイヤー",
                "Other layers",
                "다른 레이어",
            ],
            BucketMode::Enclose => ["圍住塗抹", "围住涂抹", "囲って塗る", "Enclose", "둘러싸기"],
            BucketMode::Leftovers => [
                "塗抹剩餘",
                "涂抹剩余",
                "すきま塗り",
                "Fill gaps",
                "틈새 칠하기",
            ],
        },
    )
}

pub(crate) fn hint(mode: BucketMode, l: Lang) -> &'static str {
    tr(
        l,
        match mode {
            BucketMode::Current => [
                "只依編輯圖層判斷邊界。",
                "只按编辑图层判断边界。",
                "編集中のレイヤーだけを参照して塗りつぶします。",
                "Use only the editing layer to find boundaries.",
                "편집 중인 레이어에서만 경계를 찾습니다.",
            ],
            BucketMode::Other => [
                "參照其他圖層的線條，在編輯圖層填色。",
                "参照其他图层的线条，在编辑图层填色。",
                "別のレイヤーの線画を参照して、編集中のレイヤーに色を塗ります。",
                "Use lines on other layers to fill the editing layer.",
                "다른 레이어의 선을 참조해 편집 중인 레이어를 채웁니다.",
            ],
            BucketMode::Enclose => [
                "圈住要填色的封閉區域。",
                "圈住要填色的封闭区域。",
                "線で閉じた部分を丸ごと囲みます。囲みからはみ出した部分は塗りません。",
                "Draw around the enclosed areas to fill.",
                "채울 닫힌 영역을 둘러쌉니다.",
            ],
            BucketMode::Leftovers => [
                "用筆掃過漏填的縫隙。",
                "用笔扫过漏填的缝隙。",
                "塗り残しがブラシの中に収まるようになぞります。",
                "Brush over unfilled gaps.",
                "색이 비어 있는 틈을 쓸어 칠합니다.",
            ],
        },
    )
}
