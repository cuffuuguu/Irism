//! Palette state is kept apart from the manuscript and its undo history.
use super::Session;
use crate::{
    GlazeTuning, Rgb,
    spectrum::{self, LIGHT_PRESETS, Lighting, WheelLocks},
};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone)]
struct Slot {
    name: String,
    light: Lighting,
}
#[derive(Serialize, Deserialize)]
pub(super) struct Palette {
    #[serde(skip)]
    pub(super) axes: WheelLocks,
    pub(super) record: bool,
    pub(super) history: Vec<Rgb>,
    candidate: Rgb,
    pub(super) tuning: GlazeTuning,
    slots: [Option<Slot>; 4],
}
impl Default for Palette {
    fn default() -> Self {
        Self {
            axes: Default::default(),
            record: true,
            history: vec![],
            candidate: [255; 3],
            tuning: Default::default(),
            slots: Default::default(),
        }
    }
}
#[derive(Serialize, Deserialize)]
struct Saved<T> {
    version: u8,
    light: Lighting,
    lock: Option<Rgb>,
    chroma: Option<f32>,
    hue: Option<f32>,
    palette: T,
}
fn rgb(n: u32) -> Rgb {
    let [_, r, g, b] = n.to_be_bytes();
    [r, g, b]
}
fn pack([r, g, b]: Rgb) -> u32 {
    u32::from_be_bytes([0, r, g, b])
}
fn current(s: &Session) -> Lighting {
    Lighting {
        key: rgb(s.workspace.lights[0]),
        ambient: rgb(s.workspace.lights[1]),
        levels: s.workspace.levels,
        show: true,
    }
}
fn apply(s: &mut Session, l: Lighting) {
    s.workspace.lights = [pack(l.key), pack(l.ambient)];
    s.workspace.levels = l.levels;
}
fn light(s: &Session, i: usize) -> Option<Lighting> {
    if i < 4 {
        return Some(LIGHT_PRESETS[i]);
    }
    s.wheel
        .ink
        .slots
        .get(i - 4)?
        .as_ref()
        .map(|slot| slot.light)
}
fn valid_name(n: &str) -> bool {
    n.len() <= 128 && !n.trim().is_empty() && !n.chars().any(char::is_control)
}
pub(super) fn action(s: &mut Session, op: u32, arg: i32, text: &str) -> bool {
    if !s.wheel.idle() {
        return false;
    }
    let picked = rgb(s.wheel.value(1));
    match (op, arg) {
        (1800, 0..=7) => {
            let [_, c, _] = spectrum::to_lch(picked);
            let h = s.wheel.direction();
            let a = s.wheel.ink.axes;
            s.wheel.lock = (arg & 1 != 0).then_some(s.wheel.lock.unwrap_or(picked));
            s.wheel.ink.axes = WheelLocks {
                chroma: (arg & 2 != 0).then_some(a.chroma.unwrap_or(c)),
                hue: (arg & 4 != 0).then_some(a.hue.unwrap_or(h)),
            };
        }
        (1801, 0..=1) => s.wheel.ink.record = arg != 0,
        (1803, 0..=127) => {
            let Some(&c) = s.wheel.ink.history.get(arg as usize) else {
                return false;
            };
            return s.wheel.set(0, pack(c));
        }
        (1804, 0) => s.wheel.ink.history.clear(),
        (1805, 0..=0xffffff) => s.wheel.ink.candidate = rgb(arg as u32),
        (1809, 0) => return s.wheel.set(0, pack(s.wheel.ink.candidate)),
        (1810..=1812, _) => {
            let t = s.wheel.ink.tuning;
            let mut values = [t.hue as i32, t.saturation as i32, t.warmth as i32];
            values[(op - 1810) as usize] = arg;
            let Some(t) = GlazeTuning::from_values(&values) else {
                return false;
            };
            s.wheel.ink.tuning = t;
        }
        (1813, 0) => s.wheel.ink.tuning = Default::default(),
        (1820, 0..=7) => {
            let Some(l) = light(s, arg as usize) else {
                return false;
            };
            apply(s, l);
        }
        (1821, 4..=7) if valid_name(text) => {
            s.wheel.ink.slots[arg as usize - 4] = Some(Slot {
                name: text.trim().into(),
                light: current(s),
            })
        }
        (1822, 4..=7) => s.wheel.ink.slots[arg as usize - 4] = None,
        _ => return false,
    }
    true
}
pub(super) fn info(s: &Session, k: u32) -> u32 {
    let ink = &s.wheel.ink;
    match k {
        1800 => {
            s.wheel.lock.is_some() as u32
                | ((ink.axes.chroma.is_some() as u32) << 1)
                | ((ink.axes.hue.is_some() as u32) << 2)
        }
        1801 => ink.record as u32,
        1802 => ink.history.len() as u32,
        1805 => pack(ink.candidate),
        1806..=1808 => {
            let d = spectrum::compare_colours(rgb(s.wheel.value(1)), ink.candidate);
            (match k {
                1806 => d.lightness * 1000.,
                1807 => d.chroma * 1000.,
                _ => d.hue.unwrap_or(999.),
            })
            .round() as i32 as u32
        }
        1810 => ink.tuning.hue as u32,
        1811 => ink.tuning.saturation as u32,
        1812 => ink.tuning.warmth as u32,
        1830..=1837 => light(s, (k - 1830) as usize).map_or(0, |v| pack(v.key)),
        1840..=1847 => light(s, (k - 1840) as usize).map_or(0, |v| pack(v.ambient)),
        1850..=1857 => light(s, (k - 1850) as usize).is_some() as u32,
        1900..=2027 => ink
            .history
            .get((k - 1900) as usize)
            .copied()
            .map_or(0, pack),
        _ => 0,
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gw_ink_name(p: *const Session, i: u32, out: *mut u8, cap: usize) -> usize {
    let Some(slot) = unsafe { p.as_ref() }
        .and_then(|s| s.wheel.ink.slots.get(i.checked_sub(4)? as usize))
        .and_then(Option::as_ref)
    else {
        return 0;
    };
    unsafe { super::export_bytes(slot.name.as_bytes(), out, cap) }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gw_ink_dump(p: *const Session, out: *mut u8, cap: usize) -> usize {
    let Some(s) = (unsafe { p.as_ref() }) else {
        return 0;
    };
    let ink = &s.wheel.ink;
    let saved = Saved {
        version: 1,
        light: current(s),
        lock: s.wheel.lock,
        chroma: ink.axes.chroma,
        hue: ink.axes.hue,
        palette: ink,
    };
    let Ok(buf) = serde_json::to_vec(&saved) else {
        return 0;
    };
    unsafe { super::export_bytes(&buf, out, cap) }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gw_ink_load(p: *mut Session, bytes: *const u8, n: usize) -> bool {
    if bytes.is_null() || !(1..=32768).contains(&n) {
        return false;
    }
    let Some(s) = (unsafe { p.as_mut() }) else {
        return false;
    };
    if !s.wheel.idle() || s.engine.is_drawing() || s.workspace.busy() {
        return false;
    }
    let Ok(mut v) =
        serde_json::from_slice::<Saved<Palette>>(unsafe { std::slice::from_raw_parts(bytes, n) })
    else {
        return false;
    };
    if v.version != 1
        || v.chroma.is_some_and(|c| !(0.0..=0.6).contains(&c))
        || v.hue.is_some_and(|h| !(0.0..=360.).contains(&h))
        || v.light.levels.iter().any(|&l| l > 100)
        || v.palette.history.len() > 128
        || !v.palette.tuning.valid()
        || v.palette
            .slots
            .iter()
            .flatten()
            .any(|t| !valid_name(&t.name) || t.light.levels.iter().any(|&l| l > 100))
    {
        return false;
    }
    v.palette.axes = WheelLocks {
        chroma: v.chroma,
        hue: v.hue,
    };
    s.wheel.ink = v.palette;
    s.wheel.lock = v.lock;
    apply(s, v.light);
    true
}
