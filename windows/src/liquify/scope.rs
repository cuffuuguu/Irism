//! Explain which planes share the distortion and identify the first layer
//! that prevents an atomic edit. Status messages must fit the canvas strip.
use super::*;

fn tr(l: Lang, [ja, zh, hans, en, ko]: [&'static str; 5]) -> &'static str {
    match l {
        Lang::Ja => ja,
        Lang::Zh => zh,
        Lang::ZhHans => hans,
        Lang::En => en,
        Lang::Ko => ko,
    }
}

pub(super) fn summary(l: Lang, [layers, masks]: [usize; 2]) -> String {
    match (layers, masks, l) {
        (0, n, Lang::Ja) => format!("マスクのみ　{n} 枚"),
        (0, n, Lang::Zh) => format!("僅蒙版　{n} 個"),
        (0, n, Lang::ZhHans) => format!("仅蒙版　{n} 个"),
        (0, n, Lang::Ko) => format!("마스크만 {n}개"),
        (0, 1, Lang::En) => "1 mask only".into(),
        (0, n, Lang::En) => format!("{n} masks only"),
        (p, m, Lang::Ja) => format!("レイヤー {p} 枚　·　連動マスク {m} 枚"),
        (p, m, Lang::Zh) => format!("{p} 個圖層　·　{m} 個連動蒙版"),
        (p, m, Lang::ZhHans) => format!("{p} 个图层　·　{m} 个联动蒙版"),
        (p, m, Lang::Ko) => format!("레이어 {p}개　·　연결된 마스크 {m}개"),
        (p, m, Lang::En) => format!(
            "{p} layer{}  ·  {m} linked mask{}",
            if p == 1 { "" } else { "s" },
            if m == 1 { "" } else { "s" }
        ),
    }
}

pub(super) fn reason(work: &Studio, issue: LiquifyIssue) -> String {
    use LiquifyIssue::*;
    let l = work.lang();
    let (i, text) = match issue {
        Busy => {
            return tr(
                l,
                [
                    "操作を終了してから再試行してください",
                    "請先結束目前的操作",
                    "请先结束当前操作",
                    "Finish the current operation first",
                    "현재 작업을 먼저 마치세요",
                ],
            )
            .into();
        }
        QuickMask => {
            return tr(
                l,
                [
                    "クイックマスクを終了してください",
                    "請先結束快速蒙版",
                    "请先结束快速蒙版",
                    "Exit Quick Mask first",
                    "퀵 마스크를 먼저 종료하세요",
                ],
            )
            .into();
        }
        Target => {
            return tr(
                l,
                [
                    "画素またはレイヤーマスクを選択してください",
                    "請選取圖層像素或蒙版",
                    "请选择图层像素或蒙版",
                    "Select pixels or a layer mask",
                    "픽셀 또는 레이어 마스크를 선택하세요",
                ],
            )
            .into();
        }
        Empty => {
            return tr(
                l,
                [
                    "変形する画素やマスクがありません",
                    "找不到可液化的像素或蒙版內容",
                    "找不到可液化的像素或蒙版内容",
                    "No pixels or mask details to liquify",
                    "변형할 픽셀이나 마스크가 없습니다",
                ],
            )
            .into();
        }
        Hidden(i) => (
            i,
            [
                "レイヤーと親フォルダーを表示してください",
                "請顯示圖層和上層資料夾",
                "请显示图层和上级文件夹",
                "Show this layer and its parents",
                "레이어와 상위 폴더를 표시하세요",
            ],
        ),
        Locked(i) => (
            i,
            [
                "レイヤーと親フォルダーのロックを解除してください",
                "請解除圖層和上層資料夾鎖定",
                "请解除图层和上级文件夹锁定",
                "Unlock this layer and its parents",
                "레이어와 상위 폴더의 잠금을 해제하세요",
            ],
        ),
        PositionLocked(i) => (
            i,
            [
                "位置のロックを解除してください",
                "請解除圖層或資料夾的位置鎖定",
                "请解除图层或文件夹的位置锁定",
                "Unlock the layer or folder position",
                "레이어 또는 폴더의 위치 잠금을 해제하세요",
            ],
        ),
        AlphaLocked(i) => (
            i,
            [
                "透明ピクセルのロックを解除してください",
                "請解除透明度鎖定",
                "请解除透明度锁定",
                "Unlock transparent pixels",
                "투명 픽셀 잠금을 해제하세요",
            ],
        ),
        Unsupported(i) => (
            i,
            [
                "ラスターレイヤーのみを選択してください",
                "僅支援點陣圖層，請調整選取範圍",
                "仅支持栅格图层，请调整所选图层",
                "Select only raster layers",
                "래스터 레이어만 선택하세요",
            ],
        ),
        MultipleMasks(i) => (
            i,
            [
                "連動を解除したマスクを 1 枚選択してください",
                "請單選一個已解除連動的蒙版",
                "请单选一个已解除联动的蒙版",
                "Select one unlinked mask",
                "연결을 해제한 마스크 하나를 선택하세요",
            ],
        ),
        DisabledMask(i) => (
            i,
            [
                "マスクを有効にしてください",
                "請先啟用蒙版",
                "请先启用蒙版",
                "Enable this mask first",
                "마스크를 먼저 활성화하세요",
            ],
        ),
    };
    let name: String = work
        .doc()
        .info(i)
        .map_or("", |v| v.name.as_str())
        .chars()
        .filter(|c| !c.is_control())
        .take(24)
        .collect();
    format!("{name}  ·  {}", tr(l, text))
}

pub(super) fn limit(l: Lang) -> &'static str {
    tr(
        l,
        [
            "タイル上限を超えました。Ctrl+Z で戻してください",
            "超過圖塊上限，請按 Ctrl+Z 復原",
            "超过图块上限，请按 Ctrl+Z 撤销",
            "Tile limit exceeded. Press Ctrl+Z to undo.",
            "타일 한도를 초과했습니다. Ctrl+Z로 실행 취소하세요.",
        ],
    )
}
pub(super) fn stale(l: Lang) -> &'static str {
    tr(
        l,
        [
            "対象が変更されたため、ゆがみを取り消しました",
            "目標已變更，已取消液化",
            "目标已变更，已取消液化",
            "Target changed. Liquify cancelled.",
            "대상이 변경되어 픽셀 유동화를 취소했습니다.",
        ],
    )
}
