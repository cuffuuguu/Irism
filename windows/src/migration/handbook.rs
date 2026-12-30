//! Embedded migration guide. Reading it never touches the file system.
use super::*;
use crate::paint::{boxy, cr, fill, label};
pub(crate) const COMMAND: &str = "migration.handbook";
const COPY: &str = include_str!("handbook.tsv");
const W: i32 = 1060;
const H: i32 = 700;
const SOURCES: [(&str, &str, &str); 10] = [
    ("CLIP STUDIO PAINT", "csp", "bcsp"),
    ("Krita", "krita", "bother"),
    ("Photoshop", "ps", "babr"),
    ("Procreate", "pro", "bpro"),
    ("PaintTool SAI / SAI 2", "sai", "bother"),
    ("ibisPaint", "ibis", "bother"),
    ("MediBang Paint", "medi", "bother"),
    ("FireAlpaca", "fire", "bother"),
    ("GIMP", "gimp", "bother"),
    ("Affinity Photo", "affinity", "bother"),
];
fn word(l: Lang, key: &str) -> &'static str {
    let line = COPY
        .lines()
        .find_map(|row| row.split_once('\t').filter(|v| v.0 == key).map(|v| v.1))
        .expect("missing guide string");
    let mut cols = line.split('\t');
    tr(
        l,
        std::array::from_fn(|_| cols.next().expect("missing translation")),
    )
}
pub(crate) fn title(l: Lang) -> &'static str {
    word(l, "title")
}
pub(crate) fn menu(l: Lang) -> Menu {
    let mut m = Menu::new("help", word(l, "help"));
    m.add(COMMAND, title(l));
    m.add("help", l.text("操作指南", "操作ガイド", "Quick guide"));
    m.add(
        "keys.custom",
        l.text("捷徑鍵設定…", "ショートカット設定…", "Keyboard shortcuts…"),
    );
    m.add(
        "about",
        tr(
            l,
            [
                "關於 Irism…",
                "关于 Irism…",
                "Irism について…",
                "About Irism…",
                "Irism 정보…",
            ],
        ),
    )
    .divider = true;
    m
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    Source(usize),
    Page(usize),
    Action(&'static str),
    Close,
}
struct Guide {
    l: Lang,
    source: usize,
    page: usize,
    hover: Option<Hit>,
    pressed: Option<Hit>,
    request: Option<&'static str>,
    frame: Option<crate::pointer_preview::Frame>,
}
impl Guide {
    fn new(l: Lang) -> Self {
        Self {
            l,
            source: 0,
            page: 0,
            hover: None,
            pressed: None,
            request: None,
            frame: None,
        }
    }
    fn source(&self) -> (&'static str, &'static str, &'static str) {
        SOURCES
            .get(self.source)
            .copied()
            .unwrap_or((word(self.l, "other"), "generic", "bother"))
    }
    fn steps(&self) -> [(&'static str, &'static str); 3] {
        let (_, file, brush) = self.source();
        match self.page {
            0 => [("preview", file), ("confirm", "compare"), ("safe", "irsp")],
            1 => [
                ("apply", brush),
                ("pressure", "pressurebody"),
                ("shortcuts", "defaults"),
            ],
            _ => [
                ("scene", "sceneBody"),
                ("workflow", "flowBody"),
                ("ink", "inkBody"),
            ],
        }
    }
    fn items(&self) -> Vec<(Hit, RECT, &'static str)> {
        let mut items = vec![];
        for i in 0..=SOURCES.len() {
            let name = SOURCES
                .get(i)
                .map(|e| e.0)
                .unwrap_or_else(|| word(self.l, "other"));
            items.push((Hit::Source(i), rect(17, 102 + 49 * i as i32, 229, 43), name));
        }
        for (i, name) in ["files", "brush", "start"].into_iter().enumerate() {
            items.push((
                Hit::Page(i),
                rect(286 + i as i32 * 249, 85, 241, 39),
                word(self.l, name),
            ));
        }
        let mut x = 286;
        for (cmd, key, width) in [
            ("file.open", "open", 148),
            (super::COMMAND, "cspload", 195),
            ("brush.import", "load", 158),
            ("keys.custom", "keys", 177),
        ] {
            if key == "cspload" && self.source != 0 {
                continue;
            }
            items.push((Hit::Action(cmd), rect(x, 639, width, 40), word(self.l, key)));
            x += width + 10;
        }
        items.push((Hit::Close, rect(18, 639, 226, 40), word(self.l, "done")));
        items
    }
    fn activate(&mut self, v: Hit) -> bool {
        match v {
            Hit::Source(i) => self.source = i,
            Hit::Page(i) => self.page = i,
            Hit::Action(cmd) => {
                self.request = Some(cmd);
                return true;
            }
            Hit::Close => return true,
        }
        false
    }
    unsafe fn draw(&self, dc: HDC) -> bool {
        SetBkMode(dc, TRANSPARENT as i32);
        let fg = 0xf0f2f4;
        let accent = 0x96e5ce;
        fill(dc, rect(0, 0, W, H), 0x222529);
        fill(dc, rect(0, 0, 262, H), 0x191c20);
        label(
            dc,
            rect(28, 20, 218, 36),
            word(self.l, "header"),
            fg,
            23,
            true,
            false,
        );
        label(
            dc,
            rect(28, 59, 218, 28),
            word(self.l, "guide"),
            0xb4bbc3,
            15,
            false,
            false,
        );
        label(
            dc,
            rect(286, 20, 550, 48),
            self.source().0,
            fg,
            28,
            true,
            false,
        );
        label(
            dc,
            rect(881, 26, 136, 32),
            concat!("IRISM   /   ", env!("IRISM_VERSION")),
            accent,
            15,
            true,
            true,
        );
        for (key, mut r, text) in self.items() {
            let on = key == Hit::Source(self.source) || key == Hit::Page(self.page);
            let hovered = self.hover == Some(key);
            let nav = matches!(key, Hit::Source(_));
            let bg = if on {
                if nav { 0x225147 } else { accent }
            } else if hovered {
                0x485360
            } else if nav {
                0x191c20
            } else {
                0x363b43
            };
            boxy(dc, r, bg, 6);
            if nav {
                r.left += 12;
            }
            label(
                dc,
                r,
                text,
                if on && !nav {
                    0x14201d
                } else if on {
                    accent
                } else {
                    fg
                },
                16,
                on,
                !nav,
            );
        }
        let mut ok = true;
        for (i, (head, body)) in self.steps().into_iter().enumerate() {
            let y = 141 + 161 * i as i32;
            boxy(dc, rect(286, y, 739, 151), 0x2c3036, 8);
            label(
                dc,
                rect(303, y + 10, 38, 30),
                &format!("0{}", i + 1),
                accent,
                15,
                true,
                true,
            );
            label(
                dc,
                rect(351, y + 10, 657, 30),
                word(self.l, head),
                fg,
                19,
                true,
                false,
            );
            let copy = wide(word(self.l, body));
            let mut r = rect(351, y + 46, 653, 95);
            let flags = DT_WORDBREAK | DT_NOPREFIX;
            for size in (14..=17).rev() {
                let font = CreateFontW(
                    -size,
                    0,
                    0,
                    0,
                    400,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET as u32,
                    0,
                    0,
                    CLEARTYPE_QUALITY as u32,
                    0,
                    wide(match self.l {
                        Lang::Ja => "Yu Gothic UI",
                        Lang::Ko => "Malgun Gothic",
                        Lang::ZhHans => "Microsoft YaHei UI",
                        Lang::Zh => "Microsoft JhengHei UI",
                        Lang::En => "Segoe UI",
                    })
                    .as_ptr(),
                );
                let old = SelectObject(dc, font);
                SetTextColor(dc, cr(0xd2d8df));
                let mut measured = r;
                let height = DrawTextW(dc, copy.as_ptr(), -1, &mut measured, flags | DT_CALCRECT);
                let fits =
                    height > 0 && height <= r.bottom - r.top && measured.right <= r.right + 1;
                if fits || size == 14 {
                    ok &= fits;
                    DrawTextW(dc, copy.as_ptr(), -1, &mut r, flags);
                }
                SelectObject(dc, old);
                DeleteObject(font);
                if fits {
                    break;
                }
            }
        }
        ok
    }
}
impl Panel for Guide {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, p: LPARAM) -> isize {
        if m == WM_INITDIALOG {
            let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            let scale = (GetDpiForWindow(h) as f32 / 96.)
                .min((sw - 40) as f32 / W as f32)
                .min((sh - 105) as f32 / H as f32);
            let (dw, dh) = ((scale * W as f32) as i32, (scale * H as f32) as i32);
            let mut b = rect(0, 0, dw, dh);
            AdjustWindowRectExForDpi(
                &mut b,
                GetWindowLongW(h, GWL_STYLE) as _,
                0,
                GetWindowLongW(h, GWL_EXSTYLE) as _,
                GetDpiForWindow(h),
            );
            let (dw, dh) = (b.right - b.left, b.bottom - b.top);
            SetWindowPos(
                h,
                null_mut(),
                (sw - dw) / 2,
                (sh - dh) / 2,
                dw,
                dh,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            return 1;
        }
        let mut r = RECT::default();
        GetClientRect(h, &mut r);
        let (width, height) = (r.right.max(1), r.bottom.max(1));
        let mut choice = None;
        match m {
            WM_ERASEBKGND => return 1,
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let screen = BeginPaint(h, &mut ps);
                if self
                    .frame
                    .as_ref()
                    .is_none_or(|f| f.w != width || f.h != height)
                {
                    self.frame = crate::pointer_preview::Frame::allocate(screen, width, height);
                }
                let dc = self.frame.as_ref().map_or(screen, |f| f.dc);
                let saved = SaveDC(dc);
                SetMapMode(dc, MM_ANISOTROPIC);
                SetWindowExtEx(dc, W, H, null_mut());
                SetViewportExtEx(dc, width, height, null_mut());
                self.draw(dc);
                RestoreDC(dc, saved);
                if dc != screen {
                    BitBlt(screen, 0, 0, width, height, dc, 0, 0, SRCCOPY);
                }
                EndPaint(h, &ps);
                return 1;
            }
            WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSEMOVE => {
                let x = (p as i16 as i32) * W / width;
                let y = ((p >> 16) as i16 as i32) * H / height;
                let over = self
                    .items()
                    .into_iter()
                    .find(|(_, r, _)| hit(*r, x, y))
                    .map(|v| v.0);
                if m == WM_MOUSEMOVE && over == self.hover {
                    return 1;
                }
                self.hover = over;
                if m == WM_LBUTTONDOWN {
                    self.pressed = over;
                    SetCapture(h);
                }
                if m == WM_LBUTTONUP {
                    if self.pressed.take() == over {
                        choice = over;
                    }
                    ReleaseCapture();
                }
            }
            WM_CAPTURECHANGED => self.pressed = None,
            WM_KEYDOWN => {
                choice = Some(match w as u16 {
                    VK_UP => Hit::Source(self.source.saturating_sub(1)),
                    VK_DOWN => Hit::Source((self.source + 1).min(SOURCES.len())),
                    VK_LEFT => Hit::Page(self.page.saturating_sub(1)),
                    VK_RIGHT => Hit::Page((self.page + 1).min(2)),
                    VK_ESCAPE => Hit::Close,
                    _ => return 0,
                })
            }
            WM_COMMAND if w as i32 == IDCANCEL => choice = Some(Hit::Close),
            WM_CLOSE => choice = Some(Hit::Close),
            _ => return 0,
        }
        if choice.is_some_and(|v| self.activate(v)) {
            EndDialog(h, 1);
        } else {
            InvalidateRect(h, null_mut(), 0);
        }
        1
    }
}
pub(crate) unsafe fn show(h: HWND, l: Lang) -> Result<Option<&'static str>, String> {
    let mut panel = Guide::new(l);
    Form::new(word(l, "header"), 520, 346).show(h, true, &mut panel)?;
    Ok(panel.request)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn handbook_fits_in_all_languages_and_only_launches_explicit_actions() {
        assert!(COPY.lines().all(|r| r.split('\t').count() == 6));
        unsafe {
            let screen = GetDC(null_mut());
            let frame = crate::pointer_preview::Frame::allocate(screen, W, H).unwrap();
            ReleaseDC(null_mut(), screen);
            for l in [Lang::Zh, Lang::ZhHans, Lang::Ja, Lang::En, Lang::Ko] {
                let mut g = Guide::new(l);
                for i in 0..=SOURCES.len() {
                    assert!(!g.activate(Hit::Source(i)));
                    for j in 0..3 {
                        assert!(!g.activate(Hit::Page(j)));
                        assert!(g.draw(frame.dc), "{} {i} {j}", title(l));
                        assert!(g.request.is_none());
                        let items = g.items();
                        assert_eq!(
                            items
                                .iter()
                                .any(|v| v.0 == Hit::Action(super::super::COMMAND)),
                            i == 0
                        );
                        assert!(items.iter().all(|(_, r, _)| r.left >= 0
                            && r.top >= 0
                            && r.bottom <= H
                            && r.right <= W));
                    }
                }
                assert!(g.activate(Hit::Action("file.open")));
                assert_eq!(g.request, Some("file.open"));
            }
        }
    }
}
