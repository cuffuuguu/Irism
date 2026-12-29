//! Hover help for the main window and detached workspace panes. Keep the
//! popup independent of the canvas backing store and the pen preview.
use super::*;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
mod commands;
mod content;
mod popup;

const TIMER: usize = 0x4952;
const DELAY: u32 = 400;

struct Tip {
    title: String,
    body: &'static str,
}
impl Tip {
    fn new(title: impl Into<String>, body: &'static str) -> Self {
        Self {
            title: title.into(),
            body,
        }
    }
}

struct Hover {
    owner: HWND,
    position: (i32, i32),
    since: Instant,
    window: HWND,
}

thread_local! {
    static HOVER: RefCell<Option<Hover>> = const { RefCell::new(None) };
}

unsafe fn dismiss(slot: &mut Option<Hover>) {
    if let Some(old) = slot.take() {
        KillTimer(old.owner, TIMER);
        if !old.window.is_null() {
            DestroyWindow(old.window);
        }
    }
}

unsafe fn display(hover: &mut Hover) {
    let h = hover.owner;
    if !GetCapture().is_null() || IsWindowEnabled(h) == 0 {
        return;
    }
    let dpi = GetDpiForWindow(h).max(96) as i32;
    let result = STATE.with(|state| {
        let state = state.try_borrow().ok()?;
        let a = state.as_ref()?;
        let foreground = GetForegroundWindow();
        if a.drag != Drag::Idle
            || a.pointer.is_some()
            || a.tablet_down
            || a.coach.is_some()
            || a.transform_ui.is_some()
            || a.liquify.is_some()
            || foreground.is_null()
            || !(foreground == a.hwnd || a.aux.contains(&foreground))
        {
            return None;
        }
        let (x, y) = hover.position;
        let left = if h == a.hwnd {
            0
        } else {
            Pane::ALL[a.aux.iter().position(|&hw| hw == h)?].virtual_left()
        };
        let mut cursor = POINT {
            x: (x - left) * dpi / 96,
            y: y * dpi / 96,
        };
        if ClientToScreen(h, &mut cursor) == 0 || WindowFromPoint(cursor) != h {
            return None;
        }
        Some((content::at(a, x, y)?, a.painter(), cursor))
    });
    if let Some((tip, dark, cursor)) = result {
        hover.window = popup::show(h, cursor, dpi, dark, tip);
    }
}

/// Called before borrowing STATE in both window procedures. Only the
/// dedicated timer is consumed. Win32 can re-enter during popup creation.
pub(super) unsafe fn message(h: HWND, m: u32, w: WPARAM, _l: LPARAM) -> bool {
    let timer = m == WM_TIMER && w == TIMER;
    let cancel = matches!(
        m,
        WM_MOUSELEAVE
            | WM_POINTERLEAVE
            | WM_NCMOUSEMOVE
            | WM_MOUSEWHEEL
            | WM_MOUSEHWHEEL
            | WM_LBUTTONDOWN
            | WM_RBUTTONDOWN
            | WM_MBUTTONDOWN
            | WM_XBUTTONDOWN
            | WM_LBUTTONDBLCLK
            | WM_RBUTTONDBLCLK
            | WM_MBUTTONDBLCLK
            | WM_NCLBUTTONDOWN
            | WM_KEYDOWN
            | WM_SYSKEYDOWN
            | WM_POINTERDOWN
            | WM_POINTERCAPTURECHANGED
            | WM_CANCELMODE
            | WM_CAPTURECHANGED
            | WM_KILLFOCUS
            | WM_ACTIVATE
            | WM_ACTIVATEAPP
            | WM_ENTERMENULOOP
            | WM_ENABLE
            | WM_SHOWWINDOW
            | WM_MOVE
            | WM_SIZE
            | WM_DPICHANGED
            | WM_CLOSE
            | WM_DESTROY
    );
    if !timer && !cancel {
        return false;
    }
    HOVER.with(|state| {
        let Ok(mut slot) = state.try_borrow_mut() else {
            return;
        };
        if timer {
            KillTimer(h, TIMER);
            if let Some(hover) = slot.as_mut().filter(|s| s.owner == h && s.window.is_null()) {
                // KillTimer does not retract an already queued WM_TIMER.
                let remaining = u128::from(DELAY).saturating_sub(hover.since.elapsed().as_millis());
                if remaining == 0 {
                    display(hover);
                } else {
                    SetTimer(h, TIMER, remaining as u32, None);
                }
            }
        } else if !matches!(m, WM_MOUSELEAVE | WM_POINTERLEAVE)
            || slot.as_ref().is_some_and(|s| s.owner == h)
        {
            dismiss(&mut slot);
        }
    });
    timer
}

pub(super) unsafe fn dismiss_all() {
    HOVER.with(|state| {
        if let Ok(mut slot) = state.try_borrow_mut() {
            dismiss(&mut slot);
        }
    });
}

pub(super) unsafe fn hover(h: HWND, x: i32, y: i32) {
    if h.is_null() || !GetCapture().is_null() {
        return;
    }
    HOVER.with(|state| {
        let Ok(mut slot) = state.try_borrow_mut() else {
            return;
        };
        if slot
            .as_ref()
            .is_some_and(|s| s.owner == h && s.position == (x, y))
        {
            return;
        }
        let tracking = slot.as_ref().is_some_and(|s| s.owner == h);
        dismiss(&mut slot);
        if !tracking {
            let mut track = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: h,
                dwHoverTime: 0,
            };
            TrackMouseEvent(&mut track);
        }
        if SetTimer(h, TIMER, DELAY, None) != 0 {
            *slot = Some(Hover {
                owner: h,
                position: (x, y),
                since: Instant::now(),
                window: null_mut(),
            });
        }
    });
}
