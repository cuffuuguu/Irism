//! IRSP2/3 and IRSP4 keep their old limits. IRSP5 uses the same fixed
//! header/CRC with extended layer counts and back-references within a grid.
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
const WITH_OUTSIDE: &[u8; 8] = b"IRSP4\0\r\n";
const META_SIZE: usize = 96 * 1024 * 1024;
pub const PROFILE_LIMIT: usize = 16 * 1024 * 1024;
const WITH_LARGE: &[u8; 8] = b"IRSP5\0\r\n";
const OVERHEAD:usize=META_SIZE+PROFILE_LIMIT*2+8_388_608;
pub const LIMIT: usize = MAX_GRID_TILES * (BYTES + 16) + OVERHEAD;
pub const NATIVE_LIMIT:usize=if usize::BITS>=64{MAX_TILES.saturating_mul(BYTES+16).saturating_add(OVERHEAD)}else{isize::MAX as usize};
fn invalid() -> io::Error {
    io::Error::new(
        ErrorKind::InvalidData,
        "Invalid, incomplete or unsupported Irism project",
    )
}
mod stream;
mod newer;
pub use newer::newer_irsp_version;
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
fn signature(s: &[u8]) -> bool {
    s.starts_with(M1) || s.starts_with(MAGIC) || s.starts_with(WITH_AIDS) || s.starts_with(WITH_OUTSIDE) || s.starts_with(WITH_LARGE)
}
pub fn native_header(s:&[u8])->bool{signature(s)}
fn intact(bytes: &[u8]) -> bool {
    let max=if bytes.starts_with(WITH_LARGE){NATIVE_LIMIT}else{LIMIT};
    if !(57..=max).contains(&bytes.len()) || !signature(bytes) {
        return false;
    }
    let (body, sum) = bytes.split_at(bytes.len() - 4);
    hash(body).to_le_bytes() == sum
}
impl Snapshot {
    pub fn try_encode(&self) -> io::Result<Vec<u8>> {
        let mut bytes=Vec::new();
        self.write_irsp(&mut bytes)?;
        Ok(bytes)
    }
    pub fn uses_extended_format(&self) -> bool {
        self.total_tiles()>MAX_GRID_TILES || self.sheets().any(|p|{
            p.layers.len()>512 || p.layers.iter().any(|l|
                l.position_locked || l.mask_unlinked || l.palette_color.is_some()
                || l.extra.rgb_curves.is_some() || l.extra.layer_style.is_some()
                || !l.extra.spatial_stops.is_empty()
                || l.extra.vector.as_ref().is_some_and(|v|v.has_custom_tips()))
        })
    }
    pub(crate) fn write_irsp(&self,dst:impl Write)->io::Result<Revision>{
        self.write_irsp_mode(dst,self.uses_extended_format())
    }
    pub(crate) fn write_irsp_mode(&self,dst:impl Write,extended:bool)->io::Result<Revision>{
        let mut out=stream::Writer::new(dst,extended);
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
        let outside = self.sheets().any(|p| p.layers.iter().any(Layer::has_off_canvas));
        out.bytes(if extended { WITH_LARGE } else if outside {
            WITH_OUTSIDE
        } else if needs_m3 {
            WITH_AIDS
        } else {
            MAGIC
        })?;
        for x in [self.w, self.h, self.layers.len(), self.active] {
            out.bytes(&(x as u32).to_le_bytes())?
        }
        out.bytes(&self.id.to_le_bytes())?;
        out.bytes(&self.version.to_le_bytes())?;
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
        out.bytes(&(json.len() as u32).to_le_bytes())?;
        let z = compress_to_vec_zlib(&json, 1);
        out.block(if z.len() < json.len() { &z } else { &json })?;
        out.block(&self.rgb_profile)?;
        out.block(&self.proof_profile)?;
        for p in self.sheets() {
            for l in &p.layers {
                out.grid(&l.tiles)?;
                out.grid(&l.mask)?;
                out.grid(&l.guard)?;
                out.grid(&l.divider)?;
                if l.extra.has_pigment {
                    out.grid(&l.pigment)?;
                }
                if outside || extended {
                    let o = &l.outside;
                    if !o.valid(l, p.w, p.h) {
                        return Err(invalid());
                    }
                    out.grid(&o.tiles)?;
                    out.grid(&o.mask)?;
                    out.grid(&o.guard)?;
                    out.grid(&o.divider)?;
                    out.grid(&o.pigment)?;
                }
            }
        }
        out.finish()
    }
    /// For deterministic comparisons. Production save paths return any encoding error.
    pub fn encode(&self) -> Vec<u8> {
        self.try_encode().expect("snapshot meets IRSP limits")
    }
    pub fn save(&self, path: &Path) -> io::Result<()> {
        stage_file(path, |f|self.write_irsp(f), |tmp,rev|{
            preserve_primary(path,None,rev,None)?;
            promote(tmp,path)
        })
    }
    pub fn export(&self, path: &Path, white: bool) -> io::Result<()> {
        self.save_raster(path, Raster::Png, white)
    }
}

impl Engine {
    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        if bytes.starts_with(b"IRSP") && !signature(bytes) {
            return Err(newer::reject(bytes, io::empty(), bytes.len() as u64));
        }
        if !intact(bytes) {
            return Err(invalid());
        }
        Self::decode_native(bytes,bytes.len() as u64,memory::tile_limit())
    }
    pub fn read_native(reader:impl Read, length:u64)->io::Result<Self>{
        Self::decode_native(reader,length,memory::tile_limit())
    }
    pub(crate) fn decode_native(reader:impl Read, length:u64, tile_limit:usize)->io::Result<Self>{
        let (mut s,sig)=stream::Reader::new(reader,length)?;
        let extended=&sig==WITH_LARGE;
        let (w, h, n, a) = (
            s.number()?,
            s.number()?,
            s.number()?,
            s.number()?,
        );
        let id = u128::from_le_bytes(s.fixed()?);
        let version = u64::from_le_bytes(s.fixed()?);
        if a >= n || n > MAX_LAYERS || !shape_ok(w, h) || version == u64::MAX {
            return Err(invalid());
        }
        let mut remaining = tile_limit;
        let mut doc = if &sig==M1 {
            let mut page = Page::new(w, h, n).ok_or_else(invalid)?;
            page.active = a;
            let span = page.span();
            for layer in &mut page.layers {
                let flag = s.fixed::<1>()?[0];
                if flag > 1 {
                    return Err(invalid());
                }
                layer.hidden = flag == 1;
                layer.tiles = s.grid(span, &mut remaining)?
            }
            Snapshot::fresh(page)
        } else {
            let len = s.number()?;
            if len == 0 || len > META_SIZE {
                return Err(invalid());
            }
            let stored = s.field(len)?;
            let raw;
            let meta = if stored.len() == len {
                &stored[..]
            } else {
                raw = decompress_to_vec_zlib_with_limit(&stored, len).map_err(|_| invalid())?;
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
            let rgb = s.field(PROFILE_LIMIT)?;
            let proof = s.field(PROFILE_LIMIT)?;
            check_icc(&rgb, false)?;
            check_icc(&proof, true)?;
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
                    l.tiles = s.grid(span, &mut remaining)?;
                    l.mask = s.grid(span, &mut remaining)?;
                    l.guard = s.grid(span, &mut remaining)?;
                    l.divider = s.grid(span, &mut remaining)?;
                    if l.extra.has_pigment {
                        l.pigment = s.grid(span, &mut remaining)?;
                    }
                    if extended || &sig==WITH_OUTSIDE {
                        let span = crate::transform::off_canvas::SPAN;
                        let outside = Outside {
                            tiles: s.grid(span, &mut remaining)?,
                            mask: s.grid(span, &mut remaining)?,
                            guard: s.grid(span, &mut remaining)?,
                            divider: s.grid(span, &mut remaining)?,
                            pigment: s.grid(span, &mut remaining)?,
                        };
                        if !outside.valid(l, desc.w, desc.h) {
                            return Err(invalid());
                        }
                        l.outside = Arc::new(outside);
                    }
                }
                if !p.valid() {
                    return Err(invalid());
                }
                p.refresh_outside_markers(None);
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
                rgb_profile: Arc::new(rgb),
                proof_profile: Arc::new(proof),
            }
        };
        s.finish()?;
        doc.id = id;
        doc.version = version;
        Ok(Self::from_snapshot(doc))
    }
    pub fn open(path: &Path) -> io::Result<Self> {
        let mut f=io::BufReader::with_capacity(256*1024,fs::File::open(path)?);
        let len=f.get_ref().metadata()?.len();
        let head=io::BufRead::fill_buf(&mut f)?;
        if native_header(head) || head.starts_with(b"IRSP") {
            return Self::decode_native(f,len,memory::tile_limit());
        }
        let max=if head.starts_with(b"8BPS"){memory::exchange_limit()}else{LIMIT};
        if len>max as u64{return Err(io::ErrorKind::FileTooLarge.into())}
        let mut bytes=Vec::new();
        bytes.try_reserve_exact(len as usize).map_err(io::Error::other)?;
        f.take(max as u64+1).read_to_end(&mut bytes)?;
        if bytes.len() as u64!=len{return Err(invalid())}
        if bytes.starts_with(b"8BPS") {
            let mut engine = Self::decode_photoshop(&bytes)?;
            engine.foreign = crate::exchange::Origin::new(path, &bytes, engine.import.format);
            Ok(engine)
        } else if bytes.starts_with(b"CSFCHUNK") {
            #[cfg(feature = "clip-interop")]
            {
                let mut origin = crate::exchange::Origin::new(path, &bytes, "CLIP");
                let mut engine = Self::decode_clip(bytes)?;
                if let Some(source) = &mut origin {
                    source.remember_clip(&engine);
                }
                engine.foreign = origin;
                Ok(engine)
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
        Self::open(path).or_else(|error| {
            if error.kind()==ErrorKind::OutOfMemory || newer_irsp_version(&error).is_some() {Err(error)}
            else {Self::open(&backup(path))}
        })
    }
}
pub fn backup(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_os_string();
    s.push(".bak");
    PathBuf::from(s)
}
/// A complete recovery snapshot waiting for backup and promotion. Only
/// workspace autosaves use this name. Manual exports never follow it.
pub fn pending_checkpoint(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_os_string();
    s.push(".pending");
    PathBuf::from(s)
}
static TICKET: AtomicU64 = AtomicU64::new(0);
fn promote(temp: &Path, path: &Path) -> io::Result<()> {
    fs::rename(temp, path)?;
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
}

fn stage_bytes<T>(
    path: &Path,
    bytes: &[u8],
    install: impl FnOnce(&Path) -> io::Result<T>,
) -> io::Result<T> {
    stage_file(path,|w| w.write_all(bytes),|tmp,_|install(tmp))
}

fn stage_file<T,S>(
    path:&Path,
    write:impl FnOnce(&mut io::BufWriter<&mut fs::File>)->io::Result<S>,
    install:impl FnOnce(&Path,S)->io::Result<T>,
)->io::Result<T>{
    // An interrupted process may leave an uncommitted .part file and its
    // process ID can be reused. Never truncate or adopt that file.
    let (tmp, mut file) = loop {
        let tmp = path.with_file_name(format!(
            ".irism-{}-{}.part",
            std::process::id(),
            TICKET.fetch_add(1, Ordering::Relaxed)
        ));
        match OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Err(err) if err.kind() == ErrorKind::AlreadyExists => continue,
            result => break (tmp, result?),
        }
    };
    let result = (|| {
        let mut out=io::BufWriter::with_capacity(256*1024,&mut file);
        let result=write(&mut out)?;
        out.flush()?;
        drop(out);
        file.sync_all()?;
        drop(file);
        install(&tmp,result)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

fn write_replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    stage_bytes(path, bytes, |tmp| promote(tmp, path))
}

// A delivery copy must never displace an existing drawing. Keep the staged
// bytes across retries, including a collision during the final publish.
pub(crate) fn write_new_raster(path: &Path, bytes: &[u8]) -> io::Result<PathBuf> {
    let stem = path.file_stem().ok_or(ErrorKind::InvalidInput)?;
    let ext = path.extension().ok_or(ErrorKind::InvalidInput)?;
    stage_bytes(path, bytes, |tmp| {
        let mut candidate = path.to_owned();
        for n in 1..=9999 {
            if n > 1 {
                let mut name = stem.to_os_string();
                name.push(format!("-{n}."));
                name.push(ext);
                candidate.set_file_name(name);
            }
            match publish_new(tmp, &candidate) {
                Ok(()) => return Ok(candidate),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(ErrorKind::AlreadyExists.into())
    })
}

// A previously unused name must remain unused through the final operation.
// Hard-linking the synced staging file is atomic and does not replace an
// intervening writer. On filesystems without hard links, reserve exclusively.
fn publish_new(tmp: &Path, path: &Path) -> io::Result<()> {
    match fs::hard_link(tmp, path) {
        Ok(()) => {}
        Err(err) if err.kind() == ErrorKind::AlreadyExists => return Err(err),
        Err(_) => {
            let mut input = fs::File::open(tmp)?;
            let mut dest = OpenOptions::new().write(true).create_new(true).open(path)?;
            if let Err(err) = io::copy(&mut input, &mut dest).and_then(|_| dest.sync_all()) {
                drop(dest);
                let _ = fs::remove_file(path);
                return Err(err);
            }
        }
    }
    let _ = fs::remove_file(tmp);
    #[cfg(unix)]
    if let Some(dir) = path.parent() {
        fs::File::open(if dir.as_os_str().is_empty() { Path::new(".") } else { dir })?.sync_all()?;
    }
    Ok(())
}

fn preserve_primary(
    path: &Path,
    owner: Option<(u128, u64)>,
    incoming: Revision,
    expected: Option<Revision>,
) -> io::Result<()> {
    if path.try_exists()? {
        let prev = backup(path);
        // A damaged primary must never displace a verified backup.
        let existing=match Revision::read_native(path){
            Err(e) if e.kind()==ErrorKind::InvalidData && expected.is_none()=>{
                newer::guard(path)?;
                None
            }
            other=>other?
        };
        if let Some((old_id, old_version, stamp))=existing{
            if let Some((id, version)) = owner {
                if old_id != id || old_version > version
                    || expected.is_some_and(|rev| rev != stamp)
                {
                    return Err(io::Error::new(
                        ErrorKind::AlreadyExists,
                        "The file holds a different document or revision",
                    ));
                }
            }
            // Repeated Ctrl+S or a repeated autosave must not replace the
            // last distinct backup with another copy of the current state.
            if stamp == incoming {
                return Ok(());
            }
            if prev.try_exists()?
                && (!fs::symlink_metadata(&prev)?.is_file()
                    || !matches!(Revision::read_native(&prev), Ok(Some((owner, version, _)))
                        if owner == old_id && version <= old_version))
            {
                return Err(io::Error::new(
                    ErrorKind::AlreadyExists,
                    "Backup name in use",
                ));
            }
            stage_file(&prev,|out|io::copy(&mut fs::File::open(path)?,out),|tmp,copied|{
                if copied!=stamp.len || Revision::read(tmp)?!=Some(stamp){return Err(invalid())}
                promote(tmp,&prev)
            })?
        }
    }
    Ok(())
}
pub(crate) fn atomic(path: &Path, buf: &[u8], preserve: bool) -> io::Result<()> {
    if preserve {
        preserve_primary(path, None, Revision::encoded(buf), None)?;
    }
    write_replace(path, buf)
}

// Common fixed header of M1 and IRSP2 through IRSP5. Call after checking length.
fn identity(header: &[u8]) -> (u128, u64) {
    (
        u128::from_le_bytes(header[24..40].try_into().unwrap()),
        u64::from_le_bytes(header[40..48].try_into().unwrap()),
    )
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Revision {
    pub len: u64,
    pub digest: u32,
}
impl Revision {
    fn encoded(bytes: &[u8]) -> Self {
        Self {
            len: bytes.len() as u64,
            digest: u32::from_le_bytes(bytes[bytes.len() - 4..].try_into().unwrap()),
        }
    }

    /// Only delete a workspace slot after confirming that it still holds
    /// the document its tab owns. Do not follow links to other files.
    pub fn belongs_to(path: &Path, document: &Snapshot) -> bool {
        fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
            && matches!(Self::read_native(path), Ok(Some((id, version, _)))
                if id == document.id() && version <= document.version())
    }

    pub fn read(path: &Path) -> io::Result<Option<Self>> {
        Ok(Self::read_native(path)?.map(|(_, _, rev)| rev))
    }

    fn read_native(path: &Path) -> io::Result<Option<(u128, u64, Self)>> {
        let mut file = match fs::File::open(path) {
            Ok(f) => f,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let len = file.metadata()?.len();
        if len < 57 {
            return Err(invalid());
        }
        let mut header = [0; 48];
        file.read_exact(&mut header)?;
        if !signature(&header) {
            return Err(newer::reject(&header, file, len));
        }
        if len > NATIVE_LIMIT as u64 {
            return Err(invalid());
        }
        // Exclude the trailing CRC. Hashing a CRC codeword including the CRC gives a
        // fixed residue and cannot distinguish two different saves of equal length.
        let mut digest = crc32fast::Hasher::new();
        digest.update(&header);
        let mut rest = len - 4 - header.len() as u64;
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
        let (id, version) = identity(&header);
        Ok(Some((id, version, Self { len, digest })))
    }
}
#[derive(Debug)]
pub struct Saved {
    pub path: PathBuf,
    pub revision: Revision,
    pub conflict: bool,
}
impl Snapshot {
    /// Durably stage a completed autosave *before* rotating the last good
    /// backup. A failed rotation, interrupted process or locked primary thus
    /// leaves a complete, validated candidate for workspace recovery.
    pub fn save_recovery_slot(&self, path: &Path) -> io::Result<()> {
        let pending = pending_checkpoint(path);
        for p in [path, pending.as_path()] {
            match fs::symlink_metadata(p) {
                Ok(meta) if !meta.is_file() => return Err(invalid()),
                Err(err) if err.kind() != ErrorKind::NotFound => return Err(err),
                _ => {}
            }
        }
        newer::guard(path)?;
        if let Some((id, version, _)) = Revision::read_native(&pending)?
            && (id != self.id || version > self.version)
        {
            return Err(io::Error::new(ErrorKind::AlreadyExists, "Recovery file in use"));
        }
        let incoming=stage_file(&pending,|out|self.write_irsp(out),|tmp,rev|{promote(tmp,&pending)?;Ok(rev)})?;
        preserve_primary(path, Some((self.id, self.version)), incoming, None)?;
        promote(&pending, path)
    }

    /// Save a user document only if the file is still the revision they opened.
    /// A competing writer or a damaged/foreign file always produces a sibling.
    pub fn save_checked(&self, path: &Path, expected: Option<Revision>) -> io::Result<Saved> {
        let mut guard_path = path.as_os_str().to_os_string();
        guard_path.push(".saving");
        let guard_path = PathBuf::from(guard_path);
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            // FILE_FLAG_DELETE_ON_CLOSE. Even an abrupt exit releases this
            // process's own lock. Never open or clear another editor's lock.
            opts.custom_flags(0x0400_0000);
        }
        let guard = opts.open(&guard_path);
        let result = stage_file(path, |out|self.write_irsp(out), |tmp,revision| {
            self.commit_checked(tmp, path, expected, revision, guard.is_ok())
        });
        #[cfg(not(windows))]
        if let Ok(file) = guard {
            drop(file);
            let _ = fs::remove_file(guard_path);
        }
        result
    }

    fn commit_checked(
        &self,
        tmp: &Path,
        path: &Path,
        expected: Option<Revision>,
        revision: Revision,
        owns_lock: bool,
    ) -> io::Result<Saved> {
        let saved = |dest: &Path, conflict| Saved { path: dest.to_owned(), revision, conflict };
        if owns_lock {
            if let Some(stamp) = expected {
                // Recheck the original *after* staging the new data and once
                // more after rotating the backup; both operations may be slow.
                let regular = || fs::symlink_metadata(path).is_ok_and(|m| m.is_file());
                if regular() {
                    match preserve_primary(path, Some((self.id, self.version)), revision, Some(stamp)) {
                        Ok(()) if regular() && matches!(Revision::read(path), Ok(Some(r)) if r == stamp) => {
                            promote(tmp, path)?;
                            return Ok(saved(path, false));
                        }
                        Ok(()) => {}
                        Err(err) if matches!(err.kind(),
                            ErrorKind::AlreadyExists | ErrorKind::NotFound |
                            ErrorKind::PermissionDenied | ErrorKind::InvalidData) => {}
                        Err(err) => return Err(err),
                    }
                }
            } else {
                match publish_new(tmp, path) {
                    Ok(()) => return Ok(saved(path, false)),
                    Err(err) if err.kind() == ErrorKind::AlreadyExists => {}
                    Err(err) => return Err(err),
                }
            }
        }
        let mut name = path.file_stem().unwrap_or_default().to_os_string();
        name.push(format!("-conflict-{:x}.irsp", fresh_id()));
        let dest = path.with_file_name(name);
        publish_new(tmp, &dest)?;
        Ok(saved(&dest, true))
    }
}
