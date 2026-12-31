use super::*;

pub(crate) fn unavailable(l: Lang) -> &'static str {
    tr(
        l,
        [
            "WinTab 未連線，暫用 Windows Ink。連接繪圖板後按 F6 重試。",
            "WinTab 未连接，暂用 Windows Ink。连接数位板后按 F6 重试。",
            "WinTab に接続できないため、Windows Ink を使用します。ペンタブレットを接続後、F6 で再試行できます。",
            "WinTab is unavailable. Using Windows Ink. Connect your tablet and press F6 to retry.",
            "WinTab에 연결할 수 없어 Windows Ink를 사용합니다. 태블릿을 연결한 후 F6을 눌러 다시 시도하세요.",
        ],
    )
}

pub(crate) fn switched(l: Lang, mode: Mode, connected: bool, saved: bool) -> String {
    let label = mode.label_for(connected, l);
    let hint = if !saved {
        tr(
            l,
            [
                "輸入方式已切換，但未能儲存偏好。",
                "输入方式已切换，但未能保存偏好设置。",
                "入力方式を切り替えましたが、設定を保存できませんでした。",
                "Input switched. Could not save the preference.",
                "입력 방식을 변경했지만 설정을 저장하지 못했습니다.",
            ],
        )
    } else {
        tr(
            l,
            [
                "Shift+F6 恢復自動",
                "Shift+F6 恢复自动",
                "Shift+F6 で自動判別に戻す",
                "Shift+F6 for automatic detection",
                "Shift+F6으로 자동 감지 복원",
            ],
        )
    };
    format!("{label}   ·   {hint}")
}

pub(crate) fn connection(l: Lang, connected: bool) -> &'static str {
    if connected {
        tr(
            l,
            [
                "WinTab 已連線",
                "WinTab 已连接",
                "WinTab に接続しました。",
                "WinTab connected",
                "WinTab이 연결되었습니다.",
            ],
        )
    } else {
        tr(
            l,
            [
                "WinTab 已中斷，暫用 Windows Ink。",
                "WinTab 已断开，暂用 Windows Ink。",
                "WinTab との接続が切れたため、Windows Ink に切り替えました。",
                "WinTab disconnected. Using Windows Ink.",
                "WinTab 연결이 끊겨 Windows Ink로 전환했습니다.",
            ],
        )
    }
}
