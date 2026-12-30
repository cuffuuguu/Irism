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
        if matches!(c, Tilt | Buildup | MixEnabled | ColourCard) {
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
        let labels = [
            (name, format!("{:.0} %", self.pressure * 100.)),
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

        label(
            dc,
            rect(18, 56, 360, 24),
            l.text("筆尖", "ブラシ先端", "Brush tip"),
            t.accent,
            14,
            true,
            false,
        );
        fill(dc, rect(18, 233, 380, 1), t.rule);
        label(
            dc,
            rect(18, 236, 360, 22),
            l.text("墨量與運筆", "インクと描画", "Ink and stroke"),
            t.accent,
            14,
            true,
            false,
        );
        for k in Knob::ALL {
            self.track(dc, t, k)
        }
        for c in [Tilt, Buildup, Demo, Undo, Clear, Reset, Save, Cancel, Apply] {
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
        let hint = if self.s.has_sample() {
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
            rect(432, 276, 384, 23),
            &hint,
            t.muted,
            12,
            false,
            false,
        );
        if self.mixing {
            for c in [MixEnabled, MixRestore, ColourCard] {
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
        let note = match self.hover.or(self.focus) {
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
