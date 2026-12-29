//! The palette is a per-user database, not part of any document or snapshot.
//! The native list reads only names and small previews. Load full masks on use.
use super::*;
use rusqlite::{Connection, params};
use std::io::Write;

pub struct BrushLibrary(Connection);
#[derive(Clone, Debug)]
pub struct BrushSummary {
    pub id: i64,
    pub name: String,
    pub size: f32,
    pub format: BrushFormat,
    pub partial: bool,
}
#[derive(Serialize, Deserialize)]
struct Record {
    preset: StoredBrush,
    format: BrushFormat,
    partial: bool,
    mapping: Mapping,
    frames: usize,
    grain: bool,
}
impl Record {
    fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > 16384 {
            return Err(BrushIssue::Storage);
        }
        let v: Self = serde_json::from_slice(bytes).map_err(|_| BrushIssue::Storage)?;
        if !v.preset.valid() || v.frames > 64 || !v.mapping.valid() {
            return Err(BrushIssue::Storage);
        }
        Ok(v)
    }
    fn bytes(&self) -> Result<Vec<u8>> {
        serde_json::to_vec(self).map_err(|_| BrushIssue::Storage)
    }
}

impl BrushLibrary {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "
            PRAGMA trusted_schema=OFF;
            PRAGMA foreign_keys=ON;
            CREATE TABLE IF NOT EXISTS brush(
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                profile BLOB NOT NULL, preview BLOB NOT NULL
            );
            CREATE TABLE IF NOT EXISTS mask(
                brush INTEGER NOT NULL REFERENCES brush(id) ON DELETE CASCADE,
                frame INTEGER NOT NULL, width INTEGER NOT NULL, height INTEGER NOT NULL,
                data BLOB NOT NULL, PRIMARY KEY(brush,frame)
            );",
        )?;
        Ok(Self(conn))
    }
    pub fn add_pack(&mut self, pack: &BrushPack) -> Result<Vec<i64>> {
        self.add_pack_while(pack, |_, _| true)?
            .ok_or(BrushIssue::Storage)
    }
    /// Return false in the progress callback to roll back the entire import.
    pub fn add_pack_while(
        &mut self,
        pack: &BrushPack,
        mut progress: impl FnMut(usize, usize) -> bool,
    ) -> Result<Option<Vec<i64>>> {
        if pack.brushes.is_empty() {
            return Err(BrushIssue::MissingTip);
        }
        let tx = self.0.transaction()?;
        let mut ids = Vec::with_capacity(pack.brushes.len());
        for brush in &pack.brushes {
            if !progress(ids.len(), pack.brushes.len()) {
                return Ok(None);
            }
            if !brush.valid() {
                return Err(BrushIssue::Invalid);
            }
            let profile = Record {
                preset: brush.preset.clone(),
                format: brush.format,
                partial: brush.partial,
                mapping: brush.mapping.clone(),
                frames: brush.shapes.len(),
                grain: brush.grain.is_some(),
            };
            tx.execute(
                "INSERT INTO brush(profile,preview) VALUES(?,?)",
                params![profile.bytes()?, brush.preview()],
            )?;
            let id = tx.last_insert_rowid();
            ids.push(id);
            for (i, mask) in brush
                .shapes
                .iter()
                .enumerate()
                .map(|(i, m)| (i as i32, m))
                .chain(brush.grain.iter().map(|m| (-1, m)))
            {
                let [w, h] = mask.size();
                let mut writer =
                    flate2::write::ZlibEncoder::new(vec![], flate2::Compression::fast());
                writer
                    .write_all(mask.bytes())
                    .map_err(|_| BrushIssue::Storage)?;
                let bytes = writer.finish().map_err(|_| BrushIssue::Storage)?;
                tx.execute(
                    "INSERT INTO mask(brush,frame,width,height,data) VALUES(?,?,?,?,?)",
                    params![id, i, w as u32, h as u32, bytes],
                )?;
            }
        }
        if !progress(ids.len(), pack.brushes.len()) {
            return Ok(None);
        }
        tx.commit()?;
        Ok(Some(ids))
    }
    pub fn list(&self) -> Result<Vec<BrushSummary>> {
        let mut q = self.0.prepare("SELECT id,profile FROM brush ORDER BY id")?;
        let mut rows = q.query([])?;
        let mut output = vec![];
        while let Some(row) = rows.next()? {
            let v = Record::parse(&row.get::<_, Vec<u8>>(1)?)?;
            output.push(BrushSummary {
                id: row.get(0)?,
                name: v.preset.name,
                size: v.preset.size,
                format: v.format,
                partial: v.partial,
            });
        }
        Ok(output)
    }
    pub fn preview(&self, id: i64) -> Result<Vec<u8>> {
        let p: Vec<u8> = self.0.query_row(
            "SELECT preview FROM brush WHERE id=? AND length(preview)=10752",
            [id],
            |r| r.get(0),
        )?;
        Ok(p)
    }
    fn record(&self, id: i64) -> Result<Record> {
        let profile: Vec<u8> =
            self.0
                .query_row("SELECT profile FROM brush WHERE id=?", [id], |r| r.get(0))?;
        Record::parse(&profile)
    }
    pub fn get(&self, id: i64) -> Result<ImportedBrush> {
        let mut v = self.record(id)?;
        v.preset.library_id = Some(id);
        let mut b = ImportedBrush {
            preset: v.preset,
            format: v.format,
            partial: v.partial,
            mapping: v.mapping,
            shapes: vec![],
            grain: None,
        };
        let mut q = self
            .0
            .prepare("SELECT frame,width,height,data FROM mask WHERE brush=? ORDER BY frame")?;
        let mut rows = q.query([id])?;
        let mut total = 0;
        while let Some(row) = rows.next()? {
            let i = row.get::<_, i32>(0)?;
            let w = row.get::<_, u32>(1)? as usize;
            let h = row.get::<_, u32>(2)? as usize;
            Mask::check(w, h)?;
            total += w * h;
            if total > MAX_BITMAPS {
                return Err(BrushIssue::TooLarge);
            }
            let data: Vec<u8> = row.get(3)?;
            let mut raw = Vec::with_capacity(w * h);
            flate2::read::ZlibDecoder::new(data.as_slice())
                .take((w * h + 1) as u64)
                .read_to_end(&mut raw)
                .map_err(|_| BrushIssue::Storage)?;
            let m = Mask::new(w, h, raw)?;
            if i == -1 {
                b.grain = Some(m)
            } else if i == b.shapes.len() as i32 {
                b.shapes.push(m)
            } else {
                return Err(BrushIssue::Storage);
            }
        }
        if b.shapes.len() != v.frames || b.grain.is_some() != v.grain || !b.valid() {
            return Err(BrushIssue::Storage);
        }
        Ok(b)
    }
    pub fn rename(&self, id: i64, name: &str) -> Result<()> {
        let name = clean_name(name);
        if name.is_empty() {
            return Err(BrushIssue::Invalid);
        }
        let mut v = self.record(id)?;
        v.preset.name = name;
        self.0.execute(
            "UPDATE brush SET profile=? WHERE id=?",
            params![v.bytes()?, id],
        )?;
        Ok(())
    }
    pub fn remove(&self, id: i64) -> Result<()> {
        if self.0.execute("DELETE FROM brush WHERE id=?", [id])? != 1 {
            return Err(BrushIssue::Storage);
        }
        Ok(())
    }
}
