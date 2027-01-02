//! Shift-click connects two contacts in document coordinates. Store pressure
//! after tablet calibration and before Studio gamma, just like a live sample.
use super::*;

#[derive(Clone, Copy, PartialEq)]
struct Location {
    document: u128,
    revision: u64,
    page: usize,
    layer: u32,
    target: Target,
    tool: Tool,
    imported: Option<i64>,
    transparent: bool,
    inverted: bool,
}

impl Location {
    fn of(work: &Studio, transparent: bool, inverted: bool) -> Self {
        let d = work.doc();
        Self {
            document: d.id(),
            revision: d.version(),
            page: d.page_index(),
            layer: d.current().id,
            target: work.e.target(),
            tool: work.tool,
            imported: work.imported_id(),
            transparent,
            inverted,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Contact {
    sample: Sample,
    inverted: bool,
    join: bool,
}

#[derive(Default)]
pub(crate) struct StrokeChain {
    last: Option<(Location, Sample)>,
    contact: Option<Contact>,
}

impl StrokeChain {
    pub(crate) fn joining(&self) -> bool {
        self.contact.is_some_and(|c| c.join)
    }

    pub(super) fn origin(
        &self,
        work: &Studio,
        transparent: bool,
        inverted: bool,
    ) -> Option<Sample> {
        if !work.tool.paints() || work.line_repair().is_some() || work.cleanup_brush_strength().is_some() || work.e.quick_mask() {
            return None;
        }
        let (location, point) = self.last?;
        (location == Location::of(work, transparent, inverted)).then_some(point)
    }

    pub(super) fn start(&mut self, sample: Sample, inverted: bool, join: bool) {
        self.contact = Some(Contact {
            sample,
            inverted,
            join,
        });
    }

    // For a tap, keep the maximum pressure reached before lift. Ignore pen
    // jitter on the second contact so the requested segment stays straight.
    pub(super) fn motion(&mut self, sample: Sample) -> bool {
        let Some(c) = self.contact.as_mut() else {
            return false;
        };
        let d = (c.sample.x - sample.x).hypot(c.sample.y - sample.y);
        if c.join || d < 0.5 {
            if sample.pressure > c.sample.pressure {
                c.sample = Sample {
                    x: c.sample.x,
                    y: c.sample.y,
                    ..sample
                };
            }
        } else if sample.pressure > 0. {
            c.sample = sample;
        }
        c.join
    }

    pub(super) fn take(&mut self) -> Option<Contact> {
        self.contact.take()
    }

    pub(super) fn finish(&mut self, work: &Studio, transparent: bool, contact: Option<Contact>) {
        self.last = contact.and_then(|c| {
            let p = c.sample;
            let d = work.doc();
            if work.e.quick_mask()
                || p.x < 0.
                || p.x >= d.width() as f32
                || p.y < 0.
                || p.y >= d.height() as f32
                || p.pressure <= 0.
            {
                return None;
            }
            Some((Location::of(work, transparent, c.inverted), p))
        });
    }
}

impl Contact {
    pub(super) fn resolve(mut self, work: &mut Studio) -> Self {
        if self.join {
            work.update(self.sample);
        }
        // Perspective snapping can change the actual brush endpoint.
        if let Some((_, _, [x, y], _)) = work.gesture() {
            self.sample.x = x;
            self.sample.y = y;
        }
        self
    }
}
