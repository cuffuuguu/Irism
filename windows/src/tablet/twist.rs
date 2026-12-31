//! WinTab ORIENTATION.orTwist is clockwise about the pen barrel. Never
//! substitute orAzimuth (tilt direction) or a ROTATION cursor component.
//! See Wacom's WinTab Reference (AXIS, ORIENTATION) and Basics (CSR_TYPE).
use super::*;
use std::cell::Cell;

const TU_CIRCLE: i32 = 3;
const WTI_CURSORS: u32 = 200;
const CSR_PKTDATA: u32 = 3;
const CSR_TYPE: u32 = 20;

// PK_CURSOR inserts a UINT between pkStatus and pkX. The old 16/28-byte
// layouts remain separate and are still used when this request is refused.

struct Axis {
    min: i32,
    max: i32,
    ticks: f64,
}
impl Axis {
    fn from_record([min, max, unit, resolution]: [i32; 4]) -> Option<Self> {
        // axResolution is an unsigned FIX32 (16.16) number of increments
        // per TU_CIRCLE, not necessarily tenths of a degree.
        let ticks = f64::from(resolution as u32) / 65536.;
        let span = f64::from(max) - f64::from(min);
        if unit != TU_CIRCLE || min > 0 || max <= 0 || ticks < 2. || (span - ticks).abs() > 1. {
            return None;
        }
        Some(Self { min, max, ticks })
    }
    fn degrees(&self, value: i32) -> Option<f32> {
        if !(self.min..=self.max).contains(&value) {
            return None;
        }
        // A signed axis reports negative rotations relative to zero, not
        // relative to axMin. Keep the physical zero when wrapping.
        Some((f64::from(value) * 360. / self.ticks).rem_euclid(360.) as f32 % 360.)
    }
}

pub(super) struct Decoder {
    axis: Axis,
    info: Info,
    cursor: Cell<Option<(u32, bool)>>,
}
impl Decoder {
    pub(super) unsafe fn new(info: Info, device: u32) -> Option<Self> {
        // A virtual device can combine multiple incompatible physical axes.
        // Only fall back to device 0 if it is the sole physical device.
        let physical = if device == u32::MAX {
            if device_count(info) != Some(1) {
                return None;
            }
            0
        } else {
            device
        };
        let category = WTI_DEVICES.checked_add(physical)?;
        let mut axes = [[0i32; 4]; 3];
        if info(category, DVC_ORIENTATION, null_mut()) != 48
            || info(category, DVC_ORIENTATION, axes.as_mut_ptr().cast()) != 48
        {
            return None;
        }
        Some(Self {
            axis: Axis::from_record(axes[2])?,
            info,
            cursor: Cell::new(None),
        })
    }
    pub(super) fn reset(&self) {
        self.cursor.set(None);
    }
    unsafe fn field(&self, cursor: u32, index: u32) -> Option<u32> {
        let category = WTI_CURSORS.checked_add(cursor)?;
        let mut value = 0u32;
        let info = self.info;
        if info(category, index, null_mut()) != 4
            || info(category, index, (&raw mut value).cast()) != 4
        {
            return None;
        }
        Some(value)
    }
    unsafe fn supported(&self, cursor: u32) -> bool {
        if let Some((current, supported)) = self.cursor.get()
            && current == cursor
        {
            return supported;
        }
        // A tablet may advertise rotation for all attached tools even when
        // an ordinary pen is in use. Only accept the documented Art Pen type.
        let valid = self
            .field(cursor, CSR_TYPE)
            .is_some_and(|t| t & 0x0f06 == 0x0804)
            && self
                .field(cursor, CSR_PKTDATA)
                .is_some_and(|bits| bits & PK_ORIENTATION != 0);
        self.cursor.set(Some((cursor, valid)));
        valid
    }
    pub(super) unsafe fn angle(&self,cursor:u32,twist:i32)->Option<f32>{
        if self.supported(cursor){self.axis.degrees(twist)}else{None}
    }

}
