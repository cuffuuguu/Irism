//! Workspace-local settings for the stock brush engine. Presets retain the
//! requested overrides, not inferred defaults from the last brush selected.
use super::*;
use crate::ffi::Session;
use std::io::Write;

#[derive(Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
struct Detail {
    values: [Option<u16>; 31],
    secondary: Option<u32>,
    grain: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub(in crate::ffi::workspace) struct Slot {
    basic: [Option<u16>; 12],
    stroke: [i32; 2],
    detail: Detail,
}

impl Slot {
    pub(in crate::ffi::workspace) fn forget(&mut self, removed: Option<u32>) {
        for link in [&mut self.detail.secondary, &mut self.detail.grain] {
            *link = match (*link, removed) {
                (Some(k), None) if (20..148).contains(&k) => None,
                (Some(k), Some(old)) if k == old => None,
                (Some(k), Some(old)) if k > old && k < 148 => Some(k - 1),
                (k, _) => k,
            };
        }
    }

    pub(in crate::ffi::workspace) fn valid(&self, b: &Brushes) -> bool {
        let mut tmp = Settings::default();
        self.stroke.iter().all(|v| (-1..=100).contains(v))
            && self
                .basic
                .iter()
                .enumerate()
                .all(|(i, v)| v.is_none_or(|n| valid_basic(400 + i as u32, n.into())))
            && self
                .detail
                .values
                .iter()
                .enumerate()
                .all(|(i, v)| v.is_none_or(|n| tmp.set(900 + i as u32, n.into())))
            && self
                .detail
                .secondary
                .is_none_or(|k| (10..=153).contains(&k) && b.capabilities(k - 10) & 1 != 0)
            && self
                .detail
                .grain
                .is_none_or(|k| (10..=153).contains(&k) && b.capabilities(k - 10) & 2 != 0)
    }
}

#[derive(Clone, Default)]
pub(super) struct Settings {
    edit: Detail,
    slots: [Option<Slot>; 8],
    // Material masks and the current edited tip are shared across strokes.
    // Rebuild only on a material edit or a change of tip.
    cached: Option<(u32, Arc<ImportedBrush>)>,
    created_bytes: usize,
    preview_curve: u32,
}

impl Detail {
    fn forget_imports(&mut self) {
        self.secondary = self.secondary.filter(|&k| k < 10 + BUILT_INS || k >= 148);
        self.grain = self.grain.filter(|&k| k < 10 + BUILT_INS || k >= 148);
    }

    fn mix(self, original: Option<CspPaint>) -> Option<CspPaint> {
        if self.values[16] == Some(0) {
            return None;
        }
        if self.values[16..21].iter().all(Option::is_none) {
            return original;
        }
        let mut mix = original.unwrap_or_default();
        for (dst, src) in [
            &mut mix.amount,
            &mut mix.density,
            &mut mix.stretch,
            &mut mix.bleed,
        ]
        .into_iter()
        .zip(&self.values[17..21])
        {
            if let Some(v) = src {
                *dst = f32::from(*v) / 100.;
            }
        }
        Some(mix)
    }

    fn apply_tip(&self, tip: &mut ImportedBrush) {
        let mut c = tip.controls();
        if c.csp.is_some() {
            c.csp = self.mix(c.csp);
        }
        for (i, value) in self.values.iter().enumerate() {
            let Some(v) = value.map(f32::from) else {
                continue;
            };
            match i {
                13 => c.dual_depth = v / 100.,
                14 => c.dual_scale = v / 100.,
                15 => c.dual_angle = v - 180.,
                25 => c.grain_depth = v / 100.,
                26 => c.grain_scale = v / 100.,
                27 => c.grain_angle = v - 180.,
                28 => c.invert_grain = v != 0.,
                29 => c.reverse_x = v != 0.,
                30 => c.reverse_y = v != 0.,
                _ => {}
            }
        }
        if c != tip.controls() {
            tip.preset.tip_controls = Some(c);
        }
    }
}

impl Settings {
    pub(super) fn replaced(&mut self) {
        self.edit.forget_imports();
        for slot in self.slots.iter_mut().flatten() {
            slot.detail.forget_imports();
        }
        self.cached = None;
        self.created_bytes = 0;
    }

    pub(super) fn reset(&mut self) {
        self.edit = Detail::default();
        self.cached = None;
    }

    pub(super) fn info(&self, field: u32) -> u32 {
        match field {
            900..=930 => self.edit.values[(field - 900) as usize]
                .map_or(fields::default_info(field), u32::from),
            943 => self
                .slots
                .iter()
                .enumerate()
                .fold(0, |mask, (i, slot)| mask | (u32::from(slot.is_some()) << i)),
            945 => self.edit.secondary.unwrap_or(0),
            946 => self.edit.grain.unwrap_or(0),
            948 => self.preview_curve,
            _ => 0,
        }
    }

    pub(super) fn apply(&self, d: &mut Dynamics) {
        let f = &mut d.feel;
        for (i, value) in self.edit.values.iter().enumerate() {
            let Some(v) = value.map(f32::from) else {
                continue;
            };
            match i {
                0 => f.entry = v,
                1 => f.exit = v,
                2 => f.speed_size = (v - 100.) / 100.,
                3 => f.speed_opacity = (v - 100.) / 100.,
                4 => f.speed_curve = v / 100.,
                5 => f.period = v,
                6 => f.angle = v - 180.,
                7 => f.relief = v / 100.,
                8 => f.edge_power = v / 100.,
                9 => f.particles = v / 10.,
                10 => f.particle_size = v / 10.,
                11 => f.scatter_bias = (v - 100.) / 100.,
                12 => f.scatter_turn = v / 100.,
                21 => f.perceptual = Some(v != 0.),
                22 => f.fine_blend = v != 0.,
                23 => f.vivid = v != 0.,
                24 => f.ribbon = Some(v != 0.),
                _ => {}
            }
        }
        if self.edit.values[16..21].iter().any(Option::is_some) {
            f.native_paint = self.edit.mix(f.native_paint);
            if f.native_paint.is_some() {
                d.nib = Nib::Water;
            } else if d.nib == Nib::Water {
                d.nib = Nib::Round;
            }
        }
    }

    fn set(&mut self, op: u32, arg: i32) -> bool {
        if !(900..=930).contains(&op) || (arg != fields::RESET && !fields::in_range(op, arg)) {
            return false;
        }
        let values = &mut self.edit.values;
        values[(op - 900) as usize] = u16::try_from(arg).ok();
        if op == 924 && arg == 1 {
            values[9] = Some(0);
        }
        if op == 909 && arg > 0 {
            values[24] = Some(0);
        }
        self.cached = None;
        true
    }
}

impl Brushes {
    pub(in crate::ffi::workspace) fn capture(&self, stroke: [i32; 2]) -> Slot {
        Slot {
            basic: self.overrides,
            stroke,
            detail: self.advanced.edit,
        }
    }

    pub(in crate::ffi::workspace) fn recall(&mut self, slot: Slot) -> [i32; 2] {
        self.overrides = slot.basic;
        self.advanced.edit = slot.detail;
        self.advanced.cached = None;
        slot.stroke
    }

    pub(in crate::ffi::workspace) fn slots(&self) -> [Option<Slot>; 8] {
        self.advanced.slots
    }
    pub(in crate::ffi::workspace) fn restore_slots(
        &mut self,
        slots: [Option<Slot>; 8],
        created: usize,
    ) {
        self.advanced.slots = slots;
        self.advanced.created_bytes = created;
    }
    pub(in crate::ffi::workspace) fn custom_bytes(&self) -> usize {
        self.advanced.created_bytes
    }

    pub(in crate::ffi::workspace) fn delete_tip(&mut self, kind: u32) {
        let tip = self.imports.remove((kind - 20) as usize);
        if tip.is_local_original()
            && let Some([w, h]) = tip.tip_size()
        {
            self.advanced.created_bytes = self.advanced.created_bytes.saturating_sub(w * h);
        }
        let mut current = self.capture([-1; 2]);
        current.forget(Some(kind));
        self.recall(current);
        for slot in self.advanced.slots.iter_mut().flatten() {
            slot.forget(Some(kind));
        }
        self.material_revision = self.material_revision.wrapping_add(1);
    }

    // Query eligibility without materializing any new masks when clients
    // enumerate the brush shelf. An imported secondary disallows re-export.
    pub(super) fn capabilities(&self, index: u32) -> u32 {
        let Some(tip) = self.resolve(index) else {
            return 0;
        };
        let shaped = tip.tip_count() > 0;
        let local = shaped && tip.is_local_original();
        let export = local
            && !tip.partial
            && tip.tip_count() == 1
            && self.advanced.edit.secondary.is_none_or(|k| {
                self.resolve(k - 10)
                    .is_some_and(|pair| pair.is_local_original())
            });
        let dual = tip.has_secondary() || (shaped && self.advanced.edit.secondary.is_some());
        let grain = tip.grain_size().is_some() || (local && self.advanced.edit.grain.is_some());
        u32::from(shaped)
            | (u32::from(local) << 1)
            | (u32::from(export) << 2)
            | (u32::from(dual) << 3)
            | (u32::from(grain) << 4)
            | (u32::from(shaped && !tip.is_spray()) << 5)
    }

    pub(super) fn material(&mut self, index: u32) -> Option<Arc<ImportedBrush>> {
        if let Some((id, tip)) = &self.advanced.cached
            && *id == index
        {
            return Some(Arc::clone(tip));
        }
        let mut tip = self.resolve(index)?.clone();
        let edit = self.advanced.edit;
        if let Some(k) = edit.grain
            && tip.is_local_original()
        {
            let paper = self.resolve(k.checked_sub(10)?)?;
            tip = Arc::new(tip.with_local_grain(Some(paper), &tip.preset.name).ok()?);
        }
        if let Some(k) = edit.secondary
            && tip.tip_count() > 0
        {
            let other = self.resolve(k.checked_sub(10)?)?;
            tip = Arc::new(tip.with_secondary(other, &tip.preset.name).ok()?);
        }
        if edit.values[13..21]
            .iter()
            .chain(&edit.values[25..])
            .any(Option::is_some)
        {
            edit.apply_tip(Arc::make_mut(&mut tip));
        }
        self.advanced.cached = Some((index, tip.clone()));
        Some(tip)
    }

    // Packed as tip | (diameter << 8) | (opacity << 20), as for shelf recovery.
    fn duplicate(&mut self, args: u32, name: &str, controls: [i32; 2]) -> Option<()> {
        let kind = args & 255;
        let size = (args >> 8) & 4095;
        let opacity = (args >> 20) as u8;
        if self.imports.len() >= IMPORT_COUNT
            || name.trim().is_empty()
            || name.len() > 180
            || !(1..=2048).contains(&size)
            || opacity == 0
        {
            return None;
        }
        let mut copy = match kind {
            0..=5 => {
                let tool = [
                    Tool::Ink,
                    Tool::Pencil,
                    Tool::Erase,
                    Tool::Glaze,
                    Tool::Smudge,
                    Tool::Blur,
                ][kind as usize];
                let mut studio = Studio::new(Engine::new(1, 1, 1)?);
                studio.choose(tool);
                let preset = studio.brush_snapshot()?;
                ImportedBrush::from_tool_settings(name, &preset).ok()?
            }
            10..=153 => self.material(kind - 10)?.duplicate_named(name, None).ok()?,
            _ => return None,
        };
        copy.preset.size = size as f32;
        copy.preset.opacity = opacity;
        let d = &mut copy.preset.dynamics;
        self.apply(d);
        if controls[0] >= 0 {
            d.stabilizer = controls[0] as f32 / 100.;
        }
        if controls[1] >= 0 {
            d.flow = controls[1] as f32 / 100.;
        }
        if !copy.preset.valid()
            || self.imports.iter().map(|t| t.memory()).sum::<usize>() + copy.memory()
                > 64 * 1024 * 1024
        {
            return None;
        }
        let cost = if copy.is_local_original() {
            copy.memory()
        } else {
            0
        };
        if self.advanced.created_bytes + cost > EXPANDED_LIMIT {
            return None;
        }
        self.imports.push(Arc::new(copy));
        self.material_revision = self.material_revision.wrapping_add(1);
        self.advanced.created_bytes += cost;
        Some(())
    }

    fn create(&mut self, e: &Engine, source: i32, name: &str) -> bool {
        if (4..=7).contains(&source) {
            if self.imports.len() >= IMPORT_COUNT || name.trim().is_empty() {
                return false;
            }
            let Ok(tip) = ImportedBrush::from_shape(name.trim(), (source - 4) as u8, None) else {
                return false;
            };
            let cost = tip.memory();
            if self.advanced.created_bytes + cost > EXPANDED_LIMIT {
                return false;
            }
            self.imports.push(Arc::new(tip));
            self.material_revision = self.material_revision.wrapping_add(1);
            self.advanced.created_bytes += cost;
            return true;
        }
        if self.imports.len() >= IMPORT_COUNT
            || e.quick_mask()
            || e.target() != Target::Pixels
            || e.selected_layers().len() != 1
        {
            return false;
        }
        let method = match source {
            0 => TipSource::Auto,
            1 => TipSource::Alpha,
            2 => TipSource::DarkInk,
            3 => TipSource::Colour,
            _ => return false,
        };
        let Some(snapshot) = e.snapshot() else {
            return false;
        };
        let mut pad = Studio::new(Engine::from_snapshot(snapshot));
        pad.e.selection = e.selection().cloned();
        let [x, y, r, b] = pad.active_bounds();
        let (w, h) = (r.saturating_sub(x), b.saturating_sub(y));
        if !(1..=2048).contains(&w) || !(1..=2048).contains(&h) {
            return false;
        }
        let cost = w * h * if source == 3 { 4 } else { 1 };
        if self.advanced.created_bytes + cost > EXPANDED_LIMIT {
            return false;
        }
        let Ok(pixels) = pad.brush_artwork() else {
            return false;
        };
        let label = if name.trim().is_empty() {
            "自製筆尖"
        } else {
            name.trim()
        };
        let Ok(tip) = ImportedBrush::from_artwork(label, &pixels, method, None) else {
            return false;
        };
        self.imports.push(Arc::new(tip));
        self.material_revision = self.material_revision.wrapping_add(1);
        self.advanced.created_bytes += cost;
        true
    }

    fn export(&mut self, kind: u32, path: &Path, controls: [i32; 2]) -> Option<()> {
        if !path.extension()?.eq_ignore_ascii_case("irbrush") || path.exists() {
            return None;
        }
        let copy = self.portable(kind, controls)?;
        // Only the desktop encoder can authorize a portable original. Avoid
        // any persistent library and never overwrite a different document.
        let mut db = BrushLibrary::open(Path::new(":memory:")).ok()?;
        let id = db.add_local_original(copy).ok()?;
        self.write_originals(&db, &[id], path, false)
    }

    pub(in crate::ffi::workspace) fn portable(
        &mut self,
        kind: u32,
        controls: [i32; 2],
    ) -> Option<ImportedBrush> {
        let tip = self.material(kind.checked_sub(10)?)?;
        if !tip.is_local_original() {
            return None;
        }
        let mut copy = (*tip).clone();
        let d = &mut copy.preset.dynamics;
        self.apply(d);
        if controls[0] >= 0 {
            d.stabilizer = controls[0] as f32 / 100.;
        }
        if controls[1] >= 0 {
            d.flow = controls[1] as f32 / 100.;
        }
        if d.flow == 0. {
            return None;
        }
        Some(copy)
    }

    pub(in crate::ffi::workspace) fn write_originals(
        &self,
        db: &BrushLibrary,
        ids: &[i64],
        path: &Path,
        set: bool,
    ) -> Option<()> {
        let data = db.encode_originals(ids, None).ok()?;
        if data.len() > INPUT_LIMIT || preflight(&data, set).is_err() {
            return None;
        }
        let mut file = std::fs::File::create_new(path).ok()?;
        if file
            .write_all(&data)
            .and_then(|()| file.sync_all())
            .is_err()
        {
            drop(file);
            let _ = std::fs::remove_file(path);
            return None;
        }
        Some(())
    }
}

pub(super) fn action(s: &mut Session, op: u32, arg: i32, text: &str) -> bool {
    let w = &mut s.workspace;
    let b = &mut w.brushes;
    match op {
        940..=942 if (0..8).contains(&arg) => {
            let dst = &mut b.advanced.slots[arg as usize];
            if op == 940 {
                *dst = Some(Slot {
                    basic: b.overrides,
                    stroke: w.controls,
                    detail: b.advanced.edit,
                });
            } else if op == 941 {
                let Some(slot) = *dst else { return false };
                b.overrides = slot.basic;
                w.controls = slot.stroke;
                b.advanced.edit = slot.detail;
                b.advanced.cached = None;
            } else {
                return dst.take().is_some();
            }
            true
        }
        949 => b.duplicate(arg as u32, text, w.controls).is_some(),
        944 => b.create(&s.engine, arg, text),
        945 | 946 => {
            let kind = if arg == -1 {
                None
            } else {
                if !(10..=153).contains(&arg) {
                    return false;
                }
                let Some(tip) = b.resolve(arg as u32 - 10) else {
                    return false;
                };
                if tip.tip_count() == 0 || op == 946 && !tip.is_local_original() {
                    return false;
                }
                Some(arg as u32)
            };
            if op == 945 {
                b.advanced.edit.secondary = kind;
            } else {
                b.advanced.edit.grain = kind;
            }
            b.advanced.cached = None;
            true
        }
        947 => b.export(arg as u32, Path::new(text), w.controls).is_some(),
        948 if (0..=3).contains(&arg) => {
            b.advanced.preview_curve = arg as u32;
            true
        }
        _ => b.advanced.set(op, arg),
    }
}

pub(super) fn preview(s: &Session, kind: u32, size: f32, opacity: u8) -> Option<Vec<u8>> {
    sample_path(s, kind, size, opacity, false)
}

// An A8 mask for a dark list row. Keep brush previews legible at any
// foreground colour and independent of the active document's pixels.
pub(super) fn mark(s: &Session, kind: u32, size: f32) -> Option<Vec<u8>> {
    let data = sample_path(s, kind, size, 255, true)?;
    let alpha: Vec<_> = data.chunks_exact(4).map(|p| p[3]).collect();
    alpha.iter().any(|v| *v != 0).then_some(alpha)
}
fn sample_path(s: &Session, kind: u32, size: f32, opacity: u8, mask: bool) -> Option<Vec<u8>> {
    if !size.is_finite() || size <= 0. || opacity == 0 {
        return None;
    }
    let mut tips = s.workspace.brushes.clone();
    let mut pad = Engine::new(224, 48, 1)?;
    // The isolated pad has the default sRGB profile, even on a wide-gamut page.
    let rgb = if mask {
        [24; 3]
    } else {
        super::super::rgb(s.wheel.value(1))
    };
    let erasing = kind == 2 || (kind >= 10 && tips.resolve(kind - 10)?.preset.tool == Tool::Erase);
    if erasing {
        pad.fill([78, 92, 115, 255]);
    }
    if !mask && (3..=5).contains(&kind) {
        let colors: Vec<u8> = (0..224 * 48)
            .flat_map(|i| {
                if (i % 224) / 16 % 2 == 0 {
                    [218, 147, 85, 255]
                } else {
                    [66, 120, 179, 255]
                }
            })
            .collect();
        pad = Engine::from_rgba(224, 48, &colors)?;
    } else if rgb.iter().all(|&v| v > 235) && !erasing {
        pad.fill([82, 85, 97, 255]);
    }
    let brush = Brush {
        tip: if erasing {
            Tip::Eraser
        } else if kind == 1 {
            Tip::Pencil
        } else {
            Tip::Ink
        },
        rgb,
        opacity,
        diameter: size.clamp(1., 34.),
    };
    let sample = |n: u32| {
        let t = n as f32 / 72.;
        Sample::new(
            20. + 184. * t,
            24. - 6. * (t * std::f32::consts::TAU).sin(),
            // Hardware packets arrive with the host's input curve already
            // applied. Apply it here only to the synthetic preview stroke.
            crate::ffi::gw_pressure(
                0.08 + 0.92 * (t * std::f32::consts::PI).sin(),
                s.workspace.brushes.advanced.preview_curve,
            ),
        )
        .pen(25., 15., n * 9)
    };
    let started = tips.begin_with_fence(
        &mut pad,
        kind,
        brush,
        sample(0),
        s.workspace.controls,
        None,
        Symmetry::default(),
    );
    if started {
        for i in 1..=72 {
            pad.push(sample(i));
        }
        pad.end();
    }
    let mut result = pad.doc().rgba(!mask);
    if mask {
        for pixel in result.chunks_exact_mut(4) {
            if erasing {
                pixel[3] = 255 - pixel[3];
            }
            pixel[3] = pixel[3].saturating_mul(2);
        }
    }
    Some(result)
}
