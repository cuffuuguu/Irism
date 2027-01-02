//! External interchange for the experimental workspace. A snapshot export
//! creates a new delivery copy only. It can never replace an external file.
use crate::{Engine, Kind, Photoshop, Snapshot, Warning};
use std::{
    fs::{self, File},
    io::{Cursor, Read, Write},
    path::Path,
};

const MIB: usize = 1 << 20;
const CONVERSION: u32 = 1;
const MERGED: u32 = 2;
const THUMBNAIL: u32 = 4;
const STRUCTURE: u32 = 8;
const COLOUR: u32 = 16;
const OMITTED: u32 = 32;

fn warnings(notes: &[Warning]) -> u32 {
    use Warning::*;
    notes.iter().fold(CONVERSION, |bits, w| {
        bits | match w {
            Composite | PrintMerge => MERGED,
            Thumbnail => THUMBNAIL,
            PsdText | RasterText | SpecialLayers | VectorAppearance | GradientAppearance
            | ClipEffectAppearance | Mask | Parts | ToneBaked => STRUCTURE,
            Precision | Profile | Blend => COLOUR,
            PsdChannels | PsdLayerLimit | Cropped | CanvasOnly | Pages | Unsupported | DataLoss
            | ToneOmitted => OMITTED,
        }
    })
}

#[derive(Clone, Copy)]
struct Limits {
    bytes: usize,
    side: usize,
    area: usize,
    layers: usize,
    // Aggregate pixel area of decoded planes. Independent of compressed size.
    planes: usize,
}
impl Limits {
    fn new(mobile: bool) -> Self {
        if mobile {
            let budget = super::limits::mobile();
            Self {
                bytes: budget.bytes,
                side: budget.side,
                area: budget.area,
                layers: budget.layers,
                planes: budget.planes,
            }
        } else {
            Self {
                bytes: 256 * MIB,
                side: crate::MAX_DIM,
                area: crate::MAX_PIXELS,
                layers: crate::MAX_LAYERS,
                planes: 256 * MIB,
            }
        }
    }
    fn dimensions(self, w: usize, h: usize) -> bool {
        (1..=self.side).contains(&w) && (1..=self.side).contains(&h) && w * h <= self.area
    }
    fn png_preview(self, b: &[u8]) -> bool {
        if b.len() < 24 || !b.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR") {
            return false;
        }
        self.dimensions(
            u32::from_be_bytes(b[16..20].try_into().unwrap()) as usize,
            u32::from_be_bytes(b[20..24].try_into().unwrap()) as usize,
        )
    }
}

pub(super) fn open(path: &Path, mobile: bool) -> Option<(Engine, u32)> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    if !matches!(ext.as_str(), "psd" | "psb" | "clip" | "procreate") {
        return None;
    }
    let limits = Limits::new(mobile);
    let mut f = File::open(path).ok()?;
    let info = f.metadata().ok()?;
    let size = usize::try_from(info.len()).ok()?;
    if !info.is_file() || !(26..=limits.bytes).contains(&size) {
        return None;
    }
    let mut data = Vec::new();
    data.try_reserve_exact(size).ok()?;
    data.resize(size, 0);
    f.read_exact(&mut data).ok()?;
    if f.read(&mut [0]).ok()? != 0 {
        return None;
    }
    drop(f);
    let e = match ext.as_str() {
        "psd" | "psb" => {
            psd_preflight(&data, limits, ext == "psb")?;
            Engine::decode_photoshop(&data).ok()?
        }
        "procreate" => {
            procreate_preflight(&data, limits)?;
            Engine::decode_procreate(&data).ok()?
        }
        #[cfg(feature = "clip-interop")]
        "clip" => {
            clip_preflight(&data, limits)?;
            Engine::decode_clip(data).ok()?
        }
        _ => return None,
    };
    let doc = e.doc();
    if !limits.dimensions(doc.width(), doc.height())
        || doc.layer_count() > limits.layers
        || doc.page_count() != 1
        || doc.total_tiles() > limits.planes / crate::AREA
    {
        return None;
    }
    let flags = warnings(&e.import.warnings);
    Some((e, flags))
}
fn psd_preflight(data: &[u8], limits: Limits, large: bool) -> Option<()> {
    if data.len() < 26 || !data.starts_with(b"8BPS") || data[4..6] != [0, if large { 2 } else { 1 }]
    {
        return None;
    }
    let w = u32::from_be_bytes(data[18..22].try_into().ok()?) as usize;
    let h = u32::from_be_bytes(data[14..18].try_into().ok()?) as usize;
    if !limits.dimensions(w, h) || (!large && w.max(h) > 30_000) {
        return None;
    }
    // Parse compressed records first. Signed layer and mask bounds need
    // independent checks, since a tiny canvas can contain huge layers.
    let psd = rust_motion_psd::PsdFile::from_bytes(data).ok()?;
    let bytes = (psd.header.depth as usize).div_ceil(8);
    if psd.layers().len() > limits.layers * 2
        || w * h * psd.header.channels as usize * bytes > limits.area * 8
    {
        return None;
    }
    let mut left = limits.planes * 4;
    for layer in psd.layers() {
        for channel in &layer.channels {
            let (x, y) = layer.channel_rect(channel.id).size().ok()?;
            if x != 0 && y != 0 && !limits.dimensions(x, y) {
                return None;
            }
            left = left.checked_sub(x.checked_mul(y)?.checked_mul(bytes)?)?;
        }
    }
    Some(())
}

#[cfg(feature = "clip-interop")]
fn clip_preflight(data: &[u8], limits: Limits) -> Option<()> {
    if !data.starts_with(b"CSFCHUNK") {
        return None;
    }
    let file = csp_format::ClipFile::from_bytes(data.to_vec()).ok()?;
    if !limits.dimensions(
        file.canvas.width_px as usize,
        file.canvas.height_px as usize,
    ) || file.layers.layers.len() > limits.layers + 1
    {
        return None;
    }
    let db = file.database();
    if db
        .query_row("SELECT count(*) FROM Canvas", [], |r| r.get::<_, i64>(0))
        .ok()?
        != 1
    {
        return None;
    }
    // A broken layer can trigger fallback to the PNG preview.
    let preview =
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='CanvasPreview')";
    if db.query_row(preview, [], |r| r.get::<_, bool>(0)).ok()? {
        let mut st = db
            .prepare("SELECT substr(ImageData,1,24) FROM CanvasPreview WHERE length(ImageData)>0")
            .ok()?;
        let mut rows = st.query([]).ok()?;
        if let Some(row) = rows.next().ok()? {
            if !limits.png_preview(row.get_ref(0).ok()?.as_blob().ok()?)
                || rows.next().ok()?.is_some()
            {
                return None;
            }
        }
    }
    let mut left = limits.planes;
    for layer in &file.layers.layers {
        if layer.main_id == file.canvas.root_folder {
            continue;
        }
        for id in [layer.render_mipmap, layer.mask_mipmap] {
            if id == 0 {
                continue;
            }
            if let Some(off) = file.mipmap_base(id).ok()? {
                let (x, y) = (off.parameter.width as usize, off.parameter.height as usize);
                if !limits.dimensions(x, y) {
                    return None;
                }
                left = left.checked_sub(x * y)?;
            }
        }
    }
    Some(())
}
fn procreate_preflight(data: &[u8], limits: Limits) -> Option<()> {
    use plist::Value;
    if !data.starts_with(b"PK\x03\x04") {
        return None;
    }
    let mut zip = zip::ZipArchive::new(Cursor::new(data)).ok()?;
    if zip.len() > limits.layers.min(512) * 512 || zip.has_duplicate_names() {
        return None;
    }
    let mut archive = None;
    let mut left = limits.planes * 8;
    for i in 0..zip.len() {
        let mut member = zip.by_index(i).ok()?;
        let size = usize::try_from(member.size()).ok()?;
        left = left.checked_sub(size)?;
        if member.name().ok()?.rsplit('/').next()? == "Document.archive" {
            if archive.is_some() || size > limits.bytes / 8 {
                return None;
            }
            let mut meta = Vec::new();
            member.take((size + 1) as u64).read_to_end(&mut meta).ok()?;
            if meta.len() != size || !meta.starts_with(b"bplist00") {
                return None;
            }
            archive = Some(Value::from_reader(Cursor::new(meta)).ok()?);
        } else if member.name().ok()?.ends_with("QuickLook/Thumbnail.png") {
            let mut header = [0; 24];
            member.read_exact(&mut header).ok()?;
            if !limits.png_preview(&header) {
                return None;
            }
        }
    }
    let archive = archive?;
    let top = archive.as_dictionary()?;
    let objects = top.get("$objects")?.as_array()?;
    fn resolve<'a>(v: &'a Value, objects: &'a [Value]) -> Option<&'a Value> {
        match v.as_uid().map(|id| id.get()) {
            Some(0) => None,
            Some(i) => objects.get(usize::try_from(i).ok()?),
            None => Some(v),
        }
    }
    let root = resolve(top.get("$top")?.as_dictionary()?.get("root")?, objects)?.as_dictionary()?;
    let dims = resolve(root.get("size")?, objects)?
        .as_string()?
        .trim_matches(['{', '}']);
    let (w, h) = dims.split_once(',')?;
    let w = w.trim().parse::<usize>().ok()?;
    let h = h.trim().parse::<usize>().ok()?;
    if !limits.dimensions(w, h) {
        return None;
    }
    // Resolve only layer references. Bound both depth and repeated references
    // before loading native LZO/LZ4 tiles.
    fn count(list: &Value, objects: &[Value], depth: usize, left: &mut usize) -> Option<()> {
        if depth > crate::MAX_DEPTH {
            return None;
        }
        let items = if let Some(dict) = list.as_dictionary() {
            resolve(dict.get("NS.objects")?, objects)?
        } else {
            list
        };
        for item in items.as_array()? {
            *left = left.checked_sub(1)?;
            let d = resolve(item, objects)?.as_dictionary()?;
            if let Some(child) = d.get("children").and_then(|v| resolve(v, objects)) {
                count(child, objects, depth + 1, left)?;
            }
        }
        Some(())
    }
    let mut remaining = limits.layers.min(limits.planes / (w * h));
    if let Some(list) = ["unwrappedLayers", "layers"]
        .iter()
        .find_map(|k| root.get(k).and_then(|v| resolve(v, objects)))
    {
        count(list, objects, 0, &mut remaining)?;
    }
    Some(())
}

pub(super) fn can_write(doc: &Snapshot, format: u32) -> bool {
    let limits = Limits::new(cfg!(target_os = "android"));
    if !(matches!(format, 1 | 2) || format == 3 && cfg!(feature = "clip-interop"))
        || (format == 1 && doc.width().max(doc.height()) > 30_000)
        || !limits.dimensions(doc.width(), doc.height())
        || doc.layer_count() > limits.layers
    {
        return false;
    }
    let mut left = limits.planes;
    for layer in &doc.layers {
        for mask in [false, true] {
            if mask && !layer.info.mask {
                continue;
            }
            let (mut w, mut h) = (doc.width(), doc.height());
            if let Some([l, t, r, b]) = layer.outer_bounds(mask) {
                w = (i64::from(r).max(w as i64) - i64::from(l.min(0))) as usize;
                h = (i64::from(b).max(h as i64) - i64::from(t.min(0))) as usize;
            } else if !mask && layer.kind == Kind::Paint && layer.tiles.is_empty() {
                continue;
            }
            if !limits.dimensions(w, h) || w * h > left {
                return false;
            }
            left -= w * h;
        }
    }
    true
}

pub(super) fn write(doc: &Snapshot, path: &Path, format: u32) -> bool {
    let expected = match format {
        1 => "psd",
        2 => "psb",
        3 => "clip",
        _ => return false,
    };
    if !path
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case(expected))
        || !matches!(path.try_exists(), Ok(false))
        || !can_write(doc, format)
    {
        return false;
    }
    let bytes = match format {
        1 => doc.photoshop(Photoshop::Psd),
        2 => doc.photoshop(Photoshop::Psb),
        #[cfg(feature = "clip-interop")]
        3 => doc.clip_bytes(),
        _ => return false,
    };
    let Ok(bytes) = bytes else { return false };
    // The host stages this in a private directory. Reserve the exact path
    // exclusively even if another writer wins after the existence check.
    let Ok(mut out) = File::create_new(path) else {
        return false;
    };
    if out.write_all(&bytes).and_then(|_| out.sync_all()).is_err() {
        drop(out);
        let _ = fs::remove_file(path);
        return false;
    }
    true
}
