//! A preset contains adjustment values and opacity, never document content.
use super::*;
use crate::migration::tr;
const OPEN: i32 = 271;
const SAVE: i32 = 272;

pub(super) fn fields(t: &mut Template, l: Lang, y: u16) {
    t.button(
        OPEN,
        [10, y, 92, 18],
        tr(
            l,
            [
                "載入預設…",
                "载入预设…",
                "プリセット読込…",
                "Load preset…",
                "프리셋 열기…",
            ],
        ),
    );
    t.button(
        SAVE,
        [106, y, 92, 18],
        tr(
            l,
            [
                "儲存預設…",
                "保存预设…",
                "プリセット保存…",
                "Save preset…",
                "프리셋 저장…",
            ],
        ),
    );
}

impl ToneEditor {
    pub(super) fn draft(&self) -> Option<TonePreset> {
        let LayerEffect::Tone(op, _) = self.effect else {
            return None;
        };
        TonePreset::new(
            op,
            self.opacity,
            self.curve.as_ref().and_then(curve::Nodes::rgb).cloned(),
        )
    }
    unsafe fn install_preset(&mut self, h: HWND, l: Lang, p: TonePreset) -> bool {
        let LayerEffect::Tone(op, preview) = &mut self.effect else {
            return false;
        };
        if !p.matches(*op) {
            return false;
        }
        match p.adjustment {
            ToneAdjustment::RgbCurves => {
                let (Some(nodes), Some(curves)) = (&mut self.curve, p.curves) else {
                    return false;
                };
                nodes.load_bank(h, curves, preview);
            }
            ToneAdjustment::GradientMap(map) => {
                let Some(g) = &mut self.gradient else {
                    return false;
                };
                g.load(h, map);
            }
            ToneAdjustment::ClipBalance(shifts, keep) => {
                let Some(editor) = &mut self.balance else {
                    return false;
                };
                editor.load(h, shifts, keep);
            }
            other => {
                let controls = other.controls(l);
                if controls.len() + 1 != self.controls.len() {
                    return false;
                }
                for (i, c) in controls.iter().enumerate() {
                    set_text(h, VALUE + i as i32, &c.value.to_string());
                }
            }
        }
        *op = p.adjustment;
        let percent = (p.opacity as f32 / 2.55).round() as i32;
        self.preset_opacity = Some((percent, p.opacity));
        set_text(
            h,
            VALUE + self.controls.len() as i32 - 1,
            &percent.to_string(),
        );
        if !self.read(h, l) {
            return false;
        }
        self.redraw(h);
        true
    }
    pub(super) unsafe fn preset_command(&mut self, h: HWND, l: Lang, id: i32) -> bool {
        if !matches!(id, OPEN | SAVE) {
            return false;
        }
        if id == SAVE && !self.read(h, l) {
            return true;
        }
        let Some(path) = dialogs::choose_file(
            h,
            id == OPEN,
            "Irism Tone (*.iristone)\0*.iristone\0\0",
            "iristone",
            if id == OPEN { "" } else { "Tone.iristone" },
        ) else {
            return true;
        };
        let text = if id == OPEN {
            if TonePreset::load(&path).is_ok_and(|p| self.install_preset(h, l, p)) {
                return true;
            }
            tr(
                l,
                [
                    "請選用此類型的有效預設。",
                    "请选择此类型的有效预设。",
                    "同じ色調補正のプリセットを選んでください。",
                    "Choose a valid preset for this adjustment.",
                    "같은 종류의 프리셋을 선택하세요.",
                ],
            )
        } else {
            if self.draft().is_some_and(|p| p.save(&path).is_ok()) {
                tr(
                    l,
                    [
                        "已儲存預設。",
                        "已保存预设。",
                        "プリセットを保存しました。",
                        "Preset saved.",
                        "프리셋이 저장되었습니다.",
                    ],
                )
            } else {
                tr(
                    l,
                    [
                        "無法儲存 .iristone 檔。",
                        "无法保存 .iristone 文件。",
                        "プリセットを保存できません。",
                        "Could not save the .iristone file.",
                        "프리셋을 저장하지 못했습니다.",
                    ],
                )
            }
        };
        set_text(h, NOTE, text);
        true
    }
}
