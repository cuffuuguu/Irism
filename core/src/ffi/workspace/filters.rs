//! Native adjustments and desktop filter jobs for the experimental workspace.
//! The view keeps its gesture overlay until lift; a liquify stroke then applies
//! one inverse displacement field and creates a single ordinary history edit.
use super::Session;
use crate::workbench::adjustments::{self, DIAMETER, GAUSSIAN, STRENGTH};
use crate::*;

#[derive(Clone, Copy)]
pub(super) struct LiquifySettings {
    diameter: u32,
    strength: u32,
    reverse: bool,
}

impl Default for LiquifySettings {
    fn default() -> Self {
        Self {
            diameter: DIAMETER.2 as u32,
            strength: STRENGTH.2 as u32,
            reverse: false,
        }
    }
}

pub(super) fn info(s: &Session, field: u32) -> u32 {
    let settings = s.workspace.liquify;
    match field {
        335 => settings.diameter,
        336 => settings.strength,
        337 => u32::from(settings.reverse),
        338 => s
            .engine
            .doc()
            .current()
            .adjustment
            .map_or(0, |op| op.controls(Lang::Zh).len() as u32),
        _ => 0,
    }
}

// Liquify and FilterJob use Studio for access to selection, target and paint
// settings. Borrow the existing Engine, including all history and layer IDs.
// The caller's engine must be restored on all exits, including rejected jobs.
fn with_studio(e: &mut Engine, f: impl FnOnce(&mut Studio) -> bool) -> bool {
    struct Borrowed<'a> {
        slot: &'a mut Engine,
        studio: Studio,
    }
    impl Drop for Borrowed<'_> {
        fn drop(&mut self) {
            std::mem::swap(self.slot, &mut self.studio.e);
        }
    }
    let Some(empty) = Engine::new(1, 1, 1) else {
        return false;
    };
    let mut holder = Borrowed {
        slot: e,
        studio: Studio::new(empty),
    };
    std::mem::swap(holder.slot, &mut holder.studio.e);
    f(&mut holder.studio)
}

fn add_tone(s: &mut Session, op: u32, arg: i32) -> bool {
    use ToneAdjustment as T;
    let tone = match (op, arg) {
        (290, -100..=100) => T::Brightness(arg as i16, 0),
        (291, -100..=100) => T::Brightness(0, arg as i16),
        (292, -180..=180) => T::Hsv(arg as i16, 0, 0),
        (293, -100..=100) => T::Hsv(0, arg as i16, 0),
        (294, -100..=100) => T::Hsv(0, 0, arg as i16),
        (295, 5..=1200) => T::Levels(0, 255, arg as u16, 0, 255),
        (296, 0..=255) => T::Curves([0, 64, arg as u8, 192, 255]),
        (297, -100..=100) => T::Balance([arg as i16, 0, -arg as i16]),
        (298, _) => T::Greyscale,
        (299, _) => T::Invert,
        (300, 2..=255) => T::Posterize(arg as u8),
        (301, 0..=255) => T::Threshold(arg as u8),
        (302, _) => {
            let [base, key, bounce, shadow] = s.palette();
            let stops = [(0, shadow), (80, bounce), (144, base), (255, key)]
                .map(|(at, c)| s.wheel.space.try_to_working(c).map(|v| (at, v)));
            let [Some(a), Some(b), Some(c), Some(d)] = stops else {
                return false;
            };
            let Some(map) = GradientMap::new(&[a, b, c, d], true) else {
                return false;
            };
            T::GradientMap(map)
        }
        (303, 0..=100) => T::Screen(ScreenTone::new(60, 45, arg as u8, 0, 0)),
        (304..=306, 0..=255) => {
            let mut curves = RgbCurves::default();
            let channel = (op - 303) as usize;
            if curves
                .insert(channel, [128 * 257, arg as u16 * 257])
                .is_none()
            {
                return false;
            }
            return s.engine.apply_rgb_curves(&curves, Lang::Zh, 255, false);
        }
        _ => return false,
    };
    s.engine.add_tone_layer(tone, Lang::Zh)
}

fn filter(s: &mut Session, op: u32, arg: i32, text: &str) -> bool {
    let d = s.engine.doc();
    if s.engine.target() != Target::Pixels
        || !d.editable(d.active())
        || d.current().kind != Kind::Paint
        || d.layers[d.active()].extra.has_pigment
        || d.layers[d.active()].extra.selection_layer
        || d.layers[d.active()].tiles.is_empty()
    {
        return false;
    }
    if op == 310 {
        // The Gaussian kernel uses a dense floating point scratch image,
        // including outside a small selection. Check against the shared
        // temporary-buffer allowance before allocating.
        if !text.is_empty()
            || !(GAUSSIAN.0..=GAUSSIAN.1).contains(&arg)
            || d.width().saturating_mul(d.height()).saturating_mul(32) > memory::exchange_limit()
        {
            return false;
        }
        return s.engine.adjust(Adjustment::Blur(arg as u8));
    }
    let Some(id) = adjustments::effect_id(op) else {
        return false;
    };
    let Some(panel) = FilterPanel::lookup(id, Lang::Zh) else {
        return false;
    };
    let values = if text.is_empty() {
        adjustments::defaults(&panel.controls, Some(arg))
    } else {
        // Advanced clients may send the desktop numeric sequence.
        if text.len() > 96 || text.trim().is_empty() {
            return false;
        }
        text.to_owned()
    };
    let foreground = super::rgb(s.wheel.value(0));
    with_studio(&mut s.engine, |pad| {
        pad.brush.rgb = foreground;
        let Ok(Some(job)) = pad.filter_job(id, &values) else {
            return false;
        };
        job.run().is_some_and(|result| result.commit(&mut pad.e))
    })
}

pub(super) fn action(s: &mut Session, op: u32, arg: i32, text: &str) -> bool {
    if s.engine.is_drawing() || s.engine.quick_mask() {
        return false;
    }
    match (op, arg) {
        (290..=307, _) if !text.is_empty() => {
            let Some(tone) = adjustments::tone_values(op, text) else {
                return false;
            };
            return s.engine.add_tone_layer(tone, Lang::Zh);
        }
        (290..=306, _) => return add_tone(s, op, arg),
        (310..=328, _) => return filter(s, op, arg, text),
        (335, n) if (DIAMETER.0..=DIAMETER.1).contains(&n) => {
            s.workspace.liquify.diameter = arg as u32
        }
        (336, n) if (STRENGTH.0..=STRENGTH.1).contains(&n) => {
            s.workspace.liquify.strength = arg as u32
        }
        (337, 0..=1) => s.workspace.liquify.reverse = arg == 1,
        (338, _) => {
            let Some(tone) = s.engine.doc().current().adjustment else {
                return false;
            };
            if text.len() > 192 {
                return false;
            }
            let Some(values) = text
                .split_whitespace()
                .map(|t| t.parse::<i32>().ok())
                .collect::<Option<Vec<_>>>()
            else {
                return false;
            };
            let Some(new) = tone.with_values(&values) else {
                return false;
            };
            return s.engine.edit_tone_layer(new);
        }
        _ => return false,
    }
    true
}

pub(super) fn live(s: &mut Session, tool: u32, phase: u32, p: [f32; 2]) -> bool {
    let point = Sample::new(p[0], p[1], 1.);
    if phase == 0 {
        if s.workspace.busy() || s.engine.quick_mask() {
            return false;
        }
        let settings = s.workspace.liquify;
        let mode = match tool {
            16 => LiquifyMode::Push,
            17 => LiquifyMode::Expand,
            18 => LiquifyMode::Pinch,
            19 if settings.reverse => LiquifyMode::CounterClockwise,
            19 => LiquifyMode::Clockwise,
            _ => return false,
        };
        let brush = LiquifyBrush {
            mode,
            diameter: settings.diameter as f32,
            strength: settings.strength as f32 * 0.01,
            pressure: false,
        };
        return with_studio(&mut s.engine, |studio| {
            let Some(mut stroke) = studio.liquify() else {
                return false;
            };
            if !stroke.begin(brush, point) {
                return false;
            }
            s.workspace.liquid = Some((tool, Box::new(stroke)));
            true
        });
    }
    let Some((active, mut stroke)) = s.workspace.liquid.take() else {
        return false;
    };
    if active != tool {
        return false;
    }
    stroke.update(point);
    if stroke.limit_hit() {
        return false;
    }
    if phase == 1 {
        s.workspace.liquid = Some((active, stroke));
        return true;
    }
    stroke.end(false);
    stroke.changed() && with_studio(&mut s.engine, |studio| stroke.apply(studio))
}
