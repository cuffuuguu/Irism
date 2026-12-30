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
}

fn checksum(b: &ImportedBrush) -> u32 {
    let mut hash = crc32fast::Hasher::new();
    for m in masks(b) {
        hash.update(m.bytes());
    }
    hash.finalize()
}

// Callers have matched frame counts and presence of grain and secondary masks.
// CRC is only an index. A collision cannot discard a different tip.
fn identical(a: &ImportedBrush, b: &ImportedBrush) -> bool {
    a.shapes.len() == b.shapes.len()
        && a.grain.is_some() == b.grain.is_some()
        && a.secondary.is_some() == b.secondary.is_some()
        && masks(a)
            .zip(masks(b))
            .all(|(x, y)| x.size() == y.size() && x.bytes() == y.bytes())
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
        || previous.secondary.is_some() != source.secondary.is_some()
    {
        return Ok(false);
    }
    let mut m = source.mapping.clone();
    let mut preset = source.preset.clone();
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
    fields.remove("speed_stabilization");
    fields.remove("revision_by_speed");
    m.csp = serde_json::from_value(csp).map_err(|_| BrushIssue::Invalid)?;
    Ok(
        key(&original, previous, old.frames, old.grain)?
            == key(&preset, &m, old.frames, old.grain)?,
    )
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
                        if !keep[index] || !matches_v3(&profile, &self.pack.brushes[index])? {
                            continue;
                        }
                        let id = row.get::<_, i64>(0)?;
                        if !identical(&db.get(id)?, &self.pack.brushes[index]) {
                            continue;
                        }
                        if found.is_some() {
                            // An ambiguous legacy projection cannot authorize an update.
                            found = None;
                            break;
                        }
                        found = Some((id, index));
                    }
                    if let Some(hit) = found {
                        pending.push(hit);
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
        for (id, index) in pending {
            if !keep[index] {
                continue;
            }
            if upgrade {
                db.upgrade_profile(id, &self.pack.brushes[index])?;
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

#[cfg(test)]
mod tests {
    use super::*;

    fn stripe(n: u8) -> ImportedBrush {
        let mut tip = ImportedBrush::new("Stripe", BrushFormat::Png);
        tip.shapes
            .push(Mask::new(2, 2, vec![0, 255, n, 0]).unwrap());
        tip
    }

    fn csp_pair() -> (ImportedBrush, ImportedBrush) {
        let mut old = stripe(97);
        old.format = BrushFormat::Sut;
        old.preset.tool = Tool::Water;
        old.preset.dynamics.nib = Nib::Water;
        old.preset.dynamics.build_up = true;
        old.mapping.csp = Some(Default::default());
        old.mapping.controls.csp = Some(CspPaint::default());
        old.grain = Some(Mask::new(2, 2, vec![12, 24, 36, 48]).unwrap());
        let mut new = old.clone();
        new.mapping.csp_icon = Some(104);
        new.mapping.pattern = Some(Default::default());
        new.preset.dynamics.tilt = true;
        new.mapping.controls.follow = true;
        new.mapping.angle_jitter = 0.25;
        (old, new)
    }

    fn installed(brush: ImportedBrush) -> BrushBatch {
        let mut batch = BrushBatch::default();
        assert!(batch.stage_installed_csp(brush).unwrap());
        batch
    }

    #[test]
    fn migration_brushes_upgrade_v3_only_after_confirmation() {
        let mut db = BrushLibrary::open(Path::new(":memory:")).unwrap();
        let (mut old, new) = csp_pair();
        let mut custom = old.controls();
        custom.grain_depth = 0.34;
        old.preset.tip_controls = Some(custom);
        let mut pack = BrushPack::default();
        pack.push(old).unwrap();
        let id = db.add_pack(&pack).unwrap()[0];
        let mut user = db.get(id).unwrap();
        let mut controls = user.controls();
        controls.csp.as_mut().unwrap().density = 0.23;
        user.preset.tip_controls = Some(controls);
        db.update_csp(&user).unwrap();
        let before = db.catalogue().unwrap();
        assert_eq!(installed(new.clone()).commit(&mut db).unwrap(), 0);
        assert!(db.get(id).unwrap().mapping.pattern.is_none());
        assert_eq!(
            installed(new.clone())
                .commit_with_upgrades(&mut db)
                .unwrap(),
            (0, 1)
        );
        let upgraded = db.get(id).unwrap();
        assert_eq!(upgraded.preset.library_id, Some(id));
        assert_eq!(upgraded.preset.name, user.preset.name);
        assert_eq!(upgraded.controls(), controls);
        assert_eq!(upgraded.mapping.csp_icon, Some(104));
        assert!(upgraded.mapping.pattern.is_some());
        assert!(identical(&upgraded, &user));
        assert_eq!(db.preview(id).unwrap(), upgraded.preview());
        assert!(!Arc::ptr_eq(&before, &db.catalogue().unwrap()));
        assert_eq!(
            installed(new).commit_with_upgrades(&mut db).unwrap(),
            (0, 0)
        );
        assert_eq!(db.list().unwrap().len(), 1);
    }

    #[test]
    fn migration_brushes_never_upgrade_different_names_settings_or_masks() {
        for case in 0..5 {
            let mut db = BrushLibrary::open(Path::new(":memory:")).unwrap();
            let (old, mut new) = csp_pair();
            let mut pack = BrushPack::default();
            pack.push(old.clone()).unwrap();
            let id = db.add_pack(&pack).unwrap()[0];
            match case {
                0 => new.preset.name = "Other".into(),
                1 => new.preset.dynamics.spacing = 0.92,
                2 => new.shapes[0] = Mask::new(2, 2, vec![0, 255, 98, 0]).unwrap(),
                3 => new.grain = Some(Mask::new(2, 2, vec![12, 24, 36, 49]).unwrap()),
                _ => new.mapping.controls.csp.as_mut().unwrap().amount = 0.31,
            }
            assert_eq!(
                installed(new).commit_with_upgrades(&mut db).unwrap(),
                (1, 0)
            );
            let unchanged = db.get(id).unwrap();
            assert!(unchanged.mapping.pattern.is_none());
            assert!(identical(&old, &unchanged));
        }
    }

    #[test]
    fn migration_brushes_mixed_upgrade_and_add_roll_back_together() {
        let mut db = BrushLibrary::open(Path::new(":memory:")).unwrap();
        let (old, new) = csp_pair();
        let mut pack = BrushPack::default();
        pack.push(old).unwrap();
        let id = db.add_pack(&pack).unwrap()[0];
        let pixels = db.preview(id).unwrap();
        db.0.execute_batch(
            "CREATE TEMP TRIGGER fail_insert BEFORE INSERT ON brush
            BEGIN SELECT RAISE(ABORT,'test'); END;",
        )
        .unwrap();
        let mut batch = installed(new);
        batch.stage(stripe(44)).unwrap();
        assert!(batch.commit_with_upgrades(&mut db).is_err());
        assert!(db.get(id).unwrap().mapping.pattern.is_none());
        assert_eq!(db.preview(id).unwrap(), pixels);
        assert_eq!(db.list().unwrap().len(), 1);
    }

    #[test]
    fn migration_brushes_compare_complete_masks_and_dynamics() {
        let mut db = BrushLibrary::open(Path::new(":memory:")).unwrap();
        let first = stripe(63);
        let mut batch = BrushBatch::default();
        assert!(batch.stage(first.clone()).unwrap());
        let mut renamed = first.clone();
        renamed.preset.name = "Alias".to_owned();
        assert!(!batch.stage(renamed).unwrap());
        let mut different = first.clone();
        different.preset.dynamics.spacing = 0.5;
        assert!(batch.stage(different).unwrap());
        assert!(
            batch
                .stage(first.with_secondary(&stripe(20), "Dual").unwrap())
                .unwrap()
        );
        assert!(
            batch
                .stage(first.with_secondary(&stripe(21), "Dual").unwrap())
                .unwrap()
        );
        assert_eq!(batch.commit(&mut db).unwrap(), 4);
        let mut next = BrushBatch::default();
        next.stage(first).unwrap();
        next.stage(stripe(64)).unwrap();
        assert_eq!(next.commit(&mut db).unwrap(), 1);
        assert_eq!(db.list().unwrap().len(), 5);
    }

    #[test]
    fn migration_brushes_roll_back_the_whole_transaction_on_insert_failure() {
        let mut db = BrushLibrary::open(Path::new(":memory:")).unwrap();
        db.0.execute_batch(
            "CREATE TEMP TRIGGER stop_second BEFORE INSERT ON brush
            WHEN (SELECT count(*) FROM brush)>0 BEGIN SELECT RAISE(ABORT,'test'); END;",
        )
        .unwrap();
        let mut batch = BrushBatch::default();
        batch.stage(stripe(11)).unwrap();
        batch.stage(stripe(12)).unwrap();
        assert!(batch.commit(&mut db).is_err());
        assert!(db.list().unwrap().is_empty());
        let count: i64 =
            db.0.query_row("SELECT count(*) FROM mask", [], |row| row.get(0))
                .unwrap();
        assert_eq!(count, 0);
    }
}
