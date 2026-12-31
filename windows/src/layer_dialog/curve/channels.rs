//! Native RGB curves. Imported CLIP control records deliberately remain
//! in the fixed-topology editor to avoid losing foreign channel data.
use super::*;

const CHANNEL: i32 = 252;
const ADD: i32 = 253;
pub(super) const DELETE: i32 = 254;
const RESET_ONE: i32 = 255;

pub(in crate::layer_dialog) fn fields(t: &mut Template, l: Lang) {
    t.label(
        [162, 40, 60, 15],
        tr(l, ["色版", "通道", "チャンネル", "Channel", "채널"]),
    );
    t.combo(CHANNEL, [226, 37, 146, 105]);
    t.button(
        ADD,
        [162, 66, 101, 19],
        tr(
            l,
            [
                "新增控制點",
                "添加控制点",
                "制御点を追加",
                "Add point",
                "제어점 추가",
            ],
        ),
    );
    t.button(
        DELETE,
        [270, 66, 102, 19],
        tr(
            l,
            [
                "移除控制點",
                "移除控制点",
                "制御点を削除",
                "Remove point",
                "제어점 삭제",
            ],
        ),
    );
    t.button(
        RESET_ONE,
        [162, 90, 210, 19],
        tr(
            l,
            [
                "重設此色版",
                "重置此通道",
                "このチャンネルをリセット",
                "Reset this channel",
                "이 채널 초기화",
            ],
        ),
    );
    t.label(
        [162, 116, 210, 35],
        tr(
            l,
            [
                "點曲線圖可新增控制點，右鍵移除。",
                "单击曲线图添加控制点，右键移除。",
                "グラフをクリックして点を追加し、右クリックで削除します。",
                "Click the graph to add a point. Right-click a point to remove it.",
                "그래프를 클릭하면 점이 추가되고 오른쪽 클릭하면 삭제됩니다.",
            ],
        ),
    );
}

impl Nodes {
    pub(in crate::layer_dialog) fn native(bank: RgbCurves) -> Option<Self> {
        let mut n = Self::new(bank.points(0)?.to_vec())?;
        n.initial_bank = Some(bank.clone());
        n.bank = Some(bank);
        Some(n)
    }
    pub(in crate::layer_dialog) fn rgb(&self) -> Option<&RgbCurves> {
        self.bank.as_ref()
    }
    pub(in crate::layer_dialog) fn ramp(&self) -> Option<[u8; 256]> {
        self.bank.as_ref()?.ramp(self.channel)
    }
    pub(in crate::layer_dialog) unsafe fn init_channels(&self, h: HWND, l: Lang) {
        let labels = [
            "RGB",
            tr(l, ["紅", "红", "レッド", "Red", "빨강"]),
            tr(l, ["綠", "绿", "グリーン", "Green", "초록"]),
            tr(l, ["藍", "蓝", "ブルー", "Blue", "파랑"]),
        ];
        SendDlgItemMessageW(h, CHANNEL, CB_RESETCONTENT, 0, 0);
        combo(h, CHANNEL, &labels, self.channel);
    }
    pub(super) unsafe fn update_list(&self, h: HWND) {
        SendDlgItemMessageW(h, NODE, CB_RESETCONTENT, 0, 0);
        for i in 1..=self.points.len() {
            let name = wide(&format!("{i} / {}", self.points.len()));
            SendDlgItemMessageW(h, NODE, CB_ADDSTRING, 0, name.as_ptr() as isize);
        }
        EnableWindow(GetDlgItem(h, DELETE), i32::from(self.points.len() > 2));
        EnableWindow(
            GetDlgItem(h, ADD),
            i32::from(self.points.len() < RgbCurves::LIMIT),
        );
        self.show(h);
    }
    pub(in crate::layer_dialog) unsafe fn load_bank(
        &mut self,
        h: HWND,
        curves: RgbCurves,
        preview: &mut TonePreview,
    ) {
        if !preview.set_rgb_curves(&curves) {
            return;
        }
        self.channel = 0;
        self.points = curves.points(0).unwrap().to_vec();
        self.selected = self.points.len() / 2;
        self.drag = None;
        self.bank = Some(curves);
        SendDlgItemMessageW(h, CHANNEL, CB_SETCURSEL, 0, 0);
        self.update_list(h);
    }
    pub(super) unsafe fn sync_bank(
        &mut self,
        h: HWND,
        l: Lang,
        preview: &mut TonePreview,
        full: bool,
        typed: bool,
    ) {
        let Some(bank) = self.bank.as_ref() else {
            return;
        };
        self.points = bank.points(self.channel).unwrap().to_vec();
        self.selected = self.selected.min(self.points.len() - 1);
        preview.set_rgb_curves(bank);
        if full {
            self.update_list(h);
        } else if !typed {
            self.show(h);
        }
        set_text(h, NOTE, &self.note(l, false));
        InvalidateRect(GetDlgItem(h, GRAPH), null_mut(), 0);
        if !self.redraw_pending {
            self.redraw_pending = SetTimer(h, 1, 28, None) != 0;
        }
    }
}

impl ToneEditor {
    pub(super) unsafe fn channel_command(&mut self, h: HWND, l: Lang, id: i32, code: u32) -> bool {
        let (Some(nodes), LayerEffect::Tone(ToneAdjustment::RgbCurves, preview)) =
            (&mut self.curve, &mut self.effect)
        else {
            return false;
        };
        let Some(bank) = &mut nodes.bank else {
            return false;
        };
        match id {
            CHANNEL if code == CBN_SELCHANGE => {
                let next = index(h, CHANNEL);
                if next >= 4 || !nodes.fields_match(h) {
                    SendDlgItemMessageW(h, CHANNEL, CB_SETCURSEL, nodes.channel, 0);
                    set_text(h, NOTE, &nodes.note(l, true));
                    return true;
                }
                nodes.channel = next;
                nodes.selected = nodes.bank.as_ref().unwrap().points(next).unwrap().len() / 2;
            }
            ADD if code == BN_CLICKED => {
                let Some(pair) = nodes
                    .points
                    .windows(2)
                    .filter(|p| p[1][0] - p[0][0] > 1)
                    .max_by_key(|p| p[1][0] - p[0][0])
                else {
                    return true;
                };
                let mid = std::array::from_fn(|i| {
                    ((u32::from(pair[0][i]) + u32::from(pair[1][i])) / 2) as u16
                });
                let Some(idx) = bank.insert(nodes.channel, mid) else {
                    return true;
                };
                nodes.selected = idx;
            }
            DELETE if code == BN_CLICKED => {
                if !bank.remove(nodes.channel, nodes.selected) {
                    return true;
                }
            }
            RESET_ONE if code == BN_CLICKED => {
                bank.set(nodes.channel, &[[0, 0], [65535, 65535]]);
                nodes.selected = 0;
            }
            _ => return false,
        }
        nodes.drag = None;
        nodes.sync_bank(h, l, preview, true, false);
        true
    }
}
