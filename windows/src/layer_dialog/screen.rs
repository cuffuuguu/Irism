//! Screentone uses the native adjustment controls. Show actual print pitch
//! beside the crop and flag screen frequencies that the page cannot resolve.
use super::*;

const HINT: i32 = 38220;

fn hint(l: Lang, dpi: u16, lpi: u16) -> String {
    let (normal, limit) = match l {
        Lang::Zh => ("局部預覽，選區會成為遮罩。", "線數過高，將顯示平均濃度。"),
        Lang::ZhHans => ("局部预览，选区将成为蒙版。", "线数过高，将显示平均浓度。"),
        Lang::Ja => (
            "部分表示。選択範囲はマスクになります。",
            "線数が高いため平均濃度で表示します。",
        ),
        Lang::Ko => (
            "부분 미리 보기. 선택 범위가 마스크가 됩니다.",
            "선 수가 높아 평균 농도로 표시됩니다.",
        ),
        Lang::En => (
            "Detail view. A selection becomes the mask.",
            "High frequency. Average tone only.",
        ),
    };
    let message = if lpi * 2 > dpi { limit } else { normal };
    format!(
        "{dpi} dpi   ·   {:.2} px\r\n{message}",
        dpi as f64 / lpi as f64
    )
}

pub(super) fn add_hint(t: &mut Template, l: Lang, dpi: u16, lpi: u16) {
    t.item(STATIC, HINT, 0, [10, 146, 142, 42], &hint(l, dpi, lpi));
}

pub(super) unsafe fn update_hint(h: HWND, l: Lang, dpi: u16, lpi: u16) {
    set_text(h, HINT, &hint(l, dpi, lpi))
}
