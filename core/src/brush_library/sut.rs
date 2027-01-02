//! SUT contains a SQLite subtool database. Read the selected node variant,
//! not its reset/default variant. Material archives are read entirely in memory.
//! Read supported raster records in memory and identify fallback previews.
use super::*;
use rusqlite::{Connection, Row};
mod todb;
#[cfg(feature="experimental-workspace")]
pub use todb::decode_staged_todb;
pub use todb::{import_local_todb, import_local_todb_with_legacy};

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
    aliases: Vec<String>,
    file: String,
    image: Mask,
    preview: bool,
}
fn material(data: &[u8], aliases: Vec<String>) -> Option<Material> {
    let mut role = Role::Unknown;
    let mut file = String::new();
    let mut layer = None;
    let mut image = None;
    let mut thumb = None;
    let mut at = 0usize;
    let mut entries = 0;
    while at < data.len() {
        let header = data.get(at..at.checked_add(512)?)?;
        if header.iter().all(|v| *v == 0) {
            break;
        }
        entries += 1;
        if entries > 4096 {
            return None;
        }
        // Preserve support for older headers without a checksum. If present,
        // verify the size and name before trusting either field.
        let check = std::str::from_utf8(&header[148..156])
            .ok()?
            .trim_matches(['\0', ' ']);
        if !check.is_empty() {
            let actual = 8 * 32 + header[..148].iter().chain(&header[156..])
                .map(|v| u32::from(*v)).sum::<u32>();
            if u32::from_str_radix(check, 8).ok()? != actual {
                return None;
            }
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
        at = at.checked_add(n.div_ceil(512).checked_mul(512)?)?;
        if at > data.len() {
            return None;
        }
        if !matches!(header[156], 0 | b'0') {
            continue;
        }
        if name.ends_with("layerdata.xml") {
            if d.len() > MIB {
                return None;
            }
            let text = String::from_utf8_lossy(d);
            if text.contains("BrushPattern") {
                role = Role::Tip
            } else if text.contains("PaperTexture") {
                role = Role::Grain
            }
        } else if name.ends_with(".layer") {
            if layer.is_some() {
                return None;
            }
            file = name.rsplit('/').next()?.into();
            layer = Some(d);
        } else if name.ends_with("thumbnail.png") {
            thumb = Some(d)
        } else if name.ends_with(".png") && name.split('/').any(|p| p == "data") {
            if image.is_some() {
                return None;
            }
            image = Some(d);
        }
    }
    let mode = if role == Role::Grain {
        Polarity::Grain
    } else {
        Polarity::Auto
    };
    let raw = layer
        .and_then(|d| todb::native_layer(d, mode))
        .or_else(|| image.and_then(|d| Mask::decode(d, mode).ok()));
    let preview = raw.is_none();
    let image = raw
        .or_else(|| layer.and_then(|v| layer_png(v, mode)))
        .or_else(|| thumb.and_then(|v| Mask::decode(v, mode).ok()))?;
    Some(Material {
        role,
        aliases,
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
        if len < 8 || n > 4096 || n % 2 != 0 || n > len - 8 {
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
        result.push(text.trim_end_matches('\0').to_lowercase());
        at += len;
    }
    result
}
// Compare components only, never a substring of another material's ID.
// CSP uses colon-delimited references while exported metadata may store
// the same material as a filesystem path or as a bare UUID.
fn material_key(s: &str) -> String {
    s.trim_end_matches('\0')
        .split([':', '/', '\\'])
        .filter(|p| !p.is_empty() && *p != ".")
        .collect::<Vec<_>>()
        .join(":")
        .to_lowercase()
}
fn select<'a>(
    materials: &'a [Material],
    key: &str,
    role: Role,
    index: usize,
) -> Option<&'a Material> {
    let key = material_key(key);
    let filename = key.rsplit(':').next()?;
    let path = format!(":{key}:");
    // A primary tip and its paper texture can both be named material.layer.
    // A shared catalog folder is less specific than the UUID inside it.
    if !key.is_empty() {
        let mut best = None;
        for mat in materials
            .iter()
            .filter(|m| m.role == role || m.role == Role::Unknown)
        {
            let rank = mat
                .aliases
                .iter()
                .filter_map(|alias| {
                    let exact = *alias == key;
                    if !exact && alias == filename {
                        return None;
                    }
                    let pos = path.rfind(&format!(":{alias}:"))?;
                    Some((exact, mat.role == role, pos + alias.len(), alias.len()))
                })
                .max();
            if let Some(rank) = rank {
                match best {
                    Some((score, _)) if rank < score => {}
                    Some((score, _)) if rank == score => best = Some((rank, None)),
                    _ => best = Some((rank, Some(mat))),
                }
            }
        }
        if let Some((_, mat)) = best {
            return mat;
        }
    }
    // Some exports omit all three identity fields. Fall back within that
    // anonymous set only; never silently replace a missing named material.
    for r in [role, Role::Unknown] {
        let candidates = || {
            materials
                .iter()
                .filter(|m| m.role == r && (key.is_empty() || m.aliases.is_empty()))
        };
        let matching =
            |m: &&Material| filename.is_empty() || m.file.is_empty() || m.file == filename;
        if let Some(m) = candidates().nth(index).filter(matching) {
            return Some(m);
        }
        if let Some(m) = candidates().find(matching) {
            return Some(m);
        }
    }
    None
}

/// Effectors store a pressure toggle, floor and an optional curve of (x,y)
/// pairs. Ignore malformed/unknown headers without dropping the brush.
pub(super) fn pressure(row: &Row<'_>, key: &str) -> Option<(f32, Vec<[f32; 2]>)> {
    let b = row.get_ref(key).ok()?.as_blob().ok()?;
    let header = be(b, 0)?;
    if !(20..=256).contains(&header) || header > b.len() {
        return None;
    }
    let mut curve = vec![];
    let mut minimum = 1.;
    if be(b, 8)? & 0x10 != 0 {
        minimum = be(b, 12)?.min(100) as f32 * 0.01;
        // A tilt or velocity graph can be the first table in the payload.
        // Never use it as a pressure curve if the pressure span is empty.
        if matches!(header,44|48) && be(b,32)==Some(0)
            && (be(b,36).is_some_and(|n|n!=0) || header==48 && be(b,44).is_some_and(|n|n!=0)) {
            return Some((minimum, curve))
        }
        if be(b, header) == Some(12) && be(b, header + 8) == Some(16) {
            let n = be(b, header + 4)?;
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

/// The primary and secondary size/alpha/density controls share a random
/// lower bound. Separate inactive values from unsupported active flags.
pub(super) fn jitter(row: &Row<'_>, key: &str, unsupported: &mut bool) -> Option<f32> {
    let data = row.get_ref(key).ok()?.as_blob().ok()?;
    if data.is_empty() {
        return None;
    }
    let header = be(data, 0).unwrap_or(0);
    if !(20..=256).contains(&header) || header > data.len() {
        *unsupported = true;
        return None;
    }
    let flags = be(data, 8)?;
    // Numeric tilt and speed are decoded by Motion::read in csp::configure.
    *unsupported |= flags & !0xf0 != 0;
    if flags&0x10!=0 {
        let declared=if header>=44 {be(data,32).unwrap_or(0)}else{0};
        let malformed=pressure(row,key).is_none_or(|(_,points)|{
            if points.is_empty(){data.len()!=header}
            else {points.len()<2 || points[0][0]!=0. || points.last().unwrap()[0]!=1.
                || declared!=0 && declared!=12+16*points.len()}
        });
        *unsupported |= malformed;
    }
    if flags & 0x80 == 0 {
        return None;
    }
    let Some(minimum) = be(data, 24).filter(|&n| header >= 28 && n <= 100) else {
        *unsupported = true;
        return None;
    };
    (minimum < 100).then_some(1. - minimum as f32 / 100.)
}

// Warn about extra settings in an active water edge without assigning
// values to undocumented fields. A null column carries no setting.
fn extra_edge_settings(row: &Row<'_>) -> bool {
    const KNOWN: &[&str] = &[
        "BrushWaterEdgeRadius",
        "BrushWaterEdgeRadiusUnit",
        "BrushWaterEdgeAlphaPower",
        "BrushWaterEdgeValuePower",
        "BrushWaterEdgeBlur",
        "BrushWaterEdgeBlurUnit",
        "BrushWaterEdgeAfterDrag",
    ];
    row.as_ref()
        .column_names()
        .enumerate()
        .any(|(index, name)| {
            name.get(.."BrushWaterEdge".len())
                .is_some_and(|s| s.eq_ignore_ascii_case("BrushWaterEdge"))
                && !KNOWN.iter().any(|known| known.eq_ignore_ascii_case(name))
                && row
                    .get_ref(index)
                    .is_ok_and(|v| !matches!(v, rusqlite::types::ValueRef::Null))
        })
}

// In the 5.2.2 tool database code 2 stores both diameter and particle
// size at one tenth of the displayed px value. Confirmed at 72 and 300 dpi.
// No inference about unrelated fields (blur, in/out, edge) is made here.
pub(super) fn display_size(raw: f32, unit: f32) -> (f32, Option<f32>) {
    if unit == 2. { (raw * 10., Some(raw)) } else { (raw, None) }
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
    let unit = number("BrushSizeUnit", 0.);
    let (size, legacy) = display_size(number("BrushSize", 0.), unit);
    b.mapping.legacy_diameter = legacy;
    if size <= 0. || !size.is_finite() {
        return Err(BrushIssue::Invalid);
    }
    b.preset.size = size.clamp(0.25, 2048.);
    b.preset.opacity = (255. * pct("Opacity", 100.)).round().max(1.) as u8;
    let d = &mut b.preset.dynamics;
    // CSP's paint-tool setting is AntiAlias, independent of FillAntiAlias,
    // TextAntiAlias and the second nib's DualAntiAlias.
    if let Ok(raw) = row.get_ref("AntiAlias") && !matches!(raw,rusqlite::types::ValueRef::Null) {
        match row.get::<_,f64>("AntiAlias") {
            Ok(v) if (0. ..=3.).contains(&v) && v.fract()==0. => d.feel.antialias=v as u8,
            _=> {
                b.partial=true;
                b.mapping.notices.push(BrushNotice::Control);
            }
        }
    }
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
                if mat.preview {
                    b.partial = true;
                    b.mapping.notices.push(BrushNotice::MaterialPreview);
                }
            } else {
                b.partial = true
            }
        }
        if b.shapes.is_empty() {
            return Err(BrushIssue::MissingTip);
        }
        if b.shapes.len() < keys.len() {
            b.mapping.notices.push(BrushNotice::MissingPatterns);
        }
    }
    if let Some(key) = references(row, "TextureImage")
        .first()
        .filter(|k| !k.is_empty())
    {
        if let Some(mat) = lookup(key, Role::Grain, 0) {
            b.grain = Some(mat.image.clone());
            if mat.preview {
                b.partial = true;
                b.mapping.notices.push(BrushNotice::MaterialPreview);
            }
        } else {
            b.partial = true;
            b.mapping.notices.push(BrushNotice::Texture);
        }
    }
    csp::configure(row, &mut b);
    b.load_spray(row);
    b.load_ribbon(row);
    b.load_edge(row);
    b.load_pattern(row);
    // Irism approximates perceptual colour, smear and absolute blur with
    // its own reservoir. Keep these differences visible after re-import.
    if enabled("BrushUseWaterColor") {
        let method = number("BrushWaterColor", 1.);
        let blur = number("BrushBlur", 0.);
        if enabled("BrushColorMixingMode")
            || !matches!(method, 0. | 1.)
            || (method == 1. && blur > 0.
                && (blur > 100. || enabled("BrushBlurUnit")
                    || number("BrushBlurLinkSize", 1.) != 1.))
        {
            b.partial = true;
            b.mapping.notices.push(BrushNotice::Mixer);
        }
    }
    if enabled("BrushUseWaterEdge")
        && (extra_edge_settings(row)
            || number("BrushUseWaterEdge", 0.) != 1.
            || number("BrushWaterEdgeAfterDrag", 1.) != 1.
            || !matches!(number("BrushWaterEdgeRadiusUnit", 0.), 0. | 2.)
            || !matches!(number("BrushWaterEdgeBlurUnit", 0.), 0. | 2.)
            || !(0. ..=32.).contains(&number("BrushWaterEdgeRadius", 1.))
            || !(0. ..=24.).contains(&number("BrushWaterEdgeBlur", 0.))
            || !(0. ..=100.).contains(&number("BrushWaterEdgeAlphaPower", 10.))
            || !(0. ..=100.).contains(&number("BrushWaterEdgeValuePower", 0.)))
    {
        b.partial = true;
        b.mapping.notices.push(BrushNotice::WaterEdgeOptions);
    }
    if enabled("BrushContinuousPlot") || enabled("UseDualBrush") && enabled("DualContinuousPlot") {
        b.partial = true;
        b.mapping.notices.push(BrushNotice::ContinuousPlot);
    }
    if enabled("UseDualBrush") {
        let keys = if enabled("DualUsePatternImage") {
            references(row, "DualPatternImageArray")
        } else {
            vec![]
        };
        let shapes = keys.iter().enumerate().filter_map(|(i,k)| {
            lookup(k,Role::Tip,i).map(|m| (m.image.clone(), m.preview))
        }).collect();
        b.load_dual_patterns(row, keys.len(), shapes);
        let grain = references(row, "DualTextureImage");
        if let Some(key) = grain.first().filter(|k| !k.is_empty()) {
            let texture = lookup(key,Role::Grain,0).map(|m| (m.image.clone(),m.preview));
            b.load_dual_texture(row, texture);
        }
    }
    if !matches!(unit,0.|2.) {
        b.partial = true;
        b.mapping.notices.push(BrushNotice::UnknownSizeUnit);
    }
    if !(0.25..=2048.).contains(&size) {
        b.partial = true;
        b.mapping.notices.push(BrushNotice::Size);
    }
    let mut seen = Vec::new();
    b.mapping.notices.retain(|issue| {
        if seen.contains(issue) {
            false
        } else {
            seen.push(*issue);
            true
        }
    });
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
            let aliases = ["OriginalPath", "MaterialUuid", "CatalogPath"]
                .into_iter()
                .filter_map(|k| row.get::<_, String>(k).ok())
                .filter(|s| s.len() <= 4096)
                .map(|s| material_key(&s))
                .filter(|s| !s.is_empty())
                .collect();
            if let Some(mat) = material(raw, aliases) {
                memory += mat.image.memory();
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
            let erase = row.get::<_, i64>("NodeInputOp").ok() == Some(12)
                && row.get::<_, i64>("NodeOutputOp").ok() == Some(12);
            if id != Some(0) {
                nodes.push((name, id, icon, erase))
            }
        }
    }
    if nodes.is_empty() {
        nodes.push((fallback.to_owned(), None, None, false))
    }
    if nodes.len() > MAX_PRESETS {
        return Err(BrushIssue::TooLarge);
    }
    for (name, id, icon, erase) in nodes {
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
                    if erase {
                        b.preset.tool = Tool::Erase;
                        b.preset.dynamics.nib = Nib::Round;
                        b.mapping.controls.csp = None;
                    }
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
