//! The workspace uses the same stock artwork and dynamics as Studio.
//! Only immutable materials are shared. Tool overrides belong to one stroke.
use crate::workbench::brush as fields;
use crate::*;
use flate2::{Decompress, FlushDecompress, Status};
use std::io::{Cursor, Read};
use std::path::Path;
use std::sync::{Arc, OnceLock};
mod advanced;
pub(super) use advanced::Slot;

#[derive(Clone, Default)]
pub(super) struct Brushes {
    pub(super) imports: Vec<Arc<ImportedBrush>>,
    pub(super) material_revision: u64,
    overrides: [Option<u16>; 12],
    advanced: advanced::Settings,
    status: u32,
    partial: u32,
    skipped: u32,
}

const BUILT_INS: u32 = 10;
const IMPORT_COUNT: usize = 128;
const INPUT_LIMIT: usize = 8 * 1024 * 1024;
const EXPANDED_LIMIT: usize = 16 * 1024 * 1024;

pub(super) fn mark(s: &super::Session, kind: u32, size: f32) -> Option<Vec<u8>> {
    advanced::mark(s, kind, size)
}

pub(super) fn preview(s: &super::Session, kind: u32, size: f32, opacity: u8) -> Option<Vec<u8>> {
    advanced::preview(s, kind, size, opacity)
}

pub(super) fn action(s: &mut super::Session, op: u32, arg: i32, text: &str) -> bool {
    if s.workspace.busy() || s.engine.is_drawing() || s.contact.active().is_some() {
        return false;
    }
    match op {
        420 => {
            s.workspace.controls = [-1; 2];
            s.workspace.brushes.overrides.fill(None);
            s.workspace.brushes.advanced.reset();
            return true;
        }
        900..=1099 => return advanced::action(s, op, arg, text),
        400..=411 => (),
        _ => return false,
    }
    if arg != fields::RESET && !valid_basic(op, arg) {
        return false;
    }
    s.workspace.brushes.overrides[(op - 400) as usize] = u16::try_from(arg).ok();
    true
}

fn valid_basic(op: u32, v: i32) -> bool {
    (400..=411).contains(&op) && fields::in_range(op, v)
}

pub(super) fn info(s: &super::Session, field: u32) -> u32 {
    let b = &s.workspace.brushes;
    match field {
        400..=411 => {
            b.overrides[(field - 400) as usize].map_or(fields::default_info(field), u32::from)
        }
        421 => b.status,
        422 => b.partial,
        423 => b.skipped,
        950..=1093 => b.capabilities(field - 950),
        900..=1099 => b.advanced.info(field),
        _ => 0,
    }
}

// The desktop decoder permits 256 MiB. Check the portable v1 frame *before*
// asking it to allocate masks, including the declared planes in truncated
// records. Only the existing decoder interprets and validates brush settings.
fn preflight(bytes: &[u8], set: bool) -> ImportResult<usize> {
    use BrushIssue::{Invalid, TooLarge};
    #[derive(serde::Deserialize)]
    struct Planes {
        grain: bool,
        secondary: Option<serde::de::IgnoredAny>,
    }
    fn number(input: &mut &[u8]) -> ImportResult<usize> {
        let mut value = [0; 4];
        input.read_exact(&mut value).map_err(|_| Invalid)?;
        Ok(u32::from_le_bytes(value) as usize)
    }
    let payload = bytes.strip_prefix(b"IRBR\x01\r\n\x1a").ok_or(Invalid)?;
    let (crc, stream) = payload.split_at_checked(4).ok_or(Invalid)?;
    if crc != crc32fast::hash(stream).to_le_bytes() {
        return Err(Invalid);
    }
    let mut decoder = Decompress::new(true);
    let mut body = Vec::new();
    body.try_reserve_exact(EXPANDED_LIMIT + 1)
        .map_err(|_| TooLarge)?;
    let status = decoder
        .decompress_vec(stream, &mut body, FlushDecompress::Finish)
        .map_err(|_| Invalid)?;
    if body.len() > EXPANDED_LIMIT {
        return Err(TooLarge);
    }
    if status != Status::StreamEnd || decoder.total_in() != stream.len() as u64 {
        return Err(Invalid);
    }
    let mut input = body.as_slice();
    let count = number(&mut input)?;
    if count > IMPORT_COUNT {
        return Err(TooLarge);
    }
    if count == 0 || (!set && count != 1) {
        return Err(Invalid);
    }
    for _ in 0..count {
        let len = number(&mut input)?;
        if len > 16 * 1024 {
            return Err(TooLarge);
        }
        let (header, rest) = input.split_at_checked(len).ok_or(Invalid)?;
        let layout: Planes = serde_json::from_slice(header).map_err(|_| Invalid)?;
        input = rest;
        let mask_count = 1 + usize::from(layout.grain) + usize::from(layout.secondary.is_some());
        for _ in 0..mask_count {
            let pixels = number(&mut input)?
                .checked_mul(number(&mut input)?)
                .ok_or(TooLarge)?;
            let bytes = pixels.checked_add(number(&mut input)?).ok_or(TooLarge)?;
            if bytes > EXPANDED_LIMIT {
                return Err(TooLarge);
            }
            input = input.get(bytes..).ok_or(Invalid)?;
        }
    }
    input.is_empty().then_some(count).ok_or(Invalid)
}

type ImportResult<T> = Result<T, BrushIssue>;

fn charge(left: &mut usize, amount: usize) -> ImportResult<()> {
    *left = left.checked_sub(amount).ok_or(BrushIssue::TooLarge)?;
    Ok(())
}

// Bound the source image before the desktop path expands it to RGBA8.
fn image_budget(data: &[u8], left: &mut usize) -> ImportResult<()> {
    use BrushIssue::*;
    let (w, h, stride) = if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        if data.get(8..16) != Some(b"\0\0\0\rIHDR") || data.len() < 33 {
            return Err(Invalid);
        }
        let w = u32::from_be_bytes(data[16..20].try_into().unwrap());
        let h = u32::from_be_bytes(data[20..24].try_into().unwrap());
        let mut chunks = &data[8..];
        while !chunks.is_empty() {
            let head = chunks.get(..8).ok_or(Invalid)?;
            let len = u32::from_be_bytes(head[..4].try_into().unwrap()) as usize;
            match &head[4..] {
                b"acTL" | b"fdAT" | b"fcTL" | b"zTXt" | b"iTXt" => return Err(Unsupported),
                b"iCCP" => {
                    let profile = chunks.get(8..8 + len).ok_or(Invalid)?;
                    let offset = profile.iter().position(|v| *v == 0).ok_or(Invalid)? + 2;
                    let z = flate2::read::ZlibDecoder::new(profile.get(offset..).ok_or(Invalid)?);
                    let n = std::io::copy(&mut z.take(512 * 1024 + 1), &mut std::io::sink())
                        .map_err(|_| Invalid)?;
                    if n > 512 * 1024 {
                        return Err(TooLarge);
                    }
                    charge(left, n as usize)?;
                }
                _ => {}
            }
            chunks = chunks.get(12 + len..).ok_or(Invalid)?;
        }
        (w, h, if data[24] == 16 { 8 } else { 4 })
    } else if data.starts_with(&[0xff, 0xd8]) {
        let (w, h) = image::ImageReader::with_format(Cursor::new(data), image::ImageFormat::Jpeg)
            .into_dimensions()
            .map_err(|_| Invalid)?;
        (w, h, 4)
    } else {
        return Err(Unsupported);
    };
    if !(1..=4096).contains(&w) || !(1..=4096).contains(&h) {
        return Err(TooLarge);
    }
    charge(left, w as usize * h as usize * stride)
}

fn abr_budget(data: &[u8]) -> ImportResult<()> {
    use BrushIssue::*;
    // This entry point also defers legacy and secondary bitmaps. Never
    // invoke the pattern decoder without a bound on its expanded size.
    let parser =
        brushkit_abr::parse_abr_all_deferred_without_patterns(data).map_err(|_| Invalid)?;
    let pack = &parser.pack;
    if pack
        .preset_count
        .max(pack.sampled_brushes.len())
        .max(pack.brushes.len() + pack.computed_presets.len())
        > IMPORT_COUNT
    {
        return Err(TooLarge);
    }
    let mut left = EXPANDED_LIMIT;
    for i in 0..pack.brushes.len() {
        charge(&mut left, parser.tip_decoded_len(i))?;
    }
    for d in pack
        .brushes
        .iter()
        .map(|b| &b.descriptor)
        .chain(pack.computed_presets.iter().map(|b| &b.descriptor))
    {
        if d.texture_pattern_id.is_some() {
            return Err(Unsupported);
        }
        if d.use_dual_brush {
            // A computed secondary can also require a generated primary.
            charge(&mut left, 2 * 256 * 256)?;
        }
    }
    charge(&mut left, parser.up_front_decoded_len())
}

// A small binary plist can refer to the same object many times. Walk the
// events without constructing a Value tree, charging every expanded reference.
fn check_metadata(content: &[u8]) -> ImportResult<()> {
    use serde::de::{
        Deserialize, DeserializeSeed, Deserializer, Error, MapAccess, SeqAccess, Visitor,
    };
    use std::cell::Cell;
    if content.len() > 256 * 1024 {
        return Err(BrushIssue::TooLarge);
    }
    struct Checked;
    #[derive(Clone, Copy)]
    struct Check<'a> {
        left: &'a Cell<usize>,
        depth: u8,
    }
    impl Check<'_> {
        fn spend<E: Error>(self, n: usize) -> Result<(), E> {
            self.left.set(
                self.left
                    .get()
                    .checked_sub(n)
                    .ok_or_else(|| E::custom("plist size"))?,
            );
            Ok(())
        }
    }
    impl<'de> Deserialize<'de> for Checked {
        fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            Check {
                left: &Cell::new(1024 * 1024),
                depth: 32,
            }
            .deserialize(d)?;
            Ok(Self)
        }
    }
    impl<'de> DeserializeSeed<'de> for Check<'_> {
        type Value = ();
        fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
            self.spend(128)?;
            if self.depth == 0 {
                return Err(D::Error::custom("plist depth"));
            }
            d.deserialize_any(Self {
                depth: self.depth - 1,
                ..self
            })
        }
    }
    impl<'de> Visitor<'de> for Check<'_> {
        type Value = ();
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("bounded brush metadata")
        }
        fn visit_map<A: MapAccess<'de>>(self, mut m: A) -> Result<(), A::Error> {
            while m.next_key_seed(self)?.is_some() {
                m.next_value_seed(self)?;
            }
            Ok(())
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<(), A::Error> {
            while a.next_element_seed(self)?.is_some() {}
            Ok(())
        }
        fn visit_str<E: Error>(self, s: &str) -> Result<(), E> {
            self.spend(s.len())
        }
        fn visit_bytes<E: Error>(self, b: &[u8]) -> Result<(), E> {
            self.spend(b.len())
        }
        fn visit_u64<E: Error>(self, _: u64) -> Result<(), E> {
            Ok(())
        }
        fn visit_i64<E: Error>(self, _: i64) -> Result<(), E> {
            Ok(())
        }
        fn visit_f64<E: Error>(self, _: f64) -> Result<(), E> {
            Ok(())
        }
        fn visit_bool<E: Error>(self, _: bool) -> Result<(), E> {
            Ok(())
        }
    }
    let _: Checked =
        plist::from_reader(Cursor::new(content)).map_err(|_| BrushIssue::Unsupported)?;
    Ok(())
}

fn procreate_budget(
    data: &[u8],
    set: bool,
    budget: &mut usize,
    count: &mut usize,
) -> ImportResult<()> {
    use BrushIssue::*;
    // Reject oversized directories before the ZIP reader builds its index.
    if data
        .windows(4)
        .filter(|v| *v == b"PK\x01\x02")
        .take(1025)
        .count()
        > 1024
    {
        return Err(TooLarge);
    }
    let mut archive = zip::ZipArchive::new(Cursor::new(data)).map_err(|_| Invalid)?;
    if archive.len() > 1024 {
        return Err(TooLarge);
    }
    let mut names = std::collections::HashSet::new();
    let mut members = std::collections::HashSet::new();
    for i in 0..archive.len() {
        let file = archive.by_index(i).map_err(|_| Invalid)?;
        if file.encrypted()
            || !matches!(
                file.compression(),
                zip::CompressionMethod::Stored | zip::CompressionMethod::Deflated
            )
        {
            return Err(Unsupported);
        }
        let name = file.name().map_err(|_| Invalid)?.to_ascii_lowercase();
        if name.len() > 1024 || name.contains("..") || !names.insert(name.clone()) {
            return Err(Unsupported);
        }
        let len = usize::try_from(file.size()).map_err(|_| TooLarge)?;
        charge(budget, len)?;
        let mut content = Vec::new();
        content.try_reserve_exact(len + 1).map_err(|_| TooLarge)?;
        file.take(len as u64 + 1)
            .read_to_end(&mut content)
            .map_err(|_| Invalid)?;
        if content.len() != len {
            return Err(Invalid);
        }
        if name.starts_with("reset/") || name.contains("/reset/") || name.contains("/quicklook/") {
            continue;
        }
        if name.ends_with(".brush") {
            if !set {
                return Err(Unsupported);
            }
            procreate_budget(&content, false, budget, count)?;
            continue;
        }
        if name.ends_with("brush.archive") || name == "brushset.plist" {
            check_metadata(&content)?;
        }
        for suffix in [
            "shape.png",
            "shape.jpg",
            "shape.jpeg",
            "grain.png",
            "grain.jpg",
            "grain.jpeg",
        ] {
            if let Some(prefix) = name.strip_suffix(suffix) {
                image_budget(&content, budget)?;
                if suffix.starts_with("shape") {
                    members.insert(prefix.to_owned());
                }
            }
        }
        if let Some(prefix) = name.strip_suffix("brush.archive") {
            members.insert(prefix.to_owned());
        }
    }
    charge(count, members.len())
}

fn sut_budget(data: &[u8]) -> ImportResult<()> {
    use BrushIssue::*;
    if !data.starts_with(b"SQLite format 3\0") {
        return Err(Invalid);
    }
    let mut db = rusqlite::Connection::open_in_memory()?;
    db.deserialize_read_exact("main", data, data.len(), true)
        .map_err(|_| Invalid)?;
    db.execute_batch("PRAGMA trusted_schema=OFF;PRAGMA query_only=ON;PRAGMA temp_store=MEMORY;")?;
    let mut left = EXPANDED_LIMIT;
    for table in ["Variant", "Node", "MaterialFile"] {
        let exists: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name=? COLLATE NOCASE)",
            [table],
            |r| r.get(0),
        )?;
        if !exists {
            continue;
        }
        let ordinary: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_list WHERE schema='main' AND name=? COLLATE NOCASE AND type='table')
             AND NOT EXISTS(SELECT 1 FROM pragma_table_xinfo(?) WHERE hidden!=0)",
            [table, table],
            |r| r.get(0),
        )?;
        if !ordinary {
            return Err(Unsupported);
        }
        let mut q = db.prepare(&format!("SELECT * FROM {table} LIMIT 129"))?;
        let mut rows = q.query([])?;
        let mut n = 0;
        while let Some(r) = rows.next()? {
            n += 1;
            if n > IMPORT_COUNT {
                return Err(TooLarge);
            }
            if table != "MaterialFile" {
                continue;
            }
            let Ok(rusqlite::types::ValueRef::Blob(mut tar)) = r.get_ref("FileData") else {
                continue;
            };
            // Only direct image records can be dimension-checked before
            // decoding. A proprietary nested .layer needs desktop import.
            while !tar.is_empty() {
                let hdr = tar.get(..512).ok_or(Invalid)?;
                if hdr.iter().all(|b| *b == 0) {
                    break;
                }
                let name = String::from_utf8_lossy(&hdr[..100])
                    .trim_end_matches('\0')
                    .to_ascii_lowercase();
                let raw = std::str::from_utf8(&hdr[124..136]).map_err(|_| Invalid)?;
                let len =
                    usize::from_str_radix(raw.trim_matches(['\0', ' ']), 8).map_err(|_| Invalid)?;
                tar = &tar[512..];
                let bytes = tar.get(..len).ok_or(Invalid)?;
                if name.ends_with(".layer") {
                    return Err(Unsupported);
                }
                if name.ends_with(".png") {
                    image_budget(bytes, &mut left)?;
                }
                tar = tar.get(len.div_ceil(512) * 512..).ok_or(Invalid)?;
            }
        }
    }
    Ok(())
}

fn import(path: &Path) -> ImportResult<BrushPack> {
    use BrushIssue::*;
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .ok_or(Unsupported)?
        .to_ascii_lowercase();
    if !matches!(
        ext.as_str(),
        "irbrush" | "irbrushset" | "png" | "abr" | "sut" | "brush" | "brushset"
    ) {
        return Err(Unsupported);
    }
    if !path.is_file() {
        return Err(Read);
    }
    let file = std::fs::File::open(path).map_err(|_| Read)?;
    let len = file.metadata().map_err(|_| Read)?.len();
    if len > INPUT_LIMIT as u64 {
        return Err(TooLarge);
    }
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(len as usize + 1)
        .map_err(|_| TooLarge)?;
    file.take(len + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Read)?;
    if bytes.len() != len as usize {
        return Err(Read);
    }
    let mut budget = EXPANDED_LIMIT;
    let mut slots = IMPORT_COUNT;
    let expected = match ext.as_str() {
        "irbrush" | "irbrushset" => Some(preflight(&bytes, ext == "irbrushset")?),
        "png" => {
            image_budget(&bytes, &mut budget)?;
            None
        }
        "abr" => {
            abr_budget(&bytes)?;
            None
        }
        "sut" => {
            sut_budget(&bytes)?;
            None
        }
        "brush" | "brushset" => {
            procreate_budget(&bytes, ext == "brushset", &mut budget, &mut slots)?;
            None
        }
        _ => return Err(Unsupported),
    };
    let pack = decode_brushes(path, &bytes)?;
    if pack.brushes.len() + pack.skipped > IMPORT_COUNT {
        return Err(TooLarge);
    }
    if expected.is_some_and(|count| pack.skipped != 0 || pack.brushes.len() != count) {
        return Err(Invalid);
    }
    Ok(pack)
}

fn preset(index: u32) -> Option<&'static Arc<ImportedBrush>> {
    static TIPS: OnceLock<Box<[Arc<ImportedBrush>]>> = OnceLock::new();
    TIPS.get_or_init(|| {
        BrushLibrary::workspace_essentials()
            .map(|pack| pack.brushes.into_iter().map(Arc::new).collect())
            .unwrap_or_default()
    })
    // 20..147 are already persistent import IDs. Append new native tips
    // at 148..153 so opening an older shelf never shifts its references.
    .get(match index {
        0..=9 => index,
        138..=143 => index - 128,
        _ => return None,
    } as usize)
}

pub(super) fn size(index: u32) -> u32 {
    preset(index).map_or(0, |tip| tip.preset.size.round() as u32)
}

impl Brushes {
    pub(super) fn vector_dynamics(&self, kind: u32) -> Option<Dynamics> {
        let mut d = match kind {
            0..=2 => Dynamics::default(),
            10..=153 => self.resolve(kind - 10)?.preset.dynamics,
            _ => return None,
        };
        self.apply(&mut d);
        Some(d)
    }
    pub(super) fn apply(&self, d: &mut Dynamics) {
        for (i, value) in self.overrides.iter().enumerate() {
            let Some(v) = *value else { continue };
            let ratio = f32::from(v) / 100.;
            match i {
                0 => d.spacing = ratio,
                1 => d.hardness = ratio,
                2 => d.min_size = ratio,
                3 => d.opacity_pressure = ratio,
                4 => d.gamma = ratio,
                5 => d.aspect = ratio,
                6 => d.angle = f32::from(v),
                7 => d.feel.antialias = v as u8,
                8 => d.build_up = v != 0,
                9 => d.feel.grain = ratio,
                10 => d.feel.edge = f32::from(v),
                11 => d.tilt = v != 0,
                _ => unreachable!(),
            }
        }
        self.advanced.apply(d);
    }
    pub(super) fn append_pack(&mut self, pack:BrushPack)->usize{
        let mut used=self.imports.iter().map(|b|b.memory()).sum::<usize>();
        let before=self.imports.len();
        for brush in pack.brushes{
            if self.imports.len()>=IMPORT_COUNT {break;}
            let bytes=brush.memory();
            if used.saturating_add(bytes)>64*1024*1024 {continue;}
            used+=bytes;
            self.imports.push(Arc::new(brush));
        }
        if before!=self.imports.len(){self.material_revision=self.material_revision.wrapping_add(1);}
        self.imports.len()-before
    }
    pub(super) fn append(&mut self, path: &Path) -> bool {
        let mut incoming = Self::default();
        let ok = incoming.load(path);
        self.status = incoming.status;
        self.partial = incoming.partial;
        self.skipped = incoming.skipped;
        if !ok || incoming.imports.is_empty() {
            return false;
        }
        if self.imports.len() + incoming.imports.len() > IMPORT_COUNT
            || self
                .imports
                .iter()
                .chain(&incoming.imports)
                .map(|t| t.memory())
                .sum::<usize>()
                > 64 * 1024 * 1024
        {
            self.status = 3;
            return false;
        }
        self.imports.append(&mut incoming.imports);
        self.material_revision = self.material_revision.wrapping_add(1);
        true
    }
    pub(super) fn load(&mut self, path: &Path) -> bool {
        self.partial = 0;
        self.skipped = 0;
        let pack = match import(path) {
            Ok(pack) => pack,
            Err(e) => {
                self.status = match e {
                    BrushIssue::Unsupported | BrushIssue::MissingTip => 2,
                    BrushIssue::TooLarge => 3,
                    _ => 4,
                };
                return false;
            }
        };
        self.partial = pack
            .brushes
            .iter()
            .filter(|b| {
                b.partial
                    || !b.notices().is_empty()
                    || matches!(b.format, BrushFormat::Brush | BrushFormat::Brushset)
            })
            .count() as u32;
        self.skipped = pack.skipped as u32;
        self.status = u32::from(self.partial > 0 || self.skipped > 0);
        self.imports = pack.brushes.into_iter().map(Arc::new).collect();
        self.material_revision = self.material_revision.wrapping_add(1);
        self.advanced.replaced();
        true
    }

    pub(super) fn count(&self) -> usize {
        BUILT_INS as usize + self.imports.len()
    }

    fn resolve(&self, index: u32) -> Option<&Arc<ImportedBrush>> {
        if index < BUILT_INS || (138..=143).contains(&index) {
            preset(index)
        } else {
            self.imports.get((index - BUILT_INS) as usize)
        }
    }

    pub(super) fn name(&self, index: u32) -> Option<&str> {
        Some(self.resolve(index)?.preset.name.as_str())
    }

    pub(super) fn size(&self, index: u32) -> u32 {
        if index < BUILT_INS || (138..=143).contains(&index) {
            return size(index);
        }
        self.resolve(index)
            .map_or(0, |tip| tip.preset.size.round().max(1.) as u32)
    }



    pub(super) fn begin_with_fence(
        &mut self,
        engine: &mut Engine,
        kind: u32,
        brush: Brush,
        point: Sample,
        controls: [i32; 2],
        overflow: Option<(u8, i8)>,
        symmetry: Symmetry,
    ) -> bool {
        let controls = controls.map(|v| if v < 0 { -1. } else { v as f32 / 100. });
        self.start(
            engine,
            kind,
            brush,
            point,
            controls,
            overflow,
            symmetry,
            brush.tip == Tip::Eraser,
        )
    }

    fn start(
        &mut self,
        engine: &mut Engine,
        kind: u32,
        mut brush: Brush,
        point: Sample,
        [stabilizer, flow]: [f32; 2],
        overflow: Option<(u8, i8)>,
        symmetry: Symmetry,
        erase: bool,
    ) -> bool {
        let (tip, mut dynamics) = match kind {
            0..=2 => {
                brush.tip = match kind {
                    1 => Tip::Pencil,
                    2 => Tip::Eraser,
                    _ => Tip::Ink,
                };
                (None, Dynamics::default())
            }
            3..=5 => {
                brush.tip = Tip::Ink;
                let nib = match kind {
                    3 => Nib::Glaze,
                    4 => Nib::Smudge,
                    _ => Nib::Blur,
                };
                (None, Dynamics::preset(nib))
            }
            10..=153 => {
                let Some(tip) = self.material(kind - 10) else {
                    return false;
                };
                brush.tip = match tip.preset.tool {
                    Tool::Pencil => Tip::Pencil,
                    Tool::Erase => Tip::Eraser,
                    _ => Tip::Ink,
                };
                let dynamics = tip.preset.dynamics;
                (Some(tip), dynamics)
            }
            _ => return false,
        };
        let original = dynamics.nib;
        self.apply(&mut dynamics);
        // Dedicated glaze / blending tools keep their material behaviour
        // even when a watercolour override remains set in the editor.
        if (3..=5).contains(&kind) {
            dynamics.nib = original;
            dynamics.feel.native_paint = None;
        }
        if stabilizer != -1. {
            dynamics.stabilizer = stabilizer;
        }
        if flow != -1. {
            dynamics.flow = flow;
        }
        let fence = if let Some((tolerance, expand)) = overflow {
            if engine.target() != Target::Pixels || engine.quick_mask() {
                return false;
            }
            let Some(fence) = engine.brush_fence(point, tolerance, expand) else {
                return false;
            };
            Some(fence)
        } else {
            None
        };
        let material_tip = brush.tip;
        if erase {
            brush.tip = Tip::Eraser;
        }
        engine.begin_guarded(
            brush,
            dynamics,
            point,
            tip,
            symmetry,
            [255; 3],
            None,
            fence,
            material_tip,
        )
    }
}
