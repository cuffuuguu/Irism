//! The palette is a per-user database, not part of any document or snapshot.
//! The native list reads only names and small previews. Load full masks on use.
use super::*;
use rusqlite::{Connection, params};
use std::{cell::RefCell, collections::VecDeque, io::Write};
#[path = "batch.rs"]
mod batch;
pub use batch::BrushBatch;

pub struct BrushLibrary(Connection, RefCell<CatalogueCache>);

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
        if native == Tool::Erase {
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
        Ok(Self(conn, RefCell::default()))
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
    fn write_pack(
        tx: rusqlite::Transaction<'_>,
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
            for (i, mask) in brush
                .shapes
                .iter()
                .enumerate()
                .map(|(i, m)| (i as i32, m))
                .chain(brush.grain.iter().map(|m| (-1, m)))
                .chain(brush.secondary.iter().map(|m| (-2, m)))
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
            let v = Record::parse(&row.get::<_, Vec<u8>>(1)?)?;
            output.push(BrushSummary {
                category: v.category(),
                id: row.get(0)?,
                csp_mixing: v.controls().csp.is_some(),
                name: v.preset.name,
                size: v.preset.size,
                format: v.format,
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
            if i == -2 {
                b.secondary = Some(m)
            } else if i == -1 {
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
    // Called only under BrushBatch's IMMEDIATE transaction, after comparing
    // the full legacy profile and each decoded mask. Keep the original row,
    // name, stored tip overrides, paint_override and all mask rows intact.
    fn upgrade_profile(&self, id: i64, source: &ImportedBrush) -> Result<()> {
        let mut record = self.record(id)?;
        record.mapping = source.mapping.clone();
        record.partial = source.partial;
        record.preset.dynamics.tilt = source.preset.dynamics.tilt;
        record.preset.dynamics.build_up = source.preset.dynamics.build_up;
        let mut preview = source.clone();
        preview.preset = record.preset.clone();
        preview.preset.tip_controls = Some(record.controls());
        if !preview.valid() {
            return Err(BrushIssue::Invalid);
        }
        let bytes = record.bytes()?;
        Record::parse(&bytes)?;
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
    pub(crate) fn original_csp(&self) -> Option<CspPaint> {
        self.mapping.controls.csp
    }
}

#[cfg(test)]
mod catalogue_tests {
    use super::*;

    #[test]
    fn categories_use_native_icons_and_legacy_hints_without_reassigning_the_tool() {
        let mut library = BrushLibrary::open(Path::new(":memory:")).unwrap();
        let mut pack = BrushPack::default();
        let cases = [
            ("鉛筆", None, Tool::Pencil),
            ("透明水彩", Some(104), Tool::Water),
            ("Line", Some(101), Tool::Ink),
            ("A", Some(106), Tool::Erase),
            ("B", Some(103), Tool::Marker),
            ("Soft Airbrush", None, Tool::Airbrush),
            ("平筆", None, Tool::Flat),
            ("グレーズ", None, Tool::Glaze),
            ("色混ぜ", None, Tool::Smudge),
            ("흐림", None, Tool::Blur),
            ("喷雾", None, Tool::Spray),
            ("S", Some(113), Tool::Chalk),
        ];
        for (name, icon, _) in cases {
            let mut b = ImportedBrush::new(name, BrushFormat::Sut);
            b.mapping.csp_icon = icon;
            pack.push(b).unwrap();
        }
        let ids = library.add_pack(&pack).unwrap();
        let list = library.catalogue().unwrap();
        for (item, (_, _, expected)) in list.iter().zip(cases) {
            assert_eq!(item.category(), expected);
            assert_eq!(library.get(item.id).unwrap().preset.tool, Tool::Ink);
        }
        // A legacy profile lacks the icon key altogether.
        let mut old = serde_json::to_value(library.record(ids[0]).unwrap()).unwrap();
        old["mapping"].as_object_mut().unwrap().remove("csp_icon");
        library
            .0
            .execute(
                "UPDATE brush SET profile=? WHERE id=?",
                params![serde_json::to_vec(&old).unwrap(), ids[0]],
            )
            .unwrap();
        assert_eq!(library.catalogue().unwrap()[0].category(), Tool::Pencil);
    }

    #[test]
    fn catalogue_cache_observes_local_and_external_writes() {
        let path = std::env::temp_dir().join(format!(
            "irism-catalogue-{}.sqlite3",
            Engine::new(8, 8, 1).unwrap().doc().id()
        ));
        {
            let mut reader = BrushLibrary::open(&path).unwrap();
            let mut pack = BrushPack::default();
            pack.push(ImportedBrush::new("Line", BrushFormat::Sut))
                .unwrap();
            let id = reader.add_pack(&pack).unwrap()[0];
            let first = reader.catalogue().unwrap();
            let pixels = reader.preview_cached(id).unwrap();
            assert!(Arc::ptr_eq(&first, &reader.catalogue().unwrap()));
            assert!(Arc::ptr_eq(&pixels, &reader.preview_cached(id).unwrap()));
            reader.rename(id, "Graphite").unwrap();
            assert_eq!(reader.catalogue().unwrap()[0].category(), Tool::Pencil);
            let other = BrushLibrary::open(&path).unwrap();
            other.rename(id, "Chalk").unwrap();
            assert_eq!(reader.catalogue().unwrap()[0].category(), Tool::Chalk);
            assert_eq!(first[0].name, "Line");
            let _ = reader.preview_cached(id).unwrap();
            other.remove(id).unwrap();
            assert!(reader.preview_cached(id).is_err());
            assert!(reader.catalogue().unwrap().is_empty());
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn catalogue_preview_cache_is_bounded_and_lru() {
        let db = BrushLibrary::open(Path::new(":memory:")).unwrap();
        let profile = Record {
            preset: ImportedBrush::new("X", BrushFormat::Png).preset,
            format: BrushFormat::Png,
            partial: false,
            mapping: Mapping::default(),
            frames: 0,
            grain: false,
            paint_override: None,
        }
        .bytes()
        .unwrap();
        for _ in 0..=PREVIEW_LIMIT {
            db.0.execute(
                "INSERT INTO brush(profile,preview) VALUES(?,zeroblob(10752))",
                [&profile],
            )
            .unwrap();
        }
        for id in 1..=PREVIEW_LIMIT as i64 {
            db.preview_cached(id).unwrap();
        }
        let first = db.preview_cached(1).unwrap();
        db.preview_cached(PREVIEW_LIMIT as i64 + 1).unwrap();
        assert_eq!(db.1.borrow().previews.len(), PREVIEW_LIMIT);
        assert!(!db.1.borrow().previews.iter().any(|entry| entry.0 == 2));
        assert!(Arc::ptr_eq(&first, &db.preview_cached(1).unwrap()));
    }
}

#[cfg(test)]
mod studio_tests {
    use super::*;
    use crate::{BrushKnob, BrushStudio, Preferences, Studio};

    fn sample() -> ImportedBrush {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE Variant(BrushSize REAL, BrushUsePatternImage INTEGER,
            BrushUseWaterColor INTEGER, BrushWaterColor INTEGER, BrushMixColor REAL,
            BrushMixAlpha REAL, BrushMixColorExtension REAL, BrushBlur REAL);
            INSERT INTO Variant VALUES(42,0,1,1,70,77,44,0.1);",
        )
        .unwrap();
        let bytes = db.serialize("main").unwrap();
        sut::decode(&bytes, "Watercolor").unwrap().brushes.remove(0)
    }
    fn work(path: &Path) -> Studio {
        let mut studio = Studio::new(Engine::new(96, 96, 1).unwrap());
        studio.set_brush_library(path);
        studio
    }
    #[test]
    fn csp_studio_preview_apply_reselect_restart_and_reset_preserve_source_identity() {
        let source = sample();
        let original = source.controls().csp.unwrap();
        let path = std::env::temp_dir().join(format!(
            "irism-mix-{}.sqlite3",
            Engine::new(32, 32, 1).unwrap().doc().id()
        ));
        let mut studio = work(&path);
        let mut pack = BrushPack::default();
        pack.push(source.clone()).unwrap();
        let id = studio.brush_library().unwrap().add_pack(&pack).unwrap()[0];
        studio.select_library_brush(id).unwrap();
        let doc = studio.doc().encode();
        let mut session = BrushStudio::new(&studio, false).unwrap();
        assert!(session.csp_supported() && session.coloured_pad());
        let baseline = session.pixels().to_vec();
        for (k, v) in BrushKnob::CSP.into_iter().zip([17., 35., 92., 1.7]) {
            assert!(session.set(k, v));
            assert!((session.value(k) - v).abs() < 1e-4);
            assert!(!session.set(k, f32::NAN));
            assert!(!session.set(k, 101.));
        }
        let adjusted = session.csp().unwrap();
        assert_ne!(session.pixels(), baseline.as_slice());
        assert_eq!(
            studio
                .brush_library()
                .unwrap()
                .get(id)
                .unwrap()
                .controls()
                .csp,
            Some(original)
        );
        assert!(session.apply(&mut studio, Some("")).is_err());
        assert_eq!(
            studio
                .brush_library()
                .unwrap()
                .get(id)
                .unwrap()
                .controls()
                .csp,
            Some(original)
        );
        session.apply(&mut studio, None).unwrap();
        assert_eq!(studio.doc().encode(), doc);
        assert!(!studio.e.can_undo());
        studio.choose(Tool::Pencil);
        studio.select_library_brush(id).unwrap();
        assert_eq!(
            BrushStudio::new(&studio, false).unwrap().csp(),
            Some(adjusted)
        );
        let prefs = Preferences::parse(&studio.settings_bytes()).unwrap();
        let mut reopened = work(&path);
        reopened.apply_prefs(prefs);
        let mut session = BrushStudio::new(&reopened, false).unwrap();
        assert_eq!(session.csp(), Some(adjusted));
        let mut batch = BrushBatch::default();
        assert!(batch.stage(source).unwrap());
        assert_eq!(
            batch
                .commit(&mut reopened.brush_library().unwrap())
                .unwrap(),
            0
        );
        assert!(session.set(BrushKnob::CspBleed, 0.3));
        session.apply(&mut reopened, Some("Favorite")).unwrap();
        assert_eq!(
            reopened.prefs.favorites[0].tip_controls.unwrap().csp,
            session.csp()
        );
        session.reset_csp();
        assert_eq!(session.csp(), Some(original));
        session.apply(&mut reopened, None).unwrap();
        reopened.select_library_brush(id).unwrap();
        assert_eq!(
            BrushStudio::new(&reopened, false).unwrap().csp(),
            Some(original)
        );
        assert_eq!(reopened.brush_library().unwrap().list().unwrap().len(), 1);
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn csp_legacy_watercolor_controls_are_opt_in_and_disable_cleanly() {
        let mut old = sample();
        old.mapping.controls.csp = None;
        old.mapping.csp = None;
        let mut studio = Studio::new(Engine::new(96, 96, 1).unwrap());
        studio.select_brush(old).unwrap();
        let mut session = BrushStudio::new(&studio, false).unwrap();
        assert!(session.csp_supported());
        assert!(session.csp().is_none());
        assert!(!session.set(BrushKnob::CspAmount, 1.));
        session.enable_csp(true);
        assert_eq!(session.csp(), Some(CspPaint::default()));
        assert!(session.set(BrushKnob::CspDensity, 56.));
        session.reset();
        assert!(session.csp().is_none());
        session.enable_csp(true);
        session.apply(&mut studio, None).unwrap();
        assert_eq!(
            BrushStudio::new(&studio, false).unwrap().csp(),
            Some(CspPaint::default())
        );
        let mut session = BrushStudio::new(&studio, false).unwrap();
        session.reset_csp();
        session.apply(&mut studio, None).unwrap();
        assert!(BrushStudio::new(&studio, false).unwrap().csp().is_none());
        studio.choose(Tool::Ink);
        let mut standard = BrushStudio::new(&studio, false).unwrap();
        assert!(!standard.csp_supported());
        standard.enable_csp(true);
        assert!(standard.csp().is_none());
    }
}
