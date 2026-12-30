//! Native page management and colour-managed delivery dialogs. The UI thread
//! owns the editor. Background jobs receive immutable, copy-on-write snapshots.
use super::*;
use std::io;
mod export;
mod comps;
mod folio;
mod manager;
mod spread;
mod team;

pub(super) trait Panel {
    unsafe fn event(&mut self, h: HWND, message: u32, w: WPARAM, l: LPARAM) -> isize;
}

pub(super) struct Context<'a, T> {
    dark: bool,
    panel: RefCell<&'a mut T>,
}
unsafe extern "system" fn on_dialog<T: Panel>(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> isize {
    if m == WM_INITDIALOG {
        SetWindowLongPtrW(h, GWLP_USERDATA, l);
    }
    let ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *const Context<'_, T>;
    if ptr.is_null() {
        return 0;
    }
    let context = &*ptr;
    if m == WM_INITDIALOG {
        apply_frame_theme(h, context.dark);
        if context.dark { dialogs::style_children(h); }
    }
    if context.dark
        && matches!(
            m,
            WM_CTLCOLORDLG | WM_CTLCOLORSTATIC | WM_CTLCOLORLISTBOX | WM_CTLCOLOREDIT
        )
    {
        let dc = w as HDC;
        let color = if matches!(m, WM_CTLCOLORLISTBOX | WM_CTLCOLOREDIT) {
            0x282828
        } else {
            0x383838
        };
        SetTextColor(dc, 0xeaeaea);
        SetBkColor(dc, color);
        SetDCBrushColor(dc, color);
        return GetStockObject(DC_BRUSH) as isize;
    }
    // Win32 can synchronously dispatch colour/draw requests inside SendMessage.
    // Never create a second mutable reference to the panel while doing so.
    let Ok(mut panel) = context.panel.try_borrow_mut() else {
        return 0;
    };
    panel.event(h, m, w, l)
}

pub(super) type BoxUnits = [u16; 4];
pub(super) struct Form(Vec<u16>);
impl Form {
    pub(super) fn new(title: &str, width: u16, height: u16) -> Self {
        let bits = WS_POPUP
            | WS_CAPTION
            | WS_SYSMENU
            | DS_SETFONT as u32
            | DS_CENTER as u32
            | DS_MODALFRAME as u32;
        let mut t = vec![
            bits as u16,
            (bits >> 16) as u16,
            0,
            0,
            0,
            0,
            0,
            width,
            height,
            0,
            0,
        ];
        t.extend(wide(&format!("Irism   ·   {title}")));
        t.push(9);
        t.extend(wide("Microsoft JhengHei UI"));
        Self(t)
    }
    pub(super) fn control(
        &mut self,
        class: u16,
        id: i32,
        style: u32,
        bounds: BoxUnits,
        caption: &str,
    ) {
        let bits = style | WS_CHILD | WS_VISIBLE;
        let t = &mut self.0;
        t[4] += 1;
        if !t.len().is_multiple_of(2) {
            t.push(0);
        }
        t.extend([bits as u16, (bits >> 16) as u16, 0, 0]);
        t.extend(bounds);
        t.extend([id as u16, 0xffff, class]);
        t.extend(wide(caption));
        t.push(0);
    }
    pub(super) fn label(&mut self, id: i32, r: BoxUnits, text: &str) {
        self.control(0x82, id, 0x80, r, text); // SS_NOPREFIX
    }
    pub(super) fn edit(&mut self, id: i32, r: BoxUnits, value: &str) {
        self.control(
            0x81,
            id,
            WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32,
            r,
            value,
        );
    }
    pub(super) fn button(&mut self, id: i32, r: BoxUnits, caption: &str) {
        let style = if id == IDOK {
            BS_DEFPUSHBUTTON as u32
        } else {
            0
        };
        self.control(0x80, id, WS_TABSTOP | style, r, caption);
    }
    pub(super) fn words(&self) -> Vec<u32> {
        // DWORD alignment is required for both the template and each item.
        self.0
            .chunks(2)
            .map(|p| p[0] as u32 | ((p.get(1).copied().unwrap_or(0) as u32) << 16))
            .collect()
    }
    pub(super) unsafe fn show<T: Panel>(
        &self,
        parent: HWND,
        dark: bool,
        panel: &mut T,
    ) -> Result<isize, String> {
        let data = self.words();
        let context = Context {
            dark,
            panel: RefCell::new(panel),
        };
        let out = DialogBoxIndirectParamW(
            GetModuleHandleW(null_mut()),
            data.as_ptr().cast(),
            parent,
            Some(on_dialog::<T>),
            (&raw const context) as isize,
        );
        if out < 0 {
            Err(io::Error::last_os_error().to_string())
        } else {
            Ok(out)
        }
    }
}
pub(super) unsafe fn value(h: HWND, id: i32) -> String {
    let mut buf = [0u16; 2049];
    let n = GetDlgItemTextW(h, id, buf.as_mut_ptr(), buf.len() as i32);
    String::from_utf16_lossy(&buf[..n as usize])
        .trim()
        .to_owned()
}
pub(super) unsafe fn caption(h: HWND, id: i32, text: &str) {
    SetDlgItemTextW(h, id, wide(text).as_ptr());
}
pub(super) unsafe fn enable(h: HWND, id: i32, on: bool) {
    EnableWindow(GetDlgItem(h, id), on as i32);
}

#[cfg(test)]
pub(super) unsafe fn test_form<T: Panel>(
    form: Form,
    panel: &mut T,
    dark: bool,
    inspect: impl FnOnce(HWND, &Context<'_, T>),
) {
    struct Hidden(HWND);
    impl Drop for Hidden {
        fn drop(&mut self) {
            unsafe {
                DestroyWindow(self.0);
            }
        }
    }
    let data = form.words();
    let context = Context {
        dark,
        panel: RefCell::new(panel),
    };
    let dialog = Hidden(CreateDialogIndirectParamW(
        GetModuleHandleW(null_mut()),
        data.as_ptr().cast(),
        null_mut(),
        Some(on_dialog::<T>),
        (&raw const context) as isize,
    ));
    assert!(!dialog.0.is_null(), "{}", io::Error::last_os_error());
    assert_eq!(IsWindowVisible(dialog.0), 0);
    inspect(dialog.0, &context);
}
