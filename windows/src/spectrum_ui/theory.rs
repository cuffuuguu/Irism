use super::*;
use crate::paint::{fill, hex, label};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Lighting {
    pub key: Rgb,
    pub ambient: Rgb,
    pub levels: [u8; 3],
    pub show: bool,
}
impl Default for Lighting {
    fn default() -> Self {
        Self {
            key: [255, 214, 158],
            ambient: [113, 158, 222],
            levels: [42, 40, 28],
            show: true,
        }
    }
}
impl Lighting {
    pub fn palette(self, base: Rgb) -> [Rgb; 4] {
        light_palette(base, self.key, self.ambient, self.levels)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub(crate) enum Model {
    #[default]
    Rgb,
    Hsv,
    Hsl,
    Lch,
}
impl Model {
    pub const ALL: [Self; 4] = [Self::Rgb, Self::Hsv, Self::Hsl, Self::Lch];
    pub fn title(self) -> &'static str {
        match self {
            Self::Rgb => "RGB",
            Self::Hsv => "HSV",
            Self::Hsl => "HSL",
            Self::Lch => "OKLCH",
        }
    }
    pub fn first(self) -> usize {
        self as usize * 3
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Selection {
    pub doc: u128,
    pub base: Rgb,
    pub result: Rgb,
    pub slot: usize,
}
pub(super) fn role(l: Lang, i: usize) -> &'static str {
    match i {
        0 => tr(l, ["固有色", "固有色", "固有色", "Local", "고유색"]),
        1 => tr(l, ["受光", "受光", "明部", "Light", "빛"]),
        2 => tr(l, ["環境反射", "环境反射", "反射光", "Bounce", "반사광"]),
        _ => tr(l, ["陰影", "阴影", "陰影", "Shade", "그림자"]),
    }
}
pub(super) fn source(l: Lang, key: bool) -> &'static str {
    if key {
        tr(l, ["光源色", "光源色", "光源色", "Key light", "광원색"])
    } else {
        tr(l, ["環境色", "环境色", "環境色", "Ambient", "환경색"])
    }
}
impl App {
    fn current_role(&self) -> Option<Selection> {
        self.spectrum_ui.lit.filter(|s| {
            s.doc == self.work.doc().id()
                && s.result == self.work.brush.rgb
                && self.spectrum_ui.gesture.is_none()
        })
    }
    pub(super) fn local_colour(&self) -> Rgb {
        self.current_role().map_or(self.work.brush.rgb, |s| s.base)
    }
    pub(super) fn lit_colours(&self) -> [Rgb; 4] {
        let space = ColourSpace::new(self.work.doc());
        self.spaces
            .colors
            .lighting
            .palette(space.to_display(self.local_colour()))
    }
    pub(super) fn select_role(&mut self, i: usize) {
        let base = self.local_colour();
        let space = ColourSpace::new(self.work.doc());
        let Some(&shade) = self.lit_colours().get(i) else {
            return;
        };
        let Some(rgb) = (if i == 0 {
            Some(base)
        } else {
            space.try_to_working(shade)
        }) else {
            return;
        };
        self.work.color(rgb);
        self.transparent = false;
        self.sync_color();
        self.spectrum_ui.audition = None;
        self.spectrum_ui.lit = Some(Selection {
            doc: self.work.doc().id(),
            base,
            result: self.work.brush.rgb,
            slot: i,
        });
    }
    pub(super) unsafe fn paint_role(&self, dc: HDC, r: RECT, i: usize, over: bool) {
        let l = self.work.lang();
        let mut rgb = self.lit_colours()[i];
        // Show the actual brush colour when a lightness/value lock is active.
        rgb = self.resolve_swatch(rgb);
        let c = if grey(rgb) > 141 { 0x15171a } else { 0xffffff };
        let w = r.right - r.left;
        let selected = self.current_role().map_or(0, |s| s.slot) == i && self.spectrum_display()==rgb;
        fill(dc, r, hex(rgb));
        if w >= 27 {
            let title = role(l, i);
            let compact = if i == 2 && w < 56 {
                tr(l, ["反射", "反射", "反射", "Refl.", "반사"])
            } else if i == 0 && w < 42 {
                tr(l, ["固有", "固有", "固有", "Base", "고유"])
            } else {
                title
            };
            label(
                dc,
                r,
                compact,
                c,
                if w < 45 { 11 } else { 12 },
                selected,
                true,
            );
        }
        super::rendering::ring(dc, r, selected, over);
    }
    pub(super) unsafe fn paint_reference(&self, dc: HDC, r: RECT, key: bool, over: bool) {
        let f = self.spaces.colors.lighting;
        let rgb = if key { f.key } else { f.ambient };
        fill(dc, r, if over { 0x52585c } else { 0x35363a });
        fill(
            dc,
            rect(r.left + 4, r.top + 4, 14, r.bottom - r.top - 8),
            hex(rgb),
        );
        let name = source(self.work.lang(), key);
        let w = r.right - r.left;
        if w > 42 {
            let text = if w >= 86 {
                format!("{name}  ▾")
            } else if w >= 63 && !name.is_ascii() {
                name.to_owned()
            } else {
                name.chars()
                    .take(if name.is_ascii() { 3 } else { 2 })
                    .collect()
            };
            label(
                dc,
                rect(r.left + 19, r.top, w - 20, r.bottom - r.top),
                &text,
                0xe6e6e8,
                if w >= 86 { 12 } else { 11 },
                false,
                true,
            );
        }
    }
    pub(super) unsafe fn pick_reference(&mut self, h: HWND, key: bool) {
        let l = self.work.lang();
        let mut m = Menu::new("lighting", "");
        m.add(
            "picker",
            tr(
                l,
                [
                    "選擇顏色…",
                    "选择颜色…",
                    "色を選択…",
                    "Choose colour…",
                    "색상 선택…",
                ],
            ),
        );
        m.add(
            "set",
            &format!(
                "{}  {}",
                tr(
                    l,
                    [
                        "使用目前前景色",
                        "使用当前前景色",
                        "描画色を使う",
                        "Use foreground",
                        "현재 전경색 사용"
                    ]
                ),
                hex_color(self.spectrum_display())
            ),
        );
        m.add(
            "edit",
            tr(
                l,
                [
                    "輸入色碼…",
                    "输入色码…",
                    "カラーコードを入力…",
                    "Enter hex colour…",
                    "색상 코드 입력…",
                ],
            ),
        );
        m.add("prefs", settings_name(l)).divider = true;
        let Some(item) = dialogs::popup(h, &m, None) else {
            return;
        };
        let f = self.spaces.colors.lighting;
        let rgb = match item.key.as_str() {
            "picker" => {
                let mut custom = [0xffffff; 16];
                for (dst, c) in custom.iter_mut().zip(
                    [self.spectrum_display(), f.key, f.ambient]
                        .into_iter()
                        .chain(self.lit_colours()),
                ) {
                    *dst = paint::cr(hex(c));
                }
                let mut picker = CHOOSECOLORW {
                    lStructSize: size_of::<CHOOSECOLORW>() as u32,
                    hwndOwner: h,
                    rgbResult: paint::cr(hex(if key { f.key } else { f.ambient })),
                    lpCustColors: custom.as_mut_ptr(),
                    Flags: CC_FULLOPEN | CC_RGBINIT,
                    ..Default::default()
                };
                if ChooseColorW(&mut picker) == 0 {
                    return;
                }
                let c = picker.rgbResult.to_le_bytes();
                [c[0], c[1], c[2]]
            }
            "set" => self.spectrum_display(),
            "edit" => {
                let Some(s) = dialogs::prompt(
                    h,
                    l,
                    source(l, key),
                    &hex_color(if key { f.key } else { f.ambient }),
                ) else {
                    return;
                };
                let Some(c) = rgb_hex(&s) else {
                    msg(h, "#RRGGBB", MB_ICONWARNING);
                    return;
                };
                c
            }
            "prefs" => {
                self.invoke(h, "spectrum.settings");
                return;
            }
            _ => return,
        };
        if key {
            self.spaces.colors.lighting.key = rgb;
        } else {
            self.spaces.colors.lighting.ambient = rgb;
        }
        self.refresh_lighting();
    }
    pub(super) fn refresh_lighting(&mut self) {
        // Editing a light changes the palette, never the artist's ink.
        // Keep the previous local-colour anchor even if a shade was chosen.
        self.save_due = true;
    }
    pub(super) unsafe fn show_channels(&mut self) {
        if self.dock().area(Pane::Sliders).bottom == 0 {
            let mut p = POINT::default();
            GetCursorPos(&mut p);
            self.spaces.current.float(Pane::Sliders, p.x - 80, p.y - 20);
            self.workspace_changed();
        } else if !self.aux[Pane::Sliders as usize].is_null() {
            BringWindowToTop(self.aux[Pane::Sliders as usize]);
        }
    }
    pub(super) unsafe fn model_menu(&mut self, h: HWND) {
        let l = self.work.lang();
        let mut m = Menu::new("colour.model", "");
        for model in Model::ALL {
            let item = m.mark(
                model.title(),
                model.title(),
                self.spaces.colors.model() == model,
            );
            if model == Model::Lch {
                item.enabled = ColourSpace::new(self.work.doc()).is_supported();
            }
        }
        m.add(
            "channels",
            tr(
                l,
                [
                    "顏色滑桿…",
                    "颜色滑块…",
                    "カラースライダー…",
                    "Colour sliders…",
                    "색상 슬라이더…",
                ],
            ),
        )
        .divider = true;
        m.add(
            "profile",
            tr(
                l,
                [
                    "轉換畫稿色彩空間…",
                    "转换画稿色彩空间…",
                    "画像の色空間を変換…",
                    "Convert document profile…",
                    "작품 색 공간 변환…",
                ],
            ),
        );
        let Some(item) = dialogs::popup(h, &m, None) else {
            return;
        };
        if let Some(model) = Model::ALL.into_iter().find(|m| m.title() == item.key) {
            self.spaces.colors.set_model(model);
        } else if item.key == "channels" {
            self.show_channels();
        } else if item.key == "profile" {
            let mut list = Menu::new("profile", "");
            for (id, label) in [
                ("space.srgb", "sRGB"),
                ("space.p3", "Display P3"),
                ("space.adobe", "Adobe RGB"),
            ] {
                list.add(id, label);
            }
            if let Some(dst) = dialogs::popup(h, &list, None) {
                let warning = tr(
                    l,
                    [
                        "這將轉換畫稿中的顏色。繼續嗎？",
                        "这将转换画稿中的颜色。继续吗？",
                        "画像の色を変換しますか？",
                        "Convert colours in this document?",
                        "작품의 색상을 변환할까요?",
                    ],
                );
                if msg(
                    h,
                    &format!(
                        "{} → {}\n\n{warning}",
                        self.work.doc().settings().profile_name,
                        dst.title
                    ),
                    MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
                ) == IDYES
                {
                    self.invoke(h, &dst.key);
                    self.spectrum_ui.lit = None;
                }
            }
        }
    }
}
