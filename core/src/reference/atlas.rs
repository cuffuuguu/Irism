//! A local, sharded atlas of measured views. Each observation is indexed by
//! pose, arm arrangement and morphology. All descriptors are in camera space.
//! The editor reads only the directory at activation and keeps a bounded LRU.
use super::*;
use std::{
    collections::{HashSet, VecDeque},
    fs::File,
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{
        Mutex, RwLock,
        atomic::{AtomicU64, Ordering},
    },
};
mod compile;
mod lighting;
pub(in crate::reference) use lighting::cost as light_penalty;
pub use lighting::{LightStats, build_light, verify_light};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LightPoint {
    x: u8,
    y: u8,
    region: u8,
    weight: u8,
    depth: u16,
    nx: i8,
    ny: i8,
    horizon: [u8; 8],
}
mod projection;
mod rigs;
mod use_views;
pub use compile::{build, verify};
pub(in crate::reference) use use_views::Evidence;
const W: usize = 112;
const H: usize = 80;
const YAW_STEPS: usize = 24;
const PITCH: [f32; 9] = [-16., -7., 0., 11., 23., 37., 54., 73., 86.];
const FOV: [f32; 4] = [23., 35., 49., 65.];
const SLOTS: usize = YAW_STEPS * PITCH.len() * FOV.len();
const GROUPS: usize = Gesture3::ALL.len() * rigs::VARIANTS;
const MAGIC: &[u8; 8] = b"IRVIEW02";
const INDEX_BYTES: usize = GROUPS * 20;
const FOOTER_BYTES: usize = 20;
const HEADER_BYTES: usize = 20;
const POSE_BYTES: usize = 20 * 8;
const MAX_BLOCK: usize = SLOTS * (HEADER_BYTES + POSE_BYTES + H * 8);
const SIZELIMIT: usize = 10;
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
struct Landmark {
    x: u16,
    y: u16,
    depth: u16,
    visibility: u8,
    radius: u8,
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
struct Band {
    y: u8,
    left: u8,
    right: u8,
    count: u8,
    near: u16,
    far: u16,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Observation {
    points: [Landmark; 20],
    rows: Vec<Band>,
}
struct Case {
    ordinal: usize,
    camera: Camera,
    obs: Observation,
}
struct Block {
    light: std::sync::OnceLock<Option<lighting::Subset>>,
    cases: Vec<Case>,
    lookup: Box<[u16]>,
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Stats {
    pub groups: usize,
    pub cases: u64,
    /// Measured joint and occupied span bytes only. Camera extrinsics,
    /// per-case headers, file footers and indexes never contribute.
    pub measured: u64,
    pub stored: u64,
}
impl Stats {
    fn add(&mut self, b: Self) {
        self.groups += b.groups;
        self.cases += b.cases;
        self.measured += b.measured;
        self.stored += b.stored;
    }
}
#[derive(Clone, Copy)]
struct Entry {
    offset: u64,
    size: u32,
    cases: u32,
    crc: u32,
}
struct Page {
    file: PathBuf,
    index: Vec<Entry>,
    stats: Stats,
}
pub struct Catalog {
    lighting: Option<lighting::Lighting>,
    lit: AtomicU64,
    pages: Vec<Page>,
    stats: Stats,
    cache: Mutex<VecDeque<(usize, Arc<Block>)>>,
    reads: AtomicU64,
    hits: AtomicU64,
    faults: AtomicU64,
}
static ACTIVE: RwLock<Option<Arc<Catalog>>> = RwLock::new(None);
fn bad() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "inconsistent Irism view atlas")
}
fn word(b: &[u8]) -> u16 {
    u16::from_le_bytes([b[0], b[1]])
}
fn int(b: &[u8]) -> u32 {
    u32::from_le_bytes(b[..4].try_into().unwrap())
}
fn real(b: &[u8]) -> f32 {
    f32::from_bits(int(b))
}
fn page_name(n: usize) -> String {
    format!("pose-{n:02}.irsa")
}
fn slot(y: usize, p: usize, f: usize) -> usize {
    (y * PITCH.len() + p) * FOV.len() + f
}
fn fingerprint(payload: &[u8]) -> u64 {
    use std::hash::{DefaultHasher, Hasher};
    let mut h = DefaultHasher::new();
    h.write(payload);
    h.finish()
}

impl Page {
    fn open(folder: &Path, pose: usize) -> io::Result<Self> {
        let file = folder.join(page_name(pose));
        let mut r = File::open(&file)?;
        let bytes = r.metadata()?.len();
        if bytes < (INDEX_BYTES + FOOTER_BYTES) as u64
            || bytes > ((MAX_BLOCK + 20) * GROUPS + FOOTER_BYTES) as u64
        {
            return Err(bad());
        }
        let end = bytes - (INDEX_BYTES + FOOTER_BYTES) as u64;
        r.seek(SeekFrom::Start(end))?;
        let mut block = vec![0; INDEX_BYTES + FOOTER_BYTES];
        r.read_exact(&mut block)?;
        let (raw, tail) = block.split_at(INDEX_BYTES);
        if &tail[..8] != MAGIC
            || int(&tail[8..]) as usize != pose
            || int(&tail[12..]) as usize != GROUPS
            || int(&tail[16..]) != crc32fast::hash(raw)
        {
            return Err(bad());
        }
        let mut pos = 0;
        let mut stats = Stats {
            stored: bytes,
            ..Default::default()
        };
        let mut index = Vec::with_capacity(GROUPS);
        for row in raw.as_chunks::<20>().0 {
            let e = Entry {
                offset: u64::from_le_bytes(row[..8].try_into().unwrap()),
                size: int(&row[8..]),
                cases: int(&row[12..]),
                crc: int(&row[16..]),
            };
            if e.offset != pos
                || !(1..=SLOTS).contains(&(e.cases as usize))
                || e.size as usize > MAX_BLOCK
                || (e.size as usize) < (HEADER_BYTES + POSE_BYTES + 8) * e.cases as usize
            {
                return Err(bad());
            }
            stats.measured += e.size as u64 - HEADER_BYTES as u64 * e.cases as u64;
            stats.cases += u64::from(e.cases);
            stats.groups += 1;
            pos += u64::from(e.size);
            index.push(e);
        }
        if pos != end {
            return Err(bad());
        }
        Ok(Self { file, index, stats })
    }
    fn block(
        &self,
        group: usize,
        r: &mut File,
        mut seen: Option<&mut HashSet<u64>>,
    ) -> io::Result<Block> {
        let entry = self.index.get(group).ok_or_else(bad)?;
        r.seek(SeekFrom::Start(entry.offset))?;
        let mut buf = vec![0; entry.size as usize];
        r.read_exact(&mut buf)?;
        if crc32fast::hash(&buf) != entry.crc {
            return Err(bad());
        }
        let mut rest = buf.as_slice();
        let mut lookup = vec![u16::MAX; SLOTS].into_boxed_slice();
        let mut cases = Vec::with_capacity(entry.cases as usize);
        for m in 0..entry.cases as usize {
            if rest.len() < HEADER_BYTES + POSE_BYTES {
                return Err(bad());
            }
            let [y, p, f, n] = std::array::from_fn(|i| rest[i] as usize);
            if y >= YAW_STEPS || p >= PITCH.len() || f >= FOV.len() || !(1..=H).contains(&n) {
                return Err(bad());
            }
            let at = slot(y, p, f);
            if lookup[at] != u16::MAX {
                return Err(bad());
            }
            lookup[at] = m as u16;
            let camera = Camera {
                yaw: y as f32 * 360. / YAW_STEPS as f32,
                pitch: PITCH[p],
                fov: FOV[f],
                roll: 0.,
                distance: real(&rest[4..]),
                focus: vec3(real(&rest[8..]), real(&rest[12..]), real(&rest[16..])),
            };
            if !camera.valid() {
                return Err(bad());
            }
            let end = HEADER_BYTES + POSE_BYTES + n * 8;
            let payload = rest.get(HEADER_BYTES..end).ok_or_else(bad)?;
            if let Some(set) = seen.as_mut()
                && !set.insert(fingerprint(payload))
            {
                return Err(bad());
            }
            let points = std::array::from_fn(|i| {
                let a = &payload[i * 8..];
                Landmark {
                    x: word(a),
                    y: word(&a[2..]),
                    depth: word(&a[4..]),
                    visibility: a[6],
                    radius: a[7],
                }
            });
            if points.iter().any(|p| p.depth == 0) {
                return Err(bad());
            }
            let mut rows = Vec::with_capacity(n);
            for a in payload[POSE_BYTES..].as_chunks::<8>().0 {
                let b = Band {
                    y: a[0],
                    left: a[1],
                    right: a[2],
                    count: a[3],
                    near: word(&a[4..]),
                    far: word(&a[6..]),
                };
                if b.y as usize >= H
                    || b.right as usize >= W
                    || b.left > b.right
                    || b.count == 0
                    || b.count > 1 + b.right - b.left
                    || b.near == 0
                    || b.near > b.far
                    || rows.last().is_some_and(|r: &Band| r.y >= b.y)
                {
                    return Err(bad());
                }
                rows.push(b);
            }
            cases.push(Case {
                ordinal: m,
                camera,
                obs: Observation { points, rows },
            });
            rest = &rest[end..];
        }
        if !rest.is_empty() {
            return Err(bad());
        }
        Ok(Block {
            cases,
            lookup,
            light: Default::default(),
        })
    }
}
impl Catalog {
    pub fn open(folder: &Path) -> io::Result<Self> {
        let mut stats = Stats::default();
        let mut pages = vec![];
        for p in 0..Pose::ALL.len() {
            let page = Page::open(folder, p)?;
            stats.add(page.stats);
            pages.push(page);
        }
        let lighting = lighting::Lighting::open(folder, &pages).ok();
        Ok(Self {
            lighting,
            lit: AtomicU64::new(0),
            pages,
            stats,
            cache: Mutex::new(VecDeque::new()),
            reads: AtomicU64::new(0),
            hits: AtomicU64::new(0),
            faults: AtomicU64::new(0),
        })
    }
    fn get(&self, f: &Figure) -> io::Result<Arc<Block>> {
        let page = f.pose as usize;
        let group = f.gesture as usize * rigs::VARIANTS + rigs::nearest(f);
        let key = page * GROUPS + group;
        {
            let mut cache = self.cache.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(i) = cache.iter().position(|(id, _)| *id == key) {
                let hit = cache.remove(i).unwrap();
                let data = hit.1.clone();
                cache.push_back(hit);
                self.hits.fetch_add(1, Ordering::Relaxed);
                return Ok(data);
            }
        }
        let pg = self.pages.get(page).ok_or_else(bad)?;
        let block = Arc::new(pg.block(group, &mut File::open(&pg.file)?, None)?);
        let mut cache = self.cache.lock().unwrap_or_else(|p| p.into_inner());
        if cache.len() >= SIZELIMIT {
            cache.pop_front();
        }
        cache.push_back((key, block.clone()));
        self.reads.fetch_add(1, Ordering::Relaxed);
        Ok(block)
    }
    pub fn stats(&self) -> Stats {
        self.stats
    }
    /// Select only the geometry evidence for a paired evaluation.
    #[must_use]
    pub fn geometry_only(mut self)->Self{
        self.lighting=None;
        self
    }
    pub fn usage(&self) -> (u64, u64, u64) {
        (
            self.reads.load(Ordering::Relaxed),
            self.hits.load(Ordering::Relaxed),
            self.faults.load(Ordering::Relaxed),
        )
    }
}
pub fn activate(catalog: Option<Catalog>) {
    *ACTIVE.write().unwrap_or_else(|p| p.into_inner()) = catalog.map(Arc::new);
}
pub fn current() -> Option<Arc<Catalog>> {
    ACTIVE.read().unwrap_or_else(|p| p.into_inner()).clone()
}
