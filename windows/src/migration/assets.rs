//! Read assets previously imported into this workspace.
use super::*;
use irism_core::reference::{MAX_ASSET_BYTES, MeshAsset};
use std::{
    fs,
    io::{self, Read},
    os::windows::fs::MetadataExt,
};

pub(super) const EXTENSIONS: [&str; 7] = ["png", "jpg", "jpeg", "tif", "tiff", "webp", "obj"];
const LIBRARY: &str = "ImportedAssets";
const MAX_TOTAL: usize = 128 << 20;
const MAX_IMAGE: usize = 16 << 20;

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
