//! Native Unicode controls keep IME composition, clipboard and keyboard navigation
//! in Windows. The preview is disposable and never touches the open document.
use super::*;
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, EM_SETLIMITTEXT, EM_SETSEL};

const BODY: u16 = 100;
const FAMILY: u16 = 101;
const SIZE_ID: u16 = 102;
const ALIGN: u16 = 103;
const VERTICAL: u16 = 104;
const BOLD: u16 = 105;
const ITALIC: u16 = 106;
const LEADING: u16 = 107;
const WRAP: u16 = 108;
const STROKE: u16 = 109;
const INK: u16 = 110;
const PAPER: u16 = 111;
const PREVIEW: u16 = 112;
const WEIGHT: u16 = 113;
const FILL: u16 = 114;
const SHAPE: u16 = 115;
const BASE: u16 = 116;
const GUTTER: u16 = 117;
const COUNT: u16 = 118;
const SPAN: u16 = 119;
const EDIT: u16 = 0x81;
const STATIC: u16 = 0x82;
const BUTTON: u16 = 0x80;
const COMBO: u16 = 0x85;

struct Form(Vec<u16>);
impl Form {
    fn new(title: &str, w: u16, h: u16) -> Self {
        let style = WS_POPUP
            | WS_CAPTION
            | WS_SYSMENU
            | DS_SETFONT as u32
            | DS_CENTER as u32
            | DS_MODALFRAME as u32;
        let mut words = vec![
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
        words.extend(wide(title));
        words.push(9);
        words.extend(wide("Microsoft JhengHei UI"));
        Self(words)
    }
    fn control(&mut self, class: u16, id: u16, style: u32, bounds: [u16; 4], text: &str) {
        let s = style | WS_CHILD | WS_VISIBLE | if class == STATIC { 0 } else { WS_TABSTOP };
        if !self.0.len().is_multiple_of(2) {
            self.0.push(0);
        }
        self.0[4] += 1;
        self.0.extend([s as u16, (s >> 16) as u16, 0, 0]);
        self.0.extend(bounds);
        self.0.extend([id, 0xffff, class]);
        self.0.extend(wide(text));
        self.0.push(0);
    }
    fn label(&mut self, x: u16, y: u16, w: u16, label: &str) {
        self.control(STATIC, 0xffff, 0, [x, y, w, 13], label)
    }
    fn field(&mut self, id: u16, x: u16, y: u16, w: u16, label: &str, value: impl ToString) {
        self.label(x, y, w, label);
        self.control(
            EDIT,
            id,
            WS_BORDER | ES_AUTOHSCROLL as u32,
            [x, y + 13, w, 17],
            &value.to_string(),
        );
    }
    fn check(&mut self, id: u16, x: u16, y: u16, w: u16, label: &str) {
        self.control(BUTTON, id, BS_AUTOCHECKBOX as u32, [x, y, w, 15], label)
    }
    fn combo(&mut self, id: u16, x: u16, y: u16, w: u16, label: &str, editable: bool) {
        self.label(x, y, w, label);
        let style = if editable {
            CBS_DROPDOWN | CBS_AUTOHSCROLL
        } else {
            CBS_DROPDOWNLIST
        };
        self.control(
            COMBO,
            id,
            WS_VSCROLL | style as u32,
            [x, y + 13, w, 115],
            "",
        )
    }
    fn buttons(&mut self, l: Lang, x: u16, y: u16) {
        self.control(
            BUTTON,
            IDOK as u16,
            BS_DEFPUSHBUTTON as u32,
            [x, y, 60, 20],
            l.text("確定", "OK", "OK"),
        );
        self.control(
            BUTTON,
            IDCANCEL as u16,
            0,
            [x + 66, y, 60, 20],
            l.text("取消", "キャンセル", "Cancel"),
        );
    }
    fn finish(self) -> Vec<u32> {
        self.0
            .chunks(2)
            .map(|v| v[0] as u32 | ((v.get(1).copied().unwrap_or_default() as u32) << 16))
            .collect()
    }
}
struct Card {
    lang: Lang,
    base: ComicObject,
    style: bool,
    accepted: Option<ComicObject>,
}
impl Card {
    fn template(&self) -> Vec<u32> {
        let l = self.lang;
        let ink = l.text("線條色", "線の色", "Line colour");
        if let ComicObject::Text(t) = &self.base {
            let title = if self.style {
                l.text("新文字設定", "新規テキスト設定", "New text settings")
            } else {
                l.text("文字排版", "テキスト編集", "Edit text")
            };
            let mut f = Form::new(title, 358, 246);
            f.label(10, 8, 208, l.text("文字內容", "本文", "Text"));
            f.control(
                EDIT,
                BODY,
                WS_BORDER | WS_VSCROLL | (ES_MULTILINE | ES_WANTRETURN | ES_AUTOVSCROLL) as u32,
                [10, 21, 203, 78],
                "",
            );
            f.label(
                221,
                8,
                127,
                l.text("排版預覽", "プレビュー", "Layout preview"),
            );
            f.control(STATIC, PREVIEW, 0x000d, [221, 21, 127, 78], "");
            f.combo(
                FAMILY,
                10,
                105,
                147,
                l.text("字型", "フォント", "Font family"),
                true,
            );
            f.field(
                SIZE_ID,
                164,
                105,
                63,
                l.text("字級 px", "サイズ px", "Size (px)"),
                t.size,
            );
            f.combo(
                ALIGN,
                234,
                105,
                114,
                l.text("段落對齊", "行揃え", "Alignment"),
                false,
            );
            f.field(
                LEADING,
                10,
                142,
                78,
                l.text("行距 %", "行間 %", "Line spacing %"),
                t.leading,
            );
            f.field(
                WRAP,
                95,
                142,
                118,
                l.text(
                    "換行 px  ·  0 自動",
                    "折返し px  ·  0 なし",
                    "Wrap (px)  ·  0 off",
                ),
                t.wrap,
            );
            f.field(
                STROKE,
                221,
                142,
                127,
                l.text(
                    "外框 px  ·  0 關閉",
                    "フチ px  ·  0 なし",
                    "Outline (px)  ·  0 off",
                ),
                t.stroke,
            );
            f.field(
                INK,
                10,
                179,
                78,
                l.text("文字色", "文字色", "Text colour"),
                hex_color(t.color),
            );
            f.field(
                PAPER,
                95,
                179,
                82,
                l.text("外框色", "フチの色", "Outline colour"),
                hex_color(t.stroke_color),
            );
            f.check(BOLD, 188, 192, 46, l.text("粗體", "太字", "Bold"));
            f.check(ITALIC, 235, 192, 46, l.text("斜體", "斜体", "Italic"));
            f.check(VERTICAL, 282, 192, 66, l.text("直排", "縦書き", "Vertical"));
            f.label(
                10,
                221,
                209,
                l.text(
                    "4–1024 px　·　行距 50–400%　·　外框 0–64 px",
                    "4–1024 px　·　行間 50–400%　·　フチ 0–64 px",
                    "4–1024 px   ·   Leading 50–400%   ·   Stroke 0–64 px",
                ),
            );
            f.buttons(l, 222, 216);
            return f.finish();
        }
        let (tool, weight, color) = match &self.base {
            ComicObject::Balloon(b) => (Tool::Balloon, b.weight, b.color),
            ComicObject::Frame(f) => (Tool::Frame, f.weight, f.color),
            ComicObject::Lines(m) => (
                if m.focus {
                    Tool::FocusLines
                } else {
                    Tool::SpeedLines
                },
                m.weight,
                m.color,
            ),
            _ => unreachable!(),
        };
        let mut f = Form::new(tool.title(l), 270, 147);
        f.field(
            WEIGHT,
            10,
            9,
            121,
            l.text("線寬 px", "線幅 px", "Line width (px)"),
            weight,
        );
        f.field(INK, 139, 9, 121, ink, hex_color(color));
        match &self.base {
            ComicObject::Balloon(b) => {
                f.combo(SHAPE, 10, 46, 121, l.text("形狀", "形", "Shape"), false);
                f.field(
                    BASE,
                    139,
                    46,
                    121,
                    l.text("尾巴根部寬 px", "しっぽの幅 px", "Tail width (px)"),
                    b.tail_width,
                );
                f.check(FILL, 10, 91, 102, l.text("填色", "塗りつぶし", "Fill"));
                f.field(
                    PAPER,
                    139,
                    80,
                    121,
                    l.text("填滿色", "塗りの色", "Fill colour"),
                    hex_color(b.fill.unwrap_or([255; 3])),
                );
            }
            ComicObject::Frame(frame) => {
                f.field(
                    GUTTER,
                    10,
                    46,
                    121,
                    l.text("格間距 px", "コマ間隔 px", "Gutter (px)"),
                    frame.gutter,
                );
                f.label(
                    10,
                    87,
                    250,
                    l.text(
                        "調整框線後，已建立的畫格遮罩仍保留原狀。",
                        "作成済みのコママスクは変更されません。",
                        "Existing panel masks retain their shape.",
                    ),
                );
            }
            ComicObject::Lines(m) => {
                f.field(
                    COUNT,
                    10,
                    46,
                    121,
                    l.text("線數 2–512", "本数 2–512", "Lines (2–512)"),
                    m.count,
                );
                if !m.focus {
                    f.field(
                        SPAN,
                        139,
                        46,
                        121,
                        l.text("分布寬度 px", "範囲の幅 px", "Band width (px)"),
                        m.span,
                    );
                }
            }
            _ => unreachable!(),
        }
        f.buttons(l, 134, 118);
        f.finish()
    }

    unsafe fn init(&self, h: HWND) {
        let check =
            |id: u16, v: bool| SendDlgItemMessageW(h, id as i32, BM_SETCHECK, v as usize, 0);
        let add = |id: u16, text: &str| {
            SendDlgItemMessageW(h, id as i32, CB_ADDSTRING, 0, wide(text).as_ptr() as LPARAM)
        };
        let index = |id: u16, i: usize| SendDlgItemMessageW(h, id as i32, CB_SETCURSEL, i, 0);
        let l = self.lang;
        if let ComicObject::Text(t) = &self.base {
            let body = GetDlgItem(h, BODY as i32);
            SendMessageW(body, EM_SETLIMITTEXT, TEXT_UNITS * 2, 0);
            SetWindowTextW(
                body,
                wide(&t.content.replace("\r\n", "\n").replace('\n', "\r\n")).as_ptr(),
            );
            for name in fonts::families() {
                add(FAMILY, &name);
            }
            SetDlgItemTextW(h, FAMILY as i32, wide(&t.family).as_ptr());
            check(VERTICAL, t.vertical);
            check(BOLD, t.bold);
            check(ITALIC, t.italic);
            for s in [
                l.text("靠左／上", "左／上", "Left / Top"),
                l.text("置中", "中央", "Center"),
                l.text("靠右／下", "右／下", "Right / Bottom"),
            ] {
                add(ALIGN, s);
            }
            index(ALIGN, t.align as usize);
            SendMessageW(body, EM_SETSEL, 0, -1);
        }
        if let ComicObject::Balloon(b) = &self.base {
            for s in [
                l.text("橢圓", "楕円", "Ellipse"),
                l.text("圓角方框", "角丸", "Rounded"),
                l.text("爆炸框", "ベタフラッシュ", "Burst"),
            ] {
                add(SHAPE, s);
            }
            index(SHAPE, b.shape as usize);
            check(FILL, b.fill.is_some());
        }
    }
    unsafe fn read(&self, h: HWND) -> Option<ComicObject> {
        let checked = |id: u16| SendDlgItemMessageW(h, id as i32, BM_GETCHECK, 0, 0) != 0;
        let index = |id: u16| SendDlgItemMessageW(h, id as i32, CB_GETCURSEL, 0, 0);
        let value = |id: u16| -> Option<String> {
            let ctrl = GetDlgItem(h, id as i32);
            let n = GetWindowTextLengthW(ctrl);
            if !(0..=(TEXT_UNITS * 2) as i32).contains(&n) {
                return None;
            }
            let mut buf = vec![0u16; n as usize + 1];
            let used = GetWindowTextW(ctrl, buf.as_mut_ptr(), n + 1);
            String::from_utf16(&buf[..used as usize]).ok()
        };
        let mut out = self.base.clone();
        let ink = rgb_hex(&value(INK)?)?;
        match &mut out {
            ComicObject::Text(t) => {
                t.content = value(BODY)?.replace("\r\n", "\n");
                t.family = value(FAMILY)?.trim().into();
                t.size = value(SIZE_ID)?.trim().parse().ok()?;
                t.leading = value(LEADING)?.trim().parse().ok()?;
                t.wrap = value(WRAP)?.trim().parse().ok()?;
                t.stroke = value(STROKE)?.trim().parse().ok()?;
                t.stroke_color = rgb_hex(&value(PAPER)?)?;
                t.color = ink;
                t.bold = checked(BOLD);
                t.italic = checked(ITALIC);
                t.vertical = checked(VERTICAL);
                t.align = match index(ALIGN) {
                    1 => TextAlign::Center,
                    2 => TextAlign::End,
                    _ => TextAlign::Start,
                };
            }
            ComicObject::Balloon(b) => {
                b.tail_width = value(BASE)?.trim().parse().ok()?;
                b.fill = if checked(FILL) {
                    Some(rgb_hex(&value(PAPER)?)?)
                } else {
                    None
                };
                b.color = ink;
                b.weight = value(WEIGHT)?.trim().parse().ok()?;
                b.shape = match index(SHAPE) {
                    1 => BalloonShape::Rounded,
                    2 => BalloonShape::Burst,
                    _ => BalloonShape::Ellipse,
                };
            }
            ComicObject::Frame(f) => {
                f.color = ink;
                f.weight = value(WEIGHT)?.trim().parse().ok()?;
                f.gutter = value(GUTTER)?.trim().parse().ok()?;
            }
            ComicObject::Lines(m) => {
                m.color = ink;
                m.weight = value(WEIGHT)?.trim().parse().ok()?;
                m.count = value(COUNT)?.trim().parse().ok()?;
                if !m.focus {
                    m.span = value(SPAN)?.trim().parse().ok()?;
                }
            }
        }
        out.valid().then_some(out)
    }
    unsafe fn preview(&self, h: HWND, area: &DRAWITEMSTRUCT) {
        let dc = area.hDC;
        let r = area.rcItem;
        let w = r.right - r.left;
        let height = r.bottom - r.top;
        if w < 1 || height < 1 {
            return;
        }
        let brush = CreateSolidBrush(0x00fbfaf9);
        FillRect(dc, &r, brush);
        DeleteObject(brush);
        let Some(ComicObject::Text(mut text)) = self.read(h) else {
            return;
        };
        let ratio = 24. / (text.size as f32).max(24.);
        text.size = (text.size as f32 * ratio).round() as u16;
        text.wrap = (text.wrap as f32 * ratio).round().min(2048.) as u16;
        text.stroke = (text.stroke as f32 * ratio).round().min(12.) as u8;
        text.content = text.content.chars().take(128).collect();
        let Some(mask) = fonts::mask(&text) else {
            return;
        };
        let pad = text.stroke as usize;
        let pw = (mask.size[0] + pad * 2).min(1200);
        let ph = (mask.size[1] + pad * 2).min(900);
        text.at = [
            (-mask.origin[0]) as f32 + pad as f32,
            (-mask.origin[1]) as f32 + pad as f32,
        ];
        let Some(mut engine) = Engine::new(pw, ph, 1) else {
            return;
        };
        if !engine.put_lettering(None, "Preview", ComicObject::Text(text), Some(&mask)) {
            return;
        }
        let mut surface = vec![0; pw * ph * 4];
        engine.render(&mut surface, true);
        let scale = (w as f32 / pw as f32).min(height as f32 / ph as f32);
        let bw = (pw as f32 * scale).round().max(1.) as i32;
        let bh = (ph as f32 * scale).round().max(1.) as i32;
        paint::dib(
            dc,
            rect(r.left + (w - bw) / 2, r.top + (height - bh) / 2, bw, bh),
            pw as i32,
            ph as i32,
            surface.as_ptr().cast(),
            true,
        );
    }
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> isize {
    let card = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut Card;
    match m {
        WM_INITDIALOG => {
            SetWindowLongPtrW(h, GWLP_USERDATA, l);
            (*(l as *const Card)).init(h);
            1
        }
        WM_CLOSE => {
            EndDialog(h, 0);
            1
        }
        WM_COMMAND if w as u16 == IDCANCEL as u16 => {
            EndDialog(h, 0);
            1
        }
        WM_COMMAND if !card.is_null() && w as u16 == IDOK as u16 => {
            if let Some(obj) = (*card).read(h) {
                if let ComicObject::Text(t) = &obj {
                    if !fonts::installed(&t.family) {
                        msg(h,(*card).lang.text(
                            "此裝置沒有這個字型，請從清單選擇已安裝的字型。",
                            "このフォントが見つかりません。一覧から選択してください。",
                            "This font is unavailable. Choose an installed family from the list."),MB_ICONWARNING);
                        return 1;
                    }
                    if fonts::mask(t).is_none_or(|m| m.alpha.iter().all(|&a| a == 0)) {
                        msg(h,(*card).lang.text(
                            "無法顯示這段文字，請縮小字級、減少行數或選擇其他字型。",
                            "このテキストを表示できません。サイズ、行数、フォントを変更してください。",
                            "This block cannot be rendered. Try a smaller size, fewer lines or a different font."),MB_ICONWARNING);
                        return 1;
                    }
                }
                (*card).accepted = Some(obj);
                EndDialog(h, 1);
            } else {
                msg(h,(*card).lang.text(
                    "請確認文字、數值範圍和六位十六進位色碼。格間距需小於畫格。",
                    "本文、数値の範囲、6桁のカラーコードをご確認ください。コマ間隔が広すぎる場合も設定できません。",
                    "Check text, numeric ranges and six-digit hex colours. The gutter must fit inside each panel."),MB_ICONWARNING);
            }
            1
        }
        WM_COMMAND if !card.is_null() => {
            let preview = GetDlgItem(h, PREVIEW as i32);
            if !preview.is_null() {
                InvalidateRect(preview, null_mut(), 0);
            }
            0
        }
        WM_DRAWITEM if !card.is_null() && w as u16 == PREVIEW && l != 0 => {
            (*card).preview(h, &*(l as *const DRAWITEMSTRUCT));
            1
        }
        _ => 0,
    }
}
pub(super) unsafe fn show(
    h: HWND,
    lang: Lang,
    base: ComicObject,
    style: bool,
) -> Option<ComicObject> {
    let mut card = Card {
        lang,
        base,
        style,
        accepted: None,
    };
    let words = card.template();
    let result = DialogBoxIndirectParamW(
        GetModuleHandleW(null_mut()),
        words.as_ptr().cast(),
        h,
        Some(proc),
        (&raw mut card) as LPARAM,
    );
    if result < 0 {
        msg(
            h,
            &std::io::Error::last_os_error().to_string(),
            MB_ICONERROR,
        );
    }
    card.accepted
}

#[cfg(test)]
mod tests {
    use super::*;
    // Instantiate the template offscreen. No external application is accessed.
    #[test]
    fn hidden_native_controls_round_trip() {
        let defaults = Defaults::new(Lang::Zh);
        for (lang, tool) in [
            (Lang::Zh, Tool::Text),
            (Lang::Ja, Tool::Balloon),
            (Lang::En, Tool::Frame),
            (Lang::En, Tool::FocusLines),
            (Lang::Ja, Tool::SpeedLines),
        ] {
            let mut base = defaults.sample(tool, [40, 80, 120], lang);
            if let ComicObject::Text(t) = &mut base {
                t.content = "漢字\nかな\nIrism & text".into();
                t.bold = true;
                t.align = TextAlign::End;
                t.stroke = 4;
                t.vertical = true;
                t.wrap = 200;
            }
            let mut card = Card {
                lang,
                base,
                style: false,
                accepted: None,
            };
            let stream = card.template();
            unsafe {
                let h = CreateDialogIndirectParamW(
                    GetModuleHandleW(null_mut()),
                    stream.as_ptr().cast(),
                    null_mut(),
                    Some(proc),
                    (&raw mut card) as LPARAM,
                );
                assert!(!h.is_null(), "{}", std::io::Error::last_os_error());
                assert_eq!(IsWindowVisible(h), 0);
                let read = card.read(h);
                SetDlgItemTextW(h, INK as i32, wide("not a colour").as_ptr());
                let invalid = card.read(h);
                DestroyWindow(h);
                assert_eq!(read.as_ref(), Some(&card.base));
                assert!(invalid.is_none());
            }
        }
    }
}
