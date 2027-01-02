//! Platform-neutral stylus packets and a single-contact input stream.
//! The host supplies canvas coordinates. An absent axis is distinct from zero.
use crate::Sample;
use serde::{Deserialize, Serialize};

mod recording;

pub use recording::{MAX_BYTES, MAX_EVENTS, MAX_MS, PenRecording};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum PenSource {
    Ink = 0,
    WinTab = 1,
    ApplePencil = 2,
    AppKit = 3,
    #[default]
    Mouse = 4,
    AndroidStylus = 5,
    #[cfg(target_os = "linux")]
    LinuxStylus = 6,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum PenPhase {
    #[default]
    Hover = 0,
    Down = 1,
    Move = 2,
    Up = 3,
    Cancel = 4,
    Leave = 5,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PenEvent {
    pub source: PenSource,
    pub phase: PenPhase,
    /// An ephemeral device slot, scoped to this input session.
    pub slot: u8,
    /// Elapsed milliseconds, wrapping at u32::MAX.
    pub ms: u32,
    pub x: f32,
    pub y: f32,
    pub eraser: bool,
    pub buttons: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pressure: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tilt_x: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tilt_y: Option<f32>,
    /// Clockwise degrees. Tilt is never used in place of barrel rotation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roll: Option<f32>,
}

fn coordinate(x: f32) -> bool {
    x.abs() <= 1_000_000.
}

/// An invalid axis is not a light touch. Use a wide difference for signed
/// tablet minima and endpoints that would overflow a signed subtraction.
pub fn normalize_pressure(raw: i64, min: i64, max: i64) -> Option<f32> {
    if min >= max || !(min..=max).contains(&raw) {
        return None;
    }
    Some((raw.abs_diff(min) as f64 / max.abs_diff(min) as f64) as f32)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PenTransform {
    /// Canvas origin in the same space as the incoming device coordinates.
    pub origin: [f32; 2],
    /// Device pixels per canvas pixel, including local DPI and zoom.
    pub scale: [f32; 2],
}
impl Default for PenTransform {
    fn default() -> Self {
        Self {
            origin: [0.; 2],
            scale: [1.; 2],
        }
    }
}
impl PenTransform {
    pub fn map(self, x: f32, y: f32) -> Option<[f32; 2]> {
        if self.scale.iter().any(|&v| !v.is_finite() || v <= 0.) {
            return None;
        }
        let pt = [
            (x - self.origin[0]) / self.scale[0],
            (y - self.origin[1]) / self.scale[1],
        ];
        pt.into_iter().all(coordinate).then_some(pt)
    }
}

impl PenEvent {
    pub fn valid(&self) -> bool {
        coordinate(self.x)
            && coordinate(self.y)
            && self.pressure.is_none_or(|p| (0.0..=1.).contains(&p))
            && self.tilt_x.is_none_or(|v| (-90.0..=90.).contains(&v))
            && self.tilt_y.is_none_or(|v| (-90.0..=90.).contains(&v))
            && self.roll.is_none_or(|v| (0.0..360.).contains(&v))
    }

    pub fn sample(self) -> Sample {
        self.sample_with(if matches!(self.phase, PenPhase::Down | PenPhase::Move) {
            1.
        } else {
            0.
        })
    }

    /// Use only after validity checking. Do not synthesize a missing tilt
    /// component from the opposite axis, or substitute a value for zero force.
    pub fn sample_with(self, fallback: f32) -> Sample {
        let fallback = if fallback.is_finite() {
            fallback.clamp(0., 1.)
        } else {
            0.
        };
        Sample::new(self.x, self.y, self.pressure.unwrap_or(fallback))
            .pen(
                self.tilt_x.unwrap_or(0.),
                self.tilt_y.unwrap_or(0.),
                self.ms,
            )
            .with_twist(self.roll)
    }
}

#[derive(Debug, Default, Clone)]
pub struct PenStream {
    last: Option<PenEvent>,
}

impl PenStream {
    pub fn active(&self) -> Option<PenEvent> {
        self.last
            .filter(|e| matches!(e.phase, PenPhase::Down | PenPhase::Move))
    }

    /// Exact retransmissions and stale packets have no effect. Two reports
    /// with equal times but different pressure, coordinates or axes are valid.
    pub fn push(&mut self, mut event: PenEvent) -> Option<PenEvent> {
        use PenPhase::*;
        if !event.valid() || self.last == Some(event) {
            return None;
        }
        if let Some(current) = self.active() {
            if current.source != event.source || current.slot != event.slot {
                return None;
            }
            if matches!(event.phase, Down | Hover) {
                return None;
            }
            if event.ms.wrapping_sub(current.ms) > i32::MAX as u32 {
                if event.phase == Move {
                    return None;
                }
                // A late terminal packet still ends the contact, but cannot
                // draw a tail back to an old point.
                event = PenEvent {
                    phase: event.phase,
                    ..current
                };
            }
            event.eraser = current.eraser;
            if matches!(event.phase, Cancel | Leave) {
                event = Self::cancelled(current, event.ms);
            }
            if self.last == Some(event) {
                return None;
            }
        } else if !matches!(event.phase, Down | Hover | Leave) {
            return None;
        }
        self.last = Some(event);
        Some(event)
    }

    fn cancelled(last: PenEvent, ms: u32) -> PenEvent {
        PenEvent {
            ms,
            phase: PenPhase::Cancel,
            buttons: 0,
            pressure: None,
            tilt_x: None,
            tilt_y: None,
            roll: None,
            ..last
        }
    }
    /// Explicit capture loss or a suspended window.
    pub fn cancel(&mut self) -> Option<PenEvent> {
        let current = self.active()?;
        let event = Self::cancelled(current, current.ms);
        self.last = Some(event);
        Some(event)
    }
    pub fn disconnect(&mut self, source: PenSource, slot: u8) -> Option<PenEvent> {
        let current = self.active()?;
        if current.source == source && current.slot == slot {
            self.cancel()
        } else {
            None
        }
    }
}
