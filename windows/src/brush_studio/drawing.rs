//! Buffered GDI surface in logical pixels. The pressure plot and controls
//! are independent of the disposable brush engine's BGRA pad.
use super::*;
use crate::paint::{boxy, dib, fill, label, line, ring};

#[derive(Clone, Copy)]
struct Theme {
    bg: u32,
    panel: u32,
    surface: u32,
    bar: u32,
    rule: u32,
    hover: u32,
    focus: u32,
    text: u32,
    muted: u32,
    accent: u32,
    on_accent: u32,
}
fn theme(dark: bool) -> Theme {
    if dark {
        Theme {
            bg: 0x353639,
            panel: 0x3d3f43,
            surface: 0x303135,
            bar: 0x64676d,
            rule: 0x52555b,
            hover: 0x51565e,
            focus: 0x304f57,
            text: 0xeff0f2,
            muted: 0xb8bbc3,
            accent: 0x79d8e5,
            on_accent: 0x182d31,
        }
    } else {
        Theme {
            bg: 0xf5f5f9,
            panel: 0xffffff,
            surface: 0xf0f1f6,
            bar: 0xced1df,
            rule: 0xdddfea,
            hover: 0xedecfc,
            focus: 0xe6e5fc,
            text: 0x242a3a,
            muted: 0x59617b,
            accent: 0x514bd1,
            on_accent: 0xffffff,
        }
    }
}

impl Panel {
    unsafe fn button(&self, dc: HDC, t: Theme, c: Control) {
        let r = c.area();
        let hot = Some(c) == self.hover || self.focus == Some(c);
        let enabled = self.enabled(c);
        let on = self.selected(c);
        let pressed = self.drag.is_some_and(|(d, _)| d == c);
        let (bg, fg) = if !enabled {
            (t.surface, t.bar)
        } else if pressed || c == Apply {
            (t.accent, t.on_accent)
        } else if on || c == Save {
            (t.focus, t.accent)
        } else if hot {
            (t.hover, t.text)
        } else {
            (t.surface, t.text)
        };
        boxy(dc, r, bg, 6);
        if enabled && hot {
            fill(
                dc,
                rect(r.left + 5, r.bottom - 2, r.right - r.left - 10, 2),
                if c == Apply { t.on_accent } else { t.accent },
            )
        }
        if matches!(c, Tilt | Buildup | MixEnabled | ColourCard | Perceptual | FineBlend | Vivid | Ribbon) {
            let x = r.left + 9;
            let y = r.top + 6;
            boxy(dc, rect(x, y, 14, 14), if on { t.accent } else { t.bar }, 3);
            if on {
                line(dc, x + 3, y + 7, x + 6, y + 10, t.on_accent, 2);
                line(dc, x + 6, y + 10, x + 12, y + 4, t.on_accent, 2);
            }
            label(
                dc,
                rect(x + 21, r.top, r.right - x - 23, 26),
                c.label(self.lang),
                fg,
                13,
                false,
                false,
            );
        } else {
            label(
                dc,
                r,
                c.label(self.lang),
                fg,
                13,
                c == Apply || c == Save,
                true,
            );
        }
    }
    unsafe fn track(&self, dc: HDC, t: Theme, k: Knob) {
        let y = row(k);
        let val = self.s.value(k);
        let hot = |c| self.hover == Some(c) || self.focus == Some(c);
        let active = hot(Slider(k)) || hot(Value(k));
        let enabled = self.enabled(Slider(k));
        let title = if !enabled {
            t.muted
        } else if active {
            t.accent
        } else {
            t.text
        };
        label(
            dc,
            rect(18 + offset(k), y, 138, 27),
            k.title(self.lang),
            title,
            13,
            false,
            false,
        );
        let track = if enabled {
            t
        } else {
            Theme {
                accent: t.rule,
                text: t.muted,
                ..t
            }
        };
        slide(
            dc,
            track,
            SLIDER_X + offset(k),
            y + 13,
            SLIDER_W,
            k.position(val),
            active && enabled,
        );
        let r = Value(k).area();
        boxy(dc, r, if hot(Value(k)) { t.hover } else { t.surface }, 5);
        label(
            dc,
            r,
            &format!("{}{}", value(k, val), k.unit()),
            title,
            13,
            false,
            true,
        );
    }
    unsafe fn graph(&self, dc: HDC, t: Theme) {
        let r = Graph.area();
        let w = r.right - r.left;
        let h = r.bottom - r.top;
        let loc = |x: f32, y: f32| {
            (
                r.left + (x * (w - 1) as f32).round() as i32,
                r.bottom - 1 - (y * (h - 1) as f32).round() as i32,
            )
        };
        fill(dc, r, t.surface);
        for i in 1..4 {
            fill(dc, rect(r.left + i * w / 4, r.top, 1, h), t.rule);
            fill(dc, rect(r.left, r.top + i * h / 4, w, 1), t.rule);
        }
        line(dc, r.left, r.bottom - 1, r.right - 1, r.top, t.bar, 1);
        let brush = CreatePen(
            PS_SOLID,
            2,
            ((t.accent & 255) << 16) | (t.accent & 0xff00) | (t.accent >> 16),
        );
        let previous = SelectObject(dc, brush);
        MoveToEx(dc, r.left, r.bottom - 1, null_mut());
        for x in 1..w {
            let u = x as f32 / (w - 1) as f32;
            let (x, y) = loc(u, self.s.curve_at(u));
            LineTo(dc, x, y);
        }
        SelectObject(dc, previous);
        DeleteObject(brush);
        let (x, y) = loc(0.5, self.s.curve_at(0.5));
        boxy(dc, rect(x - 5, y - 5, 11, 11), t.accent, 12);
        if self.pressure > 0. {
            let u = self.s.calibrated(self.pressure);
            let (x, y) = loc(u, self.s.curve_at(u));
            ring(dc, rect(x - 5, y - 5, 11, 11), t.text, 1);
        }
        if self.focus == Some(Graph) || self.hover == Some(Graph) {
            fill(dc, rect(r.left, r.bottom - 1, w, 1), t.accent)
        }
        let l = self.lang;
        let [diameter, peak] = self.s.response(self.pressure);
        let name = match self.input {
            Device::Mouse => l.text("滑鼠", "マウス", "Mouse"),
            Device::WinTab => "WinTab",
            Device::Ink(_) => "Ink",
        };
        let observed = match self.input {
            Device::Mouse => format!("{:.0} %", self.pressure * 100.),
            _ => self
                .report
                .last_pressure()
                .map_or_else(|| "—".into(), |v| format!("{:.1} %", v * 100.)),
        };
        let labels = [
            (name, observed),
            (
                l.text("直徑", "直径", "Diameter"),
                format!("{diameter:.1} px"),
            ),
            (
                l.text("單點濃度", "濃度", "Dab alpha"),
                format!("{:.0} %", peak * 100.),
            ),
        ];
        for (index, (name, v)) in labels.iter().enumerate() {
            let y = 340 + index as i32 * 36;
            label(dc, rect(653, y, 78, 27), name, t.muted, 13, false, false);
            label(dc, rect(730, y, 86, 27), v, t.text, 14, true, true);
            if index < 2 {
                fill(dc, rect(653, y + 30, 163, 1), t.rule)
            }
        }
        label(
            dc,
            rect(432, 451, 135, 26),
            Mouse.label(l),
            t.text,
            13,
            false,
            false,
        );
        slide(
            dc,
            t,
            570,
            464,
            186,
            self.mouse_pressure,
            self.focus == Some(Mouse) || self.hover == Some(Mouse),
        );
        label(
            dc,
            rect(762, 451, 54, 26),
            &format!("{:.0} %", self.mouse_pressure * 100.),
            t.text,
            13,
            false,
            true,
        );
    }
    unsafe fn detail_page(&self, dc: HDC, t: Theme) {
        let l = self.lang;
        let heading = |y, text: &str| label(dc, rect(18,y,380,23),text,t.accent,13,true,false);
        let note = |y, text: &str| label(dc, rect(18,y,380,23),text,t.muted,12,false,false);
        match self.section {
            1 => {
                heading(90, five(l, ["抗鋸齒","抗锯齿","アンチエイリアス","Anti-aliasing","안티에일리어싱"]));
                heading(224, five(l, ["速度反應","速度响应","速度による変化","Speed response","속도 반응"]));
                let f = self.s.dynamics().feel;
                boxy(dc, rect(18,350,380,90), t.surface, 6);
                line(dc, 28,395,388,395,t.bar,1);
                for (gain, color) in [(f.speed_opacity,t.text), (f.speed_size,t.accent)] {
                    let y = |i| {
                        let v = f.speed_factor(Some(i as f32 / 40.), gain);
                        395 - ((v - 1.) * 39.).round() as i32
                    };
                    for i in 1..=180 {
                        line(dc, 26+2*i,y(i-1),28+2*i,y(i),color,2);
                    }
                }
                let key = five(l, ["筆徑","笔径","サイズ","Size","크기"]);
                label(dc,rect(18,445,72,24),key,t.accent,12,true,false);
                label(dc,rect(92,445,116,24),Knob::Opacity.title(l),t.text,12,false,false);
                label(dc,rect(245,445,153,24),five(l,["慢 → 快","慢 → 快","低速 → 高速","Slow → Fast","느림 → 빠름"]),t.muted,12,false,true);
            }
            2 => {
                heading(90, five(l, ["紙面紋理","纸张纹理","紙質","Paper grain","종이 질감"]));
                heading(247, five(l, ["水彩邊界","水彩边缘","水彩境界","Watercolour edge","수채 경계"]));
                note(400, five(l, ["紙紋固定在畫布上。抬筆後套用水彩邊界。","纸纹固定在画布上。抬笔后应用水彩边缘。","紙目はキャンバスに固定され、境界はペンを離すと反映されます。","Grain stays on the page. Edges appear on pen lift.","종이결은 고정되고 펜을 떼면 경계가 적용됩니다."]));
                note(426, five(l, ["邊界寬度設為零可保留原始筆刷設定。","边界宽度设为零可保留原始画笔设置。","幅を 0 にすると元のブラシ設定を使用します。","Set width to 0 to use the original brush settings.","너비가 0이면 원래 브러시 설정을 사용합니다."]));
            }
            3 => {
                heading(90, five(l, ["散布效果","散布效果","散布効果","Spraying effect","분사 효과"]));
                heading(247, five(l, ["雙重筆刷","双重画笔","デュアルブラシ","Dual brush","듀얼 브러시"]));
                let help = if !self.s.supports_ribbon() {
                    ["使用圖像筆尖可開啟彩帶。","使用图像笔尖可开启丝带。","画像の先端素材があるブラシでリボンが使えます。","Choose an image tip to use ribbon mode.","이미지 펜촉에서 리본을 사용할 수 있습니다."]
                } else {
                    ["開啟彩帶時會關閉粒子散布。","开启丝带时会关闭粒子散布。","リボンをオンにすると散布を解除します。","Ribbon mode switches off particle scattering.","리본을 켜면 분사 효과가 꺼집니다."]
                };
                note(430, five(l, help));
                if !self.s.dual_tip() {
                    note(454, five(l, ["副筆尖須使用雙重筆刷。","副笔尖需要双重画笔。","第2先端はデュアルブラシで調整できます。","The second tip requires a dual brush.","보조 펜촉을 조절하려면 듀얼 브러시를 선택하세요."]));
                }
            }
            _ => (),
        }
        for c in self.controls() {
            match c {
                Slider(k @ Knob::Detail(_)) => self.track(dc, t, k),
                Smoothing(_) | Vivid | Ribbon => self.button(dc, t, c),
                _ => (),
            }
        }
    }

    pub(super) unsafe fn draw(&mut self, dc: HDC) {
        let t = theme(self.dark);
        let l = self.lang;
        SetBkMode(dc, TRANSPARENT as _);
        fill(dc, rect(0, 0, WIDTH, HEIGHT), t.bg);
        fill(dc, rect(0, 49, 414, 440), t.panel);
        fill(dc, rect(415, 49, WIDTH - 415, 440), t.panel);
        fill(dc, rect(414, 49, 1, 440), t.rule);
        fill(dc, rect(0, 48, WIDTH, 1), t.rule);
        fill(dc, rect(0, 489, WIDTH, 1), t.rule);

        let [r, g, b] = self.s.brush().rgb;
        let color = (r as u32) << 16 | (g as u32) << 8 | b as u32;
        boxy(dc, rect(18, 12, 25, 25), t.bar, 6);
        boxy(dc, rect(19, 13, 23, 23), color, 5);
        let mut title = self.s.title().to_owned();
        if self.transparent {
            title.push_str(l.text("  ·  透明色", "  ·  透明色", "  ·  Transparent"))
        }
        label(dc, rect(55, 7, 352, 34), &title, t.text, 17, true, false);
        if self.s.csp_supported() {
            self.button(dc, t, MixPage);
            self.button(dc, t, PressurePage);
        } else {
            label(
                dc,
                rect(432, 7, 268, 34),
                l.text(
                    "點數值可精確輸入",
                    "数値をクリックして直接入力",
                    "Click a value for precise input",
                ),
                t.muted,
                13,
                false,
                false,
            );
        }

        for i in 0..4 { self.button(dc, t, Section(i)); }
        if self.section == 0 {
            fill(dc, rect(18, 233, 380, 1), t.rule);
            label(dc,rect(18,236,360,22),l.text("墨量與運筆", "インクと描画", "Ink and stroke"),t.accent,14,true,false);
            for k in Knob::ALL { self.track(dc, t, k); }
            for c in [Tilt, Buildup] { self.button(dc,t,c); }
        } else {
            self.detail_page(dc,t);
        }
        for c in [Demo, Undo, Clear, Reset, Save, Cancel, Apply] {
            self.button(dc, t, c)
        }

        let scale = self.s.preview_scale();
        let scale_text = if scale < 1. {
            format!("  ·  {:.0}%", scale * 100.)
        } else {
            String::new()
        };
        label(
            dc,
            rect(432, 62, 146, 26),
            &format!("{}{scale_text}", Pad.label(l)),
            t.text,
            14,
            true,
            false,
        );
        fill(
            dc,
            rect(431, 97, 386, 178),
            if self.drag.is_some_and(|d| d.0 == Pad) {
                t.accent
            } else {
                t.bar
            },
        );
        let pixels = self.s.pixels();
        dib(
            dc,
            Pad.area(),
            BrushStudio::WIDTH as i32,
            BrushStudio::HEIGHT as i32,
            pixels.as_ptr().cast(),
            true,
        );
        let hint = if self.report.has_input() {
            self.button(dc, t, CopyInput);
            self.report.summary(l)
        } else if self.s.has_sample() && l == Lang::Ko {
            "위에 그려 보세요. 같은 획으로 설정을 비교합니다.".to_owned()
        } else if self.s.has_sample() {
            l.text(
                "在上方試畫。調整參數後可比較同一筆。",
                "上で試し描きすると、設定変更後も同じ線を比較できます。",
                "Draw above. Changes replay the same strokes.",
            )
            .to_owned()
        } else {
            format!(
                "{}  {}/{}",
                l.text("保留最近試畫", "直近の試し描き", "Recent strokes"),
                self.s.trial_count(),
                BrushStudio::MAX_TRIALS
            )
        };
        label(
            dc,
            rect(
                432,
                276,
                if self.report.has_input() { 269 } else { 384 },
                23,
            ),
            &hint,
            t.muted,
            12,
            false,
            false,
        );
        if self.mixing {
            for c in [MixEnabled, MixRestore, ColourCard, Perceptual, FineBlend] {
                self.button(dc, t, c);
            }
            for k in Knob::CSP {
                self.track(dc, t, k);
            }
        } else {
            for c in [Soft, Linear, Firm] {
                self.button(dc, t, c);
            }
            label(
                dc,
                rect(432, 303, 144, 26),
                Graph.label(l),
                t.text,
                14,
                true,
                false,
            );
            self.graph(dc, t);
        }
        let status = self.report.status(l);
        let note = match self.hover.or(self.focus) {
            _ if self.report.has_input() && self.report.copied.is_some() => &status,
            Some(CopyInput) if self.report.has_input() => five(
                l,
                [
                    "預覽裝置、驅動版本與試筆統計，可複製到 Issue。",
                    "预览设备、驱动版本与试笔统计，可复制到 Issue。",
                    "機種・ドライバー・試し描きの集計を確認できます。",
                    "Review hardware, drivers and input totals before copying.",
                    "기기, 드라이버 및 입력 통계를 확인합니다.",
                ],
            ),
            _ if self.report.has_input()
                && !matches!(self.hover, Some(Slider(_) | Value(_) | Graph | Tilt)) =>
            {
                &status
            }
            _ if self.section == 1 => five(l, [
                "設為負值，運筆越快就越細或越淡。","设为负值，运笔越快就越细或越淡。","負の値にすると速く描くほど細く、薄くなります。","Negative values thin or fade faster strokes.","음수로 설정하면 빠를수록 가늘거나 옅어집니다."
            ]),
            _ if self.section == 3 => five(l, [
                "粒子密度設為零可使用原筆刷。","粒子密度设为零可使用原画笔。","粒子密度を 0 にすると元の設定を使います。","Set particle density to 0 to restore the original tip.","입자 밀도 0은 원래 브러시를 사용합니다."
            ]),
            _ if self.mixing && self.s.native_water() && self.s.csp().is_none() => five(l, [
                "開啟下地混色，在試畫區橫向拖曳比較。","开启底色混合，在试画区横向拖动比较。","下地混色をオンにして横に描くと比較できます。","Enable mixing and draw across the colour card.","바탕색 혼합을 켜고 가로로 그려 비교하세요."
            ]),
            _ if self.mixing && self.s.native_water() => five(l, [
                "試畫底色只供比較，不會加入原稿。","试画底色仅供比较，不会加入原稿。","試し描きの下地色は作品に反映されません。","The colour card stays off your canvas.","시험용 바탕색은 작품에 적용되지 않습니다."
            ]),
            _ if self.mixing && self.s.csp().is_none() => five(
                l,
                [
                    "啟用後可調整混色，或重新匯入原始 SUT。",
                    "启用后可调整混色，或重新导入原始 SUT。",
                    "混色を有効にするか元の SUT を再読込。",
                    "Enable mixing or reimport the original SUT.",
                    "혼색을 켜거나 원본 SUT를 다시 가져오세요.",
                ],
            ),
            _ if self.mixing => five(
                l,
                [
                    "點數值輸入。套用後保留於本機筆刷庫。",
                    "点击数值输入。应用后保留在本机笔刷库。",
                    "数値をクリック。適用するとライブラリに保存。",
                    "Click a value to edit. Apply saves mixing locally.",
                    "값을 클릭하세요. 적용 시 혼색 설정을 저장합니다.",
                ],
            ),
            Some(Tilt) if !self.s.tilt_supported() => l.text(
                "此筆尖不支援傾斜",
                "この先端では傾きを使用できません",
                "Tilt is unavailable for this tip.",
            ),
            Some(Graph | Slider(Knob::Curve)) => l.text(
                "拖曳曲線調整筆壓反應",
                "曲線をドラッグして筆圧を調整",
                "Drag the curve to adjust pressure.",
            ),
            _ => l.text(
                "試畫不會修改原稿",
                "試し描きは作品に反映されません",
                "Test strokes stay off the canvas.",
            ),
        };
        label(dc, rect(244, 503, 345, 32), note, t.muted, 13, false, false);
    }
    pub(super) unsafe fn paint(&mut self, h: HWND) {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(h, &mut ps);
        let mut r = RECT::default();
        GetClientRect(h, &mut r);
        if r.right > 0 && r.bottom > 0 {
            let mem = CreateCompatibleDC(dc);
            let bmp = CreateCompatibleBitmap(dc, r.right, r.bottom);
            if !bmp.is_null() && !mem.is_null() {
                let old = SelectObject(mem, bmp);
                let save = SaveDC(mem);
                SetMapMode(mem, MM_ANISOTROPIC);
                SetWindowExtEx(mem, WIDTH, HEIGHT, null_mut());
                SetViewportExtEx(mem, r.right, r.bottom, null_mut());
                self.draw(mem);
                RestoreDC(mem, save);
                BitBlt(dc, 0, 0, r.right, r.bottom, mem, 0, 0, SRCCOPY);
                SelectObject(mem, old);
            }
            DeleteObject(bmp);
            DeleteDC(mem);
        }
        EndPaint(h, &ps);
    }
}

unsafe fn slide(dc: HDC, t: Theme, x: i32, y: i32, w: i32, f: f32, hot: bool) {
    let width = (w as f32 * f.clamp(0., 1.)).round() as i32;
    let thumb = x + width;
    fill(dc, rect(x, y - 2, w, 4), t.bar);
    if width > 0 {
        fill(dc, rect(x, y - 2, width, 4), t.accent)
    }
    boxy(
        dc,
        rect(thumb - 5, y - 7, 10, 15),
        if hot { t.accent } else { t.text },
        4,
    );
    if hot {
        boxy(dc, rect(thumb - 1, y - 4, 2, 9), t.on_accent, 2);
    }
}
