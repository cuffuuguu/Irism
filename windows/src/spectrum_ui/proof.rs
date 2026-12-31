//! The swatch report never installs a profile or changes the foreground.
use super::*;
use crate::{
    paint::{fill, hex, label},
    publishing::{Form, Panel},
};
use windows_sys::Win32::UI::Controls::DRAWITEMSTRUCT;

pub(crate) fn proof_title(l: Lang) -> &'static str {
    tr(
        l,
        [
            "查看 CMYK 校樣色…",
            "查看 CMYK 打样色…",
            "CMYK の校正色を確認…",
            "Inspect CMYK proof colour…",
            "CMYK 교정색 확인…",
        ],
    )
}
fn basis(l: Lang, b: GamutBasis) -> &'static str {
    tr(
        l,
        match b {
            GamutBasis::ProfileTable => [
                "ICC 色域表插值",
                "ICC 色域表插值",
                "ICC 色域表の補間",
                "Interpolated ICC gamut table",
                "ICC 색역표 보간",
            ],
            GamutBasis::DeltaEstimate => [
                "色差估計",
                "色差估计",
                "色差による推定",
                "Colour shift estimate",
                "색차로 추정",
            ],
        },
    )
}
fn intent(l: Lang, v: Intent) -> &'static str {
    tr(
        l,
        match v {
            Intent::Relative => [
                "相對色度",
                "相对色度",
                "相対的な色域を維持",
                "Relative colorimetric",
                "상대 색도계",
            ],
            Intent::Absolute => [
                "絕對色度",
                "绝对色度",
                "絶対的な色域を維持",
                "Absolute colorimetric",
                "절대 색도계",
            ],
            Intent::Perceptual => ["感知", "感知", "知覚的", "Perceptual", "지각적"],
            Intent::Saturation => ["飽和度優先", "饱和度优先", "彩度", "Saturation", "채도"],
        },
    )
}
pub(super) struct ProofPanel {
    l: Lang,
    sample: ProofSwatch,
    name: String,
    intent: Intent,
}
impl ProofPanel {
    pub(super) fn new(a: &App, c: Rgb) -> Result<Self, String> {
        let l = a.work.lang();
        let doc = a.work.doc();
        let sample = doc.proof_swatch(c).map_err(|_| {
            tr(
                l,
                [
                    "無法使用目前的校樣描述檔，請檢查 ICC 設定。",
                    "无法使用当前打样配置文件，请检查 ICC 设置。",
                    "校正色を計算できません。ICC プロファイルを確認してください。",
                    "Cannot calculate this colour. Check the ICC profiles.",
                    "교정색을 계산할 수 없습니다. ICC 프로파일을 확인하세요.",
                ],
            )
            .to_owned()
        })?;
        Ok(Self {
            l,
            sample,
            name: doc.proof_name().to_owned(),
            intent: doc.settings().intent,
        })
    }
    pub(super) fn form(&self) -> Form {
        let l = self.l;
        let s = self.sample;
        let mut f = Form::new(proof_title(l), 354, 253);
        f.label(
            10,
            [10, 8, 334, 15],
            &format!("{}   ·   {}", self.name, intent(l, self.intent)),
        );
        f.label(
            11,
            [10, 26, 162, 13],
            tr(
                l,
                [
                    "原色（顯示 sRGB）",
                    "原色（显示 sRGB）",
                    "元の色（表示用 sRGB）",
                    "Original · display sRGB",
                    "원본 색상 (sRGB)",
                ],
            ),
        );
        f.label(
            12,
            [179, 26, 165, 13],
            tr(
                l,
                [
                    "校樣色（顯示 sRGB）",
                    "打样色（显示 sRGB）",
                    "校正色（表示用 sRGB）",
                    "Proof · display sRGB",
                    "교정색 (sRGB)",
                ],
            ),
        );
        f.control(0x82, 100, 0x0d, [10, 40, 334, 45], "");
        f.label(
            13,
            [10, 91, 334, 14],
            tr(
                l,
                [
                    "ICC 轉換值（8 位元，0–255）",
                    "ICC 转换值（8 位，0–255）",
                    "ICC 変換後のインキ量（8 ビット値、0～255）",
                    "ICC separation values (8-bit, 0–255)",
                    "ICC 변환값 (8비트, 0–255)",
                ],
            ),
        );
        f.control(0x82, 101, 0x0d, [10, 107, 334, 23], "");
        let warning = tr(
            l,
            if s.warning {
                [
                    "有色域警示",
                    "有色域警告",
                    "色域の警告あり",
                    "Gamut warning",
                    "색역 경고 있음",
                ]
            } else {
                [
                    "未觸發警示",
                    "未触发警告",
                    "警告なし",
                    "No warning",
                    "경고 없음",
                ]
            },
        );
        f.label(
            14,
            [10, 136, 334, 15],
            &format!(
                "{warning}   ·   {}   ·   ΔE OK {:.3}",
                basis(l, s.basis),
                s.delta_ok
            ),
        );
        let caution = if s.basis == GamutBasis::ProfileTable {
            tr(
                l,
                [
                    "斜紋標示 ICC 色域表推算的色域外區域，色差依畫面 sRGB 計算。實際印刷請另做打樣。",
                    "斜纹标示 ICC 色域表估算的色域外区域，色差按显示 sRGB 计算。印刷前请另做打样。",
                    "斜線は ICC 色域表から推定した色域外の目安です。色差は表示用 sRGB から算出します。実際の仕上がりは印刷校正でご確認ください。",
                    "Stripes indicate likely out-of-gamut colours from the ICC table. The difference uses display sRGB. Verify the final result with a print proof.",
                    "빗금은 ICC 색역표에서 추정한 색역 밖 영역입니다. 색차는 표시용 sRGB로 계산합니다. 최종 색상은 인쇄 교정으로 확인하세요.",
                ],
            )
        } else {
            tr(
                l,
                [
                    "無可用 ICC 色域表。斜紋只提示校樣前後的顯示色差 ΔE OK ≥ 0.040，無法據此判定是否超出色域。",
                    "没有可用的 ICC 色域表。斜纹仅提示打样前后的显示色差 ΔE OK ≥ 0.040，无法据此判定是否超出色域。",
                    "対応する ICC 色域表がありません。斜線は校正前後の表示色差 ΔE OK が 0.040 以上の目安です。色域外と断定はできません。",
                    "No supported ICC gamut table. Stripes flag display colour shifts of ΔE OK ≥ 0.040 only. This does not establish whether a colour is out of gamut.",
                    "지원되는 ICC 색역표가 없습니다. 빗금은 화면 색차 ΔE OK가 0.040 이상일 때 표시하며 색역 밖인지 확정하지 않습니다.",
                ],
            )
        };
        f.label(15, [10, 155, 334, 40], caution);
        f.label(
            16,
            [10, 196, 334, 22],
            tr(
                l,
                [
                    "色塊以不透明色計算，未模擬筆刷透明度或混色。",
                    "色块按不透明颜色计算，未模拟画笔透明度或混色。",
                    "色見本は不透明な単色です。ブラシの不透明度や混色は含みません。",
                    "The swatch is solid. Brush opacity and blending are excluded.",
                    "불투명한 단색만 확인합니다. 브러시 불투명도와 혼합은 포함되지 않습니다.",
                ],
            ),
        );
        f.button(
            IDOK,
            [258, 224, 86, 20],
            tr(l, ["關閉", "关闭", "閉じる", "Close", "닫기"]),
        );
        f
    }
}
impl Panel for ProofPanel {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, p: LPARAM) -> isize {
        match m {
            WM_INITDIALOG => return 1,
            WM_CLOSE => {
                EndDialog(h, 0);
            }
            WM_COMMAND if matches!(w as i32, IDOK | IDCANCEL) => {
                EndDialog(h, 0);
            }
            WM_DRAWITEM if p != 0 => {
                let d = &*(p as *const DRAWITEMSTRUCT);
                let dc = d.hDC;
                let r = d.rcItem;
                SetBkMode(dc, TRANSPARENT as i32);
                if w == 100 {
                    for (i, rgb) in [self.sample.display, self.sample.proof]
                        .into_iter()
                        .enumerate()
                    {
                        let cell = colors_panel::cell(r, i as i32, 0, 2, 1);
                        fill(dc, cell, hex(rgb));
                        label(
                            dc,
                            cell,
                            &hex_color(rgb),
                            if grey(rgb) > 141 { 0x16181b } else { 0xffffff },
                            (r.bottom - r.top) * 27 / 100,
                            true,
                            true,
                        );
                    }
                } else {
                    fill(dc, r, 0x25272a);
                    for (i, (name, v)) in ["C", "M", "Y", "K"]
                        .into_iter()
                        .zip(self.sample.cmyk)
                        .enumerate()
                    {
                        let cell = colors_panel::cell(r, i as i32, 0, 4, 1);
                        let tint = [0x65e6f1, 0xff94ce, 0xffe592, 0xf0f2f4][i];
                        label(
                            dc,
                            cell,
                            &format!("{name}  {v}"),
                            tint,
                            (r.bottom - r.top) * 37 / 100,
                            true,
                            true,
                        );
                    }
                }
            }
            _ => return 0,
        }
        1
    }
}

impl App {
    pub(crate) unsafe fn proof_inspect(&self, h: HWND, colour: Rgb) -> Result<(), String> {
        let mut panel = ProofPanel::new(self, colour)?;
        panel.form().show(h, true, &mut panel)?;
        Ok(())
    }
    pub(crate) fn gamut_status(&self) -> String {
        let l = self.work.lang();
        let method = self.work.gamut_basis().map(|b| basis(l, b)).unwrap_or("");
        let stripes = tr(
            l,
            [
                "斜紋警示",
                "斜纹警告",
                "斜線表示",
                "Striped warning",
                "빗금 경고",
            ],
        );
        format!(
            "{}{} · {method}",
            if self.work.preview == Preview::Proof {
                "CMYK · "
            } else {
                ""
            },
            stripes
        )
    }
}
