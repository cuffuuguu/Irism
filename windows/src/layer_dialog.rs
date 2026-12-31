//! Native modal layer controls. Only an accepted dialog mutates the engine.
//! No application pointer is held by a window procedure during a nested loop.
use super::*;
use windows_sys::Win32::UI::Controls::DRAWITEMSTRUCT;
mod screen;
mod curve;
mod gradient;
mod live;
mod preset;
mod balance;
mod batch;

const FIELD: i32 = 101;
const OPACITY: i32 = 102;
const BLEND: i32 = 103;
const ROLE: i32 = 104;
const VISIBLE: i32 = 105;
const LOCK: i32 = 106;
const ALPHA: i32 = 107;
const ATTR: i32 = 108;
const LIST: i32 = 109;
const ALL: i32 = 110;
const PREVIEW: i32 = 111;
const ENABLE: i32 = 112;
const RESET: i32 = 113;
const GRAPH: i32 = 114;
const NOTE: i32 = 115;
const POSITION: i32 = 116;
const LINK_MASK: i32 = 117;
const TAG: i32 = 118;
const VALUE: i32 = 120;
const BAR: i32 = 140;
const STATIC: u16 = 0x82;
const OWNER_DRAW: u32 = 0x000d;
const ROLES: [Role; 4] = [Role::Artwork, Role::Reference, Role::Guide, Role::Practice];

struct Template(Vec<u16>);
impl Template {
    fn new(title: &str, w: u16, h: u16) -> Self {
        let style = WS_POPUP
            | WS_CAPTION
            | WS_SYSMENU
            | DS_SETFONT as u32
            | DS_CENTER as u32
            | DS_MODALFRAME as u32;
        let mut data = vec![
            style as u16,
            (style >> 16) as u16,
            0,
            0,
            0,
            0,
            0,
            w,
            h,
            0,
            0,
        ];
        data.extend(wide(&format!("Irism   ·   {title}")));
        data.push(10);
        data.extend(wide("Microsoft JhengHei UI"));
        Self(data)
    }
    fn item(&mut self, kind: u16, id: i32, flags: u32, area: [u16; 4], text: &str) {
        let style = WS_CHILD | WS_VISIBLE | flags;
        if !self.0.len().is_multiple_of(2) {
            self.0.push(0)
        }
        self.0[4] += 1;
        self.0.extend([style as u16, (style >> 16) as u16, 0, 0]);
        self.0.extend(area);
        self.0.extend([id as u16, 0xffff, kind]);
        self.0.extend(wide(text));
        self.0.push(0);
    }
    fn label(&mut self, area: [u16; 4], title: &str) {
        self.item(STATIC, -1, 0, area, title)
    }
    fn edit(&mut self, id: i32, area: [u16; 4]) {
        self.item(
            0x81,
            id,
            WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32,
            area,
            "",
        );
    }
    fn combo(&mut self, id: i32, area: [u16; 4]) {
        self.item(
            0x85,
            id,
            WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
            area,
            "",
        )
    }
    fn button(&mut self, id: i32, area: [u16; 4], title: &str) {
        self.item(
            0x80,
            id,
            WS_TABSTOP
                | if id == IDOK {
                    BS_DEFPUSHBUTTON as u32
                } else {
                    0
                },
            area,
            title,
        )
    }
    fn check(&mut self, id: i32, area: [u16; 4], title: &str) {
        self.item(0x80, id, WS_TABSTOP | BS_AUTOCHECKBOX as u32, area, title)
    }
    fn finish(mut self, l: Lang) -> Vec<u32> {
        let (x, y) = (self.0[7] - 10, self.0[8] - 29);
        self.button(IDOK, [x - 126, y, 60, 19], l.text("確定", "OK", "OK"));
        self.button(
            IDCANCEL,
            [x - 60, y, 60, 19],
            l.text("取消", "キャンセル", "Cancel"),
        );
        self.0
            .chunks(2)
            .map(|v| v[0] as u32 | ((v.get(1).copied().unwrap_or_default() as u32) << 16))
            .collect()
    }
}
enum LayerEffect {
    Tone(ToneAdjustment, TonePreview),
    Glaze(GlazeTuning, GlazePreview),
}
struct ToneEditor {
    effect: LayerEffect,
    curve: Option<curve::Nodes>,
    gradient: Option<gradient::Editor>,
    live: Option<live::Canvas>,
    comparing: bool,
    preset_opacity: Option<(i32, u8)>,
    balance: Option<balance::Editor>,
    histogram: Option<Box<[[u32; 256]; 4]>>,
    original_opacity: u8,
    controls: Vec<ToneControl>,
    opacity: u8,
    pixels: Vec<u8>,
    edit: bool,
}
enum Panel {
    Properties(LayerProperties, Kind, Option<ThroughIssue>),
    Find(Box<Snapshot>, Vec<usize>),
    Tone(Box<ToneEditor>),
}
struct Dialog {
    lang: Lang,
    panel: Panel,
    dark: bool,
}

unsafe fn control_text(h: HWND, id: i32) -> String {
    let mut buf = [0u16; 1026];
    let n = GetDlgItemTextW(h, id, buf.as_mut_ptr(), buf.len() as i32);
    String::from_utf16_lossy(&buf[..n as usize])
}
unsafe fn set_text(h: HWND, id: i32, value: &str) {
    SetDlgItemTextW(h, id, wide(value).as_ptr());
}
unsafe fn checked(h: HWND, id: i32) -> bool {
    SendDlgItemMessageW(h, id, BM_GETCHECK, 0, 0) == 1
}
unsafe fn check(h: HWND, id: i32, value: bool) {
    SendDlgItemMessageW(h, id, BM_SETCHECK, value as usize, 0);
}
unsafe fn combo(h: HWND, id: i32, labels: &[&str], index: usize) {
    for name in labels {
        SendDlgItemMessageW(h, id, CB_ADDSTRING, 0, wide(name).as_ptr() as isize);
    }
    SendDlgItemMessageW(h, id, CB_SETCURSEL, index, 0);
}
unsafe fn index(h: HWND, id: i32) -> usize {
    SendDlgItemMessageW(h, id, CB_GETCURSEL, 0, 0).max(0) as usize
}

impl ToneEditor {
    fn new(e: &Engine, l: Lang, op: ToneAdjustment, edit: bool) -> Option<Self> {
        // New interactive layers use the full resolution transfer functions.
        // Keep existing artwork's original rendering and command semantics.
        let op = match (edit, op) {
            (false, ToneAdjustment::Balance([0, 0, 0])) => {
                ToneAdjustment::ClipBalance([[0; 3]; 3], true)
            }
            (false, ToneAdjustment::Curves([0, 64, 128, 192, 255])) => ToneAdjustment::RgbCurves,
            _ => op,
        };
        let preview = TonePreview::new(e, op, edit, 256)?;
        let histogram = matches!(
            op,
            ToneAdjustment::RgbCurves
                | ToneAdjustment::Curves(..)
                | ToneAdjustment::ClipCurves(..)
                | ToneAdjustment::Levels(..)
                | ToneAdjustment::ClipLevels(..)
                | ToneAdjustment::Brightness(..)
                | ToneAdjustment::ClipBrightness(..)
                | ToneAdjustment::Threshold(..)
                | ToneAdjustment::ClipThreshold(..)
        )
        .then(|| Box::new(preview.input_histograms()));
        let curve = if op == ToneAdjustment::RgbCurves {
            let bank = if edit {
                e.doc().rgb_curves(e.doc().active())?.clone()
            } else {
                RgbCurves::default()
            };
            Some(curve::Nodes::native(bank)?)
        } else if matches!(op, ToneAdjustment::ClipCurves(..)) {
            Some(curve::Nodes::new(preview.clip_curve_nodes_for(op)?)?)
        } else {
            None
        };
        let opacity = if edit { e.doc().current().opacity } else { 255 };
        let mut editor = Self::build(
            l,
            LayerEffect::Tone(op, preview),
            match op {
                ToneAdjustment::GradientMap(_) => vec![],
                ToneAdjustment::ClipBalance(shifts, _) => balance::controls(shifts[1], l),
                _ => op.controls(l),
            },
            opacity,
            edit,
        );
        if let ToneAdjustment::GradientMap(map) = op {
            editor.gradient = Some(gradient::Editor::new(map, l));
        }
        if let ToneAdjustment::ClipBalance(shifts, keep) = op {
            editor.balance = Some(balance::Editor::new(shifts, keep, l));
        }
        editor.curve = curve;
        editor.histogram = histogram;
        Some(editor)
    }
    fn glaze(e: &Engine, l: Lang) -> Option<Self> {
        let d = e.doc();
        if !d.unlocked(d.active()) {
            return None;
        }
        let preview = GlazePreview::new(e, 256)?;
        let op = d.glaze_tuning(d.active())?;
        Some(Self::build(
            l,
            LayerEffect::Glaze(op, preview),
            op.controls(l),
            d.current().opacity,
            true,
        ))
    }
    fn build(
        l: Lang,
        effect: LayerEffect,
        mut controls: Vec<ToneControl>,
        opacity: u8,
        edit: bool,
    ) -> Self {
        controls.push(ToneControl {
            title: l.text("不透明度 %", "不透明度 %", "Opacity %"),
            min: 0,
            max: 100,
            value: (opacity as f32 / 2.55).round() as i32,
        });
        Self {
            effect,
            curve: None,
            gradient: None,
            live: None,
            comparing: false,
            preset_opacity: None,
            balance: None,
            histogram: None,
            original_opacity: opacity,
            controls,
            opacity,
            pixels: Vec::new(),
            edit,
        }
    }
    fn note(&self, l: Lang) -> String {
        if let Some(g) = &self.gradient {
            return g.note(l);
        }
        if let Some(nodes) = &self.curve {
            return nodes.note(l, false);
        }
        if self.balance.is_some() {
            return balance::note(l).into();
        }
        if self.histogram.is_some() {
            return crate::migration::tr(
                l,
                [
                    "直方圖顯示校正前的明暗分布（預覽取樣）。",
                    "直方图显示校正前的明暗分布（预览采样）。",
                    "補正前の明度分布をプレビューから表示します。",
                    "Histogram of input tones sampled from the preview.",
                    "미리보기에서 보정 전 명도 분포를 표시합니다.",
                ],
            )
            .into();
        }
        String::new()
    }
    fn template(&self, l: Lang) -> Template {
        let title = match &self.effect {
            LayerEffect::Tone(op, _) => op.title(l),
            LayerEffect::Glaze(..) => GlazeTuning::title(l),
        };
        let has_preset = matches!(self.effect,LayerEffect::Tone(op,_) if TonePreset::supported(op));
        let has_compare = matches!(self.effect, LayerEffect::Tone(..));
        let height = if self.curve.is_some() {
            270
        } else if self.gradient.is_some() {
            266
        } else {
            221
        } + if has_compare { 24 } else { 0 };
        let mut t = Template::new(title, 382, height);
        if self.curve.is_some() {
            t.item(STATIC, PREVIEW, OWNER_DRAW, [10, 10, 142, 108], "");
            curve::add_graph(&mut t, l);
        } else {
            t.item(STATIC, PREVIEW, OWNER_DRAW, [10, 10, 142, 132], "");
        }
        if self.gradient.is_some() {
            gradient::fields(&mut t, l);
        } else if self.curve.is_none()
            && matches!(
                self.effect,
                LayerEffect::Tone(
                    ToneAdjustment::Curves(_)
                        | ToneAdjustment::Levels(..)
                        | ToneAdjustment::Brightness(..)
                        | ToneAdjustment::Posterize(_)
                        | ToneAdjustment::Threshold(_)
                        | ToneAdjustment::ClipCurves(..)
                        | ToneAdjustment::ClipLevels(_)
                        | ToneAdjustment::ClipBrightness(..)
                        | ToneAdjustment::ClipPosterize(_)
                        | ToneAdjustment::ClipThreshold(_)
                        | ToneAdjustment::Invert,
                    _
                )
            )
        {
            t.item(STATIC, GRAPH, OWNER_DRAW, [10, 146, 142, 39], "");
        } else if let LayerEffect::Tone(ToneAdjustment::Screen(op), preview) = &self.effect {
            screen::add_hint(&mut t, l, preview.dpi(), op.lpi);
        } else if self.curve.is_none() {
            t.label(
                [10, 150, 142, 32],
                l.text(
                    "保留原圖，可隨時修改。",
                    "元の画像を保ったまま再調整できます。",
                    "Source pixels stay editable.",
                ),
            );
        }
        for (i, c) in self.controls.iter().enumerate() {
            let y = 10 + 25 * i as u16;
            let quick = self.quick_caption(l, i);
            t.label([162, y + 2, 86, 14], quick.as_deref().unwrap_or(c.title));
            t.item(
                0x84,
                BAR + i as i32,
                WS_TABSTOP | SBS_HORZ as u32,
                [247, y + 2, 82, 12],
                "",
            );
            t.edit(VALUE + i as i32, [334, y, 38, 16]);
        }
        if self.balance.is_some() {
            balance::fields(&mut t, l);
        }
        if self.curve.is_some() {
            if self.curve.as_ref().and_then(curve::Nodes::rgb).is_some() {
                curve::channels::fields(&mut t, l);
            }
            curve::add_fields(&mut t, l);
            t.item(STATIC, NOTE, 0, [162, 200, 210, 36], &self.note(l));
        } else if self.gradient.is_some() {
            t.item(STATIC, NOTE, 0, [162, 203, 210, 28], &self.note(l));
        } else {
            t.item(STATIC, NOTE, 0, [162, 161, 210, 23], &self.note(l));
        }
        if has_preset {
            preset::fields(&mut t, l, height - 53);
        }
        if has_compare {
            live::button(&mut t, l, height - 53);
        }
        t.check(
            ENABLE,
            [10, height - 28, 85, 17],
            l.text("預覽", "プレビュー", "Preview"),
        );
        t.button(
            RESET,
            [162, height - 29, 63, 19],
            l.text("重設", "リセット", "Reset"),
        );
        t
    }
    unsafe fn reset(&mut self, h: HWND) {
        self.preset_opacity = None;
        self.reset_nodes(h);
        if let (Some(balance), LayerEffect::Tone(op, _)) = (&mut self.balance, &mut self.effect) {
            *op = balance.reset(h);
        }
        if let (Some(g), LayerEffect::Tone(op, _)) = (&mut self.gradient, &mut self.effect) {
            g.reset(h);
            *op = ToneAdjustment::GradientMap(g.map);
        }
        for (i, c) in self.controls.iter().enumerate() {
            let bar = BAR + i as i32;
            // Native scroll positions remain nonnegative, including hue.
            SendDlgItemMessageW(h, bar, SBM_SETRANGE, 0, (c.max - c.min) as isize);
            SendDlgItemMessageW(h, bar, SBM_SETPOS, (c.value - c.min) as usize, 1);
            set_text(h, VALUE + i as i32, &c.value.to_string());
        }
    }
    unsafe fn read(&mut self, h: HWND, l: Lang) -> bool {
        if let Some(nodes) = &self.curve
            && !nodes.fields_match(h)
        {
            set_text(h, NOTE, &nodes.note(l, true));
            return false;
        }
        let mut vals = Vec::new();
        for (i, c) in self.controls.iter().enumerate() {
            let n = control_text(h, VALUE + i as i32).trim().parse::<i32>();
            let Some(n) = n.ok().filter(|v| (c.min..=c.max).contains(v)) else {
                set_text(h, NOTE, &format!("{}   {} – {}", c.title, c.min, c.max));
                return false;
            };
            SendDlgItemMessageW(h, BAR + i as i32, SBM_SETPOS, (n - c.min) as usize, 1);
            vals.push(n);
        }
        let value = vals.pop().unwrap_or(100);
        let changed = match &mut self.effect {
            LayerEffect::Tone(op, _) => {
                if let Some(g) = &mut self.gradient {
                    if !g.read(h, l) {
                        return false;
                    }
                    *op = ToneAdjustment::GradientMap(g.map);
                    Some(())
                } else if let Some(balance) = &mut self.balance {
                    *op = balance.read(h, &vals);
                    Some(())
                } else {
                    op.with_values(&vals).map(|value| *op = value)
                }
            }
            LayerEffect::Glaze(op, _) => GlazeTuning::from_values(&vals).map(|value| *op = value),
        };
        if changed.is_none() {
            set_text(
                h,
                NOTE,
                l.text(
                    "輸入白點必須高於黑點。",
                    "入力の白点は黒点より大きくしてください。",
                    "Input white must exceed input black.",
                ),
            );
            return false;
        };
        self.opacity =
            if let Some((_, opacity)) = self.preset_opacity.filter(|(pct, _)| *pct == value) {
                opacity
            } else if self.controls.last().is_some_and(|v| v.value == value) {
                self.original_opacity
            } else {
                ((value * 255 + 50) / 100) as u8
            };
        self.sync_quick_nodes(h);
        set_text(h, NOTE, &self.note(l));
        if let LayerEffect::Tone(ToneAdjustment::Screen(op), preview) = &self.effect {
            screen::update_hint(h, l, preview.dpi(), op.lpi);
        }
        self.schedule_live(h);
        true
    }
    unsafe fn redraw(&mut self, h: HWND) {
        self.schedule_live(h);
        if let Some(nodes) = &mut self.curve {
            nodes.redraw_pending = false;
        }
        let enabled = checked(h, ENABLE) && !self.comparing;
        self.pixels = match &mut self.effect {
            LayerEffect::Tone(op, preview) if enabled => {
                preview.render_with_opacity(*op, self.opacity)
            }
            LayerEffect::Tone(_, preview) => preview.render(None),
            LayerEffect::Glaze(op, preview) => {
                preview.render(enabled.then_some((*op, self.opacity)))
            }
        };
        for pixel in self.pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2)
        }
        for id in [PREVIEW, GRAPH] {
            let hwnd = GetDlgItem(h, id);
            if !hwnd.is_null() {
                InvalidateRect(hwnd, null_mut(), 0);
            }
        }
    }
    unsafe fn scroll(&self, h: HWND, w: WPARAM, hwnd: HWND) {
        let id = GetDlgCtrlID(hwnd) - BAR;
        let Some(c) = self.controls.get(id as usize) else {
            return;
        };
        let old = SendMessageW(hwnd, SBM_GETPOS, 0, 0) as i32;
        let page = ((c.max - c.min) / 10).max(1);
        let pos = match w as u16 as i32 {
            SB_LINELEFT => old - 1,
            SB_LINERIGHT => old + 1,
            SB_PAGELEFT => old - page,
            SB_PAGERIGHT => old + page,
            SB_LEFT => 0,
            SB_RIGHT => c.max - c.min,
            SB_THUMBPOSITION | SB_THUMBTRACK => ((w >> 16) & 0xffff) as i32,
            _ => return,
        }
        .clamp(0, c.max - c.min);
        set_text(h, VALUE + id, &(pos + c.min).to_string())
    }
    unsafe fn draw(&self, d: &DRAWITEMSTRUCT) {
        let dc = d.hDC;
        let r = d.rcItem;
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        if w <= 0 || h <= 0 {
            return;
        }
        let saved = SaveDC(dc);
        if let Some(g) = &self.gradient
            && g.draw(d)
        {
            RestoreDC(dc, saved);
            return;
        }
        SetDCBrushColor(dc, 0x00373737);
        FillRect(dc, &r, GetStockObject(DC_BRUSH));
        if d.CtlID == GRAPH as u32
            && let LayerEffect::Tone(op, preview) = &self.effect
        {
            if let Some(bins) = &self.histogram {
                let channel = self.curve.as_ref().map_or(0, |n| n.channel);
                curve::histogram(d, &bins[channel], self.curve.is_some());
            }
            if let Some(nodes) = &self.curve {
                nodes.draw(
                    d,
                    &nodes
                        .ramp()
                        .unwrap_or_else(|| preview.clip_master_ramp(*op)),
                );
                RestoreDC(dc, saved);
                return;
            }
            let pen = SelectObject(dc, GetStockObject(DC_PEN));
            SetDCPenColor(dc, 0x00595959);
            for n in 1..4 {
                MoveToEx(dc, r.left + w * n / 4, r.top, null_mut());
                LineTo(dc, r.left + w * n / 4, r.bottom);
                MoveToEx(dc, r.left, r.top + h * n / 4, null_mut());
                LineTo(dc, r.right, r.top + h * n / 4);
            }
            SetDCPenColor(dc, 0x00f2d59f);
            let ramp = preview.clip_master_ramp(*op);
            for (i, v) in ramp.into_iter().enumerate() {
                let x = r.left + i as i32 * (w - 1) / 255;
                let y = r.bottom - 2 - v as i32 * (h - 3) / 255;
                if i == 0 {
                    MoveToEx(dc, x, y, null_mut());
                } else {
                    LineTo(dc, x, y);
                }
            }
            SelectObject(dc, pen);
        } else if !self.pixels.is_empty() {
            let (iw, ih) = match &self.effect {
                LayerEffect::Tone(_, preview) => preview.dimensions(),
                LayerEffect::Glaze(_, preview) => preview.dimensions(),
            };
            let scale = (w as f32 / iw as f32).min(h as f32 / ih as f32);
            let pw = ((iw as f32 * scale).round() as i32).max(1);
            let ph = ((ih as f32 * scale).round() as i32).max(1);
            paint::dib(
                dc,
                rect(r.left + (w - pw) / 2, r.top + (h - ph) / 2, pw, ph),
                iw as i32,
                ih as i32,
                self.pixels.as_ptr().cast(),
                false,
            );
        }
        RestoreDC(dc, saved);
    }
}

impl Dialog {
    fn template(&self) -> Vec<u32> {
        let l = self.lang;
        match &self.panel {
            Panel::Tone(t) => t.template(l),
            Panel::Properties(..) => {
                let mut t = Template::new(
                    l.text("圖層屬性", "レイヤープロパティ", "Layer properties"),
                    286,
                    210,
                );
                t.label([10, 12, 82, 14], l.text("名稱", "名前", "Name"));
                t.edit(FIELD, [94, 10, 182, 16]);
                t.label(
                    [10, 36, 82, 14],
                    l.text("不透明度 %", "不透明度 %", "Opacity %"),
                );
                t.edit(OPACITY, [94, 34, 56, 16]);
                t.check(
                    VISIBLE,
                    [166, 35, 110, 16],
                    l.text("顯示圖層", "表示", "Visible"),
                );
                t.label(
                    [10, 60, 82, 14],
                    l.text("混色模式", "合成モード", "Blending mode"),
                );
                t.combo(BLEND, [94, 58, 182, 144]);
                t.label([10, 84, 82, 14], l.text("用途", "用途", "Role"));
                t.combo(ROLE, [94, 82, 182, 90]);
                t.check(LOCK, [10, 108, 80, 16], l.text("鎖定", "ロック", "Lock"));
                t.check(
                    ALPHA,
                    [94, 108, 182, 16],
                    l.text(
                        "鎖定透明像素",
                        "透明ピクセルをロック",
                        "Lock transparent pixels",
                    ),
                );
                t.check(POSITION, [10, 129, 82, 16], batch::position(l));
                t.check(LINK_MASK, [94, 129, 182, 16], migration::tr(l, [
                    "蒙版與圖層連動", "蒙版与图层链接", "マスクをレイヤーにリンク",
                    "Link mask to layer", "마스크와 레이어 연결",
                ]));
                t.label([10, 153, 82, 14], batch::palette(l));
                t.combo(TAG, [94, 151, 182, 140]);
                t
            }
            Panel::Find(..) => {
                let mut t = Template::new(
                    l.text("搜尋圖層", "レイヤーを検索", "Find layers"),
                    300,
                    219,
                );
                t.label(
                    [10, 9, 145, 14],
                    l.text("名稱包含", "名前に含む文字", "Name contains"),
                );
                t.label([162, 9, 128, 14], l.text("屬性", "属性", "Attribute"));
                t.edit(FIELD, [10, 24, 145, 16]);
                t.combo(ATTR, [162, 24, 128, 149]);
                t.item(
                    0x83,
                    LIST,
                    WS_TABSTOP
                        | WS_BORDER
                        | WS_VSCROLL
                        | LBS_NOTIFY as u32
                        | LBS_NOINTEGRALHEIGHT as u32,
                    [10, 47, 280, 120],
                    "",
                );
                t.item(STATIC, NOTE, 0, [10, 171, 280, 14], "");
                t.button(
                    ALL,
                    [10, 190, 135, 19],
                    l.text("選取全部結果", "検索結果をすべて選択", "Select all matches"),
                );
                t
            }
        }
        .finish(l)
    }
    unsafe fn init(&mut self, h: HWND) {
        let l = self.lang;
        apply_frame_theme(h, self.dark);
        match &mut self.panel {
            Panel::Tone(t) => {
                if let Some(nodes) = &t.curve {
                    nodes.init(h);
                    if nodes.rgb().is_some(){nodes.init_channels(h,l);}
                }
                t.reset(h);
                check(h, ENABLE, true);
                t.init_live(h);
                t.redraw(h);
            }
            Panel::Properties(p, kind, issue) => {
                set_text(h, FIELD, &p.name);
                set_text(h, OPACITY, &format!("{:.1}", p.opacity as f32 / 2.55));
                check(h, VISIBLE, p.visible);
                check(h, LOCK, p.locked);
                check(h, ALPHA, p.alpha_lock);
                check(h, POSITION, p.position_locked);
                check(h, LINK_MASK, p.mask_linked == Some(true));
                EnableWindow(GetDlgItem(h, LINK_MASK), i32::from(p.mask_linked.is_some()));
                let mut tags = layer_color_names(l).to_vec();
                let custom = p.palette_color.map(hex_color);
                if let Some(custom) = &custom && !LAYER_COLORS.contains(&p.palette_color) {
                    tags.push(custom);
                }
                combo(h, TAG, &tags, LAYER_COLORS.iter().position(|&c| c == p.palette_color).unwrap_or(LAYER_COLORS.len()));
                let mut labels = Blend::ALL.map(|b| b.title(l)).to_vec();
                let mut selected = Blend::ALL.iter().position(|&b| b == p.blend).unwrap_or(0);
                if *kind == Kind::Group {
                    if p.pass_through {
                        selected = labels.len();
                    }
                    let mut title = through_title(l).to_owned();
                    if let Some(reason) = issue {
                        title.push_str(" · ");
                        title.push_str(reason.title(l));
                    }
                    labels.push(&title);
                    combo(h, BLEND, &labels, selected);
                } else {
                    combo(h, BLEND, &labels, selected);
                }
                let roles = [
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
                ];
                combo(
                    h,
                    ROLE,
                    &roles,
                    ROLES.iter().position(|&r| r == p.role).unwrap_or(0),
                );
                EnableWindow(GetDlgItem(h, ROLE), i32::from(*kind != Kind::Scene));
                SendDlgItemMessageW(h, FIELD, 0x00b1, 0, -1);
            }
            Panel::Find(..) => {
                combo(h, ATTR, &LayerFilter::ALL.map(|a| a.title(l)), 0);
                self.search(h);
            }
        }
    }
    unsafe fn search(&mut self, h: HWND) {
        let Panel::Find(d, rows) = &mut self.panel else {
            return;
        };
        let filter = LayerFilter::ALL
            .get(index(h, ATTR))
            .copied()
            .unwrap_or(LayerFilter::Any);
        *rows = d.find_layers(&control_text(h, FIELD), filter);
        let list = GetDlgItem(h, LIST);
        SendMessageW(list, WM_SETREDRAW, 0, 0);
        SendMessageW(list, LB_RESETCONTENT, 0, 0);
        for &i in rows.iter() {
            if let Some(info) = d.info(i) {
                let text = format!(
                    "{}{}  {}{}   ·   {:.0}%",
                    "  ".repeat(d.depth(i)),
                    if d.visible(i) { "●" } else { "○" },
                    if info.kind == Kind::Group { "▸ " } else { "" },
                    info.name,
                    info.opacity as f32 / 2.55
                );
                SendMessageW(list, LB_ADDSTRING, 0, wide(&text).as_ptr() as isize);
            }
        }
        let active = rows.iter().position(|&i| i == d.active()).unwrap_or(0);
        SendMessageW(list, LB_SETCURSEL, active, 0);
        SendMessageW(list, WM_SETREDRAW, 1, 0);
        InvalidateRect(list, null_mut(), 1);
        set_text(
            h,
            NOTE,
            &format!(
                "{}   {}",
                self.lang
                    .text("符合圖層", "一致するレイヤー", "Matching layers"),
                rows.len()
            ),
        );
        for id in [IDOK, ALL] {
            EnableWindow(GetDlgItem(h, id), i32::from(!rows.is_empty()));
        }
    }
    unsafe fn accept(&mut self, h: HWND, all: bool) -> bool {
        let l = self.lang;
        match &mut self.panel {
            Panel::Properties(p, kind, issue) => {
                let name = control_text(h, FIELD);
                let value = control_text(h, OPACITY);
                let opacity = value
                    .trim()
                    .parse::<f32>()
                    .ok()
                    .filter(|v| (0.0..=100.).contains(v));
                if name.trim().is_empty() || name.len() > 1024 || opacity.is_none() {
                    msg(
                        h,
                        l.text(
                            "請檢查名稱與不透明度（0 至 100）。",
                            "名前と不透明度（0～100）を確認してください。",
                            "Check the name and opacity (0–100).",
                        ),
                        MB_ICONWARNING,
                    );
                    return false;
                }
                let opacity = (opacity.unwrap_or_default() * 2.55).round() as u8;
                let blend = index(h, BLEND);
                let through = *kind == Kind::Group && blend == Blend::ALL.len();
                if through && !p.pass_through
                    && let Some(reason) = issue.or((opacity != 255).then_some(ThroughIssue::Opacity))
                {
                    msg(h, reason.title(l), MB_ICONWARNING);
                    return false;
                }
                p.name = name;
                p.opacity = opacity;
                p.pass_through = through;
                p.blend = Blend::ALL.get(blend).copied().unwrap_or(Blend::Normal);
                p.role = ROLES.get(index(h, ROLE)).copied().unwrap_or(p.role);
                p.visible = checked(h, VISIBLE);
                p.locked = checked(h, LOCK);
                p.alpha_lock = checked(h, ALPHA);
                p.position_locked = checked(h, POSITION);
                p.mask_linked = p.mask_linked.map(|_| checked(h, LINK_MASK));
                if let Some(&value) = LAYER_COLORS.get(index(h, TAG)) {
                    p.palette_color = value;
                }
                true
            }
            Panel::Find(_, rows) => {
                if all {
                    return !rows.is_empty();
                }
                let i = SendDlgItemMessageW(h, LIST, LB_GETCURSEL, 0, 0) as usize;
                let Some(&j) = rows.get(i) else { return false };
                *rows = vec![j];
                true
            }
            Panel::Tone(t) => t.read(h, l),
        }
    }
}
unsafe extern "system" fn procedure(h: HWND, m: u32, w: WPARAM, param: LPARAM) -> isize {
    if m == WM_INITDIALOG {
        SetWindowLongPtrW(h, GWLP_USERDATA, param);
    }
    let ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *const RefCell<Dialog>;
    let Some(cell) = ptr.as_ref() else { return 0 };
    // Updating text and redrawing controls can synchronously re-enter us.
    let Ok(mut dialog) = cell.try_borrow_mut() else {
        return 0;
    };
    let l = dialog.lang;
    match m {
        WM_INITDIALOG => {
            dialog.init(h);
            1
        }
        WM_CTLCOLORDLG | WM_CTLCOLORSTATIC if dialog.dark => {
            let dc = w as HDC;
            SetTextColor(dc, 0x00eeeeee);
            SetBkColor(dc, 0x00403d3c);
            SetDCBrushColor(dc, 0x00403d3c);
            GetStockObject(DC_BRUSH) as isize
        }
        WM_COMMAND => {
            let id = w as u16 as i32;
            let code = (w >> 16) as u32;
            if let Panel::Tone(t) = &mut dialog.panel
                && (t.preset_command(h,l,id) || t.gradient_command(h, l, id, code) || t.curve_command(h, l, id, code)
                    || t.balance_command(h, l, id, code))
            {
                return 1;
            }
            if id == IDCANCEL {
                EndDialog(h, 0);
                return 1;
            }
            if id == IDOK || id == ALL || id == LIST && code == LBN_DBLCLK {
                if dialog.accept(h, id == ALL) {
                    EndDialog(h, 1);
                }
                return 1;
            }
            if id == FIELD && code == EN_CHANGE || id == ATTR && code == CBN_SELCHANGE {
                dialog.search(h);
                return 1;
            }
            if let Panel::Tone(t) = &mut dialog.panel
                && ((VALUE..BAR).contains(&id) && code == EN_CHANGE || id == ENABLE || id == RESET)
            {
                if id == RESET {
                    t.reset(h)
                }
                if t.read(h, l) {
                    SetTimer(h, 1, 35, None);
                }
                return 1;
            }
            0
        }
        curve::POINTER | curve::NUDGE => {
            if let Panel::Tone(t) = &mut dialog.panel {
                if t.gradient.is_some() {
                    t.gradient_pointer(h, l, m, w, param);
                } else {
                    t.curve_event(h, l, m, w, param);
                }
            }
            1
        }
        WM_HSCROLL if param != 0 => {
            if let Panel::Tone(t) = &mut dialog.panel {
                if !t.gradient_scroll(h, w, param as HWND) {
                    t.scroll(h, w, param as HWND);
                }
                if t.read(h, l) {
                    SetTimer(h, 1, 35, None);
                }
            }
            1
        }
        live::EXPOSE => {
            if let Panel::Tone(t) = &mut dialog.panel {
                t.expose_live();
            }
            1
        }
        live::HOLD => {
            if let Panel::Tone(t) = &mut dialog.panel
                && t.comparing != (w != 0)
            {
                t.comparing = w != 0;
                t.redraw(h);
            }
            1
        }
        WM_TIMER if w == live::POLL => {
            if let Panel::Tone(t) = &mut dialog.panel {
                t.poll_live(h);
            }
            1
        }
        WM_TIMER if w == 1 => {
            KillTimer(h, 1);
            if let Panel::Tone(t) = &mut dialog.panel {
                t.redraw(h);
            }
            1
        }
        WM_DRAWITEM
            if param != 0
                && (w == PREVIEW as usize || w == GRAPH as usize || gradient::swatch(w as i32)) =>
        {
            if let Panel::Tone(t) = &dialog.panel {
                t.draw(&*(param as *const DRAWITEMSTRUCT));
            }
            1
        }
        WM_CLOSE => {
            EndDialog(h, 0);
            1
        }
        _ => 0,
    }
}
impl App {
    pub(super) unsafe fn layer_dialog(&mut self, h: HWND, id: &str) -> Result<(), String> {
        if id == "layer.properties" {
            let count = self.work.e.selected_layers().len();
            if count > 1 {
                return batch::run(self, h, count);
            }
        }
        let l = self.work.lang();
        let d = self.work.doc();
        let cur = d.current();
        let mut panel = match id {
            "layer.properties" => Panel::Properties(
                cur.into(),
                cur.kind,
                self.work.e.pass_through_issue_at_opacity(255),
            ),
            "layer.find" => Panel::Find(Box::new(d.clone()), Vec::new()),
            "layer.flatten" => {
                if self.work.e.can_combine_layers(LayerMerge::Flatten) && msg(h,l.text(
                    "將目前頁面合併至紙張底色並移除隱藏圖層？可復原此操作。",
                    "現在のページを用紙色で統合し、非表示レイヤーを削除しますか？取り消し可能です。",
                    "Flatten this page onto the paper colour and discard hidden layers? You can undo this action."
                ),MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2)==IDYES {self.work.action(id,"")?;}
                return Ok(());
            }
            "glaze.tune" => {
                let Some(editor) = ToneEditor::glaze(&self.work.e, l) else {
                    return Ok(());
                };
                Panel::Tone(Box::new(editor))
            }
            _ => {
                let edit = id == "tone.edit";
                if edit && !d.unlocked(d.active()) {
                    return Ok(());
                }
                let Some(op) = (if edit {
                    cur.adjustment
                } else {
                    ToneAdjustment::preset(id)
                }) else {
                    return Ok(());
                };
                let editor = ToneEditor::new(&self.work.e, l, op, edit).ok_or_else(|| {
                    l.text(
                        "無法新增色調補償圖層。",
                        "色調補正レイヤーを追加できません。",
                        "Cannot add an adjustment layer.",
                    )
                    .to_string()
                })?;
                Panel::Tone(Box::new(editor))
            }
        };
        if let Panel::Tone(t)=&mut panel{t.bind_live(self,h);}
        let dialog = RefCell::new(Dialog {
            lang: l,
            panel,
            dark: self.painter(),
        });
        let template = dialog.borrow().template();
        let result = DialogBoxIndirectParamW(
            GetModuleHandleW(null_mut()),
            template.as_ptr().cast(),
            h,
            Some(procedure),
            (&raw const dialog) as isize,
        );
        if result < 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        if result == 1 {
            match dialog.into_inner().panel {
                Panel::Properties(p, ..) => {
                    self.work.e.set_layer_properties(p);
                }
                Panel::Find(_, rows) => {
                    self.work.e.select_layer_rows(&rows);
                }
                Panel::Tone(t) => {
                    t.commit(&mut self.work.e, l);
                    if self.work.e.limit_hit {
                        return Err(l
                            .text(
                                "超過圖塊上限。",
                                "タイル数の上限を超えました。",
                                "Tile limit reached.",
                            )
                            .into());
                    }
                }
            }
            if self.work.preview == Preview::Mask {
                self.work.e.invalidate()
            }
        }
        Ok(())
    }
}
