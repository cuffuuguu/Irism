use super::*;
use crate::publishing::{Form, Panel, caption, value};
use windows_sys::Win32::UI::Controls::DRAWITEMSTRUCT;
const SS_OWNERDRAW: u32 = 0x000d;

pub(crate) fn settings_name(l: Lang) -> &'static str {
    tr(
        l,
        [
            "光色與平移偏好…",
            "光色与平移偏好…",
            "光と色・移動の設定…",
            "Lighting and pan preferences…",
            "빛과 색 및 이동 설정…",
        ],
    )
}
struct Settings {
    l: Lang,
    lighting: Lighting,
    blur: bool,
    base: Rgb,
    foreground: Rgb,
    lab: bool,
}
impl Settings {
    fn form(&self) -> Form {
        let l = self.l;
        let mut f = Form::new(settings_name(l), 316, 248);
        f.label(
            30,
            [10, 8, 296, 16],
            tr(
                l,
                [
                    "光源與環境   ·   sRGB 色碼",
                    "光源与环境   ·   sRGB 色码",
                    "光源と環境   ·   sRGB",
                    "Light sources   ·   sRGB hex",
                    "광원과 환경   ·   sRGB 색상 코드",
                ],
            ),
        );
        for (i, rgb) in [self.lighting.key, self.lighting.ambient]
            .into_iter()
            .enumerate()
        {
            let x = 10 + 151 * i as u16;
            f.label(31 + i as i32, [x, 25, 140, 13], theory::source(l, i == 0));
            f.edit(101 + i as i32, [x, 39, 64, 17], &hex_color(rgb));
            f.button(
                111 + i as i32,
                [x + 67, 38, 78, 19],
                tr(
                    l,
                    [
                        "使用前景色",
                        "使用前景色",
                        "描画色を使う",
                        "Use foreground",
                        "전경색 사용",
                    ],
                ),
            );
        }
        let levels = [
            tr(
                l,
                [
                    "受光強度 %",
                    "受光强度 %",
                    "光の強さ %",
                    "Light %",
                    "광원 강도 %",
                ],
            ),
            tr(
                l,
                [
                    "環境影響 %",
                    "环境影响 %",
                    "環境色の強さ %",
                    "Ambient %",
                    "환경색 강도 %",
                ],
            ),
            tr(
                l,
                [
                    "陰影深度 %",
                    "阴影深度 %",
                    "影の濃さ %",
                    "Shadow depth %",
                    "그림자 농도 %",
                ],
            ),
        ];
        for i in 0..3 {
            let x = 10 + i as u16 * 100;
            f.label(40 + i as i32, [x, 65, 95, 14], levels[i]);
            f.edit(
                103 + i as i32,
                [x, 79, 92, 17],
                &self.lighting.levels[i].to_string(),
            );
        }
        f.control(0x82, 119, SS_OWNERDRAW, [10, 103, 296, 23], "");
        for i in 0..4 {
            f.label(
                50 + i,
                [10 + i as u16 * 74, 129, 72, 13],
                theory::role(l, i as usize),
            );
        }
        f.button(120, [10, 147, 144, 20], "");
        f.button(121, [161, 147, 145, 20], "");
        f.button(122, [10, 171, 296, 20], "");
        f.label(130, [10, 198, 295, 15], "");
        f.button(
            123,
            [10, 218, 90, 20],
            tr(
                l,
                [
                    "恢復預設",
                    "恢复默认",
                    "初期設定",
                    "Defaults",
                    "기본값 복원",
                ],
            ),
        );
        f.button(
            IDCANCEL,
            [161, 218, 68, 20],
            tr(l, ["取消", "取消", "キャンセル", "Cancel", "취소"]),
        );
        f.button(
            IDOK,
            [235, 218, 71, 20],
            tr(l, ["套用", "应用", "適用", "Apply", "적용"]),
        );
        f
    }
    unsafe fn refresh(&self, h: HWND) {
        let l = self.l;
        let yes = |v| if v { "●" } else { "○" };
        caption(
            h,
            120,
            &format!(
                "{}  {}",
                yes(self.lighting.show),
                tr(
                    l,
                    [
                        "顯示光色建議",
                        "显示光色建议",
                        "光と色の候補",
                        "Lighting swatches",
                        "빛과 색상 제안"
                    ]
                )
            ),
        );
        caption(h, 121, if self.lab { "OKLCH  ⇄" } else { "HSV  ⇄" });
        caption(
            h,
            122,
            &format!(
                "{}  {}",
                yes(self.blur),
                tr(
                    l,
                    [
                        "平移時柔化畫布邊緣",
                        "平移时柔化画布边缘",
                        "移動中のキャンバスの縁をぼかす",
                        "Soften canvas edges during pan",
                        "이동할 때 캔버스 가장자리 부드럽게"
                    ]
                )
            ),
        );
        let preview = GetDlgItem(h, 119);
        if !preview.is_null() {
            InvalidateRect(preview, null_mut(), 0);
        }
    }
    unsafe fn read(&self, h: HWND) -> Option<Lighting> {
        let mut s = self.lighting;
        s.key = rgb_hex(&value(h, 101))?;
        s.ambient = rgb_hex(&value(h, 102))?;
        for i in 0..3 {
            let n = value(h, 103 + i as i32).trim().parse::<u8>().ok()?;
            if n > 100 {
                return None;
            }
            s.levels[i] = n;
        }
        Some(s)
    }
}
impl Panel for Settings {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, p: LPARAM) -> isize {
        match m {
            WM_INITDIALOG => self.refresh(h),
            WM_CLOSE => {
                EndDialog(h, 0);
            }
            WM_DRAWITEM if w == 119 && p != 0 => {
                let d = &*(p as *const DRAWITEMSTRUCT);
                let palette = self.read(h).unwrap_or(self.lighting).palette(self.base);
                for (i, rgb) in palette.into_iter().enumerate() {
                    let r = colors_panel::cell(d.rcItem, i as i32, 0, 4, 1);
                    paint::fill(d.hDC, r, paint::hex(rgb));
                }
            }
            WM_COMMAND if (w >> 16) as u32 == EN_CHANGE => {
                let preview = GetDlgItem(h, 119);
                if !preview.is_null() {
                    InvalidateRect(preview, null_mut(), 0);
                }
            }
            WM_COMMAND if w >> 16 == 0 => {
                match w as i32 {
                    IDOK => {
                        let Some(s) = self.read(h) else {
                            caption(
                                h,
                                130,
                                tr(
                                    self.l,
                                    [
                                        "請輸入 #RRGGBB 和 0–100 的整數。",
                                        "请输入 #RRGGBB 和 0–100 的整数。",
                                        "色は #RRGGBB、割合は 0–100 の整数です。",
                                        "Enter #RRGGBB and whole percentages from 0 to 100.",
                                        "#RRGGBB와 0~100 사이의 정수를 입력하세요.",
                                    ],
                                ),
                            );
                            return 1;
                        };
                        self.lighting = s;
                        EndDialog(h, 1);
                        return 1;
                    }
                    IDCANCEL => {
                        EndDialog(h, 0);
                        return 1;
                    }
                    111 | 112 => caption(h, w as i32 - 10, &hex_color(self.foreground)),
                    120 => self.lighting.show ^= true,
                    121 => self.lab ^= true,
                    122 => self.blur ^= true,
                    123 => {
                        self.lighting = Lighting::default();
                        self.blur = true;
                        self.lab = true;
                        caption(h, 101, &hex_color(self.lighting.key));
                        caption(h, 102, &hex_color(self.lighting.ambient));
                        for (i, n) in self.lighting.levels.iter().enumerate() {
                            caption(h, 103 + i as i32, &n.to_string());
                        }
                    }
                    _ => return 0,
                }
                self.refresh(h);
            }
            _ => return 0,
        }
        1
    }
}
impl App {
    pub(crate) unsafe fn spectrum_settings(&mut self, h: HWND) -> Result<(), String> {
        let mut s = Settings {
            l: self.work.lang(),
            lighting: self.spaces.colors.lighting,
            blur: self.spaces.colors.pan_blur,
            base: self.lit_colours()[0],
            foreground: self.spectrum_display(),
            lab: self.spaces.colors.spectrum.lab,
        };
        if s.form().show(h, true, &mut s)? == 1 {
            self.spaces.colors.lighting = s.lighting;
            self.spaces.colors.pan_blur = s.blur;
            self.spaces.colors.spectrum.lab = s.lab;
            if !s.lab {
                self.work.lightness_lock = None;
                self.work.wheel_locks = Default::default();
            }
            self.refresh_lighting();
            self.remember();
        }
        Ok(())
    }
    pub(super) fn channel_readout(&self) -> String {
        let model = self.spaces.colors.model();
        if model == Model::Rgb {
            return hex_color(self.work.brush.rgb);
        }
        let i = model.first();
        format!(
            "{:.0} {:.0} {:.0}",
            self.channel_value(i),
            self.channel_value(i + 1),
            self.channel_value(i + 2)
        )
    }
    pub(super) unsafe fn edit_channels(&mut self, h: HWND) {
        let model = self.spaces.colors.model();
        if model == Model::Rgb {
            self.invoke(h, "color.fg");
            return;
        }
        let l = self.work.lang();
        let hint = match model {
            Model::Hsl => "H°  S%  L%",
            Model::Hsv => "H°  S%  V%",
            _ => "L%   C × 1000   H°",
        };
        let before = self.channel_readout();
        let Some(v) = dialogs::prompt(h, l, hint, &before) else {
            return;
        };
        if v.trim() == before {
            return;
        }
        let nums = v
            .split(|c: char| c.is_whitespace() || c == ',' || c == '，')
            .filter(|x| !x.is_empty())
            .map(str::parse::<f32>)
            .collect::<Result<Vec<_>, _>>();
        if let Ok(nums) = nums
            && let [a, b, c] = nums.as_slice()
            && nums
                .iter()
                .enumerate()
                .all(|(i, n)| (0. ..=colors_panel::channel_max(model.first() + i)).contains(n))
        {
            let rgb = match model {
                Model::Hsv => hsv_rgb(*a, *b / 100., *c / 100.),
                Model::Hsl => colors_panel::hsl(*a, *b, *c).0,
                _ => {
                    self.spectrum_ui.direction = *c;
                    self.choose_display(from_lch(*a / 100., *b / 1000., *c));
                    return;
                }
            };
            self.work.color(rgb);
            self.transparent = false;
            self.sync_color();
            if rgb_hsv(self.work.brush.rgb)[1] == 0. {
                self.hue = *a;
            }
        } else {
            msg(h, hint, MB_ICONWARNING);
        }
    }
}

pub(super) fn tuning_title(l: Lang) -> &'static str {
    tr(
        l,
        [
            "調整五格藏色…",
            "调整五格藏色…",
            "隠し色の調整…",
            "Adjust glaze swatches…",
            "숨은색 조정…",
        ],
    )
}
struct GlazeOptions {
    lang: Lang,
    tuning: GlazeTuning,
    base: Rgb,
}
impl GlazeOptions {
    fn form(&self) -> Form {
        let mut f = Form::new(tuning_title(self.lang), 288, 111);
        let t = self.tuning;
        for (i, (label, n)) in [
            (
                [
                    "色相偏移 °",
                    "色相偏移 °",
                    "色相差 °",
                    "Hue shift °",
                    "색상 이동 °",
                ],
                t.hue,
            ),
            (
                ["彩度 %", "饱和度 %", "彩度 %", "Saturation %", "채도 %"],
                t.saturation,
            ),
            (["冷暖", "冷暖", "暖かさ", "Warmth", "온도"], t.warmth),
        ]
        .iter()
        .enumerate()
        {
            let x = 10 + i as u16 * 90;
            f.label(210 + i as i32, [x, 9, 86, 13], tr(self.lang, *label));
            f.edit(220 + i as i32, [x, 23, 83, 18], &n.to_string());
        }
        f.control(0x82, 230, SS_OWNERDRAW, [10, 50, 263, 22], "");
        f.button(
            231,
            [10, 82, 74, 19],
            tr(self.lang, ["重設", "重设", "リセット", "Reset", "초기화"]),
        );
        f.button(
            IDCANCEL,
            [125, 82, 71, 19],
            tr(self.lang, ["取消", "取消", "キャンセル", "Cancel", "취소"]),
        );
        f.button(
            IDOK,
            [201, 82, 72, 19],
            tr(self.lang, ["套用", "应用", "適用", "Apply", "적용"]),
        );
        f
    }
    unsafe fn read(h: HWND) -> Option<GlazeTuning> {
        let n = |i| value(h, i).trim().parse::<i32>().ok();
        GlazeTuning::from_values(&[n(220)?, n(221)?, n(222)?])
    }
}
impl Panel for GlazeOptions {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, p: LPARAM) -> isize {
        match m {
            WM_DRAWITEM if w == 230 && p != 0 => {
                let d = &*(p as *const DRAWITEMSTRUCT);
                let r = d.rcItem;
                let width = r.right - r.left;
                for (i, c) in glaze_strip(self.base, self.tuning).iter().enumerate() {
                    let mut part = r;
                    part.left = r.left + width * i as i32 / 5;
                    part.right = r.left + width * (i + 1) as i32 / 5;
                    paint::fill(d.hDC, part, paint::hex(*c));
                }
            }
            WM_CLOSE => {
                EndDialog(h, 0);
            }
            WM_COMMAND => {
                match w as u16 as i32 {
                    231 => {
                        for i in 220..=222 {
                            caption(h, i, "0");
                        }
                    }
                    IDCANCEL => {
                        EndDialog(h, 0);
                        return 1;
                    }
                    IDOK => {
                        if let Some(t) = Self::read(h) {
                            self.tuning = t;
                            EndDialog(h, 1);
                        }
                        return 1;
                    }
                    220..=222 if (w >> 16) as u32 == EN_CHANGE => {}
                    _ => return 0,
                }
                let v = Self::read(h);
                crate::publishing::enable(h, IDOK, v.is_some());
                if let Some(t) = v {
                    self.tuning = t;
                    InvalidateRect(GetDlgItem(h, 230), null_mut(), 0);
                }
            }
            _ => return 0,
        }
        1
    }
}
impl App {
    pub(super) unsafe fn tune_chips(&mut self, h: HWND) -> Result<(), String> {
        let mut t = GlazeOptions {
            lang: self.work.lang(),
            tuning: self.spaces.colors.glaze_tuning,
            base: ColourSpace::new(self.work.doc()).to_display(self.chip_base()),
        };
        if t.form().show(h, true, &mut t)? == 1 {
            self.spaces.colors.glaze_tuning = t.tuning;
            self.save_due = true;
            InvalidateRect(h, null_mut(), 0);
        }
        Ok(())
    }
}
