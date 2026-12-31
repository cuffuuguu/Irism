//! Choose the owner *before* the first dab. A pressure-capable Ink tap
//! never waits for WinTab even if both drivers are installed.
use super::{Mode, Source, Streams, ink_sample, ink_tilt, ink_twist};
use crate::{App, Drag, Tool};
use std::time::{Duration, Instant};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    Graphics::Gdi::InvalidateRect,
    UI::{
        Controls::POINTER_DEVICE_INFO,
        Input::{
            KeyboardAndMouse::IsWindowEnabled,
            Pointer::{
                GetPointerDevices, POINTER_FLAG_CANCELED, POINTER_FLAG_INCONTACT, POINTER_PEN_INFO,
            },
        },
        WindowsAndMessaging::*,
    },
};

const CHOOSE_TIMER: usize = 0x5472;
const WAIT_MS: u32 = 16;
type Position = (f32, f32);

#[derive(Clone, Copy, PartialEq)]
struct Packet {
    id: u32,
    device: usize,
    tick: u32,
    frame: u32,
    counter: u64,
    at: Position,
    raw: Option<u32>,
    tilt: Position,
    twist: Option<f32>,
    flags: u32,
    mask: u32,
}
impl Packet {
    fn new(p: &POINTER_PEN_INFO, at: Position) -> Self {
        let i = p.pointerInfo;
        Self {
            id: i.pointerId,
            device: i.sourceDevice as usize,
            tick: i.dwTime,
            frame: i.frameId,
            counter: i.PerformanceCount,
            at,
            raw: (p.penMask & PEN_MASK_PRESSURE != 0).then_some(p.pressure),
            tilt: ink_tilt(p.penMask, p.tiltX, p.tiltY),
            twist: ink_twist(p.penMask, p.rotation),
            flags: p.penFlags,
            mask: p.penMask,
        }
    }
    fn same_tip(&self, tick: u32, at: Position) -> bool {
        // Coalesced batches may put the driver's message timestamp just before Ink's.
        (tick.wrapping_sub(self.tick) as i32).unsigned_abs() <= WAIT_MS
            && (at.0 - self.at.0).hypot(at.1 - self.at.1) < 12.
    }
    fn replay(&self, next: Self) -> bool {
        if self.device != 0 && next.device != 0 && next.device != self.device {
            return true;
        }
        // Sub-millisecond real samples and axis-only updates must survive.
        if self.counter != 0 && next.counter != 0 {
            if next.counter < self.counter {
                return true;
            }
        } else if self.tick != 0 && next.tick != 0
            && next.tick.wrapping_sub(self.tick) > i32::MAX as u32
        {
            // The first points of a coalesced history may already have
            // arrived. Never draw back over them when QPC is missing.
            return true;
        } else if self.tick == next.tick && self.frame != 0 && next.frame != 0
            && next.frame.wrapping_sub(self.frame) > i32::MAX as u32
        {
            return true;
        }
        (self.counter != 0 || self.frame != 0) && *self == next
    }
}
#[derive(Default)]
pub(super) struct Choice {
    pending: Option<(Packet, Instant)>,
    last: Option<Packet>,
    gaps: u8,
    // Corroborated pressure loss. A constant but nonzero signal is valid.
    witness: Option<(usize, u32)>,
}
impl Choice {
    pub(super) fn ended(&mut self) {
        self.last = None;
        self.gaps = 0;
    }
    pub(super) fn peer_lost(&mut self) {
        self.witness = None;
    }
    fn should_wait(&self, mode: Mode, connected: bool, p: Packet) -> bool {
        if mode != Mode::Auto
            || !connected
            || p.flags & (PEN_FLAG_BARREL | PEN_FLAG_ERASER | PEN_FLAG_INVERTED) != 0
        {
            return false;
        }
        match p.raw {
            None => true,
            // Zero on DOWN is normal. Wait only after a corroborated dropout.
            Some(0) => self.witness.is_some_and(|(device, tick)| {
                device == p.device && p.tick.wrapping_sub(tick) < 2000
            }),
            Some(_) => false,
        }
    }
    fn observe(&mut self, p: Packet) {
        if matches!(p.raw, Some(1..=1024)) {
            self.gaps = 0;
            self.witness = None;
        } else {
            self.gaps = self.gaps.saturating_add(1);
        }
        self.last = Some(p);
    }
    fn corroborate(&mut self, tick: u32, at: Position) {
        if self.gaps >= 3
            && let Some(last) = self.last
            && last.same_tip(tick, at)
        {
            self.witness = Some((last.device, tick));
        }
    }
    fn active_device(&self) -> Option<usize> {
        self.pending
            .map(|(p, _)| p)
            .or(self.last)
            .map(|p| p.device)
            .filter(|&device| device != 0)
    }
    // WM_POINTERDEVICECHANGE does not guarantee that lParam identifies
    // the device. A failed enumeration is not proof of a disconnect.
    unsafe fn removed(&self) -> bool {
        let Some(device) = self.active_device() else {
            return false;
        };
        let mut n = 0;
        if GetPointerDevices(&mut n, std::ptr::null_mut()) == 0 || n > 128 {
            return false;
        }
        if n == 0 {
            return true;
        }
        let mut devices = vec![POINTER_DEVICE_INFO::default(); n as usize];
        GetPointerDevices(&mut n, devices.as_mut_ptr()) != 0
            && n as usize == devices.len()
            && devices.iter().all(|p| p.device as usize != device)
    }
}
impl Streams {
    pub(crate) fn pending_ink(&self) -> bool {
        self.choice.pending.is_some()
    }
    pub(crate) fn accept_ink(&mut self, info: &POINTER_PEN_INFO, at: Position) -> bool {
        let mut p = Packet::new(info, at);
        if p.device == 0 && let Some(last) = self.choice.last.filter(|v| v.id == p.id) {
            p.device = last.device;
        }
        if self
            .choice
            .last
            .is_some_and(|last| last.id == p.id && last.replay(p))
        {
            return false;
        }
        self.choice.observe(p);
        true
    }
    unsafe fn take_pending(&mut self, h: HWND) -> Option<Packet> {
        let (p, _) = self.choice.pending.take()?;
        if !h.is_null() {
            KillTimer(h, CHOOSE_TIMER);
        }
        Some(p)
    }
}
impl App {
    unsafe fn commit_ink_down(&mut self, h: HWND, p: Packet, inverted: bool) {
        if self.drag != Drag::Idle || self.tablet_down || self.pointer.is_some() {
            return;
        }
        self.pen_streams.choice.ended();
        self.pen_streams.choice.observe(p);
        let (source, pressure) = ink_sample(p.raw.is_some(), p.raw.unwrap_or_default());
        self.tilt = p.tilt;
        self.twist = p.twist;
        self.packet.ink_mask = p.mask;
        self.pen_keys.ink_barrel = p.flags & PEN_FLAG_BARREL != 0;
        let now = self.clock.elapsed().as_millis() as u32;
        self.pen_streams.packet_ms = Some(self.pen_streams.ink_ms(p.tick, now, true));
        self.down(h, p.at.0, p.at.1, pressure, inverted, source);
        self.pen_streams.packet_ms = None;
        if self.drag != Drag::Idle {
            self.pointer = Some(p.id);
        } else {
            self.pen_streams.lifted(Source::Ink, p.tick, p.at);
        }
    }
    pub(crate) unsafe fn pen_start_ink(
        &mut self,
        h: HWND,
        pi: &POINTER_PEN_INFO,
        at: Position,
        inverted: bool,
    ) {
        let p = Packet::new(pi, at);
        if self
            .pen_streams
            .choice
            .should_wait(self.input_mode, self.tablet.is_some(), p)
            && !inverted
            && !h.is_null()
            && self.coach.is_none()
            && self.liquify.is_none()
            && self.transform_ui.is_none()
            && Tool::BRUSHES.contains(&self.work.tool)
            && self.in_view(at.0 as i32, at.1 as i32)
            && SetTimer(h, CHOOSE_TIMER, WAIT_MS, None) != 0
        {
            self.pen_streams.choice.pending = Some((p, Instant::now()));
        } else {
            self.commit_ink_down(h, p, inverted);
        }
    }
    pub(crate) unsafe fn pen_next_ink(
        &mut self,
        h: HWND,
        id: u32,
        m: u32,
        pi: Option<&POINTER_PEN_INFO>,
    ) -> bool {
        // Late UP and cancellation reports can reuse the current pointer
        // ID. Reject a different tablet before it can end or start a stroke.
        if (self.pointer == Some(id) || self.pen_streams.pending_ink())
            && let Some(device) = self.pen_streams.choice.active_device()
            && let Some(info) = pi.map(|v| v.pointerInfo)
            && !info.sourceDevice.is_null() && info.sourceDevice as usize != device
        {
            return true;
        }
        let Some((p, _)) = self.pen_streams.choice.pending else {
            return m == WM_POINTERDOWN && self.pointer.is_some();
        };
        if p.id != id || m == WM_POINTERDOWN {
            return true;
        }
        if pi.is_none() && m != WM_POINTERUP {
            return true;
        }
        self.pen_streams.take_pending(h);
        if pi.is_some_and(|p| p.pointerInfo.pointerFlags & POINTER_FLAG_CANCELED != 0) {
            self.pen_streams.lifted(Source::Ink, p.tick, p.at);
            return true;
        }
        // UP without a move is still a real tap. Recover the initial pressure if
        // a driver publishes it on its first in-contact UPDATE instead of DOWN.
        let mut start = p;
        if let Some(pi) = pi
            && pi.penMask & PEN_MASK_PRESSURE != 0
            && (1..=1024).contains(&pi.pressure)
            && pi.pointerInfo.pointerFlags & POINTER_FLAG_INCONTACT != 0
        {
            start.raw = Some(pi.pressure);
            start.mask |= PEN_MASK_PRESSURE;
        }
        self.commit_ink_down(h, start, false);
        false
    }
    pub(crate) unsafe fn pen_win_gate(
        &mut self,
        h: HWND,
        at: Position,
        pressure: f32,
        eraser: bool,
        overflow: bool,
        tick: u32,
    ) -> bool {
        let valid = pressure > 0.
            && pressure <= 1.
            && !overflow
            && !eraser
            && self.pen_keys.buttons & 0xfe == 0;
        if let Some((p, _)) = self.pen_streams.choice.pending {
            if !(pressure > 0. && pressure <= 1.) {
                if pressure == 0. {
                    self.pen_streams.wintab(true, false, pressure, tick, at);
                }
                return false;
            }
            self.pen_streams.take_pending(h);
            if self.input_mode == Mode::Auto
                && valid
                && p.same_tip(tick, at)
                && self.drag == Drag::Idle
                && self.pointer.is_none()
                && !self.tablet_down
                && self.may_start_tablet(at.0, at.1)
                && self.in_view(at.0 as i32, at.1 as i32)
                && self.pen_streams.wintab(false, false, pressure, tick, at)
            {
                self.pen_streams.choice.ended();
                return true;
            }
            self.commit_ink_down(h, p, false);
        }
        if self.pointer.is_some() && self.input_mode == Mode::Auto && valid {
            self.pen_streams.choice.corroborate(tick, at);
        }
        self.pen_streams
            .wintab(self.pointer.is_some(), self.tablet_down, pressure, tick, at)
    }
    pub(crate) unsafe fn pen_before_message(
        &mut self,
        h: HWND,
        m: u32,
        w: WPARAM,
        _l: LPARAM,
    ) -> bool {
        if m == WM_POINTERDEVICECHANGE && w as u32 & PDC_REMOVAL != 0
            || m == WM_DEVICECHANGE && w as u32 == DBT_DEVICEREMOVECOMPLETE
        {
            self.pen_keys.device_departure(Instant::now());
        } else if m == WM_TIMER && w == 1 {
            self.expire_orphaned_button(h, Instant::now());
        }
        let removed = m == WM_POINTERDEVICECHANGE
            && w as u32 & PDC_REMOVAL != 0
            && (self.pointer.is_some() || self.pen_streams.pending_ink())
            && self.pen_streams.choice.removed();
        if removed && self.pointer.is_some() {
            if let Some(last) = self.pen_streams.choice.last {
                self.pen_streams
                    .lifted(Source::Ink, GetMessageTime() as u32, last.at);
            }
            self.hide_tip(h);
            self.finish_lost_pen();
            if !h.is_null() {
                InvalidateRect(h, std::ptr::null(), 0);
            }
        }
        let timer = m == WM_TIMER && w == CHOOSE_TIMER;
        let Some((p, started)) = self.pen_streams.choice.pending else {
            if timer && !h.is_null() {
                KillTimer(h, CHOOSE_TIMER);
            }
            return timer;
        };
        if removed
            || matches!(m, WM_CANCELMODE | WM_KILLFOCUS | WM_CLOSE | WM_DESTROY)
            || m == WM_ACTIVATE && w & 65535 == 0
            || m == WM_POINTERCAPTURECHANGED && w as u32 & 65535 == p.id
        {
            self.pen_streams.take_pending(h);
            self.pen_streams
                .lifted(Source::Ink, GetMessageTime() as u32, p.at);
            return false;
        }
        if timer {
            if started.elapsed() >= Duration::from_millis(WAIT_MS as u64) {
                self.pen_streams.take_pending(h);
                if !h.is_null()
                    && GetForegroundWindow() == h
                    && IsWindowEnabled(h) != 0
                    && !self.home.active
                {
                    self.commit_ink_down(h, p, false);
                    InvalidateRect(h, std::ptr::null(), 0);
                }
            }
            return true;
        }
        matches!(m, WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSEMOVE)
    }
}
