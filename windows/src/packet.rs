//! Translate native events to the platform-independent contact model. No
//! recording is attached to this path. Only the scratch pad may keep traces.
use super::*;
use irism_core::pen_input::{PenEvent, PenPhase, PenSource, PenStream};

#[derive(Default)]
pub(super) struct Input {
    stream: PenStream,
    pub(super) ink_mask: u32,
    pub(super) line: input::StrokeChain,
}

impl Input {
    pub(super) fn end(&mut self, cancel: bool) {
        if cancel {
            self.stream.cancel();
        } else if let Some(active) = self.stream.active() {
            self.stream.push(PenEvent {
                phase: PenPhase::Up,
                buttons: 0,
                pressure: None,
                ..active
            });
        }
    }
}

impl App {
    pub(super) fn event_at(
        &self,
        source: Source,
        phase: PenPhase,
        eraser: bool,
        x: f32,
        y: f32,
        pressure: f32,
    ) -> PenEvent {
        let source_kind = match source {
            Source::Ink | Source::InkUnreported => PenSource::Ink,
            Source::WinTab => PenSource::WinTab,
            Source::Mouse | Source::None => PenSource::Mouse,
        };
        let buttons = match source_kind {
            PenSource::Ink => self.pen_keys.ink_barrel as u16 * 2,
            PenSource::WinTab => self.pen_keys.buttons as u16,
            _ => 0,
        };
        let tilt = |bit, value: f32| match source_kind {
            PenSource::Ink if self.packet.ink_mask & bit != 0 => Some(value),
            PenSource::WinTab if self.tablet.as_ref().is_some_and(|t| t.tilt_range.is_some()) => {
                Some(value)
            }
            _ if value != 0. => Some(value),
            _ => None,
        };
        let reported = match source {
            Source::Ink => self.packet.ink_mask & PEN_MASK_PRESSURE != 0,
            Source::WinTab => true,
            _ => false,
        };
        PenEvent {
            source: source_kind,
            phase,
            slot: 0,
            x,
            y,
            buttons,
            eraser,
            ms: self
                .pen_streams
                .packet_ms
                .unwrap_or_else(|| self.clock.elapsed().as_millis() as u32),
            pressure: reported.then_some(pressure),
            tilt_x: tilt(PEN_MASK_TILT_X, self.tilt.0),
            tilt_y: tilt(PEN_MASK_TILT_Y, self.tilt.1),
            roll: self.twist,
        }
    }
    pub(super) fn local_sample(&self, x: f32, y: f32, p: f32) -> Sample {
        let event = self.event_at(self.meter.source, PenPhase::Move, false, x, y, p);
        let mut point = event.sample_with(p);
        point.pressure = self.spaces.calibration.pressure(point.pressure);
        point
    }
    pub(super) fn down_packet(
        &self,
        source: Source,
        eraser: bool,
        x: f32,
        y: f32,
        p: f32,
    ) -> PenEvent {
        let [x, y] = self.projection().unproject(x, y);
        self.event_at(source, PenPhase::Down, eraser, x, y, p)
    }
    pub(super) fn start_contact(&mut self, event: PenEvent) {
        self.packet.stream = PenStream::default();
        self.packet.stream.push(event);
    }
    pub(super) fn move_contact(&mut self, x: f32, y: f32, p: f32) -> Option<Sample> {
        let Some(start) = self.packet.stream.active() else {
            // Programmatic tools can begin directly on Studio.
            return Some(self.point(x, y, p));
        };
        let [x, y] = self.projection().unproject(x, y);
        let event = self.event_at(self.meter.source, PenPhase::Move, start.eraser, x, y, p);
        let event = self.packet.stream.push(event)?;
        let mut point = event.sample_with(p);
        point.pressure = self.spaces.calibration.pressure(point.pressure);
        Some(point)
    }
}
