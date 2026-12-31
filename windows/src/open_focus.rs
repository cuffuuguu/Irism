//! Refresh the editor's own focus once, after the first frame of an opened file.
use super::*;

impl App {
    pub(super) unsafe fn activate_tablet(&mut self, on: bool) {
        if let Some(ref t) = self.tablet
            && !t.active(on)
            && on
        {
            self.tablet = None;
            self.pen_reconnect.request(Instant::now(), self.input_mode);
            self.status = self
                .work
                .lang()
                .text(
                    "WinTab 重新連線失敗，暫用 Ink。F6 重試",
                    "WinTab に再接続できません。Ink を使用します。F6 で再試行",
                    "WinTab reconnect failed. Using Ink. Press F6 to retry.",
                )
                .into();
        }
    }

    pub(super) fn take_open_focus(&mut self) -> bool {
        let Some(doc) = self.pending_open_focus.take() else {
            return false;
        };
        self.work.doc().id() == doc
            && !self.home.active
            && !self.focus
            && self.work.prefs.view.scrollbars
            && self.coach.is_none()
            && self.drag == Drag::Idle
            && self.pointer.is_none()
            && !self.tablet_down
            && !self.pen_streams.pending_ink()
            && !self.work.busy()
    }
}

unsafe fn eligible(h: HWND) -> bool {
    !h.is_null()
        && GetForegroundWindow() == h
        && GetActiveWindow() == h
        && IsWindowVisible(h) != 0
        && IsIconic(h) == 0
        && IsWindowEnabled(h) != 0
        && GetCapture().is_null()
        && GetWindowLongW(h, GWL_STYLE) as u32 & WS_HSCROLL != 0
}

pub(super) unsafe fn refresh(h: HWND) {
    // SetFocus dispatches focus messages synchronously. Do not borrow
    // STATE across it, or steal focus from a child editor or another app.
    if !eligible(h) {
        return;
    }
    let focus = GetFocus();
    if focus == h {
        SetFocus(null_mut());
    } else if !focus.is_null() {
        return;
    }
    if !eligible(h) || !GetFocus().is_null() {
        return;
    }
    SetFocus(h);
    if GetFocus() != h || !eligible(h) {
        return;
    }
    STATE.with(|s| {
        let Ok(mut state) = s.try_borrow_mut() else {
            return;
        };
        let Some(a) = state.as_mut().filter(|a| a.hwnd == h) else {
            return;
        };
        if a.tablet.is_some() && a.input_mode != Mode::Ink {
            a.activate_tablet(false);
            a.activate_tablet(true);
        }
    });
}
