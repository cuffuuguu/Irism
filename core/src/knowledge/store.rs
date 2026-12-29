//! Private, rebuildable SQLite index. The only import format is UTF-8 TSV.
//! A failed or cancelled build never opens the published file for writing.
use super::{Hit, MAX_QUERY, Rule, apply_hits, builtin_hits, consider, parse, resolve};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use std::{
    fs::{self, File},
    io::{self, BufRead, BufReader, Read},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, RwLock},
};

const NAME: &str = "irism-rules-v1.sqlite3";
const APP_ID: i64 = 0x49525331;
const MAX_LINE: usize = 1024;
const MAX_PHRASE: usize = 192;
const PREV: &str =
    "SELECT phrase FROM rules WHERE d=?1 AND phrase<=?2 ORDER BY phrase DESC LIMIT 1";
const VARIANTS: &str = "SELECT replacement,need,avoid,priority FROM rules WHERE d=?1 AND phrase=?2 ORDER BY slot LIMIT 64";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Stats {
    pub rules: u64,
    /// Size of the source TSV, including comments and line terminators.
    pub bytes: u64,
}
#[derive(Debug)]
pub enum ImportError {
    Cancelled,
    InvalidLine(u64),
    Io(io::Error),
}
impl From<io::Error> for ImportError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}
fn db_error(e: rusqlite::Error) -> io::Error {
    io::Error::other(e)
}
impl From<rusqlite::Error> for ImportError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Io(db_error(e))
    }
}
impl std::fmt::Display for ImportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => write!(f, "Import cancelled"),
            Self::InvalidLine(n) => write!(f, "Invalid TSV rule at line {n}"),
            Self::Io(e) => e.fmt(f),
        }
    }
}
impl std::error::Error for ImportError {}

#[derive(Clone, Debug)]
pub struct Store(Arc<Inner>);
#[derive(Debug)]
struct Inner {
    dir: PathBuf,
    writer: Mutex<()>,
    // Readers can use the old index throughout the build. Close all local
    // SQLite handles just for the final rename (also required on Windows).
    publish: RwLock<()>,
}
struct Staging(PathBuf);
impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

impl Store {
    /// Use a private application directory, never a path supplied by a rule pack.
    pub fn new(dir: impl AsRef<Path>) -> Self {
        Self(Arc::new(Inner {
            dir: dir.as_ref().to_owned(),
            writer: Mutex::new(()),
            publish: RwLock::new(()),
        }))
    }
    fn read<T>(&self, f: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> io::Result<Option<T>> {
        let _guard = self.0.publish.read().unwrap_or_else(|e| e.into_inner());
        let path = self.0.dir.join(NAME);
        if !path.try_exists()? {
            return Ok(None);
        }
        if !fs::symlink_metadata(&path)?.is_file() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let db = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(db_error)?;
        db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA query_only=ON; PRAGMA mmap_size=0; PRAGMA cache_size=-2048;").map_err(db_error)?;
        let id: i64 = db
            .query_row("PRAGMA application_id", [], |r| r.get(0))
            .map_err(db_error)?;
        if id != APP_ID {
            return Err(io::ErrorKind::InvalidData.into());
        }
        f(&db).map(Some).map_err(db_error)
    }
    pub fn stats(&self) -> io::Result<Option<Stats>> {
        self.read(|db| {
            db.query_row("SELECT n,bytes FROM summary WHERE id=1", [], |r| {
                Ok(Stats {
                    rules: r.get::<_, i64>(0)? as u64,
                    bytes: r.get::<_, i64>(1)? as u64,
                })
            })
        })
    }
    fn writer(&self) -> io::Result<std::sync::MutexGuard<'_, ()>> {
        self.0
            .writer
            .try_lock()
            .map_err(|_| io::ErrorKind::WouldBlock.into())
    }
    /// Removing an absent pack is harmless. No source TSV or other application data is removed.
    pub fn remove(&self) -> io::Result<()> {
        let _writer = self.writer()?;
        let _guard = self.0.publish.write().unwrap_or_else(|e| e.into_inner());
        match fs::remove_file(self.0.dir.join(NAME)) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }
    /// Replaces the entire custom pack. Return false from progress to cancel.
    /// Callbacks run on the caller's thread, at start, during import and before publication.
    pub fn import(
        &self,
        tsv: &Path,
        mut progress: impl FnMut(Stats) -> bool,
    ) -> Result<Stats, ImportError> {
        use ImportError::*;
        let _writer = self.writer()?;
        let mut stats = Stats::default();
        if !progress(stats) {
            return Err(Cancelled);
        }
        if !tsv
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("tsv"))
        {
            return Err(InvalidLine(1));
        }
        let source = File::open(tsv)?;
        let meta = source.metadata()?;
        if !meta.is_file() {
            return Err(InvalidLine(1));
        }
        fs::create_dir_all(&self.0.dir)?;
        let path = self
            .0
            .dir
            .join(format!("rules-{:x}.building", crate::fresh_id()));
        File::create_new(&path)?;
        let tmp = Staging(path);
        let mut db = Connection::open_with_flags(
            &tmp.0,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        // The temporary file is disposable. Avoid a second copy in a journal.
        db.execute_batch(
            "PRAGMA trusted_schema=OFF; PRAGMA journal_mode=OFF; PRAGMA synchronous=OFF;
   PRAGMA mmap_size=0; PRAGMA cache_size=-8192; PRAGMA temp_store=FILE;",
        )?;
        let tx = db.transaction()?;
        tx.pragma_update(None, "application_id", APP_ID)?;
        tx.execute_batch("CREATE TABLE summary(id INTEGER PRIMARY KEY,n INTEGER,bytes INTEGER);
   CREATE TABLE rules(d INTEGER,phrase TEXT,slot INTEGER,replacement TEXT,need TEXT,avoid TEXT,priority INTEGER,
    PRIMARY KEY(d,phrase,slot)) WITHOUT ROWID;")?;
        {
            // Fast path for a new key. For a repeated key, the max() seek uses
            // the same primary key and also bounds work per phrase at lookup.
            let mut first =
                tx.prepare("INSERT OR IGNORE INTO rules VALUES(?1,?2,0,?3,?4,?5,?6)")?;
            let mut extra = tx.prepare(
                "INSERT INTO rules SELECT ?1,?2,max(slot)+1,?3,?4,?5,?6 FROM rules
      WHERE d=?1 AND phrase=?2 HAVING max(slot)<63",
            )?;
            let mut input = BufReader::with_capacity(128 * 1024, source);
            let mut buf = Vec::with_capacity(MAX_LINE + 3);
            let mut line = 0u64;
            loop {
                buf.clear();
                let n = input
                    .by_ref()
                    .take((MAX_LINE + 3) as u64)
                    .read_until(b'\n', &mut buf)?;
                if n == 0 {
                    break;
                }
                line += 1;
                stats.bytes += n as u64;
                if line.is_multiple_of(1024) && !progress(stats) {
                    return Err(Cancelled);
                }
                if buf.last() == Some(&b'\n') {
                    buf.pop();
                    if buf.last() == Some(&b'\r') {
                        buf.pop();
                    }
                }
                if buf.len() > MAX_LINE || stats.bytes > meta.len() {
                    return Err(InvalidLine(line));
                }
                let s = std::str::from_utf8(&buf).map_err(|_| InvalidLine(line))?;
                let s = if line == 1 {
                    s.strip_prefix('\u{feff}').unwrap_or(s)
                } else {
                    s
                };
                if s.trim().is_empty() || s.trim_start().starts_with('#') {
                    continue;
                }
                let r = parse(s).ok_or(InvalidLine(line))?;
                let phrase = r.phrase.to_ascii_lowercase();
                let need = r.require.to_ascii_lowercase();
                let avoid = r.exclude.to_ascii_lowercase();
                let args = params![r.domain == "brush", phrase, r.out, need, avoid, r.priority];
                if first.execute(args)? == 0 && extra.execute(args)? == 0 {
                    return Err(InvalidLine(line));
                }
                stats.rules += 1;
            }
            if stats.rules == 0 {
                return Err(InvalidLine(1));
            }
            if stats.bytes != meta.len() {
                return Err(Io(io::ErrorKind::UnexpectedEof.into()));
            }
        }
        tx.execute(
            "INSERT INTO summary VALUES(1,?1,?2)",
            params![stats.rules as i64, stats.bytes as i64],
        )?;
        tx.commit()?;
        db.close().map_err(|(_, e)| e)?;
        File::options().write(true).open(&tmp.0)?.sync_all()?;
        if !progress(stats) {
            return Err(Cancelled);
        }
        let _guard = self.0.publish.write().unwrap_or_else(|e| e.into_inner());
        fs::rename(&tmp.0, self.0.dir.join(NAME))?;
        Ok(stats)
    }

    pub fn lookup(&self, domain: &str, text: &str) -> io::Result<Vec<Hit>> {
        if !matches!(domain, "scene" | "brush") || text.len() > MAX_QUERY || text.contains('\0') {
            return Ok(vec![]);
        }
        let text = text.to_ascii_lowercase();
        let mut hits = self
            .read(|db| custom_hits(db, domain, &text))?
            .unwrap_or_default();
        // Stable sort gives the custom pack precedence only on exact ties.
        hits.extend(builtin_hits(domain, &text));
        Ok(resolve(hits))
    }
    pub fn expand(&self, domain: &str, text: &str) -> io::Result<String> {
        Ok(apply_hits(text, self.lookup(domain, text)?))
    }
}

fn custom_hits(db: &Connection, domain: &str, text: &str) -> rusqlite::Result<Vec<Hit>> {
    let mut prev = db.prepare(PREV)?;
    let mut variants = db.prepare(VARIANTS)?;
    let d = domain == "brush";
    let mut hits = Vec::new();
    let mut candidates = Vec::new();
    // A phrase's context is constant for the entire query. Include the
    // following byte for the right word boundary. Left boundaries are
    // already checked below. Keep only indices into this query's hits.
    let mut seen = std::collections::HashMap::<&[u8], Option<usize>>::new();
    for (start, c) in text.char_indices() {
        if c.is_ascii_alphanumeric()
            && start > 0
            && text.as_bytes()[start - 1].is_ascii_alphanumeric()
        {
            continue;
        }
        let tail = &text[start..];
        let window = &tail.as_bytes()[..tail.len().min(MAX_PHRASE + 1)];
        if let Some(previous) = seen.get(window) {
            if let Some(index) = previous {
                let old: &Hit = &hits[*index];
                hits.push(Hit {
                    start,
                    end: start + old.phrase.len(),
                    ..old.clone()
                });
            }
            continue;
        }
        let before = hits.len();
        let mut key = &tail[..tail.floor_char_boundary(MAX_PHRASE)];
        while !key.is_empty() {
            let Some(phrase) = prev
                .query_row(params![d, key], |r| r.get::<_, String>(0))
                .optional()?
            else {
                break;
            };
            if phrase.is_empty() {
                break;
            }
            // Any matching prefix is <= key. If its predecessor diverges at
            // byte k, no matching prefix can extend past that divergence.
            if !key.starts_with(&phrase) {
                let shared = key
                    .bytes()
                    .zip(phrase.bytes())
                    .take_while(|(a, b)| a == b)
                    .count();
                key = &key[..key.floor_char_boundary(shared)];
                continue;
            }
            let mut rows = variants.query(params![d, phrase])?;
            while let Some(row) = rows.next()? {
                let rule = Rule {
                    domain,
                    phrase: &phrase,
                    out: row.get_ref(0)?.as_str()?,
                    require: row.get_ref(1)?.as_str()?,
                    exclude: row.get_ref(2)?.as_str()?,
                    priority: row.get(3)?,
                };
                consider(text, start, rule, &mut candidates);
            }
            if !candidates.is_empty() {
                hits.push(
                    candidates
                        .drain(..)
                        .min_by_key(|h| std::cmp::Reverse(h.priority))
                        .unwrap(),
                );
                break;
            }
            key = &key[..phrase.floor_char_boundary(phrase.len() - 1)];
        }
        seen.insert(window, (hits.len() > before).then_some(before));
    }
    // Exercise the real statements in debug/tests. A schema or query change
    // that causes a full table walk should fail immediately.
    for stmt in [&prev, &variants] {
        debug_assert_eq!(stmt.get_status(rusqlite::StatementStatus::FullscanStep), 0);
        debug_assert_eq!(stmt.get_status(rusqlite::StatementStatus::Sort), 0);
    }
    Ok(hits)
}
