//! Only the visible practice area handles keys and pointing devices. No
//! low-level hooks or saved event logs. The dialog owns all mutable state.
use super::*;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};

pub(super) const BASE: u32 = WM_APP + 1000;

pub(super) unsafe fn attach(h: HWND) -> bool {
    SetWindowSubclass(GetDlgItem(h, PAD), Some(pad_proc), 1, 0) != 0
}
unsafe extern "system" fn pad_proc(
    h: HWND,
    m: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    match m {
        WM_NCDESTROY => {
            RemoveWindowSubclass(h, Some(pad_proc), id);
        }
        WM_GETDLGCODE if !matches!(w as u16, VK_ESCAPE | VK_TAB | VK_RETURN) => {
            return DefSubclassProc(h, m, w, l) | DLGC_WANTMESSAGE as isize;
        }
        WM_SETFOCUS | WM_KILLFOCUS => {
            InvalidateRect(h, null_mut(), 0);
            if m == WM_KILLFOCUS {
                SendMessageW(GetParent(h), BASE + m, w, l);
            }
        }
        WM_CHAR => return 0,
        WM_KEYDOWN | WM_LBUTTONDOWN | WM_MBUTTONDOWN | WM_RBUTTONDOWN | WM_XBUTTONDOWN
        | WM_MOUSEWHEEL | WM_MOUSEHWHEEL | WM_MOUSEMOVE | WM_CAPTURECHANGED | WM_LBUTTONUP
        | WM_MBUTTONUP | WM_RBUTTONUP | WM_XBUTTONUP | WM_POINTERDOWN | WM_POINTERUPDATE
        | WM_POINTERUP | WM_POINTERLEAVE => {
            SendMessageW(GetParent(h), BASE + m, w, l);
            return if matches!(m, WM_XBUTTONDOWN | WM_XBUTTONUP) {
                1
            } else {
                0
            };
        }
        _ => (),
    }
    DefSubclassProc(h, m, w, l)
}

fn keyboard(vk: u16, mods: Option<Mods>) -> Option<Trigger> {
    let mods = mods?;
    if mods == Mods::Alt || matches!(vk, VK_ESCAPE | VK_TAB | VK_RETURN | VK_F6 | VK_F10) {
        return None;
    }
    if vk == VK_SPACE {
        return Some(Trigger::Pointer(Chord {
            key: Key::Space,
            mods,
        }));
    }
    input::key_name(
        vk,
        matches!(mods, Mods::Ctrl | Mods::CtrlShift),
        matches!(mods, Mods::Shift | Mods::CtrlShift),
        false,
    )
    .map(Trigger::Keyboard)
}

unsafe fn within(pad: HWND, pt: POINT) -> bool {
    let mut r = RECT::default();
    GetClientRect(pad, &mut r) != 0 && hit(r, pt.x, pt.y)
}

impl Setup {
    pub(super) unsafe fn stop(&mut self, h: HWND) {
        self.preview.drag = None;
        self.held = None;
        self.waiting = false;
        if GetCapture() == GetDlgItem(h, PAD) {
            ReleaseCapture();
        }
    }
    unsafe fn receive(&mut self, h: HWND, t: Trigger, point: Option<(i32, i32)>, delta: i32) {
        if self.waiting {
            self.assign(h, t, false);
            return;
        }
        if self.pending.is_some() || self.selected().as_ref() != Some(&t) {
            return;
        }
        let pad = GetDlgItem(h, PAD);
        let a = self.action();
        if let Some(pt) = point {
            self.preview.begin(pad, a, pt);
        } else if let Trigger::Pointer(c) = t
            && c.key.wheel()
        {
            self.preview.wheel(a, delta, c.key == Key::Horizontal);
        } else if matches!(t, Trigger::Keyboard(_)) {
            self.preview.key(a, delta);
        }
        self.hint(h);
        InvalidateRect(pad, null_mut(), 0);
    }
    pub(super) unsafe fn pad_input(&mut self, h: HWND, m: u32, w: usize, l: isize) {
        let pad = GetDlgItem(h, PAD);
        let mut pt = POINT {
            x: l as i16 as i32,
            y: (l >> 16) as i16 as i32,
        };
        match m {
            WM_KILLFOCUS if w as HWND == GetDlgItem(h, ARM) => (),
            WM_KILLFOCUS | WM_CAPTURECHANGED => {
                self.stop(h);
                self.hint(h);
            }
            WM_KEYDOWN => {
                let vk = w as u16;
                if l & (1 << 30) != 0 || matches!(vk, VK_CONTROL | VK_SHIFT | VK_MENU) {
                    return;
                }
                if let Some(t) = keyboard(vk, Mods::current(0)) {
                    self.receive(h, t, None, 120);
                } else if self.waiting {
                    caption(h, HINT, &words::issue(self.l, Issue::Reserved));
                }
            }
            WM_MOUSEMOVE if self.preview.drag.is_some() && self.held.is_none() => {
                self.preview.moveto(pad, self.action(), (pt.x, pt.y));
                InvalidateRect(pad, null_mut(), 0);
            }
            WM_LBUTTONUP | WM_MBUTTONUP | WM_RBUTTONUP | WM_XBUTTONUP if self.held.is_none() => {
                self.preview.drag = None;
                if GetCapture() == pad {
                    ReleaseCapture();
                }
            }
            WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERUP | WM_POINTERLEAVE => {
                if self.mode == Mode::WinTab && self.tablet.is_some() {
                    return;
                }
                let mut p = POINTER_PEN_INFO::default();
                let ok = m != WM_POINTERLEAVE
                    && GetPointerPenInfo(w as u16 as u32, &mut p) != 0
                    && p.pointerInfo.pointerFlags & POINTER_FLAG_CANCELED == 0
                    && p.penFlags & (PEN_FLAG_ERASER | PEN_FLAG_INVERTED) == 0;
                let contact = p.pointerInfo.pointerFlags & POINTER_FLAG_INCONTACT != 0;
                let key = (ok && p.penFlags & PEN_FLAG_BARREL != 0).then_some(Key::Ink);
                self.pen_input(h, key, p.pointerInfo.ptPixelLocation, ok && contact, false);
            }
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN | WM_MOUSEWHEEL
            | WM_MOUSEHWHEEL => {
                if self.held.is_some() {
                    return;
                }
                let wheel = matches!(m, WM_MOUSEWHEEL | WM_MOUSEHWHEEL);
                if wheel && ScreenToClient(pad, &mut pt) == 0 {
                    return;
                }
                if !within(pad, pt) {
                    return;
                }
                SetFocus(pad);
                let mods = Mods::current(w);
                if m == WM_LBUTTONDOWN {
                    self.touch(h, (pt.x, pt.y), mods);
                } else if let (Some(key), Some(mods)) = (Key::mouse(m, w), mods) {
                    self.receive(
                        h,
                        Trigger::Pointer(Chord { key, mods }),
                        (!wheel).then_some((pt.x, pt.y)),
                        (w >> 16) as i16 as i32,
                    );
                } else if self.waiting {
                    caption(h, HINT, &words::issue(self.l, Issue::Reserved));
                }
                if self.preview.drag.is_some() && !wheel {
                    SetCapture(pad);
                }
            }
            _ => (),
        }
    }
    unsafe fn touch(&mut self, h: HWND, pt: (i32, i32), mods: Option<Mods>) {
        let pad = GetDlgItem(h, PAD);
        if pressed(VK_SPACE)
            && let Some(mods) = mods
        {
            self.receive(
                h,
                Trigger::Pointer(Chord {
                    key: Key::Space,
                    mods,
                }),
                Some(pt),
                0,
            );
        } else if mods == Some(Mods::Alt) {
            self.receive(h, Trigger::AltPick, Some(pt), 0);
        } else if self.preview.active && !self.waiting {
            self.preview.begin(pad, self.action(), pt);
            InvalidateRect(pad, null_mut(), 0);
        }
    }
    pub(super) unsafe fn pen_input(
        &mut self,
        h: HWND,
        key: Option<Key>,
        mut pos: POINT,
        contact: bool,
        wintab: bool,
    ) {
        let pad = GetDlgItem(h, PAD);
        if GetCapture() == pad || GetForegroundWindow() != h {
            return;
        }
        // An automatic tablet can report the same stroke through both APIs.
        if self
            .held
            .is_some_and(|k| matches!(k, Key::Win(_)) != wintab)
        {
            return;
        }
        if ScreenToClient(pad, &mut pos) == 0 || !within(pad, pos) {
            self.held = None;
            self.preview.drag = None;
            return;
        }
        let pt = (pos.x, pos.y);
        let Some(key) = key else {
            if self.held.take().is_some() || !contact {
                self.preview.drag = None;
            } else if self.preview.drag.is_some() {
                self.preview.moveto(pad, self.action(), pt);
                InvalidateRect(pad, null_mut(), 0);
            } else {
                self.touch(h, pt, Mods::current(0));
            }
            return;
        };
        if !self.waiting && self.action() == Action::Erase && !contact {
            self.held = None;
            self.preview.drag = None;
            return;
        }
        if self.held == Some(key) {
            if self.preview.drag.is_some() {
                self.preview.moveto(pad, self.action(), pt);
                InvalidateRect(pad, null_mut(), 0);
            }
            return;
        }
        if let Some(mods) = Mods::current(0) {
            self.receive(h, Trigger::Pointer(Chord { key, mods }), Some(pt), 0);
            self.held = Some(key);
        }
    }
}
