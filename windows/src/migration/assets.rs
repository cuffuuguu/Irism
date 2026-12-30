//! Only paths approved by the migration scanner are staged. Keep the verified
//! bytes until confirmation, so a changed source cannot replace the preview.
use super::*;
use irism_core::reference::{MAX_ASSET_BYTES, MeshAsset};
use std::{
    fs,
    io::{self, Read, Write},
    os::windows::fs::MetadataExt,
};

pub(super) const EXTENSIONS: [&str; 7] = ["png", "jpg", "jpeg", "tif", "tiff", "webp", "obj"];
const LIBRARY: &str = "ImportedAssets";
const MAX_FILES: usize = 256;
const MAX_TOTAL: usize = 128 << 20;
const MAX_IMAGE: usize = 16 << 20;

#[derive(Default)]
pub(super) struct Batch {
    pub(super) report: Report,
    files: Vec<(PathBuf, Vec<u8>)>,
}

fn ext(path: &Path) -> String {
    path.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}

fn ordinary(meta: &fs::Metadata) -> bool {
    meta.file_attributes() & 0x400 == 0 // FILE_ATTRIBUTE_REPARSE_POINT
}

fn list(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let meta = match folder.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        m => m?,
    };
    if !ordinary(&meta) || !meta.is_dir() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut files = vec![];
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if EXTENSIONS.contains(&ext(&path).as_str()) {
            let meta = path.symlink_metadata()?;
            if ordinary(&meta) && meta.is_file() {
                files.push(path);
            }
        }
    }
    files.sort();
    Ok(files)
}

fn read(path: &Path, budget: &mut usize) -> Option<Vec<u8>> {
    let kind = ext(path);
    let meta = path.symlink_metadata().ok()?;
    let max = if kind == "obj" {
        MAX_ASSET_BYTES
    } else {
        MAX_IMAGE
    };
    if !EXTENSIONS.contains(&kind.as_str())
        || !ordinary(&meta)
        || !meta.is_file()
        || meta.len() == 0
        || meta.len() > max.min(*budget) as u64
    {
        return None;
    }
    *budget -= meta.len() as usize;
    let mut data = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(meta.len() + 1)
        .read_to_end(&mut data)
        .ok()?;
    (data.len() as u64 == meta.len()).then_some(data)
}

fn valid(path: &Path, bytes: &[u8]) -> bool {
    let matches_format = match ext(path).as_str() {
        "png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "jpg" | "jpeg" => bytes.starts_with(&[255, 216, 255]),
        "tiff" | "tif" => bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*"),
        "webp" => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
        "obj" => return !bytes.starts_with(b"glTF") && MeshAsset::parse(bytes).is_ok(),
        _ => false,
    };
    matches_format && Engine::decode_raster(bytes).is_ok()
}

fn inventory(folder: &Path) -> io::Result<(Vec<Vec<u8>>, usize)> {
    let paths = list(folder)?;
    let mut left = MAX_TOTAL;
    let mut files = Vec::new();
    for path in paths.into_iter().take(MAX_FILES) {
        files.push(read(&path, &mut left).ok_or(io::ErrorKind::InvalidData)?);
    }
    Ok((files, left))
}

impl Batch {
    fn skip(&mut self, path: &Path, why: &str) {
        self.report.skipped += 1;
        if self.report.notes.len() < 8 {
            self.report.notes.push(format!(
                "{} · {why}",
                path.file_name().unwrap_or_default().to_string_lossy()
            ));
        }
    }

    pub(super) fn commit(mut self, dir: &Path, lang: Lang) -> Report {
        let folder = dir.join(LIBRARY);
        self.report.added = 0;
        if self.files.is_empty() {
            return self.report;
        }
        let (mut existing, mut left) = inventory(&folder).unwrap_or_default();
        for (path, bytes) in std::mem::take(&mut self.files) {
            if left < bytes.len()
                || existing.len() >= MAX_FILES
                || existing.contains(&bytes)
                || save(&folder, &path, &bytes).is_err()
            {
                self.skip(
                    &path,
                    lang.text(
                        "重複、超出容量或無法儲存",
                        "重複、容量超過または保存失敗",
                        "Duplicate, storage limit or write failure",
                    ),
                );
                continue;
            }
            self.report.added += 1;
            left -= bytes.len();
            existing.push(bytes);
        }
        self.report
    }
}

fn save(folder: &Path, source: &Path, data: &[u8]) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    if !ordinary(&folder.symlink_metadata()?) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let stem: String = source
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .chars()
        .take(88)
        .collect();
    let kind = ext(source);
    for i in 0..=MAX_FILES {
        let suffix = if i == 0 {
            String::new()
        } else {
            format!(" ({i})")
        };
        let dest = folder.join(format!("{stem}{suffix}.{kind}"));
        let mut file = match fs::File::create_new(&dest) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            result => result?,
        };
        let result = file.write_all(data).and_then(|_| file.sync_all());
        drop(file);
        if result.is_err() {
            let _ = fs::remove_file(&dest);
        }
        return result;
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

pub(super) fn collect(paths: &[PathBuf], dir: &Path, lang: Lang) -> Batch {
    let mut batch = Batch::default();
    if paths.is_empty() {
        return batch;
    }
    let (existing, mut left) = inventory(&dir.join(LIBRARY)).unwrap_or_default();
    let mut budget = MAX_TOTAL;
    batch.report.skipped = paths.len().saturating_sub(MAX_FILES);
    for path in paths.iter().take(MAX_FILES) {
        let Some(data) = read(path, &mut budget)
            .filter(|d| d.len() <= left && existing.len() + batch.files.len() < MAX_FILES)
        else {
            batch.skip(
                path,
                lang.text(
                    "無法讀取或超出限制",
                    "読み込み不可または上限超過",
                    "Unreadable or over limit",
                ),
            );
            continue;
        };
        if existing.contains(&data) || batch.files.iter().any(|(_, d)| d == &data) {
            batch.skip(path, lang.text("重複素材", "重複素材", "Duplicate asset"));
        } else if !valid(path, &data) {
            batch.skip(
                path,
                lang.text("無法解析素材", "素材を解析できません", "Invalid asset"),
            );
        } else {
            left -= data.len();
            batch.files.push((path.clone(), data));
            batch.report.added += 1;
        }
    }
    batch
}

impl App {
    pub(crate) unsafe fn place_imported_asset(&mut self, h: HWND) -> Result<(), String> {
        let l = self.work.lang();
        let folder = self.session.with_file_name(LIBRARY);
        let paths = list(&folder).map_err(|e| e.to_string())?;
        if paths.is_empty() {
            msg(
                h,
                l.text(
                    "素材庫尚無匯入的圖像或 OBJ。",
                    "読み込んだ画像や OBJ はありません。",
                    "No images or OBJ files have been imported.",
                ),
                MB_OK | MB_ICONINFORMATION,
            );
            return Ok(());
        }
        let mut menu = Menu::new("imported-assets", "");
        for (i, path) in paths.iter().enumerate() {
            menu.add(
                &i.to_string(),
                &path.file_name().unwrap_or_default().to_string_lossy(),
            );
        }
        let Some(item) = dialogs::popup(h, &menu, None) else {
            return Ok(());
        };
        let Some(path) = item.key.parse::<usize>().ok().and_then(|i| paths.get(i)) else {
            return Ok(());
        };
        let mut budget = MAX_TOTAL;
        let bytes = read(path, &mut budget).ok_or_else(|| {
            l.text("素材讀取失敗", "読み込み失敗", "Cannot read asset")
                .to_owned()
        })?;
        if ext(path) == "obj" {
            let mesh = MeshAsset::parse(&bytes).map_err(|e| e.message(l).to_owned())?;
            self.load_scene_asset(None, None, std::sync::Arc::new(mesh))
        } else {
            self.open_or_create(h, "file.place", Some(path.clone()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migration_assets_validate_deduplicate_and_keep_existing_files() {
        let e = Engine::new(12, 12, 1).unwrap();
        let root = std::env::temp_dir().join(format!("irism-migration-assets-{}", e.doc().id()));
        fs::create_dir(&root).unwrap();
        let paths = [
            "ink.PNG",
            "copy.png",
            "model.obj",
            "bad.jpg",
            "bad.obj",
            "ignore.dat",
        ]
        .map(|p| root.join(p));
        let png = e.doc().raster_bytes(Raster::Png, false).unwrap();
        let mesh = b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";
        fs::write(&paths[0], &png).unwrap();
        fs::write(&paths[1], &png).unwrap();
        fs::write(&paths[2], mesh).unwrap();
        fs::write(&paths[3], &png).unwrap();
        fs::write(&paths[4], "no mesh").unwrap();
        fs::write(&paths[5], &png).unwrap();

        let folder = root.join(LIBRARY);
        let batch = collect(&paths, &root, Lang::En);
        assert_eq!((batch.report.added, batch.report.skipped), (2, 4));
        assert!(!folder.exists());
        fs::create_dir(&folder).unwrap();
        let original = folder.join("ink.png");
        fs::write(&original, b"existing").unwrap();
        let result = batch.commit(&root, Lang::En);
        assert_eq!((result.added, result.skipped), (2, 4));
        assert_eq!(fs::read(&original).unwrap(), b"existing");
        assert_eq!(fs::read(folder.join("ink (1).png")).unwrap(), png);
        assert_eq!(fs::read(folder.join("model.obj")).unwrap(), mesh);
        let repeat = collect(&paths, &root, Lang::En).commit(&root, Lang::En);
        assert_eq!((repeat.added, repeat.skipped), (0, 6));
        for file in list(&folder).unwrap().into_iter().chain(paths) {
            fs::remove_file(file).unwrap();
        }
        fs::remove_dir(folder).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
