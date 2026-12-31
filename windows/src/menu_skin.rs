//! Draw Irism command menus at the owner's DPI. Win32 retains capture,
//! cancellation, keyboard navigation, RTL placement and submenu timing.
//! No menu row borrows an App during the nested message loop.
use super::*;

use std::cell::Cell;
use windows_sys::Win32::UI::{
    Controls::{
        DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_DISABLED, ODS_GRAYED, ODS_SELECTED, ODT_MENU,
    },
    Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
};
thread_local! {
    static DARK:Cell<bool>=const{Cell::new(true)};
    static UI_FONT:Cell<&'static str>=const{Cell::new("Microsoft JhengHei UI")};
}
pub(crate) fn set_theme(dark: bool,l:Lang) {
    DARK.set(dark);
    UI_FONT.set(match l{
        Lang::Ja=>"Yu Gothic UI",
        Lang::Ko=>"Malgun Gothic",
        Lang::ZhHans=>"Microsoft YaHei UI",
        Lang::En=>"Segoe UI",
        Lang::Zh=>"Microsoft JhengHei UI",
    })
}
pub(crate) fn ui_font()->&'static str{
    UI_FONT.get()
}
#[derive(Clone, Copy)]
struct Palette {
    background: u32,
    label: u32,
    keys: u32,
    disabled: u32,
    hot: u32,
    accent: u32,
    line: u32,
}
impl Palette {
    fn new(dark: bool) -> Self {
        if dark {
            use crate::paint::dark::{ACTIVE, DIM, HEADER_BG, INK, SELECT};
            Self {
                background: HEADER_BG,
                label: INK,
                keys: DIM,
                disabled: 0x90969d,
                hot: SELECT,
                accent: ACTIVE,
                line: 0x505459,
            }
        } else {
            Self {
                background: 0xf8f9fb,
                label: 0x192433,
                keys: 0x485b70,
                disabled: 0x788391,
                hot: 0xdceaf6,
                accent: 0x0b6188,
                line: 0xd6dce4,
            }
        }
    }
}
struct Row {
    menu: usize,
    index: u32,
    title: Vec<u16>,
    keys: Vec<u16>,
    mnemonic: Option<char>,
    disabled: bool,
    checked: bool,
    separator: bool,
    child: bool,
    width: i32,
    height: i32,
    kind: u32,
}
struct Skin {
    rows: Vec<Row>,
    body: HFONT,
    small: HFONT,
    brush: HBRUSH,
    palette: Palette,
    dpi: i32,
}
impl Drop for Skin {
    fn drop(&mut self) {
        unsafe {
            for g in [self.body, self.small, self.brush] {
                if !g.is_null() {
                    DeleteObject(g);
                }
            }
        }
    }
}
fn split(title: &str) -> (String, String, Option<char>) {
    let (left, right) = title.split_once('\t').unwrap_or((title, ""));
    let mut chars = left.chars();
    let mut key = None;
    let mut label = String::new();
    while let Some(c) = chars.next() {
        if c == '&' {
            let Some(next) = chars.next() else { break };
            if next != '&' {
                key = Some(next.to_ascii_uppercase())
            }
            label.push(next)
        } else {
            label.push(c)
        }
    }
    (label, right.to_owned(), key)
}
unsafe fn font(size: i32, name: &str) -> HFONT {
    CreateFontW(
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
        wide(name).as_ptr(),
    )
}
unsafe fn measure(dc: HDC, font: HFONT, word: &[u16]) -> i32 {
    let mut size = SIZE::default();
    let old = SelectObject(dc, font);
    GetTextExtentPoint32W(dc, word.as_ptr(), word.len() as i32 - 1, &mut size);
    SelectObject(dc, old);
    size.cx
}
impl Skin {
    fn px(&self, n: i32) -> i32 {
        (n * self.dpi + 48) / 96
    }
    unsafe fn new(dc: HDC, m: HMENU, dpi: i32, dark: bool) -> Option<Self> {
        let palette = Palette::new(dark);
        let mut skin = Self {
            palette,
            rows: vec![],
            dpi: dpi.clamp(72, 768),
            body: null_mut(),
            small: null_mut(),
            brush: CreateSolidBrush(paint::cr(palette.background)),
        };
        skin.body = font(skin.px(14), ui_font());
        skin.small = font(skin.px(13), "Segoe UI");
        if skin.body.is_null() || skin.small.is_null() || skin.brush.is_null() {
            return None;
        }
        skin.collect(dc, m, 0)?;
        Some(skin)
    }
    unsafe fn collect(&mut self, dc: HDC, m: HMENU, depth: usize) -> Option<()> {
        let n = GetMenuItemCount(m);
        if n <= 0 || depth > 7 {
            return None;
        }
        let base = self.rows.len();
        let mut name_w = 0;
        let mut key_w = 0;
        let mut sub = vec![];
        for i in 0..n as u32 {
            let mut info = MENUITEMINFOW {
                cbSize: size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_STRING | MIIM_SUBMENU | MIIM_STATE | MIIM_FTYPE,
                ..Default::default()
            };
            if GetMenuItemInfoW(m, i, 1, &mut info) == 0 || info.cch > 16384 {
                return None;
            }
            let mut buf = vec![0u16; info.cch as usize + 1];
            info.cch = buf.len() as u32;
            info.dwTypeData = buf.as_mut_ptr();
            if GetMenuItemInfoW(m, i, 1, &mut info) == 0 {
                return None;
            }
            let (title, keys, mnemonic) =
                split(&String::from_utf16_lossy(&buf[..info.cch as usize]));
            let (title, keys) = (wide(&title), wide(&keys));
            let separator = info.fType & MFT_SEPARATOR != 0;
            let child = !info.hSubMenu.is_null();
            if child {
                sub.push(info.hSubMenu)
            }
            if !separator {
                name_w = name_w.max(measure(dc, self.body, &title));
                key_w = key_w.max(measure(dc, self.small, &keys));
            }
            self.rows.push(Row {
                menu: m as usize,
                index: i,
                title,
                keys,
                mnemonic,
                disabled: info.fState & MFS_DISABLED != 0,
                checked: info.fState & MFS_CHECKED != 0,
                separator,
                child,
                width: 0,
                height: self.px(if separator { 9 } else { 28 }),
                kind: info.fType,
            });
        }
        let width = (name_w + self.px(54) + if key_w > 0 { key_w + self.px(26) } else { 0 })
            .clamp(self.px(194), self.px(520));
        for r in &mut self.rows[base..] {
            r.width = width
        }
        for child in sub {
            self.collect(dc, child, depth + 1)?;
        }
        Some(())
    }
    unsafe fn install(&self, root: HMENU) -> bool {
        // Keep item identifiers and accessible text intact. 1-based indices
        // reference this immutable, stack-scoped row list, never raw pointers.
        for (i, r) in self.rows.iter().enumerate() {
            let info = MENUITEMINFOW {
                cbSize: size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_FTYPE | MIIM_DATA | if r.separator { MIIM_STATE } else { 0 },
                fState: if r.separator { MFS_DISABLED } else { 0 },
                fType: (r.kind & !MFT_SEPARATOR) | MFT_OWNERDRAW,
                dwItemData: i + 1,
                ..Default::default()
            };
            if SetMenuItemInfoW(r.menu as HMENU, r.index, 1, &info) == 0 {
                for old in &self.rows[..i] {
                    let orig = MENUITEMINFOW {
                        fMask: MIIM_FTYPE | MIIM_DATA,
                        fType: old.kind,
                        dwItemData: 0,
                        ..info
                    };
                    SetMenuItemInfoW(old.menu as HMENU, old.index, 1, &orig);
                }
                return false;
            }
        }
        let info = MENUINFO {
            cbSize: size_of::<MENUINFO>() as u32,
            fMask: MIM_APPLYTOSUBMENUS | MIM_BACKGROUND,
            hbrBack: self.brush,
            ..Default::default()
        };
        SetMenuInfo(root, &info);
        true
    }
    fn row(&self, id: usize) -> Option<&Row> {
        self.rows.get(id.checked_sub(1)?)
    }
    unsafe fn draw(&self, r: &Row, dc: HDC, area: RECT, state: u32) {
        let saved = SaveDC(dc);
        let p = self.palette;
        let enabled = !r.disabled && state & (ODS_DISABLED | ODS_GRAYED) == 0;
        let selected = enabled && state & ODS_SELECTED != 0;
        let y = (area.top + area.bottom) / 2;
        let px = |n| self.px(n);
        FillRect(dc, &area, self.brush);
        if r.separator {
            paint::fill(
                dc,
                RECT {
                    left: area.left + px(31),
                    top: y,
                    right: area.right - px(10),
                    bottom: y + px(1),
                },
                p.line,
            );
        } else {
            if selected {
                let mut inner = area;
                InflateRect(&mut inner, -px(3), -px(1));
                paint::boxy(dc, inner, p.hot, px(6));
                paint::fill(
                    dc,
                    RECT {
                        left: inner.left + px(1),
                        top: y - px(7),
                        right: inner.left + px(3),
                        bottom: y + px(7),
                    },
                    p.accent,
                );
            }
            SetBkMode(dc, TRANSPARENT as i32);
            let mut bounds = area;
            bounds.left += px(31);
            bounds.right -= px(24);
            let flags = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS;
            if r.keys.len() > 1 {
                let size = measure(dc, self.small, &r.keys);
                SelectObject(dc, self.small);
                SetTextColor(dc, paint::cr(if enabled { p.keys } else { p.disabled }));
                let mut keyrect = bounds;
                keyrect.left = (keyrect.right - size).max(bounds.left + px(68));
                DrawTextW(dc, r.keys.as_ptr(), -1, &mut keyrect, flags | DT_RIGHT);
                bounds.right = keyrect.left - px(16);
            }
            SelectObject(dc, self.body);
            SetTextColor(dc, paint::cr(if enabled { p.label } else { p.disabled }));
            DrawTextW(dc, r.title.as_ptr(), -1, &mut bounds, flags);
            if r.checked || r.child {
                let pen = CreatePen(
                    PS_SOLID,
                    px(2),
                    paint::cr(if !enabled {
                        p.disabled
                    } else if r.checked || selected {
                        p.accent
                    } else {
                        p.keys
                    }),
                );
                let old = SelectObject(dc, pen);
                if r.checked {
                    let x = area.left + px(17);
                    MoveToEx(dc, x - px(5), y, null_mut());
                    LineTo(dc, x - px(2), y + px(3));
                    LineTo(dc, x + px(5), y - px(4));
                }
                if r.child {
                    let x = area.right - px(14);
                    MoveToEx(dc, x - px(2), y - px(4), null_mut());
                    LineTo(dc, x + px(2), y);
                    LineTo(dc, x - px(2), y + px(4));
                }
                SelectObject(dc, old);
                DeleteObject(pen);
            }
        }
        if saved != 0 {
            RestoreDC(dc, saved);
        }
    }
}
unsafe extern "system" fn dispatch(
    h: HWND,
    m: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    data: usize,
) -> LRESULT {
    let skin = &*(data as *const Skin);
    match m {
        WM_MEASUREITEM if w == 0 && l != 0 => {
            let item = &mut *(l as *mut MEASUREITEMSTRUCT);
            if item.CtlType == ODT_MENU
                && let Some(r) = skin.row(item.itemData)
            {
                item.itemWidth = r.width as u32;
                item.itemHeight = r.height as u32;
                return 1;
            }
        }
        WM_DRAWITEM if w == 0 && l != 0 => {
            let item = &*(l as *const DRAWITEMSTRUCT);
            if item.CtlType == ODT_MENU
                && let Some(r) = skin.row(item.itemData)
                && r.menu == item.hwndItem as usize
            {
                skin.draw(r, item.hDC, item.rcItem, item.itemState);
                return 1;
            }
        }
        WM_MENUCHAR => {
            let key = char::from_u32(w as u16 as u32).map(|c| c.to_ascii_uppercase());
            if key.is_some()
                && let Some(r) = skin
                    .rows
                    .iter()
                    .find(|r| r.menu == l as usize && !r.disabled && r.mnemonic == key)
            {
                return ((MNC_EXECUTE << 16) | r.index) as isize;
            }
        }
        _ => {}
    }
    DefSubclassProc(h, m, w, l)
}
/// Takes ownership and destroys the popup tree before its fonts/brush expire.
pub(crate) unsafe fn track(h: HWND, m: HMENU, p: POINT) -> i32 {
    track_impl(h, m, p, TPM_NONOTIFY)
}
/// Keep the same themed popup and keyboard controls, with WM_MENUSELECT
/// enabled for the canvas preview. TPM_RETURNCMD still owns the only commit.
pub(crate) unsafe fn track_hover(h: HWND, m: HMENU, p: POINT) -> i32 {
    track_impl(h, m, p, 0)
}
unsafe fn track_impl(h: HWND, m: HMENU, p: POINT, notification: u32) -> i32 {
    let mut contrast = windows_sys::Win32::UI::Accessibility::HIGHCONTRASTW::default();
    contrast.cbSize = size_of_val(&contrast) as u32;
    let custom = SystemParametersInfoW(
        SPI_GETHIGHCONTRAST,
        contrast.cbSize,
        (&raw mut contrast).cast(),
        0,
    ) != 0
        && contrast.dwFlags & 1 == 0;
    let dc = GetDC(h);
    let skin = if custom && !dc.is_null() && !h.is_null() {
        Skin::new(dc, m, GetDpiForWindow(h) as i32, DARK.get())
    } else {
        None
    };
    if !dc.is_null() {
        ReleaseDC(h, dc);
    }
    let mut hooked = false;
    let id = (&raw const skin) as usize;
    if let Some(style) = &skin {
        hooked = SetWindowSubclass(h, Some(dispatch), id, style as *const _ as usize) != 0;
        if hooked && !style.install(m) {
            RemoveWindowSubclass(h, Some(dispatch), id);
            hooked = false;
        }
    }
    let choice = TrackPopupMenu(
        m,
        notification | TPM_RETURNCMD | TPM_RIGHTBUTTON,
        p.x,
        p.y,
        0,
        h,
        null_mut(),
    );
    if hooked {
        RemoveWindowSubclass(h, Some(dispatch), id);
    }
    DestroyMenu(m);
    choice
}
