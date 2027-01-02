//! Opt-in import of the installed CSP image-tool database. Only this path
//! resolves external references. Ordinary SUT blobs remain self-contained.
use super::*;
#[cfg(feature = "clip-interop")]
mod original;

use std::{
    collections::HashMap,
    fs,
    path::{Component, PathBuf},
};

const TOOL: &str = "CLIPStudioPaintVer1_5_0/Tool/EditImageTool.todb";
const MATERIAL: &str = "CLIPStudioCommon/Material";
const MAX_REFS: usize = 4096;

fn local_root() -> Result<PathBuf> {
    Ok(
        PathBuf::from(std::env::var_os("APPDATA").ok_or(BrushIssue::Read)?)
            .join("CELSYSUserData")
            .join("CELSYS"),
    )
}

fn redirected(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    meta.file_type().is_symlink()
}

// A missing installation can have a known second root. Permission failures,
// links, invalid components and budget exhaustion never select a fallback.
fn read_local(root: &Path, relative: &Path, remaining: &mut u64) -> Result<Option<Vec<u8>>> {
    let mut path = root.to_owned();
    for part in relative.components() {
        let Component::Normal(name) = part else {
            return Err(BrushIssue::Invalid);
        };
        path.push(name);
        let meta = match fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(BrushIssue::Read),
        };
        if redirected(&meta) {
            return Err(BrushIssue::Read);
        }
    }
    let local = path.canonicalize().map_err(|_| BrushIssue::Read)?;
    if !local.starts_with(root) || !local.is_file() {
        return Err(BrushIssue::Read);
    }
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x00200000); // FILE_FLAG_OPEN_REPARSE_POINT
    }
    let file = options.open(local).map_err(|_| BrushIssue::Read)?;
    let meta = file.metadata().map_err(|_| BrushIssue::Read)?;
    if redirected(&meta) || !meta.is_file() {
        return Err(BrushIssue::Read);
    }
    let per_file = if relative.ends_with("thumbnail/thumbnail.png") {
        4 * MIB
    } else {
        MAX_FILE
    };
    let cap = (*remaining).min(per_file as u64);
    if meta.len() > cap {
        return Err(BrushIssue::TooLarge);
    }
    let mut data = Vec::new();
    let read = file.take(cap + 1).read_to_end(&mut data);
    *remaining = remaining.saturating_sub(data.len() as u64);
    read.map_err(|_| BrushIssue::Read)?;
    if data.len() as u64 > cap {
        return Err(BrushIssue::TooLarge);
    }
    Ok(Some(data))
}

// CSP records use an abbreviated built-in path, an explicit Install path,
// or two numeric user-material buckets. Accept only the known grammar.
// Never search the directory tree or guess by material filename.
fn material_path(key: &str) -> Option<PathBuf> {
    let mut fields = key.split(':');
    if fields.next()? != "." {
        return None;
    }
    let first = fields.next()?;
    let mut path = PathBuf::from(MATERIAL);
    let decimal = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
    if decimal(first, 2) {
        let second = fields.next()?;
        if !decimal(second, 2) {
            return None;
        }
        path.push(first);
        path.push(second);
    } else {
        let source = if matches!(first, "install" | "install2") {
            fields.next()?
        } else {
            first
        };
        let version = source.strip_prefix("paint")?;
        if !decimal(version, 3) {
            return None;
        }
        path.push(if first == "install2" {
            "Install2"
        } else {
            "Install"
        });
        path.push(format!("Paint{version}"));
    }
    let id = fields.next()?;
    if id.len() != 36
        || !id.split('-').map(str::len).eq([10, 4, 4, 4, 10])
        || !id.bytes().all(|b| b == b'-' || b.is_ascii_hexdigit())
    {
        return None;
    }
    if fields.next()? != "data" {
        return None;
    }
    let file = fields.next()?;
    if fields.next().is_some()
        || !(file == "material.layer"
            || file
                .strip_prefix("material_")
                .and_then(|s| s.strip_suffix(".layer"))
                .is_some_and(|n| (1..=4).contains(&n.len()) && decimal(n, n.len())))
    {
        return None;
    }
    path.push(id);
    path.push("data");
    path.push(file);
    Some(path)
}

type Materials = HashMap<(Role, String), Option<Material>>;

pub(super) fn native_layer(data: &[u8], mode: Polarity) -> Option<Mask> {
    #[cfg(feature = "clip-interop")]
    {
        original::extract(data, mode)
    }
    #[cfg(not(feature = "clip-interop"))]
    {
        let _ = (data, mode);
        None
    }
}

type DeferredPreviews = Vec<(Mask, PathBuf, Polarity)>;

fn thumbnail(
    path: &Path,
    mode: Polarity,
    load: &mut impl FnMut(&Path) -> Result<Option<Vec<u8>>>,
) -> Result<Option<Mask>> {
    let Some(folder) = path.parent().and_then(Path::parent) else {
        return Ok(None);
    };
    let Some(png) = load(&folder.join("thumbnail/thumbnail.png"))? else {
        return Ok(None);
    };
    if png.len() > 4 * MIB || !png.starts_with(PNG) {
        return Ok(None);
    }
    Ok(Mask::decode(&png, mode)
        .ok()
        .filter(|m| m.bytes().iter().any(|&a| a != 0)))
}

fn finish_legacy(
    previews: DeferredPreviews,
    load: &mut impl FnMut(&Path) -> Result<Option<Vec<u8>>>,
) {
    for (mask, path, mode) in previews {
        if let Ok(Some(thumb)) = thumbnail(&path, mode, load) {
            mask.set_legacy_preview(&thumb);
        }
    }
}

fn resolve(
    key: &str,
    requested: &Path,
    mode: Polarity,
    legacy: Option<&mut DeferredPreviews>,
    load: &mut impl FnMut(&Path) -> Result<Option<Vec<u8>>>,
) -> Result<Option<(Mask, bool)>> {
    let mut path = requested.to_owned();
    let data = match load(&path)? {
        Some(bytes) => bytes,
        None => {
            // Only abbreviated built-ins have two approved install roots.
            // Never enumerate the library, alias a user asset or guess a name.
            let Some(relative) = key.strip_prefix(".:paint") else {
                return Ok(None);
            };
            let Some(alt) = material_path(&format!(".:install2:paint{relative}")) else {
                return Ok(None);
            };
            path = alt;
            let Some(bytes) = load(&path)? else {
                return Ok(None);
            };
            bytes
        }
    };
    if let Some(mask) = native_layer(&data, mode) {
        // The previous decoder could not read the second installation
        // root. Never let a new fallback match a different old material.
        if let Some(deferred) = legacy
            && path == requested
            && !key.starts_with(".:install2:")
        {
            if let Some(preview) =
                layer_png(&data, mode).filter(|m| m.bytes().iter().any(|&a| a != 0))
            {
                mask.set_legacy_preview(&preview);
            } else {
                deferred.push((mask.clone(), path, mode));
            }
        }
        return Ok(Some((mask, false)));
    }
    if let Some(mask) = layer_png(&data, mode).filter(|m| m.bytes().iter().any(|&a| a != 0)) {
        return Ok(Some((mask, true)));
    }
    Ok(thumbnail(&path, mode, load)?.map(|m| (m, true)))
}

fn decode(
    data: &[u8],
    legacy: bool,
    mut load: impl FnMut(&Path) -> Result<Option<Vec<u8>>>,
) -> Result<BrushPack> {
    if !data.starts_with(b"SQLite format 3\0") {
        return Err(BrushIssue::Invalid);
    }
    let mut db = Connection::open_in_memory()?;
    db.deserialize_read_exact("main", data, data.len(), true)
        .map_err(|_| BrushIssue::Invalid)?;
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA query_only=ON; PRAGMA temp_store=MEMORY;")?;
    if db.query_row("SELECT count(*) FROM sqlite_schema WHERE type='table' AND lower(name) IN ('node','variant')",[],|r| r.get::<_,i64>(0))?!=2 {
        return Err(BrushIssue::Invalid);
    }
    let mut nodes = db.prepare(
        "SELECT * FROM Node
        WHERE NodeInputOp=NodeOutputOp AND NodeInputOp IN (10,11,12)
        AND NodeVariantID>0 LIMIT 2049",
    )?;
    let mut rows = nodes.query([])?;
    let mut variant = db.prepare("SELECT * FROM Variant WHERE VariantID=? LIMIT 2")?;
    let mut materials = Materials::new();
    let mut deferred = DeferredPreviews::new();
    let mut memory = 0;
    let mut pack = BrushPack::default();
    let mut seen = 0;
    while let Some(node) = rows.next()? {
        seen += 1;
        if seen > MAX_PRESETS {
            return Err(BrushIssue::TooLarge);
        }
        let (Ok(name), Ok(id), Ok(op)) = (
            node.get::<_, String>("NodeName"),
            node.get::<_, i64>("NodeVariantID"),
            node.get::<_, i32>("NodeInputOp"),
        ) else {
            pack.skipped += 1;
            continue;
        };
        let mut data = variant.query([id])?;
        let Some(row) = data.next()? else {
            pack.skipped += 1;
            continue;
        };
        let is_on = |key: &str| row.get::<_, f64>(key).is_ok_and(|v| v != 0.);
        let dual = is_on("UseDualBrush");
        let tips = if is_on("BrushUsePatternImage") {
            references(row, "BrushPatternImageArray")
        } else {
            vec![]
        };
        let second = if dual && is_on("DualUsePatternImage") {
            references(row, "DualPatternImageArray")
        } else {
            vec![]
        };
        let texture = references(row, "TextureImage");
        let second_texture = if dual {
            references(row, "DualTextureImage")
        } else {
            vec![]
        };
        for (refs, role) in [
            (&tips, Role::Tip),
            (&second, Role::Tip),
            (&texture, Role::Grain),
            (&second_texture, Role::Grain),
        ] {
            for key in refs {
                let Some(path) = material_path(key) else {
                    continue;
                };
                let entry = (role, key.clone());
                if materials.contains_key(&entry) {
                    continue;
                }
                if materials.len() >= MAX_REFS {
                    return Err(BrushIssue::TooLarge);
                }
                let mode = if role == Role::Tip {
                    Polarity::Auto
                } else {
                    Polarity::Grain
                };
                let image =
                    match resolve(key, &path, mode, legacy.then_some(&mut deferred), &mut load) {
                        Ok(result) => result,
                        Err(BrushIssue::TooLarge) => return Err(BrushIssue::TooLarge),
                        Err(_) => None,
                    };
                if let Some((mask, _)) = &image {
                    memory += mask.memory();
                    if memory > MAX_BITMAPS {
                        return Err(BrushIssue::TooLarge);
                    }
                }
                materials.insert(
                    entry,
                    image.map(|(image, preview)| Material {
                        image,
                        role,
                        aliases: Vec::new(),
                        file: String::new(),
                        preview,
                    }),
                );
            }
        }
        let find = |key: &str, role: Role, _: usize| {
            materials
                .get(&(role, key.to_owned()))
                .and_then(Option::as_ref)
        };
        let Ok(mut brush) = preset(row, &name, find) else {
            pack.skipped += 1;
            continue;
        };
        brush.mapping.csp_icon = node.get::<_, i64>("NodeIcon").ok();
        brush.mapping.installed_schema = Some(3);
        if op == 12 {
            brush.preset.tool = Tool::Erase;
            brush.preset.dynamics.nib = Nib::Round;
            brush.mapping.controls.csp = None;
        }
        if data.next()?.is_some() {
            pack.skipped += 1;
            continue;
        }
        pack.push(brush)?;
    }
    if pack.brushes.is_empty() {
        return Err(BrushIssue::MissingTip);
    }
    // Optional legacy references must not exhaust the budget before all
    // original materials have been read. A missing preview simply disables
    // the in-place upgrade for the affected material.
    finish_legacy(deferred, &mut load);
    Ok(pack)
}

/// Import only the installed tool database. The original path is never
/// opened by SQLite; all queries use a read-only copy of the file in RAM.
pub fn import_local_todb(path: &Path, remaining: &mut u64) -> Result<BrushPack> {
    import_installed(path, remaining, false)
}

/// Also identify the exact previews used by the previous installed-CSP
/// importer. The comparison is transient. This does not write to a library.
pub fn import_local_todb_with_legacy(path: &Path, remaining: &mut u64) -> Result<BrushPack> {
    import_installed(path, remaining, true)
}

// Portable copies never resolve external material paths from the database.
#[cfg(feature="experimental-workspace")]
pub fn decode_staged_todb(data:&[u8])->Result<BrushPack>{
    if data.len()>64*1024*1024{return Err(BrushIssue::TooLarge);}
    decode(data,false,|_|Ok(None))
}
fn import_installed(path: &Path, remaining: &mut u64, legacy: bool) -> Result<BrushPack> {
    let installed = local_root().ok();
    let documents =
        std::env::var_os("USERPROFILE").map(|home| PathBuf::from(home).join("Documents/CELSYS"));
    let root = [installed, documents]
        .into_iter()
        .flatten()
        .filter(|root| root.is_absolute())
        .find_map(|root| {
            let real = root.canonicalize().ok()?;
            (path == root.join(TOOL) || path == real.join(TOOL)).then_some(real)
        })
        .ok_or(BrushIssue::Invalid)?;
    let data = read_local(&root, Path::new(TOOL), remaining)?.ok_or(BrushIssue::Read)?;
    decode(&data, legacy, |p| read_local(&root, p, remaining))
}
