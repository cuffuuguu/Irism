//! Opt-in, local calibration pad diagnostics. No document, file path,
//! hardware identifier, wall time or shell action can enter this format.
use super::{PenEvent, PenPhase, PenSource, PenStream};
use serde::{Deserialize, Serialize};

pub const MAX_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_EVENTS: usize = 8192;
pub const MAX_MS: u32 = 120_000;
const MAX_SLOTS: usize = 16;
const FORMAT: &str = "irism-pen-v1";

fn dimensions_ok(w: u32, h: u32) -> bool {
    (1..=32768).contains(&w) && (1..=32768).contains(&h)
}

#[derive(Serialize)]
struct Export<'a> {
    format: &'static str,
    width: u32,
    height: u32,
    events: &'a [PenEvent],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Import {
    format: String,
    width: u32,
    height: u32,
    #[serde(deserialize_with = "bounded_events")]
    events: Vec<PenEvent>,
}

fn bounded_events<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<PenEvent>, D::Error> {
    struct Packets;
    impl<'de> serde::de::Visitor<'de> for Packets {
        type Value = Vec<PenEvent>;
        fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
            formatter.write_str("a bounded list of calibration packets")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> Result<Self::Value, A::Error> {
            let mut items = Vec::new();
            while let Some(event) = seq.next_element()? {
                if items.len() >= MAX_EVENTS {
                    return Err(serde::de::Error::custom("too many pen events"));
                }
                items.push(event);
            }
            Ok(items)
        }
    }
    d.deserialize_seq(Packets)
}

#[derive(Clone)]
pub struct PenRecording {
    width: u32,
    height: u32,
    start: Option<u32>,
    slots: Vec<(PenSource, u8)>,
    stream: PenStream,
    events: Vec<PenEvent>,
    full: bool,
    stopped: bool,
}

impl std::fmt::Debug for PenRecording {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Avoid dumping raw source slots, time origins or pen paths in logs.
        f.debug_struct("PenRecording")
            .field("dimensions", &self.dimensions())
            .field("event_count", &self.len())
            .field("full", &self.full)
            .field("stopped", &self.stopped)
            .finish_non_exhaustive()
    }
}

impl PenRecording {
    pub fn new(width: u32, height: u32) -> Option<Self> {
        dimensions_ok(width, height).then(|| Self {
            width,
            height,
            start: None,
            slots: Vec::new(),
            stream: PenStream::default(),
            events: Vec::new(),
            full: false,
            stopped: false,
        })
    }
    pub fn dimensions(&self) -> [u32; 2] {
        [self.width, self.height]
    }
    pub fn events(&self) -> &[PenEvent] {
        &self.events
    }
    pub fn len(&self) -> usize {
        self.events.len()
    }
    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }
    pub fn is_full(&self) -> bool {
        self.full
    }

    fn inside(&self, e: PenEvent) -> bool {
        (0.0..self.width as f32).contains(&e.x) && (0.0..self.height as f32).contains(&e.y)
    }
    fn finish_full(&mut self) {
        self.full = true;
        self.stop();
    }
    /// Coordinates are relative to the calibration pad. Source slot numbers
    /// are replaced in encounter order and the first accepted packet is at 0.
    pub fn record(&mut self, mut e: PenEvent) -> bool {
        if self.stopped {
            return false;
        }
        let raw = (e.source, e.slot);
        let slot = self.slots.iter().position(|&s| s == raw);
        if let Some(last) = self.stream.active() {
            if slot != Some(last.slot as usize) {
                return false;
            }
            if !e.valid() || !self.inside(e) {
                // Never record a coordinate outside the diagnostic pad.
                if let Some(cancel) = self.stream.cancel() {
                    self.events.push(cancel);
                }
                if self.len() >= MAX_EVENTS {
                    self.finish_full();
                }
                return true;
            }
        } else if !e.valid()
            || !self.inside(e)
            || !matches!(e.phase, PenPhase::Hover | PenPhase::Down | PenPhase::Leave)
        {
            return false;
        }
        let absolute = e.ms;
        e.ms = absolute.wrapping_sub(self.start.unwrap_or(absolute));
        if let Some(&last) = self.events.last()
            && e.ms.wrapping_sub(last.ms) > i32::MAX as u32
        {
            if !matches!(e.phase, PenPhase::Up | PenPhase::Cancel | PenPhase::Leave)
                || self.stream.active().is_none()
            {
                return false;
            }
            // Match live input. A late Up still commits the stroke at its
            // last accepted point, while Cancel and Leave roll it back.
            e = PenEvent {
                phase: e.phase,
                ..last
            };
        }
        if e.ms > MAX_MS || slot.is_none() && self.slots.len() >= MAX_SLOTS {
            self.finish_full();
            return false;
        }
        e.slot = slot.unwrap_or(self.slots.len()) as u8;
        let mut next = self.stream.clone();
        let Some(frame) = next.push(e) else {
            return false;
        };
        // Always reserve a terminal packet. A truncated stroke is never
        // mistaken for a completed one, even at the maximum file length.
        if self.len() + 1 == MAX_EVENTS && next.active().is_some() {
            self.finish_full();
            return false;
        }
        self.stream = next;
        if slot.is_none() {
            self.slots.push(raw)
        }
        self.start.get_or_insert(absolute);
        self.events.push(frame);
        if self.len() == MAX_EVENTS || e.ms == MAX_MS {
            self.finish_full();
        }
        true
    }
    /// Finish once. An in-progress contact becomes a cancellation.
    pub fn stop(&mut self) {
        if let Some(cancel) = self.stream.cancel() {
            self.events.push(cancel);
        }
        self.stopped = true;
        self.start = None;
        self.slots.clear();
        self.full |= self.len() == MAX_EVENTS;
    }
    pub fn to_json(&self) -> Option<Vec<u8>> {
        if self.is_empty() || self.stream.active().is_some() {
            return None;
        }
        let bytes = serde_json::to_vec(&Export {
            format: FORMAT,
            width: self.width,
            height: self.height,
            events: &self.events,
        })
        .ok()?;
        (bytes.len() <= MAX_BYTES).then_some(bytes)
    }
    /// Reject a malformed trace as a whole. A file is never repaired by
    /// silently inventing strokes, dropping packets or clamping coordinates.
    pub fn from_json(bytes: &[u8]) -> Option<Self> {
        if bytes.len() > MAX_BYTES {
            return None;
        }
        let data: Import = serde_json::from_slice(bytes).ok()?;
        if data.format != FORMAT || data.events.is_empty() {
            return None;
        }
        let mut rec = Self::new(data.width, data.height)?;
        // Validate the encoded, already anonymised stream without repeating
        // capture-time clamping, time rebasing or implicit cancellation.
        let mut sources = Vec::new();
        let mut previous = 0;
        for (index, &event) in data.events.iter().enumerate() {
            if (index == 0 && event.ms != 0)
                || event.ms < previous
                || event.ms > MAX_MS
                || !rec.inside(event)
                || rec.stream.push(event) != Some(event)
            {
                return None;
            }
            let slot = event.slot as usize;
            if slot == sources.len() && slot < MAX_SLOTS {
                sources.push(event.source);
            }
            if sources.get(slot) != Some(&event.source) {
                return None;
            }
            previous = event.ms;
        }
        if rec.stream.active().is_some() {
            return None;
        }
        rec.full = previous == MAX_MS;
        rec.events = data.events;
        rec.stop();
        Some(rec)
    }
    /// The host decides when to deliver each report. Replaying is a pure
    /// coordinate remap with no timers, disk access or drawing side effects.
    pub fn replay(&self, width: u32, height: u32) -> Option<Vec<PenEvent>> {
        if !dimensions_ok(width, height) || self.is_empty() || self.stream.active().is_some() {
            return None;
        }
        let scale = |x: f32, src: u32, dst: u32| {
            ((x as f64 * dst as f64 / src as f64) as f32).min((dst as f32).next_down())
        };
        Some(
            self.events
                .iter()
                .map(|&e| PenEvent {
                    x: scale(e.x, self.width, width),
                    y: scale(e.y, self.height, height),
                    ..e
                })
                .collect(),
        )
    }
}
