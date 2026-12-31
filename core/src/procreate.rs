//! Read Procreate documents in memory. The keyed archive contains references
//! back to the document, so resolve only fields we use, never expand the graph.
//! Format notes: https://topsd.app/procreate-file-format-internals
use crate::*;
use plist::{Dictionary, Value};
use std::{
    collections::{HashMap, HashSet},
    io::{self, Cursor, Read},
};
use zip::ZipArchive;

type Package<'a> = ZipArchive<Cursor<&'a [u8]>>;
const METADATA_LIMIT: usize = 32 * 1024 * 1024;

fn member(zip: &mut Package, index: usize, limit: usize) -> io::Result<Vec<u8>> {
    let file = zip.by_index(index).map_err(|_| invalid_art())?;
    let size = file.size();
    if size > limit as u64 {
        return Err(too_large());
    }
    let mut bytes = Vec::with_capacity(size as usize);
    file.take(size + 1).read_to_end(&mut bytes)?;
    if bytes.len() != size as usize {
        return Err(invalid_art());
    }
    Ok(bytes)
}

fn pull<'a>(src: &mut &'a [u8], n: usize) -> io::Result<&'a [u8]> {
    src.split_off(..n).ok_or_else(invalid_art)
}
fn word(src: &mut &[u8]) -> io::Result<usize> {
    Ok(u32::from_le_bytes(pull(src, 4)?.try_into().unwrap()) as usize)
}

/// Apple's Compression framework uses linked blocks, including raw blocks.
fn apple_lz4(mut data: &[u8], out: &mut [u8]) -> io::Result<()> {
    let mut offset = 0;
    loop {
        let magic = pull(&mut data, 4)?;
        if magic == b"bv4$" && offset == out.len() && data.is_empty() {
            return Ok(());
        }
        let size = word(&mut data)?;
        if size == 0 || size > out.len() - offset {
            return Err(invalid_art());
        }
        let (prior, rest) = out.split_at_mut(offset);
        let dst = &mut rest[..size];
        match magic {
            b"bv4-" => dst.copy_from_slice(pull(&mut data, size)?),
            b"bv41" => {
                let compressed = word(&mut data)?;
                let dict = &prior[offset.saturating_sub(65536)..];
                let n = lz4_flex::block::decompress_into_with_dict(
                    pull(&mut data, compressed)?,
                    dst,
                    dict,
                )
                .map_err(|_| invalid_art())?;
                if n != size {
                    return Err(invalid_art());
                }
            }
            _ => return Err(invalid_art()),
        }
        offset += size;
    }
}

struct Chunk {
    index: usize,
    col: usize,
    row: usize,
    codec: Codec,
}
enum Codec {
    AppleLz4,
    Lzo,
    Unsupported,
}
type Index = HashMap<String, Vec<Chunk>>;

fn index_tiles(zip: &Package, prefix: &str) -> io::Result<Index> {
    let mut files = Index::new();
    for (index, raw) in zip.file_names_raw().enumerate() {
        let Some(name) = raw
            .strip_prefix(prefix.as_bytes())
            .and_then(|p| std::str::from_utf8(p).ok())
        else {
            continue;
        };
        let Some((uuid, file)) = name.split_once('/') else {
            continue;
        };
        let Some((coords, ext)) = file.rsplit_once('.') else {
            continue;
        };
        if coords.contains('/') || !coords.contains('~') {
            continue;
        }
        if uuid.len() > 128 {
            return Err(invalid_art());
        }
        let (col, row) = coords.split_once('~').ok_or_else(invalid_art)?;
        files.entry(uuid.to_owned()).or_default().push(Chunk {
            index,
            col: col.parse().map_err(|_| invalid_art())?,
            row: row.parse().map_err(|_| invalid_art())?,
            codec: match ext {
                "lz4" => Codec::AppleLz4,
                "chunk" => Codec::Lzo,
                _ => Codec::Unsupported,
            },
        });
    }
    Ok(files)
}

struct Layout {
    w: usize,
    h: usize,
    side: usize,
    transpose: bool,
    reverse_x: bool,
    reverse_y: bool,
}
impl Layout {
    fn new(a: &Archive, root: &Dictionary) -> io::Result<Self> {
        let size = a
            .get(root, "size")
            .and_then(Value::as_string)
            .ok_or_else(invalid_art)?;
        let (w, h) = size
            .trim_matches(['{', '}'])
            .split_once(',')
            .ok_or_else(invalid_art)?;
        let w = w.trim().parse().map_err(|_| invalid_art())?;
        let h = h.trim().parse().map_err(|_| invalid_art())?;
        if !shape_ok(w, h) {
            return Err(too_large());
        }
        let side = root
            .get("tileSize")
            .map_or(Some(256), Value::as_unsigned_integer)
            .ok_or_else(invalid_art)? as usize;
        if !(1..=1024).contains(&side) {
            return Err(invalid_art());
        }
        // Both tile indices and pixel rows count from the bottom. Apply
        // orientation in that coordinate space, then flip the displayed axes.
        let (transpose, x, y) = match root
            .get("orientation")
            .map_or(Some(1), Value::as_unsigned_integer)
        {
            Some(1) => (false, false, true),
            Some(2) => (false, true, false),
            Some(3) => (true, true, true),
            Some(4) => (true, false, false),
            _ => return Err(invalid_art()),
        };
        Ok(Self {
            w,
            h,
            side,
            transpose,
            reverse_x: x ^ flag(root, "flippedHorizontally"),
            reverse_y: y ^ flag(root, "flippedVertically"),
        })
    }
    fn size(&self) -> (usize, usize) {
        if self.transpose {
            (self.h, self.w)
        } else {
            (self.w, self.h)
        }
    }
    /// Visit one native tile at a time, keeping empty blocks sparse. Source
    /// rectangles at the right/top edge are cropped, never padded to tileSize.
    fn place<const N: usize>(
        &self,
        dst: &mut Plane<N>,
        origin: (usize, usize),
        size: (usize, usize),
        bytes: &[u8],
        limit: usize,
    ) -> io::Result<()> {
        let (w, h) = self.size();
        let (sx, sy) = origin;
        let (sw, sh) = size;
        let (x, y, width, height) = if self.transpose {
            (sy, sx, sh, sw)
        } else {
            (sx, sy, sw, sh)
        };
        let left = if self.reverse_x { w - x - width } else { x };
        let top = if self.reverse_y { h - y - height } else { y };
        let default = if N == 1 { 255 } else { 0 };
        let mut y = top;
        while y < top + height {
            let end_y = (y + SIDE - y % SIDE).min(top + height);
            let mut x = left;
            while x < left + width {
                let end_x = (x + SIDE - x % SIDE).min(left + width);
                let (k, start) = at(w.div_ceil(SIDE), x, y);
                let mut block = None;
                let mut plane = Some(&mut *dst);
                for j in y..end_y {
                    let v = if self.reverse_y {
                        top + height - 1 - j
                    } else {
                        j - top
                    };
                    for i in x..end_x {
                        let u = if self.reverse_x {
                            left + width - 1 - i
                        } else {
                            i - left
                        };
                        let p = if self.transpose {
                            u * sw + v
                        } else {
                            v * sw + u
                        };
                        let src = &bytes[p * N..p * N + N];
                        if src == [default; N] {
                            continue;
                        }
                        let tile =
                            block.get_or_insert_with(|| plane.take().unwrap().edit(k, default));
                        let t = (start + (j - y) * SIDE + i - x) * N;
                        tile[t..t + N].copy_from_slice(src);
                    }
                }
                if dst.len() > limit {
                    return Err(too_large());
                }
                x = end_x;
            }
            y = end_y;
        }
        Ok(())
    }
    fn plane<const N: usize>(
        &self,
        zip: &mut Package,
        chunks: &[Chunk],
        limit: usize,
        remaining: &mut usize,
    ) -> io::Result<Plane<N>> {
        let mut out = Plane::default();
        let mut seen = HashSet::new();
        for chunk in chunks {
            if chunk.col >= self.w.div_ceil(self.side)
                || chunk.row >= self.h.div_ceil(self.side)
                || !seen.insert((chunk.col, chunk.row))
            {
                return Err(invalid_art());
            }
            let (x, y) = (chunk.col * self.side, chunk.row * self.side);
            let (sw, sh) = ((self.w - x).min(self.side), (self.h - y).min(self.side));
            let len = sw * sh * N;
            *remaining = remaining.checked_sub(len).ok_or_else(too_large)?;
            let input = member(zip, chunk.index, len * 2 + 1024)?;
            let mut bytes = vec![0; len];
            match chunk.codec {
                Codec::AppleLz4 => apple_lz4(&input, &mut bytes)?,
                Codec::Lzo => {
                    if lzo::decompress_into(&input, &mut bytes).map_err(|_| invalid_art())? != len {
                        return Err(invalid_art());
                    }
                }
                Codec::Unsupported => return Err(invalid_art()),
            }
            if N == 4 {
                for c in bytes.as_chunks_mut::<4>().0 {
                    let a = c[3] as u32;
                    match a {
                        0 => *c = [0; 4],
                        255 => (),
                        _ => {
                            for v in &mut c[..3] {
                                *v = ((*v as u32 * 255 + a / 2) / a).min(255) as u8;
                            }
                        }
                    }
                }
            }
            self.place(&mut out, (x, y), (sw, sh), &bytes, limit)?;
        }
        Ok(out)
    }
}

struct Archive<'a>(&'a [Value]);
impl<'a> Archive<'a> {
    fn resolve(&self, value: &'a Value) -> Option<&'a Value> {
        match value.as_uid().map(|id| id.get()) {
            Some(0) => None,
            Some(n) => self.0.get(n as usize),
            None => Some(value),
        }
    }
    fn get(&self, dict: &'a Dictionary, key: &str) -> Option<&'a Value> {
        self.resolve(dict.get(key)?)
    }
    fn list(&self, value: &'a Value) -> io::Result<&'a [Value]> {
        let array = if let Some(d) = value.as_dictionary() {
            self.get(d, "NS.objects").ok_or_else(invalid_art)?
        } else {
            value
        };
        array.as_array().map(Vec::as_slice).ok_or_else(invalid_art)
    }
    fn chunks<'b>(&self, dict: &'a Dictionary, files: &'b Index) -> io::Result<&'b [Chunk]> {
        let uuid = self
            .get(dict, "UUID")
            .and_then(Value::as_string)
            .filter(|s| !s.is_empty())
            .ok_or_else(invalid_art)?;
        let chunks = files.get(uuid).map_or(&[][..], Vec::as_slice);
        if chunks.is_empty()
            && flag(dict, "contentsRectValid")
            && let Some(rect) = self.get(dict, "contentsRect").and_then(Value::as_data)
            && rect.len() == 32
            && rect[16..]
                .as_chunks::<8>()
                .0
                .iter()
                .all(|v| f64::from_le_bytes(*v) > 0.)
        {
            return Err(invalid_art());
        }
        Ok(chunks)
    }
}

fn flag(dict: &Dictionary, key: &str) -> bool {
    dict.get(key).and_then(Value::as_boolean).unwrap_or(false)
}
fn number(value: &Value) -> Option<f64> {
    value
        .as_real()
        .or_else(|| value.as_signed_integer().map(|n| n as f64))
        .filter(|v| v.is_finite())
}
fn blend(src: &Dictionary, report: &mut ImportReport) -> Blend {
    use Blend::*;
    let key = ["extendedBlend2", "extendedBlend", "blend"]
        .into_iter()
        .find_map(|k| src.get(k).and_then(Value::as_signed_integer))
        .unwrap_or_default();
    if matches!(key, 15 | 16 | 19) {
        report.note(Warning::Blend);
    }
    match key {
        0 => Normal,
        1 => Multiply,
        2 => Screen,
        3 => Add,
        4 => Lighten,
        5 => Exclusion,
        6 => Difference,
        7 => Subtract,
        8 => LinearBurn,
        9 => ColorDodge,
        10 => ColorBurn,
        11 => Overlay,
        12 => HardLight,
        13 => Color,
        14 => Luminosity,
        15 => Hue,
        16 => Saturation,
        17 => SoftLight,
        19 => Darken,
        20 => HardMix,
        21 => VividLight,
        22 => LinearLight,
        23 => PinLight,
        24 => LighterColor,
        25 => DarkerColor,
        26 => Divide,
        _ => {
            report.note(Warning::Blend);
            Normal
        }
    }
}

struct Reader<'a, 'b, 'c> {
    graph: Archive<'a>,
    selected: Option<&'a Value>,
    active: Option<(usize, Target)>,
    files: &'b Index,
    zip: &'b mut Package<'c>,
    layout: &'b Layout,
    doc: Snapshot,
    report: ImportReport,
    remaining: usize,
    visited: HashSet<plist::Uid>,
}
impl<'a> Reader<'a, '_, '_> {
    fn layers(&mut self, array: &'a Value, parent: Option<u32>, depth: usize) -> io::Result<()> {
        if depth > MAX_DEPTH {
            return Err(too_large());
        }
        for reference in self.graph.list(array)?.iter().rev() {
            if self.doc.layer_count() >= MAX_LAYERS {
                return Err(too_large());
            }
            if let Some(&uid) = reference.as_uid()
                && !self.visited.insert(uid)
            {
                return Err(invalid_art());
            }
            let node = self.graph.resolve(reference).ok_or_else(invalid_art)?;
            let src = node.as_dictionary().ok_or_else(invalid_art)?;
            let name = self
                .graph
                .get(src, "name")
                .and_then(Value::as_string)
                .unwrap_or_default();
            let id = self.doc.next;
            let mut dst = self.doc.page.fresh(imported_name(name, id));
            dst.parent = parent;
            dst.hidden = flag(src, "hidden") || flag(src, "isHidden");
            dst.locked = flag(src, "locked") || flag(src, "isLocked");
            dst.alpha_lock = flag(src, "preserve");
            dst.clip = flag(src, "clipped") || flag(src, "isClipped");
            dst.opacity = (self
                .graph
                .get(src, "opacity")
                .and_then(number)
                .unwrap_or(1.)
                * 255.)
                .round() as u8;
            dst.blend = blend(src, &mut self.report);
            if let Some(children) = self.graph.get(src, "children") {
                dst.kind = Kind::Group;
                dst.pass_through = dst.blend == Blend::Normal;
                self.layers(children, Some(id), depth + 1)?;
            } else {
                if self.graph.get(src, "text").is_some()
                    || self.graph.get(src, "textPDF").is_some()
                    || src
                        .get("type")
                        .and_then(Value::as_unsigned_integer)
                        .unwrap_or(0)
                        != 0
                {
                    self.report.note(Warning::SpecialLayers);
                }
                let chunks = self.graph.chunks(src, self.files)?;
                dst.tiles = self.layout.plane(
                    self.zip,
                    chunks,
                    memory::tile_limit().saturating_sub(self.doc.tile_count()),
                    &mut self.remaining,
                )?;
            }
            let mask = self.graph.get(src, "mask");
            if let Some(value) = mask {
                let m = value.as_dictionary().ok_or_else(invalid_art)?;
                let chunks = self.graph.chunks(m, self.files)?;
                dst.info.mask = true;
                dst.mask_enabled = !flag(m, "hidden");
                dst.mask = self.layout.plane(
                    self.zip,
                    chunks,
                    memory::tile_limit().saturating_sub(self.doc.tile_count()+dst.tiles.len()),
                    &mut self.remaining,
                )?;
                if m.get("opacity").and_then(number).is_some_and(|o| o != 1.) {
                    self.report.note(Warning::Mask);
                }
            }
            if let Some(selected) = self.selected {
                if std::ptr::eq(selected, node) {
                    self.active = Some((self.doc.layer_count(), Target::Pixels));
                } else if mask.is_some_and(|m| std::ptr::eq(m, selected)) {
                    self.active = Some((self.doc.layer_count(), Target::Mask));
                }
            }
            self.doc.layers.push(dst);
        }
        Ok(())
    }
    fn read(mut self, root: &'a Dictionary) -> io::Result<Engine> {
        if self
            .graph
            .get(root, "animation")
            .and_then(Value::as_dictionary)
            .and_then(|a| a.get("animationMode"))
            .and_then(Value::as_unsigned_integer)
            .is_some_and(|mode| mode != 0)
        {
            self.report.note(Warning::Unsupported);
        }
        let layers = self
            .graph
            .get(root, "unwrappedLayers")
            .or_else(|| self.graph.get(root, "layers"))
            .ok_or_else(invalid_art)?;
        let background = self
            .graph
            .get(root, "backgroundColor")
            .and_then(Value::as_data);
        if let Some(bytes) = background {
            if bytes.len() != 16 {
                return Err(invalid_art());
            }
            let rgba: Rgba = std::array::from_fn(|i| {
                (f32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap()) * 255.).round()
                    as u8
            });
            let mut layer = self.doc.page.fresh("Background");
            layer.hidden = flag(root, "backgroundHidden");
            layer.locked = true;
            layer.tiles = Ink::solid(self.doc.w, self.doc.h, rgba);
            self.doc.layers.push(layer);
        }
        let before = self.doc.layer_count();
        self.layers(layers, None, 0)?;
        if self.doc.layer_count() == before {
            return Err(invalid_art());
        }
        let mut e = finish_import(self.doc, self.report)?;
        if let Some((i, target)) = self.active {
            e.state.active = i;
            e.set_target(target);
        }
        Ok(e)
    }
}

fn report() -> ImportReport {
    ImportReport {
        format: "Procreate",
        warnings: vec![],
        affected: vec![],
    }
}
fn document(zip: &mut Package, prefix: &str, metadata: usize) -> io::Result<Engine> {
    let bytes = member(zip, metadata, METADATA_LIMIT)?;
    if !bytes.starts_with(b"bplist00") {
        return Err(invalid_art());
    }
    let plist = Value::from_reader(Cursor::new(bytes)).map_err(|_| invalid_art())?;
    let top = plist.as_dictionary().ok_or_else(invalid_art)?;
    let objects = top
        .get("$objects")
        .and_then(Value::as_array)
        .ok_or_else(invalid_art)?;
    let graph = Archive(objects);
    let arch = top
        .get("$top")
        .and_then(Value::as_dictionary)
        .ok_or_else(invalid_art)?;
    let root = graph
        .get(arch, "root")
        .and_then(Value::as_dictionary)
        .ok_or_else(invalid_art)?;
    let layout = Layout::new(&graph, root)?;
    let (w, h) = layout.size();
    let files = index_tiles(zip, prefix)?;
    let mut doc = Snapshot::fresh(Page::new(w, h, 1).ok_or_else(too_large)?);
    doc.layers.clear();
    if let Some(dpi) = graph
        .get(root, "SilicaDocumentArchiveDPIKey")
        .and_then(number)
    {
        doc.settings.dpi = (dpi.round() as u16).clamp(1, 9600);
    }
    let mut report = report();
    if let Some(profile) = graph
        .get(root, "colorProfile")
        .and_then(Value::as_dictionary)
    {
        let name = graph
            .get(profile, "SiColorProfileArchiveICCNameKey")
            .and_then(Value::as_string);
        let data = graph
            .get(profile, "SiColorProfileArchiveICCDataKey")
            .and_then(Value::as_data)
            .unwrap_or_default();
        import_rgb(&mut doc, data, &mut report);
        if !doc.rgb_profile.is_empty() {
            if let Some(s) = name.filter(|s| {
                !s.is_empty() && *s != "ColorspaceDerived" && s.len() <= 128 && !s.contains('\0')
            }) {
                doc.settings.profile_name = s.to_owned();
            }
        } else if data.is_empty() && name.is_some_and(|n| !n.starts_with("sRGB")) {
            report.note(Warning::Profile);
        }
    }
    let selected = graph
        .get(root, "selectedLayer")
        .or_else(|| graph.get(root, "primaryItem"));
    let composite = graph.get(root, "composite").and_then(Value::as_dictionary);
    let reader = Reader {
        graph: Archive(objects),
        selected,
        active: None,
        files: &files,
        zip,
        layout: &layout,
        doc: doc.clone(),
        report: report.clone(),
        // Account for work even when the decoded tiles contain only defaults.
        remaining: 4 * MAX_GRID_TILES * BYTES,
        visited: HashSet::new(),
    };
    match reader.read(root) {
        Ok(e) => Ok(e),
        Err(err) => {
            let Some(src) = composite else {
                return Err(err);
            };
            let chunks = graph.chunks(src, &files)?;
            if chunks.is_empty() {
                return Err(err);
            }
            let mut layer = doc.page.fresh("Procreate");
            let mut remaining = MAX_PIXELS * 4;
            layer.tiles = layout.plane(zip, chunks, memory::tile_limit(), &mut remaining)?;
            doc.layers.push(layer);
            report.note(Warning::Composite);
            finish_import(doc, report)
        }
    }
}

impl Engine {
    /// Open an editable document, with explicit notices if only Procreate's
    /// flattened image or a reduced, already-oriented QuickLook preview survives.
    pub fn decode_procreate(data: &[u8]) -> io::Result<Self> {
        if data.len() > LIMIT || !data.starts_with(b"PK\x03\x04") {
            return Err(invalid_art());
        }
        let mut zip = ZipArchive::new(Cursor::new(data)).map_err(|_| invalid_art())?;
        if zip.len() > 4 * MAX_GRID_TILES || zip.has_duplicate_names() {
            return Err(invalid_art());
        }
        let mut source = None;
        for (index, path) in zip.file_names_raw().enumerate() {
            if let Some(bytes) = path.strip_suffix(b"Document.archive")
                && (bytes.is_empty() || bytes.ends_with(b"/"))
            {
                if source.is_some() {
                    return Err(invalid_art());
                }
                source = Some((
                    index,
                    std::str::from_utf8(bytes)
                        .map_err(|_| invalid_art())?
                        .to_owned(),
                ));
            }
        }
        let (metadata, prefix) = source.ok_or_else(invalid_art)?;
        document(&mut zip, &prefix, metadata).or_else(|err| {
            let index = zip
                .index_for_name(&format!("{prefix}QuickLook/Thumbnail.png"))
                .ok_or(err)?;
            let image = member(&mut zip, index, METADATA_LIMIT)?;
            if !image.starts_with(b"\x89PNG\r\n\x1a\n") {
                return Err(invalid_art());
            }
            let mut e = Self::decode_raster(&image)?;
            e.import = report();
            e.import.note(Warning::Thumbnail);
            Ok(e)
        })
    }
}
