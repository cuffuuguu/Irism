//! Experimental delivery copies for macOS and Android. All formats use the
//! Windows renderer's current-page compositing, colour profile and DPI policy.
use crate::{Engine, Raster, Revision, Snapshot};
use std::{
    fs::{self, File},
    io::{self, BufReader, BufWriter, Write},
    path::Path,
};

fn raster(format: u32) -> Option<Raster> {
    match format {
        4 => Some(Raster::Png),
        5 => Some(Raster::Jpeg),
        6 => Some(Raster::WebP),
        7 => Some(Raster::Tiff),
        9 => Some(Raster::CmykTiff),
        10 => Some(Raster::CmykJpeg),
        _ => None,
    }
}

fn extension(path: &Path, format: u32) -> bool {
    let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
        return false;
    };
    matches!(
        (format, ext.to_ascii_lowercase().as_str()),
        (4, "png")
            | (5, "jpg" | "jpeg")
            | (6, "webp")
            | (7, "tif" | "tiff")
            | (8, "irsp")
            | (9, "tif" | "tiff")
            | (10, "jpg" | "jpeg")
    )
}

pub(super) fn can_write(doc: &Snapshot, format: u32) -> bool {
    if format == 8 {
        if cfg!(target_os = "android") {
            let limit = super::limits::mobile();
            return limit.fits_book(doc);
        }
        return doc.total_tiles() <= crate::memory::tile_limit();
    }
    let Some(kind) = raster(format) else {
        return false;
    };
    let (w, h) = (doc.width(), doc.height());
    if w.max(h) > kind.max_edge() {
        return false;
    }
    #[cfg(target_os = "android")]
    {
        let limit = super::limits::mobile();
        w.max(h) <= limit.side && w * h <= limit.area
    }
    #[cfg(not(target_os = "android"))]
    {
        // Keep the same page bounds as the desktop interchange workspace.
        crate::model::shape_ok(w, h)
    }
}

pub(super) fn write(doc: &Snapshot, path: &Path, format: u32) -> bool {
    if !can_write(doc, format)
        || !extension(path, format)
        || !matches!(path.try_exists(), Ok(false))
    {
        return false;
    }
    if format == 8 {
        return history_copy(doc, path).is_ok();
    }
    let Some(kind) = raster(format) else {
        return false;
    };
    let Ok(bytes) = doc.raster_bytes(kind, kind == Raster::Jpeg) else {
        return false;
    };
    new_file(path, |out| out.write_all(&bytes)).is_ok()
}

// The native host supplies a private staging path and publishes its own
// destination afterwards. Never rotate, replace or reuse a prior staging file.
fn new_file(path: &Path, write: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<()> {
    let mut file = File::create_new(path)?;
    let result = write(&mut file).and_then(|_| file.sync_all());
    drop(file);
    if result.is_err() {
        let _ = fs::remove_file(path);
    }
    result
}

// A history entry is visible only after writing and rereading a complete
// IRSP. Never rotate or claim an existing version, even after a name race.
fn history_copy(doc: &Snapshot, path: &Path) -> io::Result<()> {
    let stage = path.with_file_name(format!(".irism-history-{:x}.part", crate::fresh_id()));
    let mut expected = None;
    new_file(&stage, |file| {
        let mut buf = BufWriter::with_capacity(256 * 1024, file);
        expected = Some(doc.write_irsp(&mut buf)?);
        buf.flush()
    })?;
    let result = (|| {
        if Revision::read(&stage)? != expected {
            return Err(io::ErrorKind::InvalidData.into());
        }
        match fs::hard_link(&stage, path) {
            Ok(()) => (),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Err(e),
            Err(_) => {
                // The private provider may not support hard links.
                let mut input = File::open(&stage)?;
                new_file(path, |out| {
                    io::copy(&mut input, out)?;
                    out.sync_all()?;
                    if Revision::read(path)? != expected {
                        return Err(io::ErrorKind::InvalidData.into());
                    }
                    Ok(())
                })?;
            }
        }
        #[cfg(unix)]
        if let Some(dir) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            File::open(dir)?.sync_all()?;
        }
        Ok(())
    })();
    let _ = fs::remove_file(stage);
    result
}

// Only app-created history slots use this path. Do not inherit the smaller
// incoming-file byte cap: a private draft may grow after a successful import.
// The decoder checks every grid and verifies CRC again before returning.
pub(super) fn restore(path: &Path, mobile: bool) -> Option<Engine> {
    if !extension(path, 8) || !fs::symlink_metadata(path).ok()?.is_file() {
        return None;
    }
    let revision = Revision::read(path).ok()??;
    if mobile {
        return super::limits::recover(path);
    }
    let file = File::open(path).ok()?;
    if file.metadata().ok()?.len() != revision.len {
        return None;
    }
    Engine::read_native(BufReader::new(file), revision.len).ok()
}
