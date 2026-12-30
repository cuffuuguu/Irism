//! SUT contains a SQLite subtool database. Read the selected node variant,
//! not its reset/default variant. Material archives are read entirely in memory.
//! We use only exposed PNGs; unavailable/private layer data stays untouched.
use super::*;
use rusqlite::{Connection, Row};
mod todb;
pub use todb::import_local_todb;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
fn be(b: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?) as usize)
}

/// Public PNG preview records can span SQLite overflow pages. In the C2F
/// container the readable page stream is aligned after the two chunk headers.
/// A leaf ends with the first overflow index. Further pages start with a link.
fn collect_png(layer: &[u8], start: usize, page: usize, base: usize) -> Option<Vec<u8>> {
    let pages = layer.get(base..)?;
    let pos = start.checked_sub(base)?;
    let end = (pos / page + 1) * page - 4;
    let mut png = pages.get(pos..end)?.to_vec();
    let mut link = be(pages, end)?;
    let mut seen = std::collections::HashSet::new();
    while link != 0 {
        if png.len() > 64 * MIB || !seen.insert(link) {
            return None;
        }
        let at = link.checked_sub(1)?.checked_mul(page)?;
        link = be(pages, at)?;
        png.extend_from_slice(pages.get(at + 4..at + page)?);
    }
    Some(png)
}
fn layer_png(data: &[u8], mode: Polarity) -> Option<Mask> {
    let start = data.windows(PNG.len()).position(|p| p == PNG)?;
    if let Ok(m) = Mask::decode(&data[start..], mode) {
        return Some(m);
    }
    let base = if data.starts_with(b"\x89C2F") { 52 } else { 0 };
    for page in [1024, 4096, 2048, 8192, 16384] {
        if let Some(png) = collect_png(data, start, page, base)
            && let Ok(m) = Mask::decode(&png, mode)
        {
            return Some(m);
        }
    }
    None
}

#[derive(PartialEq, Eq, Clone, Copy, Hash)]
enum Role {
    Tip,
    Grain,
    Unknown,
}
struct Material {
    role: Role,
    path: String,
    file: String,
    image: Mask,
    preview: bool,
}
fn material(data: &[u8], path: String) -> Option<Material> {
    let mut role = Role::Unknown;
    let mut file = String::new();
    let mut layer = None;
    let mut image = None;
    let mut thumb = None;
    let mut at = 0;
    for _ in 0..4096 {
        let Some(header) = data.get(at..at + 512) else {
            break;
        };
        if header.iter().all(|v| *v == 0) {
            break;
        }
        let name = String::from_utf8_lossy(&header[..100])
            .trim_end_matches('\0')
            .to_ascii_lowercase();
        let size = std::str::from_utf8(&header[124..136])
            .ok()?
            .trim_matches(['\0', ' ']);
        let n = usize::from_str_radix(size, 8).ok()?;
        at += 512;
        let d = data.get(at..at.checked_add(n)?)?;
        at += n.div_ceil(512) * 512;
        if name.ends_with("layerdata.xml") {
            let text = String::from_utf8_lossy(d);
            if text.contains("BrushPattern") {
                role = Role::Tip
            } else if text.contains("PaperTexture") {
                role = Role::Grain
            }
        } else if name.ends_with(".layer") {
            file = name.rsplit('/').next()?.into();
            layer = Some(d);
        } else if name.ends_with("thumbnail.png") {
            thumb = Some(d)
        } else if name.ends_with(".png") && name.contains("data/") {
            image = Some(d);
        }
    }
    let mode = if role == Role::Grain {
        Polarity::Grain
    } else {
        Polarity::Auto
    };
    let raw = image.and_then(|d| Mask::decode(d, mode).ok());
    let preview = raw.is_none();
    let image = raw
        .or_else(|| layer.and_then(|v| layer_png(v, mode)))
        .or_else(|| thumb.and_then(|v| Mask::decode(v, mode).ok()))?;
    Some(Material {
        role,
        path: path.to_lowercase(),
        file,
        image,
        preview,
    })
}

fn references(row: &Row<'_>, key: &str) -> Vec<String> {
    let Ok(blob) = row.get::<_, Vec<u8>>(key) else {
        return vec![];
    };
    let count = be(&blob, 4).unwrap_or(0).min(64);
    let mut at = 8;
    let mut result = Vec::new();
    for _ in 0..count {
        let Some(len) = be(&blob, at) else { break };
        let Some(n) = be(&blob, at + 4) else { break };
        if len < 8 || n > 4096 || n > len - 8 {
            break;
        }
        let Some(b) = blob.get(at + 8..at + 8 + n) else {
            break;
        };
        let text = String::from_utf16_lossy(
            &b.as_chunks::<2>()
                .0
                .iter()
                .map(|p| u16::from_le_bytes(*p))
                .collect::<Vec<_>>(),
        );
        result.push(text.to_lowercase());
        at += len;
    }
    result
}
fn select<'a>(
    materials: &'a [Material],
    key: &str,
    role: Role,
    index: usize,
) -> Option<&'a Material> {
    let group = || materials.iter().filter(|v| v.role == role);
    let filename = key.rsplit(':').next()?;
    materials
        .iter()
        .find(|m| {
            m.path.len() >= 8 && (key.contains(&m.path) || m.path.contains(key) && key.len() >= 8)
        })
        .or_else(|| {
            group()
                .filter(|m| !filename.is_empty() && m.file == filename)
                .nth(index)
        })
        .or_else(|| group().nth(index))
        .or_else(|| {
            materials
                .iter()
                .filter(|m| m.role == Role::Unknown)
                .nth(index)
        })
}

/// Effectors store a pressure toggle, floor and an optional curve of (x,y)
/// pairs. Ignore malformed/unknown headers without dropping the brush.
pub(super) fn pressure(row: &Row<'_>, key: &str) -> Option<(f32, Vec<[f32; 2]>)> {
    let b = row.get::<_, Vec<u8>>(key).ok()?;
    let header = be(&b, 0)?;
    if !(20..=256).contains(&header) || header > b.len() {
        return None;
    }
    let mut curve = vec![];
    let mut minimum = 1.;
    if be(&b, 8)? & 0x10 != 0 {
        minimum = be(&b, 12)?.min(100) as f32 * 0.01;
        if be(&b, header) == Some(12) && be(&b, header + 8) == Some(16) {
            let n = be(&b, header + 4)?;
            if n > 64 {
                return None;
            }
            let number = |j| -> Option<f32> {
                Some(f64::from_be_bytes(b.get(j..j + 8)?.try_into().ok()?) as f32)
            };
            for i in 0..n {
                let pos = header + 12 + i * 16;
                let [x, y] = [number(pos)?, number(pos + 8)?];
                if !(0.0..=1.).contains(&x)
                    || !(0.0..=1.).contains(&y)
                    || curve.last().is_some_and(|p: &[f32; 2]| p[0] >= x)
                {
                    curve.clear();
                    break;
                }
                curve.push([x, y]);
            }
        }
    }
    Some((minimum, curve))
}

fn preset<'a>(
    row: &Row<'_>,
    name: &str,
    lookup: impl Fn(&str, Role, usize) -> Option<&'a Material>,
) -> Result<ImportedBrush> {
    let number = |k: &str, default: f32| {
        row.get::<_, f32>(k)
            .ok()
            .filter(|x| x.is_finite())
            .unwrap_or(default)
    };
    let pct = |k: &str, default: f32| (number(k, default) / 100.).clamp(0., 1.);
    let enabled = |k: &str| number(k, 0.) != 0.;
    let mut b = ImportedBrush::new(name, BrushFormat::Sut);
    let size = number("BrushSize", 0.);
    if size <= 0. {
        return Err(BrushIssue::Invalid);
    }
    b.preset.size = size.clamp(0.25, 2048.);
    b.preset.opacity = (255. * pct("Opacity", 100.)).round().max(1.) as u8;
    let d = &mut b.preset.dynamics;
    d.hardness = pct("BrushHardness", 100.);
    d.flow = pct("BrushFlow", 100.).max(0.01);
    d.spacing = pct("BrushInterval", 10.).max(0.01);
    d.aspect = pct("BrushThickness", 100.).max(0.05);
    d.angle = number("BrushRotation", 0.) % 360.;
    // FlickerReduction controls live stabilization. BrushRevision is an
    // independent post-correction and must not change the pen response.
    d.stabilizer = pct("FlickerReduction", 0.);
    if enabled("BrushUseWaterColor") {
        d.nib = Nib::Water;
        d.build_up = true;
        b.preset.tool = Tool::Water;
    }
    let m = &mut b.mapping;
    if let Some((floor, curve)) = pressure(row, "BrushSizeEffector") {
        d.min_size = floor;
        m.size_curve = curve;
    }
    if let Some((floor, curve)) = pressure(row, "BrushOpacityEffector") {
        d.opacity_pressure = 1. - floor;
        m.opacity_curve = curve;
    }
    if let Some((floor, _)) = pressure(row, "BrushFlowEffector") {
        m.flow_pressure = 1. - floor
    }
    let m = &mut m.controls;
    m.reverse_x = enabled("BrushPatternReverseHorizontal");
    m.reverse_y = enabled("BrushPatternReverseVertical");
    m.grain_angle = number("TextureRotate", 0.) % 360.;
    m.grain_depth = pct("TextureDensity", 100.);
    m.grain_scale =
        (number("TextureScale2", number("TextureScale", 100.)) / 100.).clamp(0.01, 100.);
    m.invert_grain = enabled("TextureReverseDensity");
    let keys = references(row, "BrushPatternImageArray");
    if number("BrushUsePatternImage", (!keys.is_empty()) as i32 as f32) != 0. {
        for i in 0..keys.len().max(1) {
            if let Some(mat) = lookup(keys.get(i).map_or("", String::as_str), Role::Tip, i) {
                b.shapes.push(mat.image.clone());
                b.partial |= mat.preview;
            } else {
                b.partial = true
            }
        }
        if b.shapes.is_empty() {
            return Err(BrushIssue::MissingTip);
        }
    }
    if let Some(key) = references(row, "TextureImage")
        .first()
        .filter(|k| !k.is_empty())
    {
        if let Some(mat) = lookup(key, Role::Grain, 0) {
            b.grain = Some(mat.image.clone());
            b.partial |= mat.preview;
        } else {
            b.partial = true
        }
    }
    csp::configure(row, &mut b);
    b.load_spray(row);
    b.load_ribbon(row);
    b.load_edge(row);
    b.load_pattern(row);
    if enabled("UseDualBrush") {
        let keys = references(row, "DualPatternImageArray");
        let secondary = keys
            .first()
            .filter(|_| enabled("DualUsePatternImage"))
            .and_then(|k| lookup(k, Role::Tip, 0));
        b.load_dual(row, secondary.map(|m| m.image.clone()));
        b.partial |= keys.len() > 1 || secondary.is_some_and(|m| m.preview);
    }
    b.partial |= enabled("BrushSizeUnit") || size > 2048.;
    Ok(b)
}

pub(super) fn decode(data: &[u8], fallback: &str) -> Result<BrushPack> {
    if !data.starts_with(b"SQLite format 3\0") {
        return Err(BrushIssue::Invalid);
    }
    let mut db = Connection::open_in_memory()?;
    db.deserialize_read_exact("main", data, data.len(), true)
        .map_err(|_| BrushIssue::Invalid)?;
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA query_only=ON; PRAGMA temp_store=MEMORY;")?;
    let table = |name: &str| {
        db.query_row(
            "SELECT 1 FROM sqlite_schema WHERE type='table' AND name=? COLLATE NOCASE",
            [name],
            |_| Ok(()),
        )
        .is_ok()
    };
    if !table("Variant") {
        return Err(BrushIssue::Invalid);
    }
    let mut materials = vec![];
    let mut memory = 0;
    if table("MaterialFile") {
        let mut q = db.prepare("SELECT * FROM MaterialFile LIMIT 256")?;
        let mut rows = q.query([])?;
        while let Some(row) = rows.next()? {
            let Ok(raw) = row
                .get_ref("FileData")
                .and_then(|v| v.as_blob().map_err(Into::into))
            else {
                continue;
            };
            let path = ["OriginalPath", "MaterialUuid", "CatalogPath"]
                .into_iter()
                .filter_map(|k| row.get::<_, String>(k).ok())
                .find(|s| !s.is_empty())
                .unwrap_or_default();
            if let Some(mat) = material(raw, path) {
                memory += mat.image.bytes().len();
                if memory > MAX_BITMAPS {
                    return Err(BrushIssue::TooLarge);
                }
                materials.push(mat)
            }
        }
    }
    let mut pack = BrushPack::default();
    let mut nodes = vec![];
    if table("Node") {
        let mut q = db.prepare("SELECT * FROM Node LIMIT 2049")?;
        let mut rows = q.query([])?;
        while let Some(row) = rows.next()? {
            let name = row
                .get::<_, String>("NodeName")
                .ok()
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| fallback.to_owned());
            let id = row.get::<_, i64>("NodeVariantID").ok();
            let icon = row.get::<_, i64>("NodeIcon").ok();
            if id != Some(0) {
                nodes.push((name, id, icon))
            }
        }
    }
    if nodes.is_empty() {
        nodes.push((fallback.to_owned(), None, None))
    }
    if nodes.len() > MAX_PRESETS {
        return Err(BrushIssue::TooLarge);
    }
    for (name, id, icon) in nodes {
        let mut query = if id.is_some() {
            db.prepare("SELECT * FROM Variant WHERE VariantID=? LIMIT 1")?
        } else {
            db.prepare("SELECT * FROM Variant WHERE ? IS NULL LIMIT 1")?
        };
        let mut rows = query.query([id])?;
        if let Some(row) = rows.next()? {
            match preset(row, &name, |key, role, index| {
                select(&materials, key, role, index)
            }) {
                Ok(mut b) => {
                    b.mapping.csp_icon = icon;
                    pack.push(b)?
                }
                Err(BrushIssue::TooLarge) => return Err(BrushIssue::TooLarge),
                Err(_) => pack.skipped += 1,
            }
        } else {
            pack.skipped += 1
        }
    }
    Ok(pack)
}
