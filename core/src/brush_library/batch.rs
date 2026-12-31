//! Staging never creates a database. Match effective settings and actual
//! bitmap bytes, ignoring file names, library IDs and format annotations.
use super::*;
use std::collections::HashMap;

#[derive(Default)]
pub struct BrushBatch {
    pack: BrushPack,
    groups: HashMap<Vec<u8>, HashMap<u32, Vec<usize>>>,
    // Only native profile imports may refresh the older projection.
    installed: HashMap<String, Vec<usize>>,
}

fn key(preset: &StoredBrush, mapping: &Mapping, frames: usize, grain: bool) -> Result<Vec<u8>> {
    let mut material = mapping.clone();
    material.notices.clear();
    material.csp_icon = None;
    material.installed_schema = None;
    material.collection = None;
    material.controls = preset.tip_controls.unwrap_or(mapping.controls);
    serde_json::to_vec(&(
        preset.tool,
        preset.size,
        preset.opacity,
        preset.dynamics,
        material,
        frames,
        grain,
    ))
    .map_err(|_| BrushIssue::Invalid)
}

fn masks(b: &ImportedBrush) -> impl Iterator<Item = &Mask> {
    b.shapes
        .iter()
        .chain(b.grain.iter())
        .chain(b.secondary.iter())
        .chain(b.dual_frames.iter())
        .chain(b.dual_grain.iter())
}

fn checksum(b: &ImportedBrush) -> u32 {
    let mut hash = crc32fast::Hasher::new();
    for m in masks(b) {
        hash.update(m.bytes());
        if let Some(inks) = m.inks() {
            hash.update(inks)
        }
    }
    hash.finalize()
}

// Callers have matched frame counts and presence of grain and secondary masks.
// CRC is only an index. A collision cannot discard a different tip.
fn identical(a: &ImportedBrush, b: &ImportedBrush) -> bool {
    a.shapes.len() == b.shapes.len()
        && a.grain.is_some() == b.grain.is_some()
        && a.secondary.is_some() == b.secondary.is_some()
        && a.dual_frames.len() == b.dual_frames.len()
        && a.dual_grain.is_some() == b.dual_grain.is_some()
        && masks(a)
            .zip(masks(b))
            .all(|(x, y)| x.size() == y.size() && x.bytes() == y.bytes() && x.inks() == y.inks())
}

/// Compare the representation emitted by the previous local-profile decoder.
/// It had the CSP watercolour mapping but no icon, pattern, paper edge,
/// ribbon, scatter, speed switch or independent secondary stamp stream.
/// Reconstruct only fields that decoder derived differently. Leave old
/// pressure curves, source mixing, brush size and other dynamics in the key.
fn matches_v3(old: &Record, source: &ImportedBrush) -> Result<bool> {
    let previous = &old.mapping;
    if old.format != BrushFormat::Sut
        || source.format != BrushFormat::Sut
        || previous.csp.is_none()
        || previous.pattern.is_some()
        || previous.csp_icon.is_some()
        || previous.dual.is_some()
        || previous.spray.is_some()
        || previous.ribbon.is_some()
        || previous.edge.is_some()
        || source.mapping.pattern.is_none()
        || source.mapping.csp.is_none()
        || source.preset.name != old.preset.name
        || old.frames != source.shapes.len()
        || old.grain != source.grain.is_some()
        || !source.dual_frames.is_empty()
        || source.dual_grain.is_some()
        || previous.secondary.is_some() != source.secondary.is_some()
    {
        return Ok(false);
    }
    let mut m = source.mapping.clone();
    let mut preset = source.preset.clone();
    if source.mapping.installed_schema==Some(3){preset.dynamics.feel.antialias=2;}
    let mut original = old.preset.clone();
    // Compare only immutable import controls, never the artist's overrides.
    original.tip_controls = None;
    preset.tip_controls = None;
    let pattern = serde_json::to_value(m.pattern.take()).map_err(|_| BrushIssue::Invalid)?;
    m.spray = None;
    m.edge = None;
    m.ribbon = None;
    m.controls.follow = false;
    m.controls.random_tips = false;
    m.angle_jitter = 0.;
    m.size_jitter = 0.;
    if !source.shapes.is_empty() {
        m.controls.reverse_x = pattern["flip"][0].as_u64().unwrap_or_default() != 0;
        m.controls.reverse_y = pattern["flip"][1].as_u64().unwrap_or_default() != 0;
    }
    preset.dynamics.tilt = false;
    if source.grain.is_some() && preset.tool != Tool::Erase {
        preset.dynamics.build_up = preset.tool == Tool::Water;
    }
    if let Some(settings) = m.dual.take() {
        if source.secondary.is_some() {
            let dual = serde_json::to_value(settings).map_err(|_| BrushIssue::Invalid)?;
            m.secondary = Some(dual::Geometry {
                aspect: (dual["thickness"].as_f64().ok_or(BrushIssue::Invalid)? as f32)
                    .clamp(0.05, 1.),
                flip_x: dual["flip"][0].as_u64().unwrap_or_default() != 0,
                flip_y: dual["flip"][1].as_u64().unwrap_or_default() != 0,
            });
            m.controls.dual_depth = dual["flow"].as_f64().ok_or(BrushIssue::Invalid)? as f32;
            m.controls.dual_angle = (m.controls.dual_angle - preset.dynamics.angle) % 360.;
        } else {
            m.controls.dual_depth = 1.;
            m.controls.dual_angle = 0.;
            m.controls.dual_scale = 1.;
        }
    }
    let mut csp = serde_json::to_value(&m.csp).map_err(|_| BrushIssue::Invalid)?;
    let fields = csp.as_object_mut().ok_or(BrushIssue::Invalid)?;
    for field in [
        "speed_stabilization",
        "revision_by_speed",
        "revision_by_view_scale",
        "taper_by_speed",
        "flow",
        "flow_jitter",
        "opacity_jitter",
        "adjust_flow",
        "thickness",
        "interval",
        "extended_spacing",
        "size_motion",
        "flow_motion",
        "opacity_motion",
        "perceptual_level",
        "blur_unit",
        "continuous",
        "dual_continuous",
    ] {
        fields.remove(field);
    }
    m.csp = serde_json::from_value(csp).map_err(|_| BrushIssue::Invalid)?;
    Ok(
        key(&original, previous, old.frames, old.grain)?
            == key(&preset, &m, old.frames, old.grain)?,
    )
}

// Only these fields were absent from the 0.0.1 CSP projection. Later
// importers omit individual inactive channels too, so never discard a single
// difference in isolation. Test the *whole* old field set and require that
// its other controls, pressure curves, tip images and paper still match.
const AFTER_001: [&str; 7] = [
    "flow", "flow_jitter", "opacity_jitter", "adjust_flow",
    "thickness", "interval", "extended_spacing",
];

fn public_preview_schema(mapping: &Mapping) -> bool {
    use BrushNotice::*;
    mapping.installed_schema.is_none()
        && mapping.csp_icon.is_some()
        && mapping.size_jitter == 0.
        && mapping.notices.iter().all(|n| matches!(n,
            DualMissing | DualMultiply | DualScatter | Texture | Colour | Wet |
            Scatter | Size | Spacing | Mixer | Opacity | Flow | Pose |
            Roundness | Noise | Flip | Blend | TextureDynamics | Control
        ))
        && mapping.csp.as_ref().is_some_and(|settings| {
            serde_json::to_value(settings).ok().is_some_and(|c| {
                c.is_object() && AFTER_001.iter().all(|k| c.get(*k).is_none())
            })
        })
}

// The immediately preceding Windows importer recorded the CSP icon and
// controls, but read only embedded previews. Admit upgrades only when the
// current scan supplies each original material's exact former preview.
// Never match by name, the icon, or a checksum alone.
fn matches_preview_import(old: &Record, source: &ImportedBrush) -> Result<bool> {
    let previous = &old.mapping;
    if source.format != BrushFormat::Sut
        || old.format != BrushFormat::Sut
        || !matches!(source.mapping.installed_schema,Some(2|3))
        || previous.installed_schema.is_some()
        || previous.csp_icon.is_none()
        || previous.csp_icon != source.mapping.csp_icon
        || previous.csp.is_none()
        || source.mapping.csp.is_none()
        || old.preset.name != source.preset.name
        || old.frames != source.shapes.len()
        || old.grain != source.grain.is_some()
    {
        return Ok(false);
    }
    let normalized = |preset: &StoredBrush, mapping: &Mapping| -> Result<serde_json::Value> {
        let mut preset = preset.clone();
        if mapping.installed_schema==Some(3){preset.dynamics.feel.antialias=2;}
        preset.tip_controls = None;
        if let Some(raw)=mapping.legacy_diameter {
            preset.size=raw.clamp(0.25,2048.);
        }
        let mut value: serde_json::Value =
            serde_json::from_slice(&key(&preset, mapping, old.frames, old.grain)?)
                .map_err(|_| BrushIssue::Invalid)?;
        let m = &mut value[4];
        if let Some(spray)=m.get_mut("spray").and_then(|v|v.as_object_mut()){
            if let Some(raw)=mapping.legacy_diameter { spray.insert("source_width".into(), serde_json::json!(raw)); }
            if let Some(raw)=mapping.legacy_particle { spray.insert("size".into(), serde_json::json!(raw)); }
        }
        // These properties did not exist in the older representation. All
        // other settings, including each saved pressure point, must match.
        if let Some(c) = m.get_mut("csp").and_then(|v| v.as_object_mut()) {
            for field in [
                "revision_by_view_scale",
                "taper_by_speed",
                "size_motion",
                "flow_motion",
                "opacity_motion",
                "continuous",
                "dual_continuous",
                "perceptual_level",
                "blur_unit",
            ] {
                c.remove(field);
            }
            for field in ["thickness", "interval"] {
                if let Some(channel) = c.get_mut(field).and_then(|v| v.as_object_mut()) {
                    channel.remove("motion");
                    // A tilt/speed-only channel used to be absent altogether.
                    if channel.len() == 3
                        && channel.get("minimum").and_then(|v| v.as_f64()) == Some(1.)
                        && channel.get("random_minimum").and_then(|v| v.as_f64()) == Some(1.)
                        && channel
                            .get("curve")
                            .and_then(|v| v.as_array())
                            .is_some_and(|v| v.is_empty())
                    {
                        c.remove(field);
                    }
                }
            }
        }
        for path in [
            "/spray/density_channel",
            "/spray/size_channel",
            "/pattern/density",
            "/dual/size_curve",
            "/dual/flow_curve",
            "/dual/aspect_curve",
            "/dual/interval_curve",
            "/dual/spray/size_curve",
            "/dual/spray/density_curve",
        ] {
            if let Some(channel) = m.pointer_mut(path).and_then(|v| v.as_object_mut()) {
                channel.remove("motion");
            }
        }
        if let Some(pattern) = m.get_mut("pattern").and_then(|v| v.as_object_mut()) {
            for k in ["per_plot", "pen_direction", "pen_twist", "horizontal_thickness", "thickness_overflow"] { pattern.remove(k); }
        }
        if let Some(dual) = m.get_mut("dual").and_then(|v| v.as_object_mut()) {
            for k in [
                "darken",
                "rgb",
                "order",
                "texture",
                "additional",
                "ribbon",
                "azimuth",
                "twist",
            ] {
                dual.remove(k);
            }
        }
        Ok(value)
    };
    let prior = normalized(&old.preset, previous)?;
    let mut now = normalized(&source.preset, &source.mapping)?;
    if prior == now {
        return Ok(true);
    }
    if !public_preview_schema(previous) {
        return Ok(false);
    }
    // Project the incoming record back to what 0.0.1 read. Keep every
    // control the old decoder actually read, including scalar flow pressure.
    let Some(c) = now[4].get_mut("csp").and_then(|v| v.as_object_mut()) else {
        return Ok(false);
    };
    for key in AFTER_001 {
        c.remove(key);
    }
    now[4]["size_jitter"] = serde_json::json!(0.0);
    Ok(prior == now)
}

fn matches_previous_materials(old: &ImportedBrush, new: &ImportedBrush) -> bool {
    if old.shapes.len() != new.shapes.len()
        || old.grain.is_some() != new.grain.is_some()
        || old.secondary.is_some() != new.secondary.is_some()
        || old.dual_grain.is_some()
        || !old.dual_frames.is_empty()
        || (!new.dual_frames.is_empty()
            && !old.notices().contains(&BrushNotice::DualFirstTip)
            && !(old.partial && public_preview_schema(&old.mapping)))
    {
        return false;
    }
    let legacy = old.shapes.iter().chain(&old.grain).chain(&old.secondary);
    let current = new.shapes.iter().chain(&new.grain).chain(&new.secondary);
    legacy.zip(current).all(|(prior, next)| {
        (prior.size() == next.size()
            && prior.bytes() == next.bytes()
            && prior.inks() == next.inks())
            || next.matches_legacy_preview(prior)
    })
}

/// RC7 decoded these exact same pixels, but all primary nibs used medium
/// anti-aliasing. Only an explicit installed-profile refresh can migrate
/// those rows. A user edit to any other parameter disqualifies the match.
fn matches_before_antialias(old:&Record,new:&ImportedBrush)->Result<bool>{
    if old.format!=BrushFormat::Sut || new.format!=BrushFormat::Sut
        || old.mapping.installed_schema!=Some(2) || new.mapping.installed_schema!=Some(3)
        || old.preset.name!=new.preset.name || old.mapping.csp_icon!=new.mapping.csp_icon
        || old.preset.dynamics.feel.antialias!=2 || new.preset.dynamics.feel.antialias==2
        || old.mapping.csp.is_none() || new.mapping.csp.is_none(){
        return Ok(false);
    }
    let mut previous=old.preset.clone();
    let mut projected=new.preset.clone();
    previous.tip_controls=None;
    projected.tip_controls=None;
    projected.dynamics.feel.antialias=2;
    Ok(key(&previous,&old.mapping,old.frames,old.grain)?
        ==key(&projected,&new.mapping,new.shapes.len(),new.grain.is_some())?)
}

impl BrushBatch {
    pub fn len(&self) -> usize {
        self.pack.brushes.len()
    }
    pub fn is_empty(&self) -> bool {
        self.pack.brushes.is_empty()
    }

    /// Opt in only for the local .todb reader. Ordinary file imports never
    /// rewrite records, even when their names happen to match a CSP preset.
    pub fn stage_installed_csp(&mut self, brush: ImportedBrush) -> Result<bool> {
        if brush.format != BrushFormat::Sut {
            return Err(BrushIssue::Invalid);
        }
        let name = brush.preset.name.clone();
        let index = self.len();
        let added = self.stage(brush)?;
        if added {
            self.installed.entry(name).or_default().push(index);
        }
        Ok(added)
    }

    /// Returns false for duplicate paint behaviour, even across named packs.
    pub fn stage(&mut self, brush: ImportedBrush) -> Result<bool> {
        if !brush.valid() {
            return Err(BrushIssue::Invalid);
        }
        let profile = key(
            &brush.preset,
            &brush.mapping,
            brush.shapes.len(),
            brush.grain.is_some(),
        )?;
        let hash = checksum(&brush);
        if self
            .groups
            .get(&profile)
            .and_then(|g| g.get(&hash))
            .is_some_and(|indices| {
                indices
                    .iter()
                    .any(|&i| identical(&brush, &self.pack.brushes[i]))
            })
        {
            return Ok(false);
        }
        let index = self.len();
        if index >= MAX_PRESETS || brush.memory() > MAX_BITMAPS - self.pack.bytes {
            return Err(BrushIssue::TooLarge);
        }
        self.pack.push(brush)?;
        self.groups
            .entry(profile)
            .or_default()
            .entry(hash)
            .or_default()
            .push(index);
        Ok(true)
    }

    /// Match under the same SQLite write reservation as the eventual insert.
    /// A concurrent importer cannot race the comparison. No row is replaced.
    pub fn commit(self, db: &mut BrushLibrary) -> Result<usize> {
        self.commit_impl(db, false).map(|(added, _)| added)
    }

    /// Explicit profile re-import. Counts new rows and in-place upgrades
    /// separately. Both operations commit or roll back together.
    pub fn commit_with_upgrades(self, db: &mut BrushLibrary) -> Result<(usize, usize)> {
        self.commit_impl(db, true)
    }

    fn commit_impl(mut self, db: &mut BrushLibrary, upgrade: bool) -> Result<(usize, usize)> {
        if self.is_empty() {
            return Ok((0, 0));
        }
        let tx =
            rusqlite::Transaction::new_unchecked(&db.0, rusqlite::TransactionBehavior::Immediate)?;
        let mut keep = vec![true; self.len()];
        let mut pending = Vec::new();
        {
            let mut q = tx.prepare("SELECT id, profile FROM brush")?;
            let mut rows = q.query([])?;
            while let Some(row) = rows.next()? {
                let profile = Record::parse(&row.get::<_, Vec<u8>>(1)?)?;
                if let Some(candidates) = self.installed.get(&profile.preset.name) {
                    let mut found = None;
                    for &index in candidates {
                        if !keep[index] {
                            continue;
                        }
                        let incoming = &self.pack.brushes[index];
                        let previous = matches_preview_import(&profile, incoming)?;
                        if !previous && !matches_v3(&profile, incoming)? && !matches_before_antialias(&profile,incoming)? {
                            continue;
                        }
                        let id = row.get::<_, i64>(0)?;
                        let prior = db.get(id)?;
                        let same = identical(&prior, incoming);
                        if !same && !(previous && matches_previous_materials(&prior, incoming)) {
                            continue;
                        }
                        if found.is_some() {
                            // An ambiguous legacy projection cannot authorize an update.
                            found = None;
                            break;
                        }
                        found = Some((id, index, !same));
                    }
                    if let Some(hit) = found {
                        pending.push(hit);
                        continue;
                    }
                }
                let mut preset = profile.preset;
                if profile.format == BrushFormat::Sut
                    && profile.mapping.csp.is_some()
                    && self.installed.contains_key(&preset.name)
                {
                    // A pre-existing material override belongs to the artist;
                    // it does not distinguish the re-imported source preset.
                    preset.tip_controls = None;
                }
                let k = key(&preset, &profile.mapping, profile.frames, profile.grain)?;
                let Some(group) = self.groups.get_mut(&k) else {
                    continue;
                };
                let existing = db.get(row.get(0)?)?;
                let hash = checksum(&existing);
                let Some(matches) = group.get_mut(&hash) else {
                    continue;
                };
                if let Some(pos) = matches
                    .iter()
                    .position(|&i| identical(&existing, &self.pack.brushes[i]))
                {
                    keep[matches.swap_remove(pos)] = false;
                    if matches.is_empty() {
                        group.remove(&hash);
                    }
                    if group.is_empty() {
                        self.groups.remove(&k);
                    }
                    if self.groups.is_empty() {
                        return Ok((0, 0));
                    }
                }
            }
        }
        let mut upgraded = 0;
        // Duplicated old rows may belong to separate artists' variants.
        // Never choose a destination by an arbitrary SQL iteration order.
        let mut owners = vec![0usize; keep.len()];
        for &(_, index, _) in &pending {
            owners[index] += 1;
        }
        for (id, index, refresh_masks) in pending {
            if !keep[index] || owners[index] != 1 {
                continue;
            }
            if upgrade {
                db.upgrade_profile(id, &self.pack.brushes[index], refresh_masks)?;
                upgraded += 1;
            }
            keep[index] = false;
        }
        let mut retained = keep.into_iter();
        self.pack.brushes.retain(|_| retained.next().unwrap());
        BrushLibrary::write_pack(tx, &self.pack, |_, _| true)?
            .map(|ids| (ids.len(), upgraded))
            .ok_or(BrushIssue::Storage)
    }
}
