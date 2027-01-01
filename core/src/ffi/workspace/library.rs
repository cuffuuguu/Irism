//! Private workflow shelf. The active stage never changes the current brush.
use super::{
    Session,
    brushes::{Brushes, Slot},
};
use crate::{BrushLibrary, BrushPack};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::{path::Path, sync::Arc};

const STAGES: usize = 8;
const PER_STAGE: usize = 16;
const APP_ID: i32 = 0x49525337;
const MIB: usize = 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Favorite {
    kind: u32,
    diameter: u32,
    opacity: u8,
    settings: Slot,
}

#[derive(Default)]
pub(super) struct State {
    active: u32,
    stage: usize,
    favorites: [Vec<Favorite>; STAGES],
    revision: i64,
    cached_revision: u64,
    ids: Vec<i64>,
    profile_path: Option<std::path::PathBuf>,
}

#[derive(Serialize, Deserialize)]
struct Saved {
    version: u8,
    stage: usize,
    favorites: [Vec<Favorite>; STAGES],
    settings: Slot,
    slots: [Option<Slot>; 8],
    custom_bytes: usize,
    ids: Vec<i64>,
}

impl Favorite {
    fn valid(&self, b: &Brushes) -> bool {
        (self.kind <= 5 || self.kind >= 10 && b.name(self.kind - 10).is_some())
            && (1..=2048).contains(&self.diameter)
            && self.opacity != 0
            && self.settings.valid(b)
    }
}

pub(super) fn replaced(s: &mut Session) {
    for stage in &mut s.workspace.library.favorites {
        stage.retain_mut(|f| {
            f.settings.forget(None);
            !(20..148).contains(&f.kind)
        });
    }
}

fn remove(s: &mut Session, kind: u32) {
    s.workspace.brushes.delete_tip(kind);
    for stage in &mut s.workspace.library.favorites {
        stage.retain_mut(|f| {
            f.settings.forget(Some(kind));
            if f.kind == kind {
                return false;
            }
            if f.kind > kind && f.kind < 148 {
                f.kind -= 1;
            }
            true
        });
    }
}

fn dimensions(text: &str, kind: u32, b: &Brushes) -> Option<(u32, u8)> {
    if text.trim().is_empty() {
        let size = match kind {
            0 => 16,
            1 => 9,
            2 => 42,
            3 => 72,
            4 | 5 => 48,
            10..=153 => b.size(kind - 10),
            _ => return None,
        };
        return Some((size, 255));
    }
    let mut parts = text.split_whitespace();
    let size: f32 = parts.next()?.parse().ok()?;
    let opacity: u8 = parts.next()?.parse().ok()?;
    if !(0.25..=2048.).contains(&size) || opacity == 0 || parts.next().is_some() {
        return None;
    }
    Some((size.round().max(1.) as u32, opacity))
}

pub(super) fn action(s: &mut Session, op: u32, arg: i32, text: &str) -> bool {
    if s.engine.is_drawing() || s.workspace.busy() || s.contact.active().is_some() {
        return false;
    }
    if (1312..=1316).contains(&op) {
        return swap_library(s, Path::new(text), op, arg).is_some();
    }
    if matches!(op, 1310 | 1311) {
        return profile(s, Path::new(text), op == 1311).is_some();
    }
    let w = &mut s.workspace;
    let b = &mut w.brushes;
    let shelf = &mut w.library;
    let rows = &mut shelf.favorites[shelf.stage];
    let kind = arg as u32;
    let i = arg as usize;
    match op {
        1300 if i < STAGES => shelf.stage = i,
        1301 => {
            let Some((diameter, opacity)) = dimensions(text, kind, b) else {
                return false;
            };
            let f = Favorite {
                kind,
                diameter,
                opacity,
                settings: b.capture(w.controls),
            };
            if !f.valid(b) || rows.len() >= PER_STAGE || rows.contains(&f) {
                return false;
            }
            rows.push(f);
        }
        1302 if i < rows.len() => {
            let f = rows[i];
            if !f.valid(b) {
                return false;
            }
            w.controls = b.recall(f.settings);
        }
        1303 if i < rows.len() => {
            rows.remove(i);
        }
        1304 if i > 0 && i < rows.len() => rows.swap(i, i - 1),
        1305 if i < rows.len().saturating_sub(1) => rows.swap(i, i + 1),
        1306 if i >= 20 && i - 20 < b.imports.len() => {
            let name = text.trim();
            if name.is_empty() || name.len() > 180 || name.chars().any(char::is_control) {
                return false;
            }
            Arc::make_mut(&mut b.imports[i - 20]).preset.name = name.into();
            b.material_revision = b.material_revision.wrapping_add(1);
            b.recall(b.capture(w.controls));
        }
        1307 if i >= 20 && i - 20 < b.imports.len() => remove(s, kind),
        1308 => return export(b, rows, Path::new(text)).is_some(),
        _ => return false,
    }
    true
}

pub(super) fn info(s: &Session, field: u32) -> u32 {
    let shelf = &s.workspace.library;
    let rows = &shelf.favorites[shelf.stage];
    match field {
        1300 => shelf.stage as u32,
        1301 => rows.len() as u32,
        1317 => shelf.active,
        1320..=1335 => rows.get((field - 1320) as usize).map_or(0, |f| f.kind),
        1340..=1355 => rows.get((field - 1340) as usize).map_or(0, |f| f.diameter),
        1360..=1375 => rows
            .get((field - 1360) as usize)
            .map_or(0, |f| f.opacity as u32),
        _ => 0,
    }
}

fn export(source: &Brushes, rows: &[Favorite], path: &Path) -> Option<()> {
    if rows.is_empty() || path.exists() || !path.extension()?.eq_ignore_ascii_case("irbrushset") {
        return None;
    }
    let mut db = BrushLibrary::open(Path::new(":memory:")).ok()?;
    let mut b = source.clone();
    let mut ids = Vec::with_capacity(rows.len());
    let mut budget = 16 * MIB;
    for f in rows {
        let controls = b.recall(f.settings);
        let mut tip = b.portable(f.kind, controls)?;
        for ([width, height], channels) in [
            (tip.tip_size()?, 4),
            (tip.grain_size().unwrap_or_default(), 1),
            (tip.secondary_tip_size(0).unwrap_or_default(), 4),
        ] {
            budget = budget.checked_sub(width * height * channels)?;
        }
        tip.preset.size = f.diameter as f32;
        tip.preset.opacity = f.opacity;
        ids.push(db.add_local_original(tip).ok()?);
    }
    b.write_originals(&db, &ids, path, true)
}

// Material rows are immutable while referenced by the published profile.
// On a shelf edit, append new rows first, then switch and retire old rows in
// one transaction. A stale window must not overwrite newer work.
fn profile(s: &mut Session, folder: &Path, save: bool) -> Option<()> {
    if !folder.is_absolute() || !folder.is_dir() {
        return None;
    }
    let path = folder.join("irism-brushes-v1.sqlite3");
    if save
        && s.workspace
            .library
            .profile_path
            .as_ref()
            .is_some_and(|p| p != &path)
    {
        return None;
    }
    let exists = path.try_exists().ok()?;
    if path.is_symlink() || exists && !path.is_file() {
        return None;
    }
    if !exists {
        if !save {
            return Some(());
        }
        if s.workspace.library.revision != 0 {
            return None;
        }
        std::fs::File::create_new(&path).ok()?;
    }
    let mut db = Connection::open(&path).ok()?;
    db.execute_batch("PRAGMA trusted_schema=OFF;PRAGMA foreign_keys=ON;PRAGMA temp_store=MEMORY;PRAGMA busy_timeout=150;")
        .ok()?;
    if !exists {
        db.pragma_update(None, "application_id", APP_ID).ok()?;
        db.execute_batch("CREATE TABLE irism_shelf(id INTEGER PRIMARY KEY CHECK(id=1), rev INTEGER NOT NULL, settings BLOB NOT NULL)").ok()?;
    }
    let id: i32 = db
        .pragma_query_value(None, "application_id", |r| r.get(0))
        .ok()?;
    if id != APP_ID {
        return None;
    }
    let revision = |c: &Connection| -> Option<i64> {
        c.query_row("SELECT rev FROM irism_shelf WHERE id=1", [], |r| r.get(0))
            .optional()
            .ok()
            .map(|r| r.unwrap_or(0))
    };
    let generation = revision(&db)?;
    let w = &mut s.workspace;

    if save {
        let state = &mut w.library;
        let b = &w.brushes;
        if generation != state.revision {
            return None;
        }
        let modified =
            state.cached_revision != b.material_revision || state.ids.len() != b.imports.len();
        let ids = if !modified {
            state.ids.clone()
        } else if b.imports.is_empty() {
            Vec::new()
        } else {
            let mut catalogue = BrushLibrary::open(&path).ok()?;
            let mut pack = BrushPack::default();
            for tip in &b.imports {
                pack.brushes.push((**tip).clone());
            }
            catalogue.add_pack(&pack).ok()?
        };
        let data = serde_json::to_vec(&Saved {
            version: 1,
            stage: state.stage,
            favorites: state.favorites.clone(),
            settings: b.capture(w.controls),
            slots: b.slots(),
            custom_bytes: b.custom_bytes(),
            ids: ids.clone(),
        })
        .ok()?;
        if data.len() > 256 * 1024 {
            return None;
        }
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .ok()?;
        if revision(&tx)? != generation {
            return None;
        }
        // Repeated lifecycle callbacks with identical settings should not
        // invalidate another editor that still holds the same revision.
        if !modified
            && generation > 0
            && tx
                .query_row(
                    "SELECT settings=? FROM irism_shelf WHERE id=1",
                    params![data],
                    |r| r.get::<_, bool>(0),
                )
                .ok()?
        {
            return Some(());
        }
        let next = generation.checked_add(1)?;
        tx.execute(
            "INSERT OR REPLACE INTO irism_shelf VALUES(1,?,?)",
            params![next, data],
        )
        .ok()?;
        if modified {
            let held = match previous(&tx)? {
                Some((raw, _)) => serde_json::from_slice::<Saved>(&raw).ok()?.ids,
                None => vec![],
            };
            for id in &state.ids {
                if held.contains(id) {
                    continue;
                }
                tx.execute("DELETE FROM brush WHERE id=?", [id]).ok()?;
            }
        }
        tx.commit().ok()?;
        state.revision = next;
        state.profile_path = Some(path);
        state.ids = ids;
        state.cached_revision = b.material_revision;
        return Some(());
    }
    if generation == 0 {
        return Some(());
    }
    let raw: Vec<u8> = db
        .query_row(
            "SELECT settings FROM irism_shelf WHERE id=1 AND length(settings)<=262144",
            [],
            |r| r.get(0),
        )
        .ok()?;
    let data: Saved = serde_json::from_slice(&raw).ok()?;
    let next = decode_library(&db, &path, &data)?;
    if revision(&db)? != generation {
        return None;
    }
    install_library(s, path, generation, data, next);
    Some(())
}
fn decode_library(db: &Connection, path: &Path, data: &Saved) -> Option<Brushes> {
    if data.version != 1
        || data.stage >= STAGES
        || data.custom_bytes > 16 * MIB
        || data.ids.len() > 128
        || data.ids.iter().any(|id| *id <= 0)
        || !data.ids.windows(2).all(|w| w[0] < w[1])
    {
        return None;
    }
    let mut next = Brushes::default();
    if !data.ids.is_empty() {
        let catalogue = BrushLibrary::open(&path).ok()?;
        let mut left = 64 * MIB;
        for id in &data.ids {
            let size: i64 = db
                .query_row(
                    "SELECT COALESCE(SUM(width*height),0) FROM mask WHERE brush=?",
                    [id],
                    |r| r.get(0),
                )
                .ok()?;
            left = left.checked_sub(usize::try_from(size).ok()?)?;
            let mut tip = catalogue.get(*id).ok()?;
            tip.preset.library_id = None;
            next.imports.push(Arc::new(tip));
        }
    }

    if !data.settings.valid(&next)
        || data.slots.iter().flatten().any(|slot| !slot.valid(&next))
        || data
            .favorites
            .iter()
            .any(|v| v.len() > PER_STAGE || v.iter().any(|f| !f.valid(&next)))
    {
        return None;
    }
    next.restore_slots(data.slots, data.custom_bytes);
    Some(next)
}
fn install_library(
    s: &mut Session,
    path: std::path::PathBuf,
    generation: i64,
    data: Saved,
    mut next: Brushes,
) {
    let w = &mut s.workspace;
    w.controls = next.recall(data.settings);
    w.brushes = next;
    w.library = State {
        stage: data.stage,
        favorites: data.favorites,
        revision: generation,
        cached_revision: w.brushes.material_revision,
        ids: data.ids,
        profile_path: Some(path),
        active: 0,
    };
}

// Save the live settings first. The backup references immutable tip rows
// in the same database, so a failed write leaves the old generation intact.
fn swap_library(s: &mut Session, folder: &Path, op: u32, arg: i32) -> Option<()> {
    let mut active = arg as u32;
    let kind = active & 255;
    if arg < 0
        || (6..10).contains(&kind)
        || (kind >= 10 && s.workspace.brushes.name(kind - 10).is_none())
        || !(1..=2048).contains(&((active >> 8) & 4095))
        || (active >> 20) & 255 == 0
    {
        return None;
    }
    profile(s, folder, true)?;
    let path = folder.join("irism-brushes-v1.sqlite3");
    let mut db = Connection::open(&path).ok()?;
    db.execute_batch("PRAGMA trusted_schema=OFF;PRAGMA foreign_keys=ON;PRAGMA busy_timeout=200;")
        .ok()?;
    let generation = s.workspace.library.revision;
    let original: Vec<u8> = db
        .query_row(
            "SELECT settings FROM irism_shelf WHERE id=1 AND rev=? AND length(settings)<=262144",
            [generation],
            |r| r.get(0),
        )
        .ok()?;
    let mut state: Saved = serde_json::from_slice(&original).ok()?;
    let backup = previous(&db)?;
    let mut previous_ids = vec![];
    if let Some((ref raw, _)) = backup {
        previous_ids = serde_json::from_slice::<Saved>(raw).ok()?.ids;
    }
    let before = active;
    match op {
        1312 | 1313 | 1315 => {
            if op == 1315 {
                state.ids.clear();
                state.custom_bytes = 0;
                state.favorites = Default::default();
                state.slots = [None; 8];
                active = 0;
            }
            if op != 1313 || !(20..148).contains(&kind) {
                let id = active & 255;
                state.settings = Brushes::default().capture([-1; 2]);
                active = id | (dimensions("", id, &s.workspace.brushes)?.0 << 8) | (255 << 20);
            }
        }
        1314 => {
            let mut any = false;
            for (index, brush) in s.workspace.brushes.imports.iter().enumerate().rev() {
                if brush.is_local_original() {
                    continue;
                }
                any = true;
                state.ids.remove(index);
                let gone = index as u32 + 20;
                state.settings.forget(Some(gone));
                for slot in state.slots.iter_mut().flatten() {
                    slot.forget(Some(gone))
                }
                for rows in &mut state.favorites {
                    rows.retain_mut(|f| {
                        f.settings.forget(Some(gone));
                        if f.kind == gone {
                            return false;
                        }
                        if f.kind > gone && f.kind < 148 {
                            f.kind -= 1
                        }
                        true
                    });
                }
                let tip = active & 255;
                if tip == gone {
                    active = (16 << 8) | (255 << 20);
                    state.settings = Brushes::default().capture([-1; 2]);
                } else if tip > gone && tip < 148 {
                    active -= 1
                }
            }
            if !any {
                return None;
            }
        }
        1316 => {
            let (raw, old) = backup?;
            state = serde_json::from_slice(&raw).ok()?;
            active = old;
        }
        _ => return None,
    }
    let next = decode_library(&db, &path, &state)?;
    let id = active & 255;
    if (6..10).contains(&id)
        || id >= 10 && next.name(id - 10).is_none()
        || !(1..=2048).contains(&((active >> 8) & 4095))
        || (active >> 20) & 255 == 0
    {
        return None;
    }
    let encoded = serde_json::to_vec(&state).ok()?;
    let revision = generation.checked_add(1)?;
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .ok()?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS irism_previous(id INTEGER PRIMARY KEY,settings BLOB NOT NULL,active INTEGER NOT NULL)").ok()?;
    tx.execute(
        "INSERT OR REPLACE INTO irism_previous VALUES(1,?,?)",
        params![original, before],
    )
    .ok()?;
    if tx
        .execute(
            "UPDATE irism_shelf SET settings=?,rev=? WHERE id=1 AND rev=?",
            params![encoded, revision, generation],
        )
        .ok()?
        != 1
    {
        return None;
    }
    for id in previous_ids {
        if !state.ids.contains(&id) && !s.workspace.library.ids.contains(&id) {
            tx.execute("DELETE FROM brush WHERE id=?", [id]).ok()?;
        }
    }
    tx.commit().ok()?;
    install_library(s, path, revision, state, next);
    s.workspace.library.active = active;
    Some(())
}

fn previous(db: &Connection) -> Option<Option<(Vec<u8>, u32)>> {
    let exists:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='irism_previous')",[],|r|r.get(0)).ok()?;
    if !exists {
        return Some(None);
    }
    db.query_row(
        "SELECT settings,active FROM irism_previous WHERE id=1 AND length(settings)<=262144",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
    .ok()
}
