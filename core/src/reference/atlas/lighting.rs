//! Indexed transfer samples for pose-aware light selection. All-zero
//! background cells are absent. One independently compressed payload per view.
use super::*;
mod compile;
mod meter;
pub use compile::{build_light, verify_light};
pub(in crate::reference) use meter::cost;
const SIGNATURE: &[u8; 8] = b"IRLITE02";
const TABLE: usize = GROUPS * 24;
const FOOT: usize = 24;
const LIMIT: usize = W * H / 4;
fn name(p: usize) -> String {
    format!("light-{p:02}.irsl")
}

#[derive(Clone, Copy, Debug, Default)]
pub struct LightStats {
    pub cases: u64,
    pub samples: u64,
    pub payload: u64,
    pub compressed: u64,
    pub stored: u64,
}
impl LightStats {
    fn add(&mut self, r: Self) {
        self.cases += r.cases;
        self.samples += r.samples;
        self.payload += r.payload;
        self.compressed += r.compressed;
        self.stored += r.stored;
    }
}

struct Slice {
    offset: u64,
    packed: u32,
    points: u32,
    count: u32,
    crc: u32,
}
struct LightPage {
    path: PathBuf,
    groups: Vec<Slice>,
    stats: LightStats,
}
struct Segment {
    offset: u64,
    len: u16,
    size: u16,
    crc: u32,
}
pub(super) struct Subset {
    file: Mutex<File>,
    values: Vec<Segment>,
}
impl LightPage {
    fn open(dir: &Path, id: usize, layout: &Page) -> io::Result<Self> {
        let path = dir.join(name(id));
        let mut file = File::open(&path)?;
        let total = file.metadata()?.len();
        let end = total.checked_sub((TABLE + FOOT) as u64).ok_or_else(bad)?;
        file.seek(SeekFrom::Start(end))?;
        let mut data = vec![0; TABLE + FOOT];
        file.read_exact(&mut data)?;
        let (index, t) = data.split_at(TABLE);
        if &t[..8] != SIGNATURE
            || int(&t[8..]) as usize != id
            || int(&t[12..]) as usize != GROUPS
            || int(&t[16..]) != crc32fast::hash(index)
            || int(&t[20..]) != layout_id(layout)
        {
            return Err(bad());
        }
        let mut offset = 0u64;
        let mut groups = Vec::new();
        let mut stats = LightStats {
            stored: total,
            ..Default::default()
        };
        for (e, record) in layout.index.iter().zip(index.as_chunks::<24>().0) {
            let s = Slice {
                offset: u64::from_le_bytes(record[..8].try_into().unwrap()),
                packed: int(&record[8..]),
                points: int(&record[12..]),
                count: int(&record[16..]),
                crc: int(&record[20..]),
            };
            if s.offset != offset
                || s.count != e.cases
                || s.points as usize > s.count as usize * LIMIT
                || s.packed > 65535 * s.count
            {
                return Err(bad());
            }
            stats.samples += u64::from(s.points);
            stats.payload += 16 * u64::from(s.points);
            stats.cases += u64::from(s.count);
            stats.compressed += u64::from(s.packed);
            offset += 8 * u64::from(s.count) + u64::from(s.packed);
            groups.push(s);
        }
        if offset != end {
            return Err(bad());
        }
        Ok(Self {
            path,
            groups,
            stats,
        })
    }
    fn segments(&self, file: &mut File, group: usize) -> io::Result<Vec<Segment>> {
        let e = self.groups.get(group).ok_or_else(bad)?;
        file.seek(SeekFrom::Start(e.offset))?;
        let mut buf = vec![0; e.count as usize * 8];
        file.read_exact(&mut buf)?;
        if crc32fast::hash(&buf) != e.crc {
            return Err(bad());
        }
        let mut out = Vec::with_capacity(e.count as usize);
        let mut pos = e.offset + buf.len() as u64;
        let mut sum = 0u32;
        for record in buf.as_chunks::<8>().0 {
            let s = Segment {
                offset: pos,
                len: word(record),
                size: word(&record[2..]),
                crc: int(&record[4..]),
            };
            if s.size == 0 || s.size as usize > LIMIT {
                return Err(bad());
            }
            pos += u64::from(s.len);
            if s.len > 0 {
                sum += u32::from(s.size);
            }
            out.push(s);
        }
        if pos != e.offset + u64::from(e.packed) + buf.len() as u64 || sum != e.points {
            return Err(bad());
        }
        Ok(out)
    }
    fn subset(&self, group: usize) -> io::Result<Subset> {
        let mut file = File::open(&self.path)?;
        let values = self.segments(&mut file, group)?;
        Ok(Subset {
            file: Mutex::new(file),
            values,
        })
    }
}
fn layout_id(pg: &Page) -> u32 {
    let mut h = crc32fast::Hasher::new();
    for e in &pg.index {
        h.update(&e.crc.to_le_bytes());
    }
    h.finalize()
}
fn decode(packed: &[u8], s: &Segment) -> io::Result<Vec<u8>> {
    let bytes = s.size as usize * 16;
    let out = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(packed, bytes)
        .map_err(|_| bad())?;
    if out.len() != bytes || crc32fast::hash(&out) != s.crc {
        return Err(bad());
    }
    Ok(out)
}
fn unpack(raw: &[u8]) -> io::Result<Vec<LightPoint>> {
    if raw.is_empty() || raw.len() > LIMIT * 16 || !raw.len().is_multiple_of(16) {
        return Err(bad());
    }
    let mut points = Vec::with_capacity(raw.len() / 16);
    let mut prior = None;
    for r in raw.as_chunks::<16>().0 {
        let p = LightPoint {
            x: r[0],
            y: r[1],
            region: r[2],
            weight: r[3],
            depth: word(&r[4..]),
            nx: r[6] as i8,
            ny: r[7] as i8,
            horizon: r[8..].try_into().unwrap(),
        };
        let cell = p.y as usize / 2 * (W / 2) + p.x as usize / 2;
        if p.x as usize >= W
            || p.y as usize >= H
            || p.region >= 20
            || !(1..=4).contains(&p.weight)
            || p.depth == 0
            || p.nx == i8::MIN
            || p.ny == i8::MIN
            || prior.is_some_and(|i| cell <= i)
        {
            return Err(bad());
        }
        prior = Some(cell);
        points.push(p);
    }
    Ok(points)
}

pub(super) struct Lighting {
    pages: Vec<LightPage>,
    stats: LightStats,
}
impl Lighting {
    pub(super) fn open(dir: &Path, pages: &[Page]) -> io::Result<Self> {
        let mut stats = LightStats::default();
        let mut items = Vec::new();
        for (id, p) in pages.iter().enumerate() {
            let pg = LightPage::open(dir, id, p)?;
            stats.add(pg.stats);
            items.push(pg);
        }
        Ok(Self {
            pages: items,
            stats,
        })
    }
}
impl Catalog {
    pub fn light_stats(&self) -> Option<LightStats> {
        self.lighting.as_ref().map(|l| l.stats)
    }
    pub fn light_reads(&self) -> u64 {
        self.lit.load(Ordering::Relaxed)
    }
    fn sample(&self, block: &Block, f: &Figure, c: &Case) -> io::Result<Vec<LightPoint>> {
        let light = self.lighting.as_ref().ok_or_else(bad)?;
        let idx = f.gesture as usize * rigs::VARIANTS + rigs::nearest(f);
        let subset = block
            .light
            .get_or_init(|| light.pages[f.pose as usize].subset(idx).ok())
            .as_ref()
            .ok_or_else(bad)?;
        let entry = subset.values.get(c.ordinal).ok_or_else(bad)?;
        if entry.len == 0 {
            return compile::regenerate(f.pose, idx, c.camera, entry);
        }
        let mut buf = vec![0; entry.len as usize];
        {
            let mut r = subset.file.lock().unwrap_or_else(|e| e.into_inner());
            r.seek(SeekFrom::Start(entry.offset))?;
            r.read_exact(&mut buf)?;
        }
        let samples = unpack(&decode(&buf, entry)?)?;
        self.lit.fetch_add(1, Ordering::Relaxed);
        Ok(samples)
    }
}
