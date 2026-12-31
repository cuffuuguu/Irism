use super::*;
use crate::migration::tr;

impl App {
    pub(crate) fn arm_layer_pick(&mut self) {
        if self.work.busy() || self.work.e.quick_mask() {
            return;
        }
        self.pending_layer_pick = Some(self.work.doc().id());
        self.status = tr(
            self.work.lang(),
            [
                "點畫布選取圖層，Esc 取消",
                "点击画布选择图层，Esc 取消",
                "キャンバスをクリックしてレイヤーを選択　Esc でキャンセル",
                "Click the canvas to select a layer. Esc to cancel.",
                "캔버스를 클릭해 레이어 선택, Esc 취소",
            ],
        )
        .into();
    }

    pub(super) unsafe fn pick_artwork_layer(&mut self, h: HWND, p: Sample, list: bool) {
        if self.work.busy() || self.work.e.quick_mask() {
            return;
        }
        self.status.clear();
        let l = self.work.lang();
        let d = self.work.doc();
        if !p.x.is_finite() || !p.y.is_finite() || p.x < 0. || p.y < 0. {
            return;
        }
        let helpers =
            self.work.helpers && !matches!(self.work.preview, Preview::Proof | Preview::Contrast);
        let hits = d.layers_at_pixel(p.x as usize, p.y as usize, helpers);
        let Some(&first) = hits.first() else {
            self.status = tr(
                l,
                [
                    "此處沒有可見圖層",
                    "此处没有可见图层",
                    "この位置に表示中のレイヤーはありません",
                    "No visible layer here",
                    "이 위치에 표시된 레이어가 없습니다",
                ],
            )
            .into();
            return;
        };
        let selected = if list && hits.len() > 1 && !h.is_null() {
            let mut m = Menu::new("layers_here", "");
            for &i in &hits {
                let info = d.info(i).unwrap();
                let name: String = info
                    .name
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(72)
                    .collect();
                m.mark(
                    &i.to_string(),
                    &format!("{}   {}", d.layer_count() - i, name),
                    i == d.active(),
                );
            }
            let Some(item) = menu_tree::choose(h, &[m], "layers_here", None) else {
                return;
            };
            let Ok(index) = item.key.parse::<usize>() else {
                return;
            };
            index
        } else {
            first
        };
        if self.work.choose_layer(selected) {
            self.last_click = None;
            self.status = self.work.doc().current().name.clone();
            self.show_active();
        }
    }
}
