//! Native, cancellable white-paper line proof. The dialog owns a read-only
//! sample of the source. Only OK dispatches an edit to the live document.
use super::*;
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, SetScrollPos, SetScrollRange};

pub(crate) mod vector;

const PICTURE: u16 = 101;
const SLIDER: u16 = 102;
const LABEL: u16 = 103;
const ORIGINAL: u16 = 104;
const FOLLOW: u16 = 107;
const OWNER_DRAW_STATIC: u32 = 0x0000_000d;

struct Proof {
    image: CleanupPreview,
    strength: i32,
    original: bool,
    // The selection may contain a mixture of protection, neutral areas and
    // boosted brush strokes. A single slider value can't represent this.
    current: Option<Vec<u8>>,
    current_label: Option<&'static str>,
}
impl Proof {
    fn open(e: &Engine, lang: Lang, local: bool) -> Option<Self> {
        let image = e.cleanup_preview(local)?;
        let d = e.doc();
        let fx = d.cleanup_index(d.active());
        let mut strength = 76;
        let mut current = None;
        let mut current_label = None;
        if let Some(i) = fx {
            if local {
                // Match CleanupPreview's sampling grid and white background.
                // Sample the existing rendition, without fitting a second time.
                let sel = e.selection()?;
                let [l, t, r, b] = sel.bounds();
                let mut pixels = Vec::with_capacity(image.width * image.height * 4);
                let mut range = (255u8, 0u8);
                for row in 0..image.height {
                    let y = t + row * (b - t) / image.height;
                    for col in 0..image.width {
                        let x = l + col * (r - l) / image.width;
                        let [red, green, blue, alpha] = d.pixel(i, x, y);
                        let white =
                            |c: u8| 255 - (((255 - c) as u32 * alpha as u32 + 127) / 255) as u8;
                        pixels.extend([white(blue), white(green), white(red), 255]);
                        if sel.sample(x, y) != 0 {
                            let q = d.cleanup_influence(i, x, y)?;
                            range = (range.0.min(q), range.1.max(q));
                        }
                    }
                }
                current = Some(pixels);
                strength = if range.0 == range.1 {
                    let q = range.0 as i32;
                    if q <= 127 {
                        (q * 50 + 63) / 127
                    } else {
                        50 + ((q - 127) * 50 + 64) / 128
                    }
                } else {
                    current_label = Some(match lang {
                        Lang::Zh => "現況",
                        Lang::ZhHans => "现状",
                        Lang::Ja => "現状",
                        Lang::En => "Current",
                        Lang::Ko => "현재",
                    });
                    50
                };
            } else {
                let raw = d.info(i)?.strength;
                strength = (raw as f32 / 2.55).round() as i32;
                current = Some(image.bgra(raw, false));
            }
        }
        Some(Self {
            image,
            strength,
            original: false,
            current,
            current_label,
        })
    }
    fn pixels(&self) -> std::borrow::Cow<'_, [u8]> {
        if !self.original
            && let Some(current) = &self.current
        {
            return std::borrow::Cow::Borrowed(current);
        }
        self.image
            .bgra_percent(self.strength as f32, self.original)
            .into()
    }
    fn adjust(&mut self, value: i32) {
        self.current = None;
        self.current_label = None;
        self.strength = value.clamp(0, 100);
        self.original = false;
    }
    fn argument(&self) -> Option<String> {
        self.current.is_none().then(|| self.strength.to_string())
    }
}
unsafe fn draw_proof(item: &DRAWITEMSTRUCT, p: &Proof) {
    let area = item.rcItem;
    let width = area.right - area.left;
    let height = area.bottom - area.top;
    let scale = (width as f32 / p.image.width as f32).min(height as f32 / p.image.height as f32);
    let w = (p.image.width as f32 * scale).round().max(1.) as i32;
    let h = (p.image.height as f32 * scale).round().max(1.) as i32;
    let x = area.left + (width - w) / 2;
    let y = area.top + (height - h) / 2;
    let brush = CreateSolidBrush(0x0038322f);
    FillRect(item.hDC, &area, brush);
    DeleteObject(brush);
    let pixels = p.pixels();
    paint::dib(
        item.hDC,
        RECT {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        },
        p.image.width as i32,
        p.image.height as i32,
        pixels.as_ptr().cast(),
        scale < 1.,
    );
}
unsafe fn refresh(h: HWND, proof: &Proof) {
    SetScrollPos(GetDlgItem(h, SLIDER as i32), SB_CTL, proof.strength, 1);
    let amount = format!("{}%", proof.strength);
    SetDlgItemTextW(
        h,
        LABEL as i32,
        wide(proof.current_label.unwrap_or(&amount)).as_ptr(),
    );
    SendDlgItemMessageW(h, ORIGINAL as i32, BM_SETCHECK, proof.original as usize, 0);
    InvalidateRect(GetDlgItem(h, PICTURE as i32), null_mut(), 0);
}
unsafe extern "system" fn proof_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> isize {
    if m == WM_INITDIALOG {
        SetWindowLongPtrW(h, GWLP_USERDATA, l);
        SetScrollRange(GetDlgItem(h, SLIDER as i32), SB_CTL, 0, 100, 0);
        refresh(h, &*(l as *const Proof));
        return 1;
    }
    let p = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut Proof;
    if p.is_null() {
        return 0;
    }
    match m {
        WM_DRAWITEM if w as u16 == PICTURE && l != 0 => {
            draw_proof(&*(l as *const DRAWITEMSTRUCT), &*p);
            1
        }
        WM_HSCROLL if l as HWND == GetDlgItem(h, SLIDER as i32) => {
            let old = (*p).strength;
            let next = match (w as u16) as i32 {
                SB_THUMBTRACK | SB_THUMBPOSITION => (w >> 16) as i32,
                SB_LINELEFT => old - 1,
                SB_LINERIGHT => old + 1,
                SB_PAGELEFT => old - 10,
                SB_PAGERIGHT => old + 10,
                SB_LEFT => 0,
                SB_RIGHT => 100,
                _ => return 1,
            }
            .clamp(0, 100);
            if next != old {
                (*p).adjust(next);
                refresh(h, &*p);
            }
            1
        }
        WM_COMMAND if w as u16 == FOLLOW => {
            (*p).adjust(50);
            refresh(h, &*p);
            1
        }
        WM_COMMAND if w as u16 == ORIGINAL => {
            (*p).original = SendDlgItemMessageW(h, ORIGINAL as i32, BM_GETCHECK, 0, 0) != 0;
            InvalidateRect(GetDlgItem(h, PICTURE as i32), null_mut(), 0);
            1
        }
        WM_COMMAND if w as u16 == IDOK as u16 => {
            EndDialog(h, 1);
            1
        }
        WM_COMMAND if w as u16 == IDCANCEL as u16 => {
            EndDialog(h, 0);
            1
        }
        WM_CLOSE => {
            EndDialog(h, 0);
            1
        }
        _ => 0,
    }
}
fn proof_template(lang: Lang, title: &str, region: bool) -> Vec<u32> {
    let style = WS_POPUP
        | WS_CAPTION
        | WS_SYSMENU
        | DS_SETFONT as u32
        | DS_CENTER as u32
        | DS_MODALFRAME as u32;
    let mut t = vec![
        style as u16,
        (style >> 16) as u16,
        0,
        0,
        if region { 9 } else { 8 },
        0,
        0,
        324,
        250,
        0,
        0,
    ];
    t.extend(wide(title));
    t.push(9);
    t.extend(wide("Microsoft JhengHei UI"));
    let mut control = |cls: u16, id: u16, style: u32, rect: [u16; 4], text: &str| {
        if !t.len().is_multiple_of(2) {
            t.push(0);
        }
        let bits = style | WS_CHILD | WS_VISIBLE;
        t.extend([bits as u16, (bits >> 16) as u16, 0, 0]);
        t.extend(rect);
        t.extend([id, 0xffff, cls]);
        t.extend(wide(text));
        t.push(0);
    };
    control(0x82, PICTURE, OWNER_DRAW_STATIC, [9, 8, 306, 161], "");
    control(
        0x82,
        105,
        0,
        [10, 178, 50, 13],
        lang.text("清稿強度", "清書の強さ", "Strength"),
    );
    control(
        0x84,
        SLIDER,
        WS_TABSTOP | SBS_HORZ as u32,
        [62, 177, 208, 13],
        "",
    );
    control(0x82, LABEL, 0, [278, 178, 36, 13], "");
    control(
        0x82,
        106,
        0,
        [10, 198, 304, 14],
        if region {
            lang.text(
                "選區內 0% 還原原稿，50% 跟隨圖層，100% 加強。",
                "選択範囲内で 0% は元の線、50% はレイヤーの設定、100% は強調。",
                "In selection · 0% restores, 50% follows the layer, 100% boosts.",
            )
        } else {
            lang.text(
                "以白底預覽線稿，保留原圖層與近鄰線條。",
                "白地に線を表示。元レイヤーと近接線を保持します。",
                "White-paper preview. The source and nearby lines are preserved.",
            )
        },
    );
    control(
        0x80,
        ORIGINAL,
        WS_TABSTOP | BS_AUTOCHECKBOX as u32,
        [10, 221, if region { 92 } else { 146 }, 19],
        lang.text("比對原稿", "元の線と比較", "Show original"),
    );
    if region {
        control(
            0x80,
            FOLLOW,
            WS_TABSTOP,
            [104, 220, 66, 20],
            match lang {
                Lang::Zh => "跟隨圖層",
                Lang::ZhHans => "跟随图层",
                Lang::Ja => "レイヤーに従う",
                Lang::En => "Follow layer",
                Lang::Ko => "레이어 따르기",
            },
        );
    }
    control(
        0x80,
        IDOK as u16,
        WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
        [178, 220, 65, 20],
        lang.text("套用", "適用", "Apply"),
    );
    control(
        0x80,
        IDCANCEL as u16,
        WS_TABSTOP,
        [250, 220, 65, 20],
        lang.text("取消", "キャンセル", "Cancel"),
    );
    t.chunks(2)
        .map(|a| a[0] as u32 | ((a.get(1).copied().unwrap_or(0) as u32) << 16))
        .collect()
}
impl App {
    pub(super) unsafe fn cleanup_command(&mut self, h: HWND, id: &str) -> Result<(), String> {
        let lang = self.work.lang();
        let Some(item) = self
            .work
            .menus()
            .into_iter()
            .find(|m| m.key == "cleanup")
            .and_then(|m| m.items.into_iter().find(|i| i.key == id && i.enabled))
        else {
            return Ok(());
        };
        let mut arg = String::new();
        if matches!(id, "cleanup.local" | "cleanup.full" | "cleanup.strength") {
            let Some(mut state) = Proof::open(&self.work.e, lang, id == "cleanup.local") else {
                return Ok(());
            };
            let d = self.work.doc();
            let region = id == "cleanup.local" && d.cleanup_index(d.active()).is_some();
            let template = proof_template(lang, item.title.trim_end_matches('…'), region);
            let result = DialogBoxIndirectParamW(
                GetModuleHandleW(null_mut()),
                template.as_ptr().cast(),
                h,
                Some(proof_proc),
                (&mut state as *mut Proof) as _,
            );
            if result < 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }
            if result == 0 {
                return Ok(());
            }
            if !state.image.is_current(&self.work.e) {
                return Err(lang
                    .text(
                        "圖稿或選區已變更，請重新預覽。",
                        "原稿または選択範囲が変わりました。もう一度プレビューしてください。",
                        "The artwork or selection changed. Open the preview again.",
                    )
                    .into());
            }
            let Some(value) = state.argument() else {
                return Ok(());
            };
            arg = value;
        }
        self.work.action(id, &arg)?;
        self.transparent = false;
        self.status = self.work.status.clone();
        Ok(())
    }
}
