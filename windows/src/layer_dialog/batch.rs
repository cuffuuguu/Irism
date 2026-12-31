use super::*;
use crate::migration::tr;
use crate::publishing::{Form, Panel as NativePanel};

pub(super) fn palette(l: Lang) -> &'static str {
    tr(
        l,
        [
            "圖層色標",
            "图层色标",
            "パレットカラー",
            "Palette colour",
            "팔레트 컬러",
        ],
    )
}

pub(super) fn position(l: Lang) -> &'static str {
    tr(
        l,
        [
            "鎖定位置",
            "锁定位置",
            "位置をロック",
            "Lock position",
            "위치 잠금",
        ],
    )
}

fn form(l: Lang, count: usize) -> Form {
    let title = tr(
        l,
        [
            "批次圖層屬性",
            "批量图层属性",
            "レイヤーの一括設定",
            "Edit selected layers",
            "선택한 레이어 일괄 설정",
        ],
    );
    let mut f = Form::new(&format!("{title}  ({count})"), 322, 266);
    f.label(
        -1,
        [10, 10, 302, 14],
        tr(
            l,
            [
                "留白或選「不變」保留原設定。",
                "留空或选“不变”保留原设置。",
                "空欄または「変更しない」の項目はそのままです。",
                "Blank fields and unchanged settings keep their original values.",
                "빈칸이나 변경하지 않은 항목은 그대로 유지합니다.",
            ],
        ),
    );
    f.label(
        -1,
        [10, 32, 120, 14],
        tr(
            l,
            [
                "名稱前綴＋序號",
                "名称前缀＋序号",
                "名前＋連番",
                "Name + numbering",
                "이름 + 일련번호",
            ],
        ),
    );
    f.edit(FIELD, [139, 30, 173, 16], "");
    f.label(
        -1,
        [10, 55, 120, 14],
        l.text("不透明度 %", "不透明度 %", "Opacity %"),
    );
    f.edit(OPACITY, [139, 53, 58, 16], "");
    let fields = [
        (BLEND, l.text("混色模式", "合成モード", "Blending mode")),
        (TAG, palette(l)),
        (ROLE, l.text("用途", "用途", "Role")),
        (VISIBLE, l.text("顯示圖層", "表示", "Visible")),
        (
            LOCK,
            tr(
                l,
                [
                    "鎖定圖層",
                    "锁定图层",
                    "レイヤーをロック",
                    "Lock layer",
                    "레이어 잠금",
                ],
            ),
        ),
        (POSITION, position(l)),
        (
            ALPHA,
            l.text(
                "鎖定透明像素",
                "透明ピクセルをロック",
                "Lock transparent pixels",
            ),
        ),
    ];
    for (i, (id, label)) in fields.into_iter().enumerate() {
        let y = 76 + i as u16 * 22;
        f.label(-1, [10, y + 2, 125, 15], label);
        f.control(
            0x85,
            id,
            WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
            [139, y, 173, 140],
            "",
        );
    }
    f.button(IDOK, [172, 236, 66, 19], l.text("套用", "適用", "Apply"));
    f.button(
        IDCANCEL,
        [245, 236, 67, 19],
        l.text("取消", "キャンセル", "Cancel"),
    );
    f
}

struct Batch {
    lang: Lang,
    prefix: Option<String>,
    changes: Vec<LayerFlag>,
}

impl Batch {
    unsafe fn init(&self, h: HWND) {
        let l = self.lang;
        let keep = tr(l, ["不變", "不变", "変更しない", "Unchanged", "변경 안 함"]);
        let mut modes = vec![keep];
        modes.extend(Blend::ALL.map(|v| v.title(l)));
        combo(h, BLEND, &modes, 0);
        let mut colors = vec![keep];
        colors.extend(layer_color_names(l));
        combo(h, TAG, &colors, 0);
        combo(
            h,
            ROLE,
            &[
                keep,
                l.text("作品", "作品", "Artwork"),
                l.text(
                    "參考，不輸出",
                    "参照・書き出さない",
                    "Reference · omit on export",
                ),
                l.text(
                    "草稿，不輸出",
                    "下描き・書き出さない",
                    "Draft · omit on export",
                ),
                l.text(
                    "練習，不輸出",
                    "練習・書き出さない",
                    "Practice · omit on export",
                ),
            ],
            0,
        );
        let values = [
            keep,
            tr(l, ["開", "开", "オン", "On", "켜기"]),
            tr(l, ["關", "关", "オフ", "Off", "끄기"]),
        ];
        for id in [VISIBLE, LOCK, POSITION, ALPHA] {
            combo(h, id, &values, 0);
        }
    }

    unsafe fn accept(&mut self, h: HWND) -> bool {
        let prefix = control_text(h, FIELD);
        let prefix = prefix.trim();
        let opacity = control_text(h, OPACITY);
        let amount = opacity
            .trim()
            .parse::<f32>()
            .ok()
            .filter(|v| (0.0..=100.).contains(v));
        if prefix.len() > 1000 || !opacity.trim().is_empty() && amount.is_none() {
            msg(
                h,
                tr(
                    self.lang,
                    [
                        "請檢查名稱與不透明度（0–100）。",
                        "请检查名称与不透明度（0–100）。",
                        "名前の長さと不透明度（0～100）を確認してください。",
                        "Check the name length and opacity (0–100).",
                        "이름 길이와 불투명도(0~100)를 확인하세요.",
                    ],
                ),
                MB_ICONWARNING,
            );
            return false;
        }
        self.prefix = (!prefix.is_empty()).then(|| prefix.to_owned());
        self.changes.clear();
        if let Some(v) = amount {
            self.changes
                .push(LayerFlag::Opacity((v * 2.55).round() as u8));
        }
        let choice = |id| index(h, id).checked_sub(1);
        if let Some(&v) = choice(BLEND).and_then(|i| Blend::ALL.get(i)) {
            self.changes.push(LayerFlag::Blend(v));
        }
        if let Some(&v) = choice(TAG).and_then(|i| LAYER_COLORS.get(i)) {
            self.changes.push(LayerFlag::PaletteColor(v));
        }
        if let Some(&v) = choice(ROLE).and_then(|i| ROLES.get(i)) {
            self.changes.push(LayerFlag::Role(v));
        }
        for id in [VISIBLE, LOCK, POSITION, ALPHA] {
            if let Some(i) = choice(id) {
                let on = i == 0;
                self.changes.push(match id {
                    VISIBLE => LayerFlag::Hidden(!on),
                    LOCK => LayerFlag::Lock(on),
                    POSITION => LayerFlag::LockPosition(on),
                    _ => LayerFlag::Alpha(on),
                });
            }
        }
        true
    }
}

impl NativePanel for Batch {
    unsafe fn event(&mut self, h: HWND, message: u32, w: WPARAM, _: LPARAM) -> isize {
        match message {
            WM_INITDIALOG => self.init(h),
            WM_COMMAND if w as u16 as i32 == IDOK => {
                if self.accept(h) {
                    EndDialog(h, 1);
                }
            }
            WM_CLOSE | WM_COMMAND if message == WM_CLOSE || w as u16 as i32 == IDCANCEL => {
                EndDialog(h, 0);
            }
            _ => return 0,
        }
        1
    }
}

pub(super) unsafe fn run(a: &mut App, h: HWND, count: usize) -> Result<(), String> {
    let mut batch = Batch {
        lang: a.work.lang(),
        prefix: None,
        changes: vec![],
    };
    if form(batch.lang, count).show(h, a.painter(), &mut batch)? == 1 {
        a.work
            .e
            .update_selected_layers(&batch.changes, batch.prefix.as_deref());
    }
    Ok(())
}
