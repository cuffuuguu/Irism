//! IRSP2-compatible for plain artwork. Assisted documents require IRSP3 so
//! legacy readers cannot silently discard editable scenes or pigment planes.
//! No architecture-dependent integers or pointers occur on disk.
use crate::*;
use crc32fast::hash;
use miniz_oxide::{deflate::compress_to_vec_zlib, inflate::decompress_to_vec_zlib_with_limit};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, OpenOptions},
    io::{self, ErrorKind, Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

const M1: &[u8; 8] = b"GWHM1\0\r\n";
const MAGIC: &[u8; 8] = b"IRSP2\0\r\n";
const WITH_AIDS: &[u8; 8] = b"IRSP3\0\r\n";
const META_SIZE: usize = 96 * 1024 * 1024;
pub const PROFILE_LIMIT: usize = 16 * 1024 * 1024;
pub const LIMIT: usize = MAX_TILES * (BYTES + 16) + META_SIZE + PROFILE_LIMIT * 2 + 8_388_608;
fn invalid() -> io::Error {
    io::Error::new(
        ErrorKind::InvalidData,
        "Invalid, incomplete or unsupported Irism project",
    )
}
fn num(s: &mut &[u8]) -> io::Result<u32> {
    Ok(u32::from_le_bytes(take(s, 4)?.try_into().unwrap()))
}
fn take<'a>(s: &mut &'a [u8], n: usize) -> io::Result<&'a [u8]> {
    let (head, tail) = s.split_at_checked(n).ok_or_else(invalid)?;
    *s = tail;
    Ok(head)
}
fn field<'a>(s: &mut &'a [u8], limit: usize) -> io::Result<&'a [u8]> {
    let n = num(s)? as usize;
    if n > limit {
        return Err(invalid());
    }
    take(s, n)
}
fn put(dst: &mut Vec<u8>, x: usize) {
    dst.extend_from_slice(&(x as u32).to_le_bytes())
}
fn block(dst: &mut Vec<u8>, buf: &[u8]) {
    put(dst, buf.len());
    dst.extend_from_slice(buf)
}
#[derive(Serialize, Deserialize)]
struct PageInfo {
    #[serde(default, skip_serializing_if = "crate::delivery::LayerComps::is_empty")]
    comps: crate::delivery::LayerComps,
    w: usize,
    h: usize,
    active: usize,
    label: String,
    next: u32,
    layers: Vec<(LayerInfo, Arc<Extra>)>,
}
#[derive(Serialize, Deserialize)]
struct Metadata {
    #[serde(default, skip_serializing_if = "WorkflowKind::is_blank")]
    workflow: WorkflowKind,
    #[serde(default, skip_serializing_if = "BookSettings::is_default")]
    book: BookSettings,
    index: usize,
    settings: Settings,
    pages: Vec<PageInfo>,
}
fn write_grid<const C: usize>(dst: &mut Vec<u8>, grid: &Plane<C>) {
    put(dst, grid.len());
    for (&k, tile) in grid.iter() {
        put(dst, k as usize);
        let z = compress_to_vec_zlib(tile, 1);
        if z.len() < tile.len() {
            block(dst, &z)
        } else {
            block(dst, tile)
        }
    }
}
fn read_grid<const C: usize>(
    s: &mut &[u8],
    span: usize,
    remaining: &mut usize,
) -> io::Result<Plane<C>> {
    let n = num(s)? as usize;
    if n > span || n > *remaining {
        return Err(invalid());
    }
    *remaining -= n;
    let mut grid = Plane::default();
    for _ in 0..n {
        let k = num(s)?;
        let data = field(s, C * AREA)?;
        if k as usize >= span || data.is_empty() || grid.contains_key(&k) {
            return Err(invalid());
        }
        let raw = if data.len() == C * AREA {
            data.to_vec()
        } else {
            decompress_to_vec_zlib_with_limit(data, C * AREA).map_err(|_| invalid())?
        };
        if raw.len() != C * AREA {
            return Err(invalid());
        }
        grid.insert(k, Arc::new(raw));
    }
    Ok(grid)
}
fn signature(s: &[u8]) -> bool {
    s.starts_with(M1) || s.starts_with(MAGIC) || s.starts_with(WITH_AIDS)
}
fn intact(bytes: &[u8]) -> bool {
    if !(57..=LIMIT).contains(&bytes.len()) || !signature(bytes) {
        return false;
    }
    let (body, sum) = bytes.split_at(bytes.len() - 4);
    hash(body).to_le_bytes() == sum
}
impl Snapshot {
    pub fn try_encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Vec::new();
        let needs_m3 = !self.book().is_default() || !self.workflow.is_blank()
            || self.sheets().any(|p| !p.comps.is_empty())
            || self.sheets().any(|p| {
                p.layers.iter().any(|layer| {
                    layer.extra.has_pigment
                        || layer.extra.scene.is_some()
                        || layer.extra.vector.is_some()
                        || layer.extra.flats.is_some()
                        || matches!(
                            layer.kind,
                            Kind::Cleanup | Kind::Scene | Kind::Glaze | Kind::Flats
                        )
                })
            });
        out.extend_from_slice(if needs_m3 { WITH_AIDS } else { MAGIC });
        for x in [self.w, self.h, self.layers.len(), self.active] {
            put(&mut out, x)
        }
        out.extend_from_slice(&self.id.to_le_bytes());
        out.extend_from_slice(&self.version.to_le_bytes());
        let meta = Metadata {
            book: self.book.clone(),
            workflow: self.workflow,
            index: self.index,
            settings: self.settings.clone(),
            pages: self
                .sheets()
                .map(|p| PageInfo {
                    comps: p.comps.clone(),
                    w: p.w,
                    h: p.h,
                    active: p.active,
                    label: p.label.clone(),
                    next: p.next,
                    layers: p
                        .layers
                        .iter()
                        .map(|l| (l.info.clone(), l.extra.clone()))
                        .collect(),
                })
                .collect(),
        };
        let json = serde_json::to_vec(&meta).map_err(io::Error::other)?;
        if json.len() > META_SIZE
            || self.total_tiles() > MAX_TILES
            || self.rgb_profile.len() > PROFILE_LIMIT
            || self.proof_profile.len() > PROFILE_LIMIT
        {
            return Err(io::Error::new(
                ErrorKind::FileTooLarge,
                "Project exceeds the document budget",
            ));
        }
        put(&mut out, json.len());
        let z = compress_to_vec_zlib(&json, 1);
        block(&mut out, if z.len() < json.len() { &z } else { &json });
        block(&mut out, &self.rgb_profile);
        block(&mut out, &self.proof_profile);
        for p in self.sheets() {
            for l in &p.layers {
                write_grid(&mut out, &l.tiles);
                write_grid(&mut out, &l.mask);
                write_grid(&mut out, &l.guard);
                write_grid(&mut out, &l.divider);
                if l.extra.has_pigment {
                    write_grid(&mut out, &l.pigment);
                }
            }
        }
        let sum = hash(&out);
        out.extend_from_slice(&sum.to_le_bytes());
        Ok(out)
    }
    /// For deterministic comparisons. Production save paths return any encoding error.
    pub fn encode(&self) -> Vec<u8> {
        self.try_encode().expect("snapshot meets IRSP limits")
    }
    pub fn save(&self, path: &Path) -> io::Result<()> {
        atomic(path, &self.try_encode()?, true)
    }
    pub fn export(&self, path: &Path, white: bool) -> io::Result<()> {
        self.save_raster(path, Raster::Png, white)
    }
}

impl Engine {
    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        if !intact(bytes) {
            return Err(invalid());
        }
        let mut s = &bytes[8..bytes.len() - 4];
        let (w, h, n, a) = (
            num(&mut s)? as usize,
            num(&mut s)? as usize,
            num(&mut s)? as usize,
            num(&mut s)? as usize,
        );
        let id = u128::from_le_bytes(take(&mut s, 16)?.try_into().unwrap());
        let version = u64::from_le_bytes(take(&mut s, 8)?.try_into().unwrap());
        if a >= n || n > MAX_LAYERS || !shape_ok(w, h) || version == u64::MAX {
            return Err(invalid());
        }
        let mut remaining = MAX_TILES;
        let mut doc = if bytes.starts_with(M1) {
            let mut page = Page::new(w, h, n).ok_or_else(invalid)?;
            page.active = a;
            let span = page.span();
            for layer in &mut page.layers {
                let flag = take(&mut s, 1)?[0];
                if flag > 1 {
                    return Err(invalid());
                }
                layer.hidden = flag == 1;
                layer.tiles = read_grid(&mut s, span, &mut remaining)?
            }
            Snapshot::fresh(page)
        } else {
            let len = num(&mut s)? as usize;
            if len == 0 || len > META_SIZE {
                return Err(invalid());
            }
            let stored = field(&mut s, len)?;
            let raw;
            let meta = if stored.len() == len {
                stored
            } else {
                raw = decompress_to_vec_zlib_with_limit(stored, len).map_err(|_| invalid())?;
                if raw.len() != len {
                    return Err(invalid());
                }
                &raw
            };
            let info: Metadata = serde_json::from_slice(meta).map_err(|_| invalid())?;
            if info.pages.len() > MAX_PAGES
                || !info.book.valid()
                || info.index >= info.pages.len()
                || !(1..=9600).contains(&info.settings.dpi)
            {
                return Err(invalid());
            }
            let rgb = field(&mut s, PROFILE_LIMIT)?;
            let proof = field(&mut s, PROFILE_LIMIT)?;
            check_icc(rgb, false)?;
            check_icc(proof, true)?;
            let mut pages = Vec::new();
            for desc in info.pages {
                let mut p = Page::new(desc.w, desc.h, desc.layers.len()).ok_or_else(invalid)?;
                p.active = desc.active;
                p.next = desc.next;
                if !desc.comps.valid(p.next) {
                    return Err(invalid());
                }
                p.comps = desc.comps;
                p.label = desc.label;
                let span = p.span();
                for (l, (props, extra)) in p.layers.iter_mut().zip(desc.layers) {
                    l.info = props;
                    l.extra = extra;
                    l.tiles = read_grid(&mut s, span, &mut remaining)?;
                    l.mask = read_grid(&mut s, span, &mut remaining)?;
                    l.guard = read_grid(&mut s, span, &mut remaining)?;
                    l.divider = read_grid(&mut s, span, &mut remaining)?;
                    if l.extra.has_pigment {
                        l.pigment = read_grid(&mut s, span, &mut remaining)?;
                    }
                }
                if !p.valid() {
                    return Err(invalid());
                }
                pages.push(Arc::new(p));
            }
            let page = Arc::unwrap_or_clone(pages.remove(info.index));
            if (page.w, page.h, page.layer_count(), page.active) != (w, h, n, a) {
                return Err(invalid());
            }
            Snapshot {
                page,
                others: pages,
                index: info.index,
                id,
                version,
                settings: info.settings,
                book: info.book,
                workflow: info.workflow,
                rgb_profile: Arc::new(rgb.to_vec()),
                proof_profile: Arc::new(proof.to_vec()),
            }
        };
        if !s.is_empty() {
            return Err(invalid());
        }
        doc.id = id;
        doc.version = version;
        Ok(Self::from_snapshot(doc))
    }
    pub fn open(path: &Path) -> io::Result<Self> {
        let f = fs::File::open(path)?;
        if f.metadata()?.len() > LIMIT as u64 {
            return Err(invalid());
        }
        let mut bytes = Vec::new();
        f.take(LIMIT as u64 + 1).read_to_end(&mut bytes)?;
        if signature(&bytes) {
            Self::decode(&bytes)
        } else if bytes.starts_with(b"8BPS") {
            Self::decode_photoshop(&bytes)
        } else if bytes.starts_with(b"CSFCHUNK") {
            #[cfg(feature = "clip-interop")]
            {
                Self::decode_clip(bytes)
            }
            #[cfg(not(feature = "clip-interop"))]
            {
                Err(io::Error::new(
                    ErrorKind::Unsupported,
                    "CLIP reader is not linked",
                ))
            }
        } else if bytes.starts_with(b"PK\x03\x04") {
            Self::decode_procreate(&bytes)
        } else {
            Self::decode_raster(&bytes)
        }
    }
    pub fn recover(path: &Path) -> io::Result<Self> {
        Self::open(path).or_else(|_| Self::open(&backup(path)))
    }
}
pub fn backup(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_os_string();
    s.push(".bak");
    PathBuf::from(s)
}
static TICKET: AtomicU64 = AtomicU64::new(0);
fn write_replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut temp = path.as_os_str().to_os_string();
    temp.push(format!(
        ".{}.{}.part",
        std::process::id(),
        TICKET.fetch_add(1, Ordering::Relaxed)
    ));
    let tmp = PathBuf::from(temp);
    let mut file = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)?;
        #[cfg(unix)]
        if let Some(dir) = path.parent() {
            fs::File::open(if dir.as_os_str().is_empty() {
                Path::new(".")
            } else {
                dir
            })?
            .sync_all()?
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
pub(crate) fn atomic(path: &Path, buf: &[u8], preserve: bool) -> io::Result<()> {
    if preserve && path.try_exists()? {
        let prev = backup(path);
        let old = fs::File::open(path)?;
        if old.metadata()?.len() > LIMIT as u64 {
            return Err(invalid());
        }
        let mut bytes = Vec::new();
        old.take(LIMIT as u64 + 1).read_to_end(&mut bytes)?;
        // Never let a corrupt primary replace the last intact backup.
        if intact(&bytes) {
            if prev.try_exists()? {
                let mut magic = [0; 8];
                fs::File::open(&prev)?.read_exact(&mut magic)?;
                if !signature(&magic) {
                    return Err(io::Error::new(
                        ErrorKind::AlreadyExists,
                        "Backup name in use",
                    ));
                }
            }
            write_replace(&prev, &bytes)?
        }
    }
    write_replace(path, buf)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Revision {
    pub len: u64,
    pub digest: u32,
}
impl Revision {
    pub fn read(path: &Path) -> io::Result<Option<Self>> {
        let mut file = match fs::File::open(path) {
            Ok(f) => f,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let len = file.metadata()?.len();
        if len > LIMIT as u64 || len < 4 {
            return Err(invalid());
        }
        // Exclude the trailing CRC. Hashing a CRC codeword including the CRC gives a
        // fixed residue and cannot distinguish two different saves of equal length.
        let mut digest = crc32fast::Hasher::new();
        let mut rest = len - 4;
        let mut chunk = [0; 32768];
        while rest > 0 {
            let n = chunk.len().min(rest as usize);
            file.read_exact(&mut chunk[..n])?;
            digest.update(&chunk[..n]);
            rest -= n as u64
        }
        let mut sum = [0; 4];
        file.read_exact(&mut sum)?;
        let digest = digest.finalize();
        if digest.to_le_bytes() != sum {
            return Err(invalid());
        }
        Ok(Some(Self { len, digest }))
    }
}
#[derive(Debug)]
pub struct Saved {
    pub path: PathBuf,
    pub revision: Revision,
    pub conflict: bool,
}
impl Snapshot {
    /// Save a user document only if the file is still the revision they opened.
    /// A competing writer or a damaged/foreign file always produces a sibling.
    pub fn save_checked(&self, path: &Path, expected: Option<Revision>) -> io::Result<Saved> {
        let buf = self.try_encode()?;
        let mut guard_path = path.as_os_str().to_os_string();
        guard_path.push(".saving");
        let guard_path = PathBuf::from(guard_path);
        let guard = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&guard_path);
        let result = (|| {
            let conflict =
                guard.is_err() || !matches!(Revision::read(path),Ok(actual) if actual==expected);
            let dest = if conflict {
                let mut name = path.file_stem().unwrap_or_default().to_os_string();
                name.push(format!("-conflict-{:x}.irsp", fresh_id()));
                path.with_file_name(name)
            } else {
                path.to_owned()
            };
            if conflict && dest.try_exists()? {
                return Err(io::Error::from(ErrorKind::AlreadyExists));
            }
            atomic(&dest, &buf, true)?;
            let revision = Revision {
                len: buf.len() as u64,
                digest: u32::from_le_bytes(buf[buf.len() - 4..].try_into().unwrap()),
            };
            Ok(Saved {
                path: dest,
                revision,
                conflict,
            })
        })();
        if let Ok(file) = guard {
            drop(file);
            let _ = fs::remove_file(guard_path);
        }
        result
    }
}
