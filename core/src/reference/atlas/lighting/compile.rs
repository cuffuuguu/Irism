//! The light atlas is bound to the exact projection directory. The meter
//! can read a single view without decompressing the rest of the page.
use super::*;
use std::{fs, io::BufWriter, time::Instant};
pub(super) fn regenerate(
    pose: Pose,
    group: usize,
    camera: Camera,
    s: &Segment,
) -> io::Result<Vec<LightPoint>> {
    let f = rigs::build(
        pose,
        Gesture3::ALL[group / rigs::VARIANTS],
        group % rigs::VARIANTS,
    );
    let sample = projection::sample_light(&f, camera).ok_or_else(bad)?;
    if sample.len() != s.size as usize || crc32fast::hash(&encode(&sample)) != s.crc {
        return Err(bad());
    }
    Ok(sample)
}
fn encode(points: &[LightPoint]) -> Vec<u8> {
    let mut data = Vec::with_capacity(points.len() * 16);
    for p in points {
        data.extend_from_slice(&[p.x, p.y, p.region, p.weight]);
        data.extend_from_slice(&p.depth.to_le_bytes());
        data.extend_from_slice(&[p.nx as u8, p.ny as u8]);
        data.extend_from_slice(&p.horizon);
    }
    data
}
fn build_page(folder: &Path, pg: &Page, pose: Pose, seen: &mut HashSet<u64>) -> io::Result<()> {
    let id = pose as usize;
    let dest = folder.join(name(id));
    let temp = folder.join(format!("light-{id:02}.{}.part", std::process::id()));
    let mut src = File::open(&pg.file)?;
    let mut w = BufWriter::with_capacity(1024 * 1024, File::create_new(&temp)?);
    let mut index = Vec::with_capacity(TABLE);
    let mut offset = 0u64;
    for group in 0..GROUPS {
        let block = pg.block(group, &mut src, None)?;
        let f = rigs::build(
            pose,
            Gesture3::ALL[group / rigs::VARIANTS],
            group % rigs::VARIANTS,
        );
        let mut header = Vec::with_capacity(block.cases.len() * 8);
        let mut data = Vec::with_capacity(3 * 1024 * 1024);
        let mut total = 0u32;
        for c in &block.cases {
            let sample = projection::sample_light(&f, c.camera).ok_or_else(bad)?;
            let raw = encode(&sample);
            let crc = crc32fast::hash(&raw);
            // Identical observations arise when a changed limb is completely
            // behind the torso. A zero length encodes a recompute instruction;
            // this row contributes neither samples nor bytes to the payload.
            if !seen.insert(fingerprint(&raw)) {
                header.extend_from_slice(&0u16.to_le_bytes());
                header.extend_from_slice(&(sample.len() as u16).to_le_bytes());
                header.extend_from_slice(&crc.to_le_bytes());
                continue;
            }
            let compressed = miniz_oxide::deflate::compress_to_vec_zlib(&raw, 1);
            let packed = u16::try_from(compressed.len()).map_err(|_| bad())?;
            header.extend_from_slice(&packed.to_le_bytes());
            header.extend_from_slice(&(sample.len() as u16).to_le_bytes());
            header.extend_from_slice(&crc.to_le_bytes());
            total += sample.len() as u32;
            data.extend_from_slice(&compressed);
        }
        index.extend_from_slice(&offset.to_le_bytes());
        index.extend_from_slice(&(data.len() as u32).to_le_bytes());
        index.extend_from_slice(&total.to_le_bytes());
        index.extend_from_slice(&(block.cases.len() as u32).to_le_bytes());
        index.extend_from_slice(&crc32fast::hash(&header).to_le_bytes());
        w.write_all(&header)?;
        w.write_all(&data)?;
        offset += (header.len() + data.len()) as u64;
    }
    w.write_all(&index)?;
    w.write_all(SIGNATURE)?;
    w.write_all(&(id as u32).to_le_bytes())?;
    w.write_all(&(GROUPS as u32).to_le_bytes())?;
    w.write_all(&crc32fast::hash(&index).to_le_bytes())?;
    w.write_all(&layout_id(pg).to_le_bytes())?;
    w.flush()?;
    w.get_ref().sync_all()?;
    drop(w);
    fs::rename(temp, dest)
}

fn check_page(
    folder: &Path,
    profile: &Page,
    pose: Pose,
    seen: &mut HashSet<u64>,
) -> io::Result<LightStats> {
    let map = LightPage::open(folder, pose as usize, profile)?;
    let mut file = File::open(&map.path)?;
    let mut repeats = 0u64;
    let mut source = File::open(&profile.file)?;
    for (group, info) in map.groups.iter().enumerate() {
        let grid = profile.block(group, &mut source, None)?;
        let table = map.segments(&mut file, group)?;
        let mut data = vec![0; info.packed as usize];
        file.read_exact(&mut data)?;
        let check = (group * 13 + pose as usize) % table.len();
        let mut pos = 0;
        for (i, segment) in table.iter().enumerate() {
            if segment.len == 0 {
                let rebuilt = regenerate(pose, group, grid.cases[i].camera, segment)?;
                if !seen.contains(&fingerprint(&encode(&rebuilt))) {
                    return Err(bad());
                }
                repeats += 1;
                continue;
            }
            let end = pos + segment.len as usize;
            let bytes = decode(&data[pos..end], segment)?;
            pos = end;
            if !seen.insert(fingerprint(&bytes)) {
                return Err(bad());
            }
            let samples = unpack(&bytes)?;
            let base = &grid.cases[i];
            let area: usize = base.obs.rows.iter().map(|b| b.count as usize).sum();
            if samples.iter().map(|p| p.weight as usize).sum::<usize>() != area {
                return Err(bad());
            }
            if i == check {
                let f = rigs::build(
                    pose,
                    Gesture3::ALL[group / rigs::VARIANTS],
                    group % rigs::VARIANTS,
                );
                if projection::sample_light(&f, base.camera).as_ref() != Some(&samples) {
                    return Err(io::Error::other(format!(
                        "live lighting mismatch: {pose:?}, {group}, {i}"
                    )));
                }
            }
        }
    }
    if repeats != 0 {
        println!("Excluded {repeats} repeated light measurements from {pose:?}");
    }
    Ok(map.stats)
}

pub fn build_light(folder: &Path) -> io::Result<LightStats> {
    let mut stats = LightStats::default();
    let mut seen = HashSet::with_capacity(Pose::ALL.len() * GROUPS * SLOTS);
    let timer = Instant::now();
    for (p, &pose) in Pose::ALL.iter().enumerate() {
        let data = Page::open(folder, p)?;
        if folder.join(name(p)).exists() {
            stats.add(check_page(folder, &data, pose, &mut seen)?);
        } else {
            build_page(folder, &data, pose, &mut seen)?;
            stats.add(LightPage::open(folder, p, &data)?.stats);
        }
        println!(
            "lighting {}/{} {pose:?} total {} unique views, {} samples, {} bytes compressed, {:.1}s",
            p + 1,
            Pose::ALL.len(),
            seen.len(),
            stats.samples,
            stats.compressed,
            timer.elapsed().as_secs_f32()
        );
    }
    Ok(stats)
}
pub fn verify_light(folder: &Path) -> io::Result<LightStats> {
    let mut stats = LightStats::default();
    let mut seen = HashSet::with_capacity(Pose::ALL.len() * GROUPS * SLOTS);
    let clock = Instant::now();
    for (p, &pose) in Pose::ALL.iter().enumerate() {
        let geometry = Page::open(folder, p)?;
        stats.add(check_page(folder, &geometry, pose, &mut seen)?);
        println!(
            "lighting verified {pose:?} · {} unique views in {:.1}s",
            seen.len(),
            clock.elapsed().as_secs_f32()
        );
    }
    println!(
        "{} full frames, {} unique transfer maps, {} recompute references",
        stats.cases,
        seen.len(),
        stats.cases - seen.len() as u64
    );
    Ok(stats)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sparse_sample_roundtrip_and_bad_records_are_rejected() {
        let f = rigs::build(Pose::Stand, Gesture3::Cup, 1);
        let c = Camera {
            distance: 3.2,
            ..Camera::default()
        };
        let pts = projection::sample_light(&f, c).unwrap();
        let raw = encode(&pts);
        assert_eq!(unpack(&raw).unwrap(), pts);
        let packed = miniz_oxide::deflate::compress_to_vec_zlib(&raw, 1);
        let mut seg = Segment {
            offset: 0,
            len: packed.len() as u16,
            size: pts.len() as u16,
            crc: crc32fast::hash(&raw),
        };
        assert_eq!(decode(&packed, &seg).unwrap(), raw);
        seg.crc ^= 1;
        assert!(decode(&packed, &seg).is_err());
        assert!(unpack(&raw[1..]).is_err());
        for (k, v) in [(0, W as u8), (1, H as u8), (2, 22), (3, 0), (6, 128)] {
            let mut bad = raw.clone();
            bad[k] = v;
            assert!(unpack(&bad).is_err());
        }
    }
}
