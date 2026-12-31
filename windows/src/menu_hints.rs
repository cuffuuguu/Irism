//! Defer only the menu lettering. Tools and shortcuts still read the real modifier.
use super::*;
use std::time::Duration;

pub(super) const TIMER: usize = 0x6b52;
const HOLD_MS: u32 = 160;

#[derive(Default)]
pub(super) enum Hints {
    #[default]
    Hidden,
    Pending(Instant),
    Visible,
    Dial,
}

impl Hints {
    pub(super) fn visible(&self) -> bool {
        matches!(self, Self::Visible)
    }

    pub(super) unsafe fn begin(&mut self, h: HWND) {
        // Only a fresh keydown calls begin. A driver can omit the previous keyup.
        self.clear(h);
        if !h.is_null() && SetTimer(h, TIMER, HOLD_MS, None) != 0 {
            *self = Self::Pending(Instant::now());
        }
    }

    pub(super) unsafe fn tick(&mut self, h: HWND) {
        let Self::Pending(since) = self else { return };
        // A queued WM_TIMER may belong to the previous press.
        if since.elapsed() < Duration::from_millis(HOLD_MS as u64) {
            return;
        }
        KillTimer(h, TIMER);
        *self = Self::Hidden;
        if pressed(VK_MENU) && !pressed(VK_CONTROL) && !pressed(VK_SHIFT) {
            *self = Self::Visible;
            InvalidateRect(h, null_mut(), 0);
        }
    }

    pub(super) unsafe fn other_key(&mut self, h: HWND) {
        if !matches!(self, Self::Dial) {
            self.clear(h);
        }
    }

    pub(super) fn dial(&mut self) {
        *self = Self::Dial;
    }

    pub(super) unsafe fn clear(&mut self, h: HWND) -> bool {
        match std::mem::take(self) {
            Self::Pending(_) => { KillTimer(h, TIMER); }
            Self::Visible => { InvalidateRect(h, null_mut(), 0); }
            Self::Dial => return true,
            Self::Hidden => {}
        }
        false
    }
}
