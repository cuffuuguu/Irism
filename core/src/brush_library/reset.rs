//! One reversible, workspace-local checkpoint. Material rows and their masks
//! stay in SQLite. Companion settings use a durable outbox until the host
//! has synced its preference files, including after an interrupted shutdown.
use super::*;
use rusqlite::{OptionalExtension, TransactionBehavior};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrushReset {
    Current(Option<i64>),
    Builtins,
    Imports,
    Factory,
    Restore,
}

pub enum BrushResetChange {
    Current(Option<StoredBrush>),
    Builtins(Vec<StoredBrush>),
    Removed(BTreeSet<i64>),
    Factory,
    Restore(Vec<u8>),
}

const BACKUP: &str = "
CREATE TABLE IF NOT EXISTS irism_undo(id INTEGER PRIMARY KEY, state BLOB NOT NULL, tips INTEGER NOT NULL, masks INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS irism_undo_brush(g INTEGER, id INTEGER, profile BLOB NOT NULL, preview BLOB NOT NULL, PRIMARY KEY(g,id));
CREATE TABLE IF NOT EXISTS irism_undo_mask(g INTEGER, brush INTEGER, frame INTEGER, width INTEGER,height INTEGER,data BLOB NOT NULL, PRIMARY KEY(g,brush,frame));
CREATE TABLE IF NOT EXISTS irism_pending(id INTEGER PRIMARY KEY CHECK(id=1), state BLOB NOT NULL);";

impl BrushLibrary {
    pub fn remove_with_settings(&mut self,id:i64,state:&[u8])->Result<()> {
        if state.is_empty() || state.len()>24*MIB{return Err(BrushIssue::Invalid)}
        let tx=self.0.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute_batch(BACKUP)?;
        tx.execute("INSERT INTO irism_pending VALUES(1,?)",[state])?;
        if tx.execute("DELETE FROM brush WHERE id=?",[id])?!=1{return Err(BrushIssue::Storage)}
        tx.commit()?;
        Ok(())
    }

    // Old installations seeded the original ten tips as a single contiguous
    // block. Match the original tool, dynamics and slot, not the visible name.
    // Later copies of a factory tip can inherit its collection string.
    pub(super) fn tag_legacy(db: &Connection, stock: &BrushPack) -> Result<()> {
        let mut candidates = BTreeMap::<i64, Vec<(i64, usize, Record)>>::new();
        let mut q = db.prepare("SELECT id,profile FROM brush ORDER BY id")?;
        let mut rows = q.query([])?;
        while let Some(row) = rows.next()? {
            let id: i64 = row.get(0)?;
            let mut r = Record::parse(&row.get::<_, Vec<u8>>(1)?)?;
            if r.format != BrushFormat::Irism
                || !r.mapping.created_here
                || r.mapping.collection.as_deref() != Some("Irism Essentials")
                || r.mapping.secondary.is_some()
                || r.mapping.stock_slot.is_some()
                || r.preset.tip_controls.is_some()
            {
                continue;
            }
            if let Some(i) = stock.brushes.iter().take(10).position(|b| {
                b.preset.tool == r.preset.tool
                    && b.preset.size == r.preset.size
                    && b.preset.dynamics == r.preset.dynamics
                    && b.preset.opacity == r.preset.opacity
            }) {
                let base = id - i as i64;
                if base > 0 {
                    r.mapping.stock_slot = Some(i as u8);
                    candidates.entry(base).or_default().push((id, i, r));
                }
            }
        }
        drop(rows);
        drop(q);
        if let Some((start, group)) = candidates
            .into_iter()
            .max_by_key(|(start, rows)| (rows.len(), std::cmp::Reverse(*start)))
        {
            if group.len() > 1 || start == 1 {
                for (id, _, record) in group {
                    db.execute(
                        "UPDATE brush SET profile=? WHERE id=?",
                        params![record.bytes()?, id],
                    )?;
                }
            }
        }
        Ok(())
    }

    fn backup_table(&self, name: &str) -> Result<bool> {
        Ok(self.0.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?)",
            [name],
            |r| r.get(0),
        )?)
    }
    pub fn has_brush_backup(&self) -> Result<bool> {
        Ok(self.backup_table("irism_undo")?
            && self
                .0
                .query_row("SELECT EXISTS(SELECT 1 FROM irism_undo)", [], |r| r.get(0))?)
    }
    pub fn pending_brush_settings(&self) -> Result<Option<Vec<u8>>> {
        if !self.backup_table("irism_pending")? {
            return Ok(None);
        }
        Ok(self
            .0
            .query_row("SELECT state FROM irism_pending WHERE id=1", [], |r| {
                r.get(0)
            })
            .optional()?)
    }
    pub fn synced_brush_settings(&self, data: &[u8]) -> Result<()> {
        if self
            .0
            .execute("DELETE FROM irism_pending WHERE id=1 AND state=?", [data])?
            != 1
        {
            return Err(BrushIssue::Storage);
        }
        Ok(())
    }

    fn restore_tip(&self, id: i64, stock: &BrushPack) -> Result<StoredBrush> {
        let mut r = self.record(id)?;
        if let Some(slot) = r.mapping.stock_slot {
            let b = stock
                .brushes
                .get(slot as usize)
                .ok_or(BrushIssue::Invalid)?;
            if r.format != BrushFormat::Irism || !r.mapping.created_here {
                return Err(BrushIssue::Invalid);
            }
            r.preset = b.preset.clone();
            r.mapping = b.mapping.clone();
            r.frames = b.shapes.len();
            r.partial = false;
            r.grain = b.grain.is_some();
            r.paint_override = None;
            self.0.execute("DELETE FROM mask WHERE brush=?", [id])?;
            Self::write_masks(&self.0, id, b)?;
        }
        // Imported and custom tips revert to their own source settings.
        r.paint_override = None;
        self.0.execute(
            "UPDATE brush SET profile=? WHERE id=?",
            params![r.bytes()?, id],
        )?;
        let fresh = self.get(id)?;
        self.0.execute(
            "UPDATE brush SET preview=? WHERE id=?",
            params![fresh.preview(), id],
        )?;
        Ok(fresh.preset)
    }

    pub fn reset_brushes(
        &mut self,
        lang: Lang,
        op: BrushReset,
        before: &[u8],
        update: impl FnOnce(BrushResetChange) -> Result<Vec<u8>>,
    ) -> Result<Vec<u8>> {
        if before.is_empty() || before.len() > 24 * MIB {
            return Err(BrushIssue::Invalid);
        }
        self.install_essentials(lang)?;
        let tx = rusqlite::Transaction::new_unchecked(&self.0, TransactionBehavior::Immediate)?;
        tx.execute_batch(BACKUP)?;
        if self.pending_brush_settings()?.is_some() {
            return Err(BrushIssue::Storage);
        }
        let old: i64 = tx.query_row("SELECT COALESCE(MAX(id),0) FROM irism_undo", [], |r| {
            r.get(0)
        })?;
        let new = 1 - old;
        let count = tx.execute(
            "INSERT INTO irism_undo_brush SELECT ?,id,profile,preview FROM brush",
            [new],
        )?;
        let masks = tx.execute(
            "INSERT INTO irism_undo_mask SELECT ?,brush,frame,width,height,data FROM mask",
            [new],
        )?;
        tx.execute(
            "INSERT INTO irism_undo VALUES(?,?,?,?)",
            params![new, before, count as i64, masks as i64],
        )?;
        let stock = || essentials::essentials(lang);
        let result = match op {
            BrushReset::Restore => {
                let (saved, nt, nm): (Vec<u8>, i64, i64) = tx.query_row(
                    "SELECT state,tips,masks FROM irism_undo WHERE id=?",
                    [old],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )?;
                tx.execute("DELETE FROM brush", [])?;
                let tips = tx.execute(
                    "INSERT INTO brush SELECT id,profile,preview FROM irism_undo_brush WHERE g=?",
                    [old],
                )?;
                let planes=tx.execute("INSERT INTO mask SELECT brush,frame,width,height,data FROM irism_undo_mask WHERE g=?",[old])?;
                if (nt, nm) != (tips as i64, planes as i64) {
                    return Err(BrushIssue::Invalid);
                }
                for tip in self.catalogue()?.iter() {
                    self.get(tip.id)?;
                }
                BrushResetChange::Restore(saved)
            }
            BrushReset::Current(id) => BrushResetChange::Current(match id {
                Some(id) => Some(self.restore_tip(id, &stock()?)?),
                None => None,
            }),
            BrushReset::Factory => {
                tx.execute("DELETE FROM brush", [])?;
                Self::insert_pack(&tx, &stock()?, |_, _| true)?.ok_or(BrushIssue::Storage)?;
                BrushResetChange::Factory
            }
            BrushReset::Builtins | BrushReset::Imports => {
                let mut slots = BTreeMap::new();
                let mut imports = BTreeSet::new();
                {
                    let mut q = tx.prepare("SELECT id,profile FROM brush")?;
                    let mut rows = q.query([])?;
                    while let Some(row) = rows.next()? {
                        let id: i64 = row.get(0)?;
                        let r = Record::parse(&row.get::<_, Vec<u8>>(1)?)?;
                        if let Some(slot) = r.mapping.stock_slot {
                            if slots.insert(slot, id).is_some() {
                                return Err(BrushIssue::Invalid);
                            }
                        } else if r.format != BrushFormat::Irism && !r.mapping.paired_here {
                            imports.insert(id);
                        }
                    }
                }
                if op == BrushReset::Imports {
                    if imports.is_empty() {
                        return Err(BrushIssue::MissingTip);
                    }
                    for &id in &imports {
                        self.remove(id)?;
                    }
                    BrushResetChange::Removed(imports)
                } else {
                    let stock = stock()?;
                    let mut presets = vec![];
                    let mut missing = BrushPack::default();
                    for (i, b) in stock.brushes.iter().enumerate() {
                        if let Some(&id) = slots.get(&(i as u8)) {
                            presets.push(self.restore_tip(id, &stock)?);
                        } else {
                            missing.push(b.clone())?;
                        }
                    }
                    for id in
                        Self::insert_pack(&tx, &missing, |_, _| true)?.ok_or(BrushIssue::Storage)?
                    {
                        presets.push(self.get(id)?.preset);
                    }
                    BrushResetChange::Builtins(presets)
                }
            }
        };
        let after = update(result)?;
        if after.is_empty() || after.len() > 24 * MIB {
            return Err(BrushIssue::Invalid);
        }
        for sql in [
            "DELETE FROM irism_undo WHERE id=?",
            "DELETE FROM irism_undo_brush WHERE g=?",
            "DELETE FROM irism_undo_mask WHERE g=?",
        ] {
            tx.execute(sql, [old])?;
        }
        tx.execute("INSERT INTO irism_pending VALUES(1,?)", [&after])?;
        tx.commit()?;
        Ok(after)
    }
}
