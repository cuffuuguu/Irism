//! Source attribution and pressure measurements are scoped to a single stroke.
mod auto;
pub(super) mod status;
use super::{Lang, migration::tr};
use std::time::{Duration, Instant};
use windows_sys::Win32::UI::Input::{
    GetCurrentInputMessageSource, IMDT_PEN, IMDT_TOUCH, INPUT_MESSAGE_SOURCE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    PEN_MASK_ROTATION, PEN_MASK_TILT_X, PEN_MASK_TILT_Y,
};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{KillTimer, SetTimer},
};

/// Driver attachment can generate a burst of separate HID, display, and
/// WinTab notifications. Reopen once the driver settles, never per message.
#[derive(Default)]
pub(super) struct Reconnect {
    due: Option<Instant>,
    retry: bool,
}

/// A window-local timer is installed only while a continuous brush is down.
/// Do not reset the timer on every move: high-rate pen updates would starve it.
pub(super) const PLOT_TIMER: usize = 0x5471;
#[derive(Default)]
pub(super) struct PlotTimer(std::cell::Cell<bool>);
impl PlotTimer {
    pub(super) unsafe fn sync(&self, h: HWND, interval: Option<u32>) {
        if h.is_null() || interval.is_some() == self.0.get() {
            return;
        }
        if let Some(ms) = interval {
            self.0.set(SetTimer(h, PLOT_TIMER, ms, None) != 0);
        } else {
            self.0.set(false);
            KillTimer(h, PLOT_TIMER);
        }
    }
}
impl Reconnect {
    pub(super) fn request(&mut self, now: Instant, mode: Mode) {
        self.due = (mode != Mode::Ink).then(|| now + Duration::from_millis(550));
        self.retry = self.due.is_some();
    }
    pub(super) fn ready(&self, now: Instant) -> bool {
        self.due.is_some_and(|due| now >= due)
    }
    pub(super) fn attempted(&mut self, now: Instant, connected: bool) {
        // A USB device may enumerate before the WinTab service is ready.
        self.due = (!connected && self.retry).then(|| now + Duration::from_secs(2));
        self.retry = false;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Mode {
    #[default]
    Auto,
    WinTab,
    Ink,
}
impl Mode {
    pub fn selected(has_tablet: bool, automatic: bool) -> Self {
        if automatic {
            Self::Auto
        } else if has_tablet {
            Self::Ink
        } else {
            Self::WinTab
        }
    }
    pub fn from_config(value: Option<&str>) -> Self {
        match value.map(str::trim) {
            Some("ink") => Self::Ink,
            Some("wintab") => Self::WinTab,
            _ => Self::Auto,
        }
    }
    pub fn value(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Ink => "ink",
            Self::WinTab => "wintab",
        }
    }
    pub fn label_for(self, has_tablet: bool, l: Lang) -> &'static str {
        if l == Lang::Zh {
            return self.label(has_tablet);
        }
        match self {
            Self::Auto if has_tablet => tr(
                l,
                [
                    "自動 Ink / WinTab",
                    "自动 Ink / WinTab",
                    "自動 Ink / WinTab",
                    "Auto Ink / WinTab",
                    "자동 Ink / WinTab",
                ],
            ),
            Self::Auto => tr(
                l,
                ["自動 Ink", "自动 Ink", "自動 Ink", "Auto Ink", "자동 Ink"],
            ),
            Self::WinTab if !has_tablet => tr(
                l,
                [
                    "Ink (備援)",
                    "Ink (备用)",
                    "Ink（代替）",
                    "Ink (fallback)",
                    "Ink (대체)",
                ],
            ),
            _ => self.label(has_tablet),
        }
    }
    pub fn label(self, has_tablet: bool) -> &'static str {
        match self {
            Self::Auto if has_tablet => "自動 Ink / WinTab",
            Self::Auto => "自動 Ink",
            Self::WinTab if has_tablet => "WinTab",
            Self::WinTab => "Ink (備援)",
            Self::Ink => "Windows Ink",
        }
    }
}

// The same physical contact may be posted by both APIs. An open WinTab
// context alone is not proof that it is delivering any packets.
#[derive(Default)]
pub(super) struct Streams {
    muted_win: Option<u32>,
    last_lift: Option<(Source, u32, (f32, f32))>,
    choice: auto::Choice,
    // (last Ink dwTime, last time in the app's brush/timer clock).
    ink_time: Option<(u32, u32)>,
    // Set only during dispatch of one Ink sample. Mouse, WinTab and idle
    // timer work must continue to read the host clock.
    pub(super) packet_ms: Option<u32>,
}
impl Streams {
    /// History samples may all be dispatched in the same millisecond.
    /// Translate their original spacing into the local timer's epoch.
    pub(super) fn ink_ms(&mut self, tick: u32, now: u32, first: bool) -> u32 {
        let time = match self.ink_time {
            None => now,
            Some(_) if first => now,
            // Synthetic sources can leave all packet timestamps at zero.
            Some((0, _)) if tick == 0 => now,
            Some((last, time)) => {
                let elapsed = tick.wrapping_sub(last);
                if elapsed > i32::MAX as u32 {
                    return time;
                }
                time.wrapping_add(elapsed)
            }
        };
        self.ink_time = Some((tick, time));
        time
    }

    pub(super) fn lifted(&mut self, source: Source, time: u32, point: (f32, f32)) {
        self.choice.ended();
        self.last_lift = Some((source, time, point));
    }
    fn echo(&self, peer: Source, time: u32, point: (f32, f32)) -> bool {
        // Use message timestamps (including their 32-bit wrap), not wall time
        // between dispatches of two packets that waited in a busy UI queue.
        self.last_lift.is_some_and(|(source, tick, (x, y))| {
            source == peer && time.wrapping_sub(tick) < 40 && (point.0 - x).hypot(point.1 - y) < 12.
        })
    }
    pub(super) fn ink_down(
        &self,
        mode: Mode,
        has_context: bool,
        win_down: bool,
        time: u32,
        point: (f32, f32),
    ) -> bool {
        !win_down
            && (!has_context
                || mode == Mode::Ink
                || (mode == Mode::Auto && !self.echo(Source::WinTab, time, point)))
    }
    pub(super) fn wintab(
        &mut self,
        ink_down: bool,
        win_down: bool,
        pressure: f32,
        time: u32,
        point: (f32, f32),
    ) -> bool {
        if !pressure.is_finite() || !(0.0..=1.0).contains(&pressure) {
            return false;
        }
        if pressure == 0. {
            if self.muted_win.is_some() && !ink_down {
                self.last_lift = None;
            }
            self.muted_win = None;
            return !ink_down;
        }
        let tail = self.muted_win.is_some_and(|t| time.wrapping_sub(t) < 300);
        if !win_down && (ink_down || tail || self.echo(Source::Ink, time, point)) {
            self.muted_win = Some(time);
            return false;
        }
        // Once the WinTab side of an Ink contact has been observed, suppress
        // its tail even if Ink released first and its final point is far away.
        // A lost WinTab UP must not silence an unrelated future contact.
        self.muted_win = None;
        !ink_down
    }
    pub(super) fn wintab_left(&mut self) {
        self.muted_win = None;
        self.choice.peer_lost();
    }
}

fn promoted(extra: usize, device: i32) -> bool {
    extra & 0xffffff00 == 0xff515700 || matches!(device, IMDT_TOUCH | IMDT_PEN)
}
pub(super) unsafe fn promoted_mouse(extra: usize) -> bool {
    let mut source = INPUT_MESSAGE_SOURCE::default();
    GetCurrentInputMessageSource(&mut source);
    promoted(extra, source.deviceType)
}
// A driver-generated mouse event may be untagged. Touch must never use
// the nearby-stylus heuristic, even if a palm is on the display.
pub(super) fn mouse_origin() -> Option<Source> {
    let mut source = INPUT_MESSAGE_SOURCE::default();
    let extra = unsafe {
        GetCurrentInputMessageSource(&mut source);
        windows_sys::Win32::UI::WindowsAndMessaging::GetMessageExtraInfo() as usize
    };
    if source.deviceType == IMDT_TOUCH || extra & 0xffffff80 == 0xff515780 {
        Some(Source::None)
    } else if source.deviceType == IMDT_PEN || extra & 0xffffff80 == 0xff515700 {
        Some(Source::Ink)
    } else {
        None
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Source {
    #[default]
    None,
    Mouse,
    Ink,
    InkUnreported,
    WinTab,
}
impl Source {
    pub fn name_for(self, l: Lang) -> &'static str {
        match self {
            Self::None => tr(l, ["待下筆", "等待落笔", "待機中", "Ready", "대기 중"]),
            Self::Mouse => tr(l, ["滑鼠", "鼠标", "マウス", "Mouse", "마우스"]),
            Self::InkUnreported => tr(
                l,
                [
                    "Ink 無壓感",
                    "Ink 无压感",
                    "Ink 筆圧なし",
                    "Ink (no pressure)",
                    "Ink 필압 없음",
                ],
            ),
            _ => self.name(),
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "待下筆",
            Self::Mouse => "滑鼠",
            Self::Ink => "Ink",
            Self::InkUnreported => "Ink 無壓感",
            Self::WinTab => "WinTab",
        }
    }
    pub fn pressure_capable(self) -> bool {
        matches!(self, Self::Ink | Self::WinTab)
    }
}
#[derive(Default)]
pub struct Meter {
    pub source: Source,
    pub count: u32,
    pub low: f32,
    pub high: f32,
    pub now: f32,
}
impl Meter {
    pub fn begin(&mut self, source: Source, p: f32) {
        *self = Self {
            source,
            low: 1.,
            ..Self::default()
        };
        self.sample(p)
    }
    pub fn sample(&mut self, p: f32) {
        if !self.source.pressure_capable() {
            return;
        }
        self.now = p.clamp(0., 1.);
        if self.now == 0. {
            return;
        }
        self.low = self.low.min(self.now);
        self.high = self.high.max(self.now);
        self.count = self.count.saturating_add(1);
    }
    /// Missing pressure mid-stroke must not become a full-pressure dab. A
    /// reported zero is different from an absent field.
    pub(super) fn ink_motion(&mut self, reported: bool, raw: u32) -> f32 {
        let (source, pressure) = ink_sample(reported, raw);
        if self.source == Source::Ink && !reported {
            return self.now;
        }
        if self.source == Source::InkUnreported && source == Source::Ink {
            self.source = source;
        }
        pressure
    }

    pub fn label_for(&self, drawing: bool, l: Lang) -> String {
        let name = self.source.name_for(l);
        if self.source == Source::None || self.source == Source::InkUnreported {
            return name.into();
        }
        if !self.source.pressure_capable() {
            return format!(
                "{name} · {}",
                tr(
                    l,
                    [
                        "固定粗細",
                        "固定粗细",
                        "太さ固定",
                        "Fixed width",
                        "두께 고정"
                    ]
                )
            );
        }
        if self.count == 0 {
            return format!(
                "{name} · {}",
                tr(
                    l,
                    [
                        "無有效壓力",
                        "无有效压力",
                        "筆圧なし",
                        "No pressure",
                        "필압 없음"
                    ]
                )
            );
        }
        if drawing {
            format!(
                "{name}   {} {:.0}%",
                tr(l, ["筆壓", "笔压", "筆圧", "Pressure", "필압"]),
                self.now * 100.
            )
        } else {
            format!(
                "{name}   {} {:.0}–{:.0}%",
                tr(l, ["上筆", "上笔", "直前の筆圧", "Last", "직전 필압"]),
                self.low * 100.,
                self.high * 100.
            )
        }
    }
}
pub fn ink_sample(reported: bool, raw: u32) -> (Source, f32) {
    if reported {
        (Source::Ink, (raw.min(1024) as f32) / 1024.)
    } else {
        (Source::InkUnreported, 1.)
    }
}
/// POINTER_PEN_INFO.rotation is clockwise barrel rotation in whole degrees.
/// A zero in an unsupported field is not a measurement at zero degrees.
pub(super) fn ink_twist(mask: u32, rotation: u32) -> Option<f32> {
    (mask & PEN_MASK_ROTATION != 0 && rotation < 360).then_some(rotation as f32)
}
pub(super) fn ink_tilt(mask: u32, x: i32, y: i32) -> (f32, f32) {
    let axis = |bit: u32, value: i32| {
        if mask & bit == 0 {
            0.
        } else {
            value.clamp(-90, 90) as f32
        }
    };
    (axis(PEN_MASK_TILT_X, x), axis(PEN_MASK_TILT_Y, y))
}
