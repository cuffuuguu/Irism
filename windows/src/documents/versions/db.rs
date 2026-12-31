//! History is a separate local database. A version and its bounded chunks
//! commit together. Neither a backup failure nor a quota change edits a slot.
use super::*;
use rusqlite::{Connection, OpenFlags, TransactionBehavior, params};
use std::io::{Read, Seek, SeekFrom};
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

const IDENT: i32 = 0x49524837;
const CHUNK: usize = 256 * 1024;
const PER_DOCUMENT: usize = 8;
const MAX_ROWS: usize = 64;

impl From<rusqlite::Error> for Issue {
    fn from(err: rusqlite::Error) -> Self {
        if err.sqlite_error_code() == Some(rusqlite::ErrorCode::DiskFull) {
            Self::Full
        } else {
            Self::Unavailable
        }
    }
}

fn owned_file(path: &Path) -> Result<bool, Issue> {
    let mut f = match regular(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(_) => return Err(Issue::Unavailable),
    };
    file_id(&f)?;
    let mut header = [0; 72];
    f.read_exact(&mut header)?;
    if &header[..16] != b"SQLite format 3\0" || header[68..] != IDENT.to_be_bytes() {
        return Err(Issue::Unavailable);
    }
    Ok(true)
}

fn check_sidecars(path: &Path, exists: bool) -> Result<(), Issue> {
    for suffix in ["-journal", "-wal", "-shm"] {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        match fs::symlink_metadata(&name) {
            Ok(m)
                if !exists
                    || suffix != "-journal"
                    || !m.is_file()
                    || m.file_type().is_symlink() =>
            {
                return Err(Issue::Unavailable);
            }
            Ok(_) => {
                // SQLite can reclaim a hot rollback journal after a crash.
                // A collision with an unrelated sibling must remain untouched.
                let mut file = regular(Path::new(&name))?;
                file_id(&file)?;
                let mut header = [0; 28];
                file.read_exact(&mut header)?;
                // An interrupted pre-sync header may have an unset magic
                // string but still describes SQLite's sector and page sizes.
                let plausible = |size: u32| size.is_power_of_two() && (512..=65536).contains(&size);
                let initial = header[..8] == [0; 8]
                    && plausible(u32::from_be_bytes(header[20..24].try_into().unwrap()))
                    && plausible(u32::from_be_bytes(header[24..28].try_into().unwrap()));
                if !initial && header[..8] != [0xd9, 0xd5, 0x05, 0xf9, 0x20, 0xa1, 0x63, 0xd7] {
                    return Err(Issue::Unavailable);
                }
            }
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(Issue::Unavailable),
            _ => {}
        }
    }
    Ok(())
}

fn open(path: &Path) -> Result<Connection, Issue> {
    let c = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_NO_MUTEX
            | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )?;
    c.busy_timeout(std::time::Duration::from_secs(2))?;
    c.execute_batch(
        "PRAGMA trusted_schema=OFF; PRAGMA foreign_keys=ON;
        PRAGMA synchronous=FULL; PRAGMA cache_size=-2048;",
    )?;
    Ok(c)
}

pub(super) fn connect(path: &Path) -> Result<Connection, Issue> {
    let exists = owned_file(path)?;
    check_sidecars(path, exists)?;
    if !exists {
        let tmp = path.with_extension(format!(
            "{}.{}.part",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        check_sidecars(&tmp, false)?;
        let (mut part, handle) = Part::create(tmp)?;
        drop(handle);
        let c = open(&part.path)?;
        c.execute_batch("PRAGMA auto_vacuum=FULL; BEGIN IMMEDIATE;
            PRAGMA application_id=0x49524837; PRAGMA user_version=1;
            CREATE TABLE settings (id INTEGER PRIMARY KEY CHECK(id=1), mib INTEGER NOT NULL);
            INSERT INTO settings VALUES(1,2048);
            CREATE TABLE versions (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                doc TEXT NOT NULL, version TEXT NOT NULL, title TEXT NOT NULL,
                opened INTEGER NOT NULL, stamp TEXT NOT NULL, bytes INTEGER NOT NULL,
                digest INTEGER NOT NULL, w INTEGER NOT NULL, h INTEGER NOT NULL, dpi INTEGER NOT NULL,
                page INTEGER NOT NULL, layer INTEGER NOT NULL);
            CREATE TABLE chunks (
                owner INTEGER NOT NULL REFERENCES versions(id) ON DELETE CASCADE,
                seq INTEGER NOT NULL, data BLOB NOT NULL,
                PRIMARY KEY(owner,seq)) WITHOUT ROWID;
            COMMIT;")?;
        drop(c);
        part.publish(path)?;
    }
    let c = open(path)?;
    if c.pragma_query_value(None, "application_id", |r| r.get::<_, i32>(0))? != IDENT
        || c.pragma_query_value(None, "user_version", |r| r.get::<_, i32>(0))? != 1
    {
        return Err(Issue::Unavailable);
    }
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS retained(
        owner INTEGER PRIMARY KEY REFERENCES versions(id) ON DELETE CASCADE)",
    )?;
    Ok(c)
}

fn quota(c: &Connection) -> Result<u64, Issue> {
    let value = c.query_row("SELECT mib FROM settings WHERE id=1", [], |r| {
        r.get::<_, i64>(0)
    })? as u64;
    LIMITS
        .contains(&value)
        .then_some(value)
        .ok_or(Issue::Unavailable)
}

pub(super) fn catalog(c: &Connection) -> Result<Catalog, Issue> {
    let mut stmt = c.prepare(
        "SELECT id,doc,version,title,opened,stamp,bytes,digest,w,h,dpi,page,layer,
        EXISTS(SELECT 1 FROM retained WHERE owner=versions.id)
        FROM versions ORDER BY id DESC LIMIT 65",
    )?;
    let mut items = Vec::new();
    let mut rows = stmt.query([])?;
    while let Some(r) = rows.next()? {
        let item = Entry {
            id: r.get(0)?,
            doc: r.get(1)?,
            version: r.get(2)?,
            title: r.get(3)?,
            opened: r.get(4)?,
            stamp: r.get(5)?,
            bytes: r.get::<_, i64>(6)? as u64,
            digest: r.get(7)?,
            width: r.get::<_, u32>(8)? as usize,
            height: r.get::<_, u32>(9)? as usize,
            dpi: r.get(10)?,
            page: r.get::<_, u32>(11)? as usize,
            layer: r.get::<_, u32>(12)? as usize,
            retained: r.get(13)?,
        };
        if items.len() >= MAX_ROWS || !item.valid() {
            return Err(Issue::Unavailable);
        }
        items.push(item);
    }
    Ok(Catalog {
        items,
        limit: quota(c)?,
        warning: None,
    })
}

fn cap_pages(c: &Connection, mib: u64) -> Result<(), Issue> {
    let page_size = c.pragma_query_value(None, "page_size", |row| row.get::<_, i64>(0))?;
    if page_size <= 0 {
        return Err(Issue::Unavailable);
    }
    let pages = mib * MIB / page_size as u64;
    let allowed = c.query_row(&format!("PRAGMA max_page_count={pages}"), [], |row| {
        row.get::<_, i64>(0)
    })?;
    if allowed as u64 != pages {
        return Err(Issue::Limit);
    }
    Ok(())
}

pub(super) fn configure(c: &mut Connection, change: Change) -> Result<Catalog, Issue> {
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    match change {
        Change::Limit(mib) => {
            if !LIMITS.contains(&mib) || mib > 0 && catalog(&tx)?.bytes() > mib * MIB {
                return Err(Issue::Limit);
            }
            if mib > 0 {
                cap_pages(&tx, mib)?;
            }
            tx.execute("UPDATE settings SET mib=?1 WHERE id=1", [mib as i64])?;
        }
        Change::Remove(Some(id)) => {
            if tx.execute("DELETE FROM versions WHERE id=?1", [id])? != 1 {
                return Err(Issue::Unreadable);
            }
        }
        Change::Remove(None) => {
            tx.execute("DELETE FROM versions", [])?;
        }
    }
    let result = catalog(&tx)?;
    tx.commit()?;
    Ok(result)
}

// Never prune other documents to fit a large incoming save. Preserve the
// latest opening baseline of this document as its manual versions roll.
pub(super) fn victims(items: &[Entry], incoming: &Entry, budget: u64) -> Result<Vec<i64>, Issue> {
    let mut bytes = items.iter().map(|v| v.bytes).sum::<u64>() + incoming.bytes;
    let mut count = items.iter().filter(|v| v.doc == incoming.doc).count() + 1;
    let protected = items
        .iter()
        .find(|v| v.doc == incoming.doc && v.opened)
        .filter(|_| !incoming.opened)
        .map(|v| v.id);
    let mut ids = vec![];
    let mut total = items.len() + 1;
    for v in items.iter().rev() {
        if bytes <= budget && count <= PER_DOCUMENT && total <= MAX_ROWS {
            break;
        }
        if v.doc == incoming.doc && Some(v.id) != protected && !v.retained {
            ids.push(v.id);
            bytes -= v.bytes;
            count -= 1;
            total -= 1;
        }
    }
    if bytes > budget || total > MAX_ROWS || count > PER_DOCUMENT {
        return Err(Issue::Full);
    }
    Ok(ids)
}

fn room(path: &Path, bytes: u64) -> Result<(), Issue> {
    let dir: Vec<_> = path
        .parent()
        .ok_or(Issue::Unavailable)?
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect();
    let mut free = 0;
    if unsafe { GetDiskFreeSpaceExW(dir.as_ptr(), &mut free, null_mut(), null_mut()) } == 0
        || free < bytes + bytes / 10 + 128 * MIB
    {
        return Err(Issue::Full);
    }
    Ok(())
}

// Same standard CRC-32 footer as IRSP. This incremental check operates on
// the pinned handle, even if a new checkpoint has since replaced its name.
const TABLE: [u32; 256] = {
    let mut out = [0; 256];
    let mut i = 0;
    while i < 256 {
        let mut n = i as u32;
        let mut b = 0;
        while b < 8 {
            n = (n >> 1) ^ if n & 1 != 0 { 0xedb88320 } else { 0 };
            b += 1;
        }
        out[i] = n;
        i += 1;
    }
    out
};

pub(super) fn capture(c: &mut Connection, path: &Path, mut job: Capture) -> Result<(), Issue> {
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let book = catalog(&tx)?;
    if book.limit == 0 {
        return Ok(());
    }
    cap_pages(&tx, book.limit)?;
    let v = &mut job.entry;
    if !v.valid() || v.bytes != job.file.metadata()?.len() {
        return Err(Issue::Unavailable);
    }
    let mut head = [0; 48];
    job.file.read_exact(&mut head)?;
    let id = u128::from_le_bytes(head[24..40].try_into().unwrap());
    let version = u64::from_le_bytes(head[40..48].try_into().unwrap());
    if !native_header(&head) || format!("{id:032x}") != v.doc || version.to_string() != v.version {
        return Err(Issue::Unavailable);
    }
    job.file.seek(SeekFrom::End(-4))?;
    let mut tail = [0; 4];
    job.file.read_exact(&mut tail)?;
    v.digest = u32::from_le_bytes(tail);
    job.file.rewind()?;
    if book.items.iter().find(|p| p.doc == v.doc).is_some_and(|p| {
        !p.retained
            && p.digest == v.digest
            && p.bytes == v.bytes
            && p.version == v.version
            && p.title == v.title
            && (p.opened || !v.opened)
            && p.page == v.page
            && p.layer == v.layer
    }) {
        return Ok(());
    }
    let expired = victims(&book.items, v, book.limit * MIB)?;
    room(path, v.bytes)?;
    for id in expired {
        tx.execute("DELETE FROM versions WHERE id=?1", [id])?;
    }
    tx.execute(
        "INSERT INTO versions(doc,version,title,opened,stamp,bytes,digest,w,h,dpi,page,layer)
        VALUES(?,?,?,?,?,?,?,?,?,?,?,?)",
        params![
            v.doc,
            v.version,
            v.title,
            v.opened,
            v.stamp,
            v.bytes as i64,
            v.digest,
            v.width as i64,
            v.height as i64,
            v.dpi,
            v.page as i64,
            v.layer as i64
        ],
    )?;
    let owner = tx.last_insert_rowid();
    let mut buffer = vec![0; CHUNK];
    let mut hash = !0u32;
    {
        let mut insert = tx.prepare("INSERT INTO chunks VALUES(?,?,?)")?;
        for (seq, offset) in (0..v.bytes as usize).step_by(CHUNK).enumerate() {
            let n = CHUNK.min(v.bytes as usize - offset);
            job.file.read_exact(&mut buffer[..n])?;
            let body = n.min((v.bytes as usize - 4).saturating_sub(offset));
            for &byte in &buffer[..body] {
                hash = (hash >> 8) ^ TABLE[((hash as u8) ^ byte) as usize];
            }
            insert.execute(params![owner, seq as i64, &buffer[..n]])?;
        }
    }
    if !hash != v.digest {
        return Err(Issue::Unavailable);
    }
    tx.commit()?;
    Ok(())
}

// Keep only a single bounded SQLite chunk in memory. The native decoder
// consumes the same bytes we stage into the new detached session.
struct Blocks<'a, W> {
    rows: rusqlite::Rows<'a>,
    sink: W,
    len: usize,
    digest: [u8; 4],
    fetched: usize,
    at: usize,
    chunk: Vec<u8>,
}

impl<W: io::Write> Read for Blocks<'_, W> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        if self.at == self.chunk.len() {
            if self.fetched == self.len {
                return Ok(0);
            }
            let invalid = || io::Error::from(io::ErrorKind::InvalidData);
            let row = self
                .rows
                .next()
                .map_err(|_| invalid())?
                .ok_or_else(invalid)?;
            let data = row
                .get_ref(1)
                .map_err(|_| invalid())?
                .as_blob()
                .map_err(|_| invalid())?;
            if row.get::<_, i64>(0).map_err(|_| invalid())? != (self.fetched / CHUNK) as i64
                || data.len() != CHUNK.min(self.len - self.fetched)
            {
                return Err(invalid());
            }
            let next = self.fetched + data.len();
            // The CRC footer can straddle two chunk boundaries.
            let first = (self.len - 4).max(self.fetched);
            if first < next
                && data[first - self.fetched..]
                    != self.digest[first - (self.len - 4)..next - (self.len - 4)]
            {
                return Err(invalid());
            }
            self.sink.write_all(data)?;
            self.chunk.clear();
            self.chunk.extend_from_slice(data);
            self.fetched = next;
            self.at = 0;
        }
        let count = out.len().min(self.chunk.len() - self.at);
        out[..count].copy_from_slice(&self.chunk[self.at..self.at + count]);
        self.at += count;
        Ok(count)
    }
}

pub(super) fn stream(
    c: &Connection,
    id: i64,
    sink: impl io::Write,
) -> Result<(Engine, Entry), Issue> {
    let v = catalog(c)?
        .items
        .into_iter()
        .find(|v| v.id == id)
        .ok_or(Issue::Unreadable)?;
    let result = (|| {
        let mut stmt = c.prepare("SELECT seq,data FROM chunks WHERE owner=? ORDER BY seq")?;
        let mut reader = Blocks {
            rows: stmt.query([id])?,
            sink,
            len: v.bytes as usize,
            digest: v.digest.to_le_bytes(),
            fetched: 0,
            at: 0,
            chunk: Vec::with_capacity(CHUNK),
        };
        let mut engine =
            Engine::read_native(io::BufReader::with_capacity(CHUNK, &mut reader), v.bytes)
                .map_err(|error| match error.kind() {
                    io::ErrorKind::StorageFull => Issue::Full,
                    io::ErrorKind::PermissionDenied | io::ErrorKind::WriteZero => {
                        Issue::Unavailable
                    }
                    _ => Issue::Unreadable,
                })?;
        if reader.fetched != reader.len || reader.rows.next()?.is_some() {
            return Err(Issue::Unreadable);
        }
        // Page and layer selection can differ without changing the revision.
        if (engine.doc().page_index() != v.page && !engine.switch_page(v.page))
            || !engine.select(v.layer)
        {
            return Err(Issue::Unreadable);
        }
        let d = engine.doc();
        if format!("{:032x}", d.id()) != v.doc
            || d.version().to_string() != v.version
            || d.width() != v.width
            || d.height() != v.height
        {
            return Err(Issue::Unreadable);
        }
        Ok(engine)
    })();
    if matches!(result, Err(Issue::Unreadable)) {
        // Leave unreadable or temporarily over-budget versions for explicit
        // recovery. Never rotate them out merely because decoding failed.
        let _ = c.execute("INSERT OR IGNORE INTO retained(owner) VALUES(?)", [id]);
    } else if result.is_ok() && v.retained {
        let _ = c.execute("DELETE FROM retained WHERE owner=?", [id]);
    }
    Ok((result?, v))
}
