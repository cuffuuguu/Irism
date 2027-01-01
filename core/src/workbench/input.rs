//! Canvas input decisions shared by native hosts. The host reads device
//! messages, owns focus and clocks, and applies the resulting view changes.
//! A mere pen hover does not turn a vertical wheel into a two-axis gesture.
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Variant names and order are part of the existing Windows profile format.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Binding {
    #[default]
    Native,
    Pick,
    Pan,
    Erase,
    Undo,
    Redo,
    Ignore,
    Quick,
    Zoom,
    Rotate,
}
impl Binding {
    pub fn once_per_press(self) -> bool {
        matches!(self, Self::Undo | Self::Redo | Self::Quick)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Modifier {
    #[default]
    Plain,
    Ctrl,
    Shift,
    CtrlShift,
    Alt,
}
impl Modifier {
    /// Do not consume OS shortcuts, AltGr or Alt+Shift language switching.
    pub fn safe(ctrl: bool, shift: bool, alt: bool, system: bool) -> Option<Self> {
        if system {
            return None;
        }
        match (ctrl, shift, alt) {
            (false, false, false) => Some(Self::Plain),
            (true, false, false) => Some(Self::Ctrl),
            (false, true, false) => Some(Self::Shift),
            (true, true, false) => Some(Self::CtrlShift),
            (false, false, true) => Some(Self::Alt),
            _ => None,
        }
    }
    /// Preserve the original 8 slots and the special Ctrl+right slot.
    pub fn chord_code(self, slot: u16) -> u16 {
        if slot == 0 && self == Self::Ctrl {
            1
        } else {
            slot | (self as u16) << 8
        }
    }
}

/// In the side-button mask bit 0 is tip contact. Reject ambiguous chords.
pub fn single_side_button(buttons: u32) -> Option<u8> {
    let sides = buttons & !1;
    (sides.is_power_of_two() && sides <= 0x80).then(|| sides.trailing_zeros() as u8 + 1)
}

/// A device can synthesize Ctrl for its second button. Learned overrides,
/// including an explicit Ignore, take priority.
pub fn side_button(binding: Binding, ctrl_alias: bool, second: Binding) -> Binding {
    if ctrl_alias && binding == Binding::Native {
        second
    } else {
        binding
    }
}

/// Which (if any) pen origin may affect a mapped pointer button. Hosts can
/// avoid reading or advancing a hover tracker for explicitly assigned keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerProbe {
    None,
    Nearby,
    Anchor,
}
pub fn pointer_probe(
    binding: Binding,
    right: bool,
    modifier: Modifier,
    driver_buttons: bool,
) -> PointerProbe {
    if !right || binding != Binding::Native {
        return PointerProbe::None;
    }
    match modifier {
        Modifier::Plain => PointerProbe::Nearby,
        Modifier::Ctrl if !driver_buttons => PointerProbe::Anchor,
        _ => PointerProbe::None,
    }
}

/// `pen` carries an associated pen's configured binding. Explicit Native
/// on that pen is distinct from a physical right click without a pen.
pub fn pointer_button(
    binding: Binding,
    right: bool,
    modifier: Modifier,
    driver_buttons: bool,
    pen: Option<Binding>,
) -> Binding {
    match pointer_probe(binding, right, modifier, driver_buttons) {
        PointerProbe::None => binding,
        PointerProbe::Nearby if driver_buttons && pen.is_some() => Binding::Native,
        PointerProbe::Nearby => pen.unwrap_or(Binding::Pick),
        PointerProbe::Anchor => pen.unwrap_or(Binding::Native),
    }
}

pub const ROTATE_WHEEL: u8 = 5;
pub const SPEEDS: [u16; 8] = [50, 75, 100, 125, 150, 200, 300, 400];
pub const HOVER_GRACE: Duration = Duration::from_millis(120);

/// Both axes use the original square tolerance, not a Euclidean radius.
pub fn same_anchor(a: [i32; 2], b: [i32; 2]) -> bool {
    a[0].abs_diff(b[0]) <= 8 && a[1].abs_diff(b[1]) <= 8
}
pub fn companion_active(age: Duration, a: [i32; 2], b: [i32; 2]) -> bool {
    age < HOVER_GRACE && same_anchor(a, b)
}
pub fn hover_matches(age: Duration, pen: [f32; 2], cursor: [i32; 2], ctrl: bool) -> bool {
    age < HOVER_GRACE
        && (pen[0] - cursor[0] as f32).hypot(pen[1] - cursor[1] as f32)
            <= if ctrl { 128. } else { 10. }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WheelAction {
    Zoom,
    PanX,
    PanY,
    Rotate,
    Ignore,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WheelProbe {
    Direct,
    ForcedPan,
    Driver,
    Companion,
    Hover,
}

/// One normalized axis. For a two-axis packet resolve X first and set
/// `companion` on Y. A host receiving split packets can instead supply a
/// recent matching horizontal pulse. `pen` is the second-button binding
/// at the matching anchor, never a tablet model or a guessed device ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WheelEvent {
    pub horizontal: bool,
    pub modifier: Modifier,
    /// 0 default, 1 vertical pan, 2 horizontal pan, 3 ignore,
    /// 4 horizontal wheel zoom, 5 rotate.
    pub option: u8,
    pub pan_wheels: bool,
    pub driver_buttons: bool,
    pub vertical_zoom: bool,
    pub companion: bool,
    pub pen: Option<Binding>,
}
impl Default for WheelEvent {
    fn default() -> Self {
        Self {
            horizontal: false,
            modifier: Modifier::Plain,
            option: 0,
            pan_wheels: false,
            driver_buttons: false,
            vertical_zoom: true,
            companion: false,
            pen: None,
        }
    }
}
impl WheelEvent {
    /// A direct binding bypasses the pen tracker. The global "pan both wheels"
    /// override only supersedes plain and Ctrl vertical events.
    pub fn probe(self) -> WheelProbe {
        if self.horizontal || !matches!(self.modifier, Modifier::Plain | Modifier::Ctrl) {
            WheelProbe::Direct
        } else if self.pan_wheels {
            WheelProbe::ForcedPan
        } else if self.option != 0 {
            WheelProbe::Direct
        } else if self.driver_buttons {
            WheelProbe::Driver
        } else if self.vertical_zoom {
            WheelProbe::Companion
        } else {
            WheelProbe::Hover
        }
    }
    pub fn decide(self) -> WheelAction {
        use WheelProbe::*;
        let binding = match self.probe() {
            Direct => return direct_wheel(self.option, self.horizontal),
            ForcedPan => Binding::Pan,
            Driver => Binding::Native,
            Companion if !self.companion => Binding::Native,
            Companion => self.pen.unwrap_or(Binding::Pan),
            Hover => self.pen.unwrap_or(Binding::Native),
        };
        match binding {
            Binding::Pan => WheelAction::PanY,
            Binding::Ignore => WheelAction::Ignore,
            _ => WheelAction::Zoom,
        }
    }
}

/// Unassociated scroll messages and explicitly bound wheels. A returned
/// zoom may be delegated to the host's ordinary cursor-centred zoom path.
pub fn direct_wheel(option: u8, horizontal: bool) -> WheelAction {
    match (option, horizontal) {
        (ROTATE_WHEEL, _) => WheelAction::Rotate,
        (3, _) => WheelAction::Ignore,
        (1, _) => WheelAction::PanY,
        (2, false) => WheelAction::PanX,
        (4, true) => WheelAction::Zoom,
        (_, true) => WheelAction::PanX,
        _ => WheelAction::Zoom,
    }
}

/// Preserve subpixel driver line pulses. Separate signed remainders are
/// kept for each axis by the host and reset on focus loss.
pub fn fractional_pan(delta: i32, remainder: i32) -> (i32, i32) {
    let units = delta.saturating_mul(2).saturating_add(remainder);
    (units / 5, units % 5)
}
pub fn rounded_pan(delta: i32) -> i32 {
    (delta as f32 * 0.4).round() as i32
}

/// Per-axis hysteresis for a pan that the host has already identified.
/// A direction change must travel two logical pixels. Once moving, pass
/// through every same-direction sample, including single driver pulses.
#[derive(Default)]
pub struct PanAxis {
    pending: i32,
    direction: i32,
    last: Option<std::time::Instant>,
    remainder: i32,
}
impl PanAxis {
    fn take(&mut self, step: i32, threshold: i32, now: std::time::Instant) -> i32 {
        if step == 0 {
            return 0;
        }
        if self.last.is_some_and(|last| now.saturating_duration_since(last) >= Duration::from_millis(90)) {
            self.direction = 0;
        }
        self.last = Some(now);
        self.pending = self.pending.saturating_add(step);
        if self.pending.signum() != self.direction && self.pending.unsigned_abs() < threshold as u32 {
            return 0;
        }
        if self.pending != 0 {
            self.direction = self.pending.signum();
        }
        std::mem::take(&mut self.pending)
    }

    /// Absolute hand drags have a defined beginning and end. Keep small
    /// deltas even when the artist pauses between two slow movements.
    pub fn drag(&mut self, pixels: i32, now: std::time::Instant) -> i32 {
        self.take(pixels, 2, now)
    }

    /// Wheel packets have no end event. A new burst cannot inherit an
    /// unconfirmed displacement or a fractional pixel from an old burst.
    pub fn wheel(&mut self, units: i32, now: std::time::Instant) -> i32 {
        if self.last.is_some_and(|last| now.saturating_duration_since(last) >= HOVER_GRACE) {
            *self = Self::default();
        }
        // Five units at the existing 2/5 gain make two logical pixels.
        let committed = self.take(units, 5, now);
        let (pixels, carry) = fractional_pan(committed, self.remainder);
        self.remainder = carry;
        pixels
    }
}
pub fn speed(percent: u16) -> u16 {
    if SPEEDS.contains(&percent) {
        percent
    } else {
        100
    }
}
pub fn rotation(degrees: f32, percent: u16, reverse: bool) -> f32 {
    let step = degrees * (speed(percent) as f32 / 100.);
    if reverse { -step } else { step }
}
pub fn wheel_zoom(delta: i32, percent: u16, reverse: bool) -> f32 {
    let sign = if reverse { -1. } else { 1. };
    let steps = (delta as f32 / 120.) * (speed(percent) as f32 / 100.) * sign;
    1.15_f32.powf(steps.clamp(-100., 100.))
}
pub fn dial_step(
    command: &str,
    zoom: u16,
    reverse_zoom: bool,
    turn: u16,
    reverse_turn: bool,
) -> Option<(f32, f32)> {
    match command {
        "view.left" => Some((1., rotation(-15., turn, reverse_turn))),
        "view.right" => Some((1., rotation(15., turn, reverse_turn))),
        "view.in" | "view.out" => {
            let inward = (command == "view.in") ^ reverse_zoom;
            let step = speed(zoom) as f32 / 100.;
            Some((1.25_f32.powf(if inward { step } else { -step }), 0.))
        }
        _ => None,
    }
}
