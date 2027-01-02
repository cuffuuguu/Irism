//! Native painting tools shared by the three experimental workspaces.
use super::{Session, pack, rgb};
use crate::{
    workbench::mixing::{self, MixMode, MixPad},
    *,
};
use serde::{Deserialize, Serialize};
use std::{
    ffi::{CStr, c_char},
    path::Path,
};

mod atlas_download;
mod atlas_folder;
#[derive(Clone, Serialize, Deserialize)]
struct Step(u32, i32, String);
impl Step {
    fn safe(&self) -> bool {
        // Only ordinary, layer-relative edits. Files, links, clipboard,
        // session settings, nested actions and raw strokes never enter a replay.
        matches!(self.0,10..=19|26..=30|200..=204|206..=211|213..=215|217..=218|290..=306|310..=328|2100..=2101|2103..=2104)
            && self.2.len() <= 256
            && !self.2.chars().any(char::is_control)
    }
}
#[derive(Default, Clone, Serialize, Deserialize)]
struct Recording {
    name: String,
    steps: Vec<Step>,
}
#[derive(Serialize, Deserialize)]
struct Library {
    version: u8,
    corners: [Rgb; 4],
    axes: usize,
    range: usize,
    diameter: u8,
    actions: Vec<Recording>,
}
impl Default for Library {
    fn default() -> Self {
        Self {
            version: 1,
            corners: [
                [255, 249, 224],
                [250, 133, 95],
                [78, 131, 166],
                [56, 39, 88],
            ],
            axes: 0,
            range: 1,
            diameter: 48,
            actions: Vec::new(),
        }
    }
}
fn valid_name(n: &str) -> bool {
    !n.trim().is_empty() && n.len() <= 120 && !n.chars().any(char::is_control)
}
const MAX_LIBRARY: usize = 128 * 1024;
impl Library {
    fn valid(&self) -> bool {
        self.version == 1
            && self.axes < 3
            && self.range < 3
            && (4..=128).contains(&self.diameter)
            && self.actions.len() <= 32
            && self.actions.iter().enumerate().all(|(i, r)| {
                valid_name(&r.name)
                    && !self.actions[..i].iter().any(|a| a.name == r.name)
                    && (1..=64).contains(&r.steps.len())
                    && r.steps.iter().all(Step::safe)
            })
    }
}
#[derive(Default)]
pub(super) struct State {
    lib: Library,
    pad: MixPad,
    pub(super) mixing: bool,
    recording: Option<Vec<Step>>,
    skipped: u32,
}
impl State {
    pub(super) fn record(&mut self, op: u32, arg: i32, text: &str) {
        if (2140..=2144).contains(&op) {
            return;
        }
        if let Some(steps) = self.recording.as_mut() {
            let step = Step(op, arg, text.into());
            if steps.len() < 64 && step.safe() {
                steps.push(step);
            } else {
                self.skipped = self.skipped.saturating_add(1);
            }
        }
    }
    fn stop(&mut self, name: &str) -> bool {
        let Some(steps) = self.recording.as_ref() else {
            return false;
        };
        let name = name.trim();
        if steps.is_empty()
            || !valid_name(name)
            || self.lib.actions.len() >= 32
            || self.lib.actions.iter().any(|v| v.name == name)
        {
            return false;
        }
        self.lib.actions.push(Recording {
            name: name.into(),
            steps: steps.clone(),
        });
        if serde_json::to_vec(&self.lib).map_or(true, |v| v.len() > MAX_LIBRARY) {
            self.lib.actions.pop();
            return false;
        }
        self.recording = None;
        true
    }
    pub(super) fn cancel_mix(&mut self) {
        if self.mixing {
            self.pad.end(true);
            self.mixing = false;
        }
    }
}
pub(super) fn mix(s: &mut Session, tool: u32, phase: u32, p: [f32; 2]) -> bool {
    if phase == 0 && s.workspace.busy() {
        return false;
    }
    let a = &mut s.workspace.artist;
    if tool != 31 || phase > 2 || p.iter().any(|v| !v.is_finite()) || (phase != 0 && !a.mixing) {
        a.cancel_mix();
        return false;
    }
    let [x, y] = p.map(|n| n.round().clamp(0., 383.) as i32);
    let pick = a.pad.mode == MixMode::Pick;
    if phase == 0 {
        a.mixing = true;
        if !pick {
            a.pad.begin();
        }
    }
    if !pick {
        a.pad
            .stroke(Some((x, y)), rgb(s.wheel.value(1)), a.lib.diameter, 1.);
    }
    if phase == 2 {
        a.mixing = false;
        if pick {
            return a.pad.sample(x, y).is_some_and(|c| s.wheel.set(0, pack(c)));
        }
        a.pad.end(false);
    }
    true
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_mix_rgba(ptr: *const Session, out: *mut u8, n: usize) -> bool {
    let Some(s) = (unsafe { ptr.as_ref() }) else {
        return false;
    };
    const SIZE: usize = 384 * 384 * 4;
    if out.is_null() || n < SIZE {
        return false;
    }
    let pixels = &s.workspace.artist.pad.pixels;
    for (index, dst) in unsafe { std::slice::from_raw_parts_mut(out, SIZE) }
        .chunks_exact_mut(4)
        .enumerate()
    {
        let [r, g, b] = rgb(pixels.get(index).copied().unwrap_or(mixing::BLANK));
        dst.copy_from_slice(&[r, g, b, 255]);
    }
    true
}

fn play(s: &mut Session, i: usize) -> bool {
    let a = &s.workspace.artist;
    if a.recording.is_some() || s.engine.quick_mask() {
        return false;
    }
    let Some(action) = a.lib.actions.get(i).cloned() else {
        return false;
    };
    let Some(snapshot) = s.engine.snapshot() else {
        return false;
    };
    // Share tiles, run to completion off the live engine and commit just the
    // resulting page. A failed step cannot leave an earlier change behind.
    let mut draft = Engine::from_snapshot(snapshot);
    draft.selection = s.engine.selection.clone();
    draft.target = s.engine.target;
    draft.layer_set = s.engine.layer_set.clone();
    let limit = s.engine.allocation_limit();
    draft.set_working_set(
        limit.saturating_mul(BYTES + 96).saturating_mul(3) / 2,
        BYTES,
        None,
    );
    std::mem::swap(&mut s.engine, &mut draft);
    let ok = action
        .steps
        .iter()
        .all(|step| step.safe() && s.execute_command(step.0, step.1, &step.2));
    std::mem::swap(&mut s.engine, &mut draft);
    if !ok
        || draft.doc().total_tiles() > limit
        || draft.doc().page_index() != s.engine.doc().page_index()
    {
        return false;
    }
    s.engine.edit(|doc| {
        doc.page = draft.state.page;
        true
    })
}
fn comp_name(e: &Engine, i: i32) -> Option<String> {
    e.doc()
        .layer_comp_names()
        .nth(i.try_into().ok()?)
        .map(String::from)
}

pub(super) fn action(s: &mut Session, op: u32, arg: i32, text: &str) -> bool {
    let e = &mut s.engine;
    let d = e.doc();
    let page = d.page_index();
    let a = &mut s.workspace.artist;
    match op {
        2100 => {
            if cfg!(target_os = "android") && d.layer_count() >= super::limits::mobile().layers {
                return false;
            }
            e.add_glaze(
                if text.trim().is_empty() {
                    "Glaze"
                } else {
                    text.trim()
                },
                d.current().id,
            )
        }
        2101 => e.bake_glaze(),
        2102 => d
            .info(arg as usize)
            .map(|row| row.id)
            .is_some_and(|id| e.set_glaze_source(id)),
        2103 => {
            let Ok(v) = text
                .split_whitespace()
                .map(str::parse::<i32>)
                .collect::<Result<Vec<_>, _>>()
            else {
                return false;
            };
            if v.len() != 4 || !(0..=100).contains(&v[3]) {
                return false;
            }
            GlazeTuning::from_values(&v[..3])
                .is_some_and(|t| e.apply_glaze_settings(t, ((v[3] * 255 + 50) / 100) as u8))
        }
        2104 => e.apply_glaze_settings(Default::default(), d.current().opacity),
        2110..=2113 if (0..=0xffffff).contains(&arg) => {
            a.lib.corners[(op - 2110) as usize] = rgb(arg as u32);
            true
        }
        2114 if (0..3).contains(&arg) => {
            a.lib.axes = arg as usize;
            true
        }
        2115 if (0..3).contains(&arg) => {
            a.lib.range = arg as usize;
            true
        }
        2120 => {
            a.pad.clear();
            true
        }
        2121 if a.pad.can_undo() => {
            a.pad.undo();
            true
        }
        2122 if a.pad.can_redo() => {
            a.pad.redo();
            true
        }
        2123 if (0..3).contains(&arg) => {
            a.pad.mode = [MixMode::Paint, MixMode::Smear, MixMode::Pick][arg as usize];
            true
        }
        2124 if (4..=128).contains(&arg) => {
            a.lib.diameter = arg as u8;
            true
        }
        2130 => e.save_layer_comp(&[page], text.trim()).is_ok(),
        2131..=2133 => {
            let Some(name) = comp_name(e, arg) else {
                return false;
            };
            match op {
                2131 => e.apply_layer_comp(&[page], &name),
                2132 => e.remove_layer_comp(&[page], &name),
                _ => e.rename_layer_comp(page, &name, text.trim()),
            }
            .is_ok()
        }
        2140 if a.recording.is_none() => {
            a.recording = Some(vec![]);
            a.skipped = 0;
            true
        }
        2141 => a.stop(text),
        2142 => a.recording.take().is_some(),
        2143 => play(s, arg as usize),
        2144 if (arg as usize) < a.lib.actions.len() => {
            a.lib.actions.remove(arg as usize);
            true
        }
        2150 if !cfg!(target_os = "android") && (512..=32768).contains(&arg) => {
            let bytes = arg as usize * memory::MIB;
            memory::configure_mib(arg as usize);
            e.set_working_set(bytes, bytes / 5, None);
            true
        }
        2152 => {
            s.display = vec![];
            s.wheel.trim();
            e.invalidate();
            e.maintain_history();
            true
        }
        2160 if arg == 1 => {
            reference::atlas::activate(None);
            true
        }
        2160 if arg == 0 => atlas_folder::atlas(Path::new(text)),
        _ => false,
    }
}

pub(super) fn info(s: &Session, k: u32) -> u32 {
    let e = &s.engine;
    let d = e.doc();
    let a = &s.workspace.artist;
    match k {
        2100 => (d.current().kind == Kind::Glaze) as u32,
        2101 => d.glaze_source(d.active()).map_or(0, |i| i as u32 + 1),
        2102..=2104 => {
            let t = d.glaze_tuning(d.active()).unwrap_or_default();
            [t.hue, t.saturation, t.warmth][(k - 2102) as usize] as i32 as u32
        }
        2105 => (d.current().opacity as u32 * 100 + 127) / 255,
        2110..=2113 => pack(a.lib.corners[(k - 2110) as usize]),
        2114 => a.lib.axes as u32,
        2115 => a.lib.range as u32,
        2123 => a.pad.mode as u32,
        2124 => a.lib.diameter as u32,
        2130 => d.layer_comp_names().count() as u32,
        2140 => a.recording.is_some() as u32,
        2141 => a.recording.as_ref().map_or(0, |v| v.len() as u32),
        2142 => a.lib.actions.len() as u32,
        2145 => a.skipped,
        2150 => {
            if cfg!(target_os = "android") {
                super::limits::mobile().mib as u32
            } else {
                (memory::budget_bytes() / memory::MIB) as u32
            }
        }
        2151 => {
            let (hot, _) = e.history_usage();
            (d.total_tiles()
                .saturating_mul(BYTES + 96)
                .saturating_add(hot)
                .saturating_add(s.view.capacity())
                .saturating_add(s.display.capacity()))
            .div_ceil(memory::MIB) as u32
        }
        2160 => reference::atlas::current().is_some() as u32,
        2200..=2280 | 2300..=2380 => {
            let i = k % 100;
            let x = (i % 9) as f32 / 8.;
            let y = (i / 9) as f32 / 8.;
            pack(if k < 2300 {
                mixing::intermediate(a.lib.corners, x, y)
            } else {
                mixing::approximate(
                    rgb_hsv(rgb(s.wheel.value(1))),
                    a.lib.axes,
                    a.lib.range,
                    x,
                    y,
                )
            })
        }
        _ => 0,
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_artist_data(
    p: *const Session,
    kind: u32,
    out: *mut u8,
    cap: usize,
) -> usize {
    let Some(s) = (unsafe { p.as_ref() }) else {
        return 0;
    };
    let a = &s.workspace.artist;
    let data = match kind {
        0 => serde_json::to_vec(&s.engine.doc().layer_comp_names().collect::<Vec<_>>()),
        1 => serde_json::to_vec(&a.lib.actions.iter().map(|r| &r.name).collect::<Vec<_>>()),
        2 => serde_json::to_vec(&a.lib),
        4 => {
            let Some(c) = reference::atlas::current() else {
                return 0;
            };
            let (reads, hits, faults) = c.usage();
            Ok(format!("{} · {} / {} / {}", c.stats().cases, reads, hits, faults).into_bytes())
        }
        _ => return 0,
    };
    data.map_or(0, |buf| unsafe { crate::ffi::export_bytes(&buf, out, cap) })
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_artist_restore(p: *mut Session, data: *const u8, n: usize) -> bool {
    if data.is_null() || !(1..=MAX_LIBRARY).contains(&n) {
        return false;
    }
    let Some(s) = (unsafe { p.as_mut() }) else {
        return false;
    };
    if s.workspace.busy() || s.engine.is_drawing() || s.workspace.artist.recording.is_some() {
        return false;
    }
    let Ok(lib) = serde_json::from_slice::<Library>(unsafe { std::slice::from_raw_parts(data, n) })
    else {
        return false;
    };
    if !lib.valid() {
        return false;
    }
    s.workspace.artist.lib = lib;
    true
}
#[unsafe(no_mangle)]
unsafe extern "C" fn iw_artist_export(
    snapshot: *mut Snapshot,
    path: *const c_char,
    indices: *const c_char,
) -> bool {
    if snapshot.is_null() {
        return false;
    }
    let snap = unsafe { Box::from_raw(snapshot) };
    let Some(path) = (unsafe { crate::ffi::path(path) }) else {
        return false;
    };
    if indices.is_null() {
        return false;
    }
    let Ok(raw) = unsafe { CStr::from_ptr(indices) }.to_str() else {
        return false;
    };
    if raw.len() > 256 {
        return false;
    }
    let all = snap.layer_comp_names().collect::<Vec<_>>();
    let names = if raw.trim().is_empty() {
        all
    } else {
        let Some(v) = raw
            .split(',')
            .map(|p| all.get(p.trim().parse::<usize>().ok()?).copied())
            .collect::<Option<Vec<_>>>()
        else {
            return false;
        };
        v
    };
    snap.plan_layer_comps(&[snap.page_index()], &names)
        .is_ok_and(|plan| plan.publish_variant_zip(&path).is_ok())
}
