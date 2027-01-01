//! The palette is a per-user database, not part of any document or snapshot.
//! The native list reads only names and small previews. Load full masks on use.
use super::*;
use rusqlite::{Connection, params};
use std::{cell::RefCell, collections::VecDeque, io::Write};
#[path = "batch.rs"]
mod batch;
#[path = "essentials.rs"]
mod essentials;
#[path = "reset.rs"]
mod reset;
pub use batch::BrushBatch;
pub use reset::{BrushReset, BrushResetChange};

pub struct BrushLibrary(Connection, RefCell<CatalogueCache>, Option<Lang>);

// One per database handle, owned by its reader thread. SQLite's data_version
// sees writes from other connections, total_changes sees this connection.
const PREVIEW_LIMIT: usize = 128;
const CATALOGUE_LIMIT: usize = 8192;
#[derive(Default)]
struct CatalogueCache {
    version: (i64, u64),
    list: Option<Arc<[BrushSummary]>>,
    previews: VecDeque<(i64, Arc<[u8]>)>,
}
#[derive(Clone, Debug)]
pub struct BrushSummary {
    /// Display grouping only. Selecting a brush still uses its saved tool.
    pub category: Tool,
    pub id: i64,
    pub name: String,
    pub size: f32,
    pub format: BrushFormat,
    pub collection: Option<String>,
    pub partial: bool,
    pub csp_mixing: bool,
}

impl BrushSummary {
    pub fn category(&self) -> Tool {
        self.category
    }
}
// The stored import remains the source of truth for duplicate detection.
// A missing override restores that source; a present one can also disable
// mixing without losing the imported channel curves.
#[derive(Serialize, Deserialize)]
struct PaintOverride {
    paint: Option<CspPaint>,
}
#[derive(Serialize, Deserialize)]
struct Record {
    preset: StoredBrush,
    format: BrushFormat,
    partial: bool,
    mapping: Mapping,
    frames: usize,
    grain: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    paint_override: Option<PaintOverride>,
}
impl Record {
    // The library has old rows predating icon capture, as well as PNG tips
    // with no tool metadata. Never read a mask just to decide where to list it.
    fn category(&self) -> Tool {
        let d = self.preset.dynamics;
        let native = self.preset.tool;
        if native == Tool::Erase || self.mapping.stock_slot.is_some() || self.format == BrushFormat::Irism {
            return native;
        }
        let icon = self
            .mapping
            .csp_icon
            .filter(|_| self.format == BrushFormat::Sut);
        // Node icons are hints: many art brushes share a generic brush icon.
        match icon {
            Some(106) => return Tool::Erase,
            Some(102) => return Tool::Pencil,
            Some(103) => return Tool::Marker,
            Some(113) => return Tool::Chalk,
            _ => {}
        }
        if !matches!(native, Tool::Ink | Tool::Water) {
            return native;
        }
        let name = self.preset.name.to_lowercase();
        let has = |words: &[&str]| words.iter().any(|word| name.contains(*word));
        if has(&["eraser", "消しゴム", "消しごむ", "橡皮", "지우개"]) {
            return Tool::Erase;
        }
        if has(&["ぼかし", "ぼかす", "模糊", "블러", "흐림", "blur"]) || d.nib == Nib::Blur
        {
            return Tool::Blur;
        }
        if has(&[
            "指先",
            "色混ぜ",
            "なじませ",
            "混色",
            "塗抹",
            "涂抹",
            "문지르",
            "smudge",
            "blender",
        ]) || d.nib == Nib::Smudge
        {
            return Tool::Smudge;
        }
        if has(&["鉛筆", "铅笔", "えんぴつ", "연필", "pencil", "graphite"]) {
            return Tool::Pencil;
        }
        if has(&[
            "粉彩",
            "粉筆",
            "粉笔",
            "蠟筆",
            "蜡笔",
            "木炭",
            "パステル",
            "チョーク",
            "クレヨン",
            "파스텔",
            "크레용",
            "pastel",
            "chalk",
            "charcoal",
            "crayon",
        ]) || d.nib == Nib::Chalk
        {
            return Tool::Chalk;
        }
        if has(&[
            "麥克筆",
            "马克笔",
            "螢光筆",
            "荧光笔",
            "マーカー",
            "마커",
            "marker",
            "highlighter",
        ]) || d.nib == Nib::Marker
        {
            return Tool::Marker;
        }
        if has(&[
            "噴槍",
            "喷枪",
            "エアブラシ",
            "에어브러시",
            "에어브러쉬",
            "airbrush",
            "air brush",
        ]) || d.nib == Nib::Airbrush
        {
            return Tool::Airbrush;
        }
        if has(&[
            "噴濺",
            "喷溅",
            "噴霧",
            "喷雾",
            "飛沫",
            "スプレー",
            "스프레이",
            "spray",
            "splatter",
            "spatter",
        ]) || d.nib == Nib::Spray
            || self.mapping.spray.is_some()
        {
            return Tool::Spray;
        }
        if has(&["罩染", "藏色", "グレーズ", "글레이즈", "glaze", "glazing"]) || d.nib == Nib::Glaze
        {
            return Tool::Glaze;
        }
        if has(&[
            "水彩",
            "水墨",
            "수채",
            "watercolor",
            "watercolour",
            "aquarelle",
        ]) {
            return Tool::Water;
        }
        if has(&[
            "平筆",
            "平笔",
            "油彩",
            "油畫",
            "油画",
            "厚塗り",
            "アクリル",
            "ガッシュ",
            "유화",
            "flat brush",
            "oil paint",
            "gouache",
            "acrylic",
        ]) || d.nib == Nib::Flat
        {
            return Tool::Flat;
        }
        match icon {
            Some(105) => Tool::Airbrush,
            Some(109) => Tool::Smudge,
            Some(110) => Tool::Water,
            Some(112) => Tool::Pencil,
            Some(120 | 123 | 128 | 129) if self.frames > 0 => Tool::Spray,
            _ if native == Tool::Water || d.nib == Nib::Water || self.controls().csp.is_some() => {
                Tool::Water
            }
            _ if icon == Some(101) => Tool::Ink,
            _ if self.frames > 1 && d.spacing >= 0.25 => Tool::Spray,
            _ if d.aspect < 0.5 => Tool::Flat,
            _ if self.frames == 0 && d.hardness < 0.25 && d.flow <= 0.4 => Tool::Airbrush,
            _ if self.grain && self.frames > 0 => Tool::Chalk,
            _ => Tool::Ink,
        }
    }

    fn controls(&self) -> TipControls {
        let mut controls = self.preset.tip_controls.unwrap_or(self.mapping.controls);
        if let Some(edit) = &self.paint_override {
            controls.csp = edit.paint;
        }
        controls
    }
    fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > 16384 {
            return Err(BrushIssue::Storage);
        }
        let v: Self = serde_json::from_slice(bytes).map_err(|_| BrushIssue::Storage)?;
        if !v.preset.valid() || v.frames > 64 || !v.mapping.valid() || !v.controls().valid() {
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
        Ok(Self(conn, RefCell::default(), None))
    }
    pub fn in_language(mut self, lang: Lang) -> Self {
        self.2 = Some(lang);
        self.1 = RefCell::default();
        self
    }
    fn translate(&self, v: &mut Record) {
        if let Some(lang) = self.2
            && !v.mapping.user_named
        {
            v.preset.name =
                essentials::display_name(v.mapping.stock_slot, &v.preset.name, lang).to_owned();
        }
    }
    pub fn add_pack(&mut self, pack: &BrushPack) -> Result<Vec<i64>> {
        self.add_pack_while(pack, |_, _| true)?
            .ok_or(BrushIssue::Storage)
    }
    /// Return false in the progress callback to roll back the entire import.
    pub fn add_pack_while(
        &mut self,
        pack: &BrushPack,
        progress: impl FnMut(usize, usize) -> bool,
    ) -> Result<Option<Vec<i64>>> {
        if pack.brushes.is_empty() {
            return Err(BrushIssue::MissingTip);
        }
        let tx = self.0.transaction()?;
        Self::write_pack(tx, pack, progress)
    }
    // Call only inside the same transaction as the brush metadata write.
    fn write_masks(db: &Connection, id: i64, brush: &ImportedBrush) -> Result<()> {
        for (i, mask) in brush
            .shapes
            .iter()
            .enumerate()
            .map(|(i, m)| (i as i32, m))
            .chain(brush.grain.iter().map(|m| (-1, m)))
            .chain(brush.secondary.iter().map(|m| (-2, m)))
            .chain(
                brush
                    .dual_frames
                    .iter()
                    .enumerate()
                    .map(|(n, m)| (64 + n as i32, m)),
            )
            .chain(brush.dual_grain.iter().map(|m| (127, m)))
        {
            let [w, h] = mask.size();
            let mut writer = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::fast());
            writer
                .write_all(mask.bytes())
                .map_err(|_| BrushIssue::Storage)?;
            // Legacy rows store exactly width * height coverage bytes.
            // An optional, length-checked colour payload follows coverage.
            if let Some(ink) = mask.inks() {
                writer
                    .write_all(b"INK1")
                    .and_then(|_| writer.write_all(ink))
                    .map_err(|_| BrushIssue::Storage)?;
            }
            let bytes = writer.finish().map_err(|_| BrushIssue::Storage)?;
            db.execute(
                "INSERT INTO mask(brush,frame,width,height,data) VALUES(?,?,?,?,?)",
                params![id, i, w as u32, h as u32, bytes],
            )?;
        }
        Ok(())
    }
    fn write_pack(
        tx: rusqlite::Transaction<'_>,
        pack: &BrushPack,
        progress: impl FnMut(usize, usize) -> bool,
    ) -> Result<Option<Vec<i64>>> {
        let Some(ids) = Self::insert_pack(&tx, pack, progress)? else {
            return Ok(None);
        };
        tx.commit()?;
        Ok(Some(ids))
    }
    fn insert_pack(
        tx: &Connection,
        pack: &BrushPack,
        mut progress: impl FnMut(usize, usize) -> bool,
    ) -> Result<Option<Vec<i64>>> {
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
                paint_override: None,
            };
            tx.execute(
                "INSERT INTO brush(profile,preview) VALUES(?,?)",
                params![profile.bytes()?, brush.preview()],
            )?;
            let id = tx.last_insert_rowid();
            ids.push(id);
            Self::write_masks(tx, id, brush)?;
        }
        if !progress(ids.len(), pack.brushes.len()) {
            return Ok(None);
        }
        Ok(Some(ids))
    }
    pub fn list(&self) -> Result<Vec<BrushSummary>> {
        Ok(self.catalogue()?.to_vec())
    }

    fn refresh_cache(&self) -> Result<()> {
        let version = (
            self.0
                .query_row("PRAGMA data_version", [], |row| row.get::<_, i64>(0))?,
            self.0.total_changes(),
        );
        let mut cache = self.1.borrow_mut();
        if cache.version != version {
            *cache = CatalogueCache {
                version,
                ..Default::default()
            };
        }
        Ok(())
    }

    /// Share an immutable metadata snapshot across picker searches. This
    /// query does not read previews or decompress any source masks.
    pub fn catalogue(&self) -> Result<Arc<[BrushSummary]>> {
        self.refresh_cache()?;
        if let Some(list) = &self.1.borrow().list {
            return Ok(list.clone());
        }
        let mut q = self.0.prepare("SELECT id,profile FROM brush ORDER BY id")?;
        let mut rows = q.query([])?;
        let mut output = vec![];
        while let Some(row) = rows.next()? {
            let mut v = Record::parse(&row.get::<_, Vec<u8>>(1)?)?;
            self.translate(&mut v);
            output.push(BrushSummary {
                category: v.category(),
                id: row.get(0)?,
                csp_mixing: v.controls().csp.is_some(),
                name: v.preset.name,
                size: v.preset.size,
                format: v.format,
                collection: v.mapping.collection,
                partial: v.partial,
            });
        }
        let list: Arc<[BrushSummary]> = output.into();
        if list.len() <= CATALOGUE_LIMIT {
            self.1.borrow_mut().list = Some(list.clone());
        }
        Ok(list)
    }
    pub fn preview(&self, id: i64) -> Result<Vec<u8>> {
        Ok(self.preview_cached(id)?.to_vec())
    }

    /// 224 × 48 coverage bytes per item, retained for the most recent rows.
    pub fn preview_cached(&self, id: i64) -> Result<Arc<[u8]>> {
        self.refresh_cache()?;
        let mut cache = self.1.borrow_mut();
        if let Some(index) = cache.previews.iter().position(|entry| entry.0 == id) {
            let (_, pixels) = cache.previews.remove(index).unwrap();
            cache.previews.push_front((id, pixels.clone()));
            return Ok(pixels);
        }
        let p: Vec<u8> = self.0.query_row(
            "SELECT preview FROM brush WHERE id=? AND length(preview)=10752",
            [id],
            |r| r.get(0),
        )?;
        let pixels: Arc<[u8]> = p.into();
        if cache.previews.len() == PREVIEW_LIMIT {
            cache.previews.pop_back();
        }
        cache.previews.push_front((id, pixels.clone()));
        Ok(pixels)
    }
    fn record(&self, id: i64) -> Result<Record> {
        let profile: Vec<u8> =
            self.0
                .query_row("SELECT profile FROM brush WHERE id=?", [id], |r| r.get(0))?;
        Record::parse(&profile)
    }
    pub fn get(&self, id: i64) -> Result<ImportedBrush> {
        let mut v = self.record(id)?;
        self.translate(&mut v);
        if v.paint_override.is_some() {
            v.preset.tip_controls = Some(v.controls());
        }
        v.preset.library_id = Some(id);
        let mut b = ImportedBrush {
            preset: v.preset,
            format: v.format,
            partial: v.partial,
            mapping: v.mapping,
            shapes: vec![],
            secondary: None,
            dual_frames: vec![],
            dual_grain: None,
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
            let limit = (w * h * 3).min(MAX_BITMAPS - total);
            let mut raw = Vec::with_capacity(w * h);
            flate2::read::ZlibDecoder::new(data.as_slice())
                .take((w * h + limit + 5) as u64)
                .read_to_end(&mut raw)
                .map_err(|_| BrushIssue::Storage)?;
            let m = if raw.len() > w * h {
                let ink = raw
                    .get(w * h..)
                    .and_then(|v| v.strip_prefix(b"INK1"))
                    .filter(|v| v.len() <= limit)
                    .ok_or(BrushIssue::Storage)?
                    .to_vec();
                total += ink.len();
                raw.truncate(w * h);
                raw.shrink_to_fit();
                Mask::new(w, h, raw)?.with_inks(ink)?
            } else {
                Mask::new(w, h, raw)?
            };
            if i == 127 {
                b.dual_grain = Some(m)
            } else if i >= 64 && i == 64 + b.dual_frames.len() as i32 {
                b.dual_frames.push(m)
            } else if i == -2 {
                b.secondary = Some(m)
            } else if i == -1 {
                b.grain = Some(m)
            } else if i < 64 && i == b.shapes.len() as i32 {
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
    // Keep the primary key, name, favourites, and per-artist overrides.
    // A failed replacement of any frame rolls the entire transaction back.
    fn upgrade_profile(&self, id: i64, source: &ImportedBrush, refresh_masks: bool) -> Result<()> {
        if !source.valid() {
            return Err(BrushIssue::Invalid);
        }

        let mut record = self.record(id)?;
        record.mapping = source.mapping.clone();
        record.partial = source.partial;
        // The matcher has checked both the old imported diameter and unit.
        // Saved favourites and per-tool diameter overrides live separately.
        if source.mapping.legacy_diameter.is_some() {
            record.preset.size = source.preset.size;
        }
        record.preset.dynamics.tilt = source.preset.dynamics.tilt;
        if source.mapping.installed_schema == Some(3) && record.preset.dynamics.feel.antialias == 2
        {
            record.preset.dynamics.feel.antialias = source.preset.dynamics.feel.antialias;
        }
        record.preset.dynamics.build_up = source.preset.dynamics.build_up;
        let mut preview = source.clone();
        preview.preset = record.preset.clone();
        preview.preset.tip_controls = Some(record.controls());
        if !preview.valid() {
            return Err(BrushIssue::Invalid);
        }
        let bytes = record.bytes()?;
        Record::parse(&bytes)?;
        if refresh_masks {
            self.0.execute("DELETE FROM mask WHERE brush=?1", [id])?;
            Self::write_masks(&self.0, id, source)?;
        }
        if self.0.execute(
            "UPDATE brush SET profile=?,preview=? WHERE id=?",
            params![bytes, preview.preview(), id],
        )? != 1
        {
            return Err(BrushIssue::Storage);
        }
        Ok(())
    }

    pub(crate) fn update_csp(&self, tip: &ImportedBrush) -> Result<()> {
        let id = tip.preset.library_id.ok_or(BrushIssue::Invalid)?;
        let paint = tip.controls().csp;
        if paint.is_some_and(|v| !v.valid()) {
            return Err(BrushIssue::Invalid);
        }
        let tx = rusqlite::Transaction::new_unchecked(
            &self.0,
            rusqlite::TransactionBehavior::Immediate,
        )?;
        let mut record = self.record(id)?;
        if record.format != BrushFormat::Sut || record.preset.dynamics.nib != Nib::Water {
            return Err(BrushIssue::Invalid);
        }
        let original = record
            .preset
            .tip_controls
            .unwrap_or(record.mapping.controls)
            .csp;
        record.paint_override = (paint != original).then_some(PaintOverride { paint });
        // The studio already owns the decoded, shared masks. Do not read a
        // second copy from SQLite just to rebuild this small catalogue swatch.
        let mut preview = tip.clone();
        preview.preset = record.preset.clone();
        preview.preset.tip_controls = Some(record.controls());
        let bytes = record.bytes()?;
        Record::parse(&bytes)?;
        if tx.execute(
            "UPDATE brush SET profile=?, preview=? WHERE id=?",
            params![bytes, preview.preview(), id],
        )? != 1
        {
            return Err(BrushIssue::Storage);
        }
        tx.commit()?;
        Ok(())
    }
    pub fn rename(&self, id: i64, name: &str) -> Result<()> {
        let name = clean_name(name);
        if name.is_empty() {
            return Err(BrushIssue::Invalid);
        }
        let mut v = self.record(id)?;
        v.preset.name = name;
        v.mapping.user_named = true;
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

impl ImportedBrush {
    pub(crate) fn title_in(&self, lang: Lang) -> &str {
        if self.mapping.user_named {
            &self.preset.name
        } else {
            essentials::display_name(self.mapping.stock_slot, &self.preset.name, lang)
        }
    }
    pub(crate) fn original_csp(&self) -> Option<CspPaint> {
        self.mapping.controls.csp
    }
}
