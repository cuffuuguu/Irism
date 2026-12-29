//! Offline compiler. Reject views below the floor or outside the projection,
//! then deduplicate the actual observation (excluding its camera and key).
use super::*;
use std::{fs, io::BufWriter, time::Instant};

fn capture_rig(f: &Figure, c: &mut Camera) -> Option<Observation> {
    let (right, up, forward) = c.basis();
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    let bounds = Joint::ALL.map(|j| {
        let p = f.world(f[j]);
        let margin = f.scale
            * match j {
                Joint::Head => 0.137 * f.head_scale(),
                Joint::Chest | Joint::Pelvis => 0.137 * f.build.sqrt(),
                Joint::HandL | Joint::HandR => 0.09,
                Joint::HipL | Joint::HipR => 0.092,
                _ => 0.065,
            };
        let local = vec3(p.dot(right), p.dot(up), p.dot(forward));
        lo = lo.min(local - Vec3::splat(margin));
        hi = hi.max(local + Vec3::splat(margin));
        (local, margin)
    });
    let centre = (lo + hi) * 0.5;
    c.focus = right * centre.x + up * centre.y + forward * centre.z;
    let k = (0.5 * c.fov.to_radians()).tan();
    let mut distance = 0.26f32;
    for (v, r) in bounds {
        let d = v - centre;
        let size = ((d.x.abs() + r) * (H as f32 / W as f32)).max(d.y.abs() + r);
        distance = distance.max(1.06 * size / k - d.z + 0.63 * r);
    }
    c.distance = distance;
    if !c.valid() || c.eye().y < 0.025 {
        return None;
    }
    projection::observe(f, *c)
}
fn encode(obs: &Observation, data: &mut Vec<u8>) {
    for p in obs.points {
        data.extend_from_slice(&p.x.to_le_bytes());
        data.extend_from_slice(&p.y.to_le_bytes());
        data.extend_from_slice(&p.depth.to_le_bytes());
        data.extend_from_slice(&[p.visibility, p.radius]);
    }
    for r in &obs.rows {
        data.extend_from_slice(&[r.y, r.left, r.right, r.count]);
        data.extend_from_slice(&r.near.to_le_bytes());
        data.extend_from_slice(&r.far.to_le_bytes());
    }
}
fn collect(f: &Figure, seen: &mut HashSet<u64>, data: &mut Vec<u8>) -> u32 {
    let mut count = 0;
    data.clear();
    for y in 0..YAW_STEPS {
        for (p, &pitch) in PITCH.iter().enumerate() {
            for (a, &fov) in FOV.iter().enumerate() {
                let mut c = Camera {
                    yaw: y as f32 * 360. / YAW_STEPS as f32,
                    pitch,
                    fov,
                    roll: 0.,
                    ..Default::default()
                };
                let Some(obs) = capture_rig(f, &mut c) else {
                    continue;
                };
                let start = data.len();
                data.extend_from_slice(&[y as u8, p as u8, a as u8, obs.rows.len() as u8]);
                for v in [c.distance, c.focus.x, c.focus.y, c.focus.z] {
                    data.extend_from_slice(&v.to_le_bytes());
                }
                encode(&obs, data);
                if !seen.insert(fingerprint(&data[start + HEADER_BYTES..])) {
                    data.truncate(start);
                    continue;
                }
                count += 1;
            }
        }
    }
    count
}
fn validate(page: &Page, seen: &mut HashSet<u64>) -> io::Result<()> {
    let mut r = File::open(&page.file)?;
    for g in 0..GROUPS {
        page.block(g, &mut r, Some(seen))?;
    }
    Ok(())
}
/// A full rebuild can resume on exact per-posture boundaries. Existing
/// pages must pass every block check and the cross-page duplicate test.
pub fn build(path: &Path) -> io::Result<Stats> {
    fs::create_dir_all(path)?;
    let mut seen = HashSet::with_capacity(SLOTS * GROUPS * Pose::ALL.len());
    let mut data = Vec::with_capacity(MAX_BLOCK);
    let mut stats = Stats::default();
    let all = Instant::now();
    for (p, &pose) in Pose::ALL.iter().enumerate() {
        let name = path.join(page_name(p));
        if name.exists() {
            let page = Page::open(path, p)?;
            validate(&page, &mut seen)?;
            stats.add(page.stats);
            println!("Reused verified {pose:?}: {} cases", page.stats.cases);
            continue;
        }
        let tmp = path.join(format!("pose-{p:02}.{}.part", std::process::id()));
        let mut r = BufWriter::with_capacity(1024 * 1024, File::create_new(&tmp)?);
        let mut offset = 0u64;
        let mut index = Vec::with_capacity(INDEX_BYTES);
        for &gesture in &Gesture3::ALL {
            for variant in 0..rigs::VARIANTS {
                let f = rigs::build(pose, gesture, variant);
                let cases = collect(&f, &mut seen, &mut data);
                if cases == 0 {
                    return Err(io::Error::other(format!(
                        "no unique measurements for {pose:?} {gesture:?} {variant}"
                    )));
                }
                index.extend_from_slice(&offset.to_le_bytes());
                index.extend_from_slice(&(data.len() as u32).to_le_bytes());
                index.extend_from_slice(&cases.to_le_bytes());
                index.extend_from_slice(&crc32fast::hash(&data).to_le_bytes());
                r.write_all(&data)?;
                offset += data.len() as u64;
            }
        }
        r.write_all(&index)?;
        r.write_all(MAGIC)?;
        r.write_all(&(p as u32).to_le_bytes())?;
        r.write_all(&(GROUPS as u32).to_le_bytes())?;
        r.write_all(&crc32fast::hash(&index).to_le_bytes())?;
        r.flush()?;
        r.get_ref().sync_all()?;
        drop(r);
        fs::rename(tmp, name)?;
        let page = Page::open(path, p)?;
        stats.add(page.stats);
        println!(
            "{}/{} {pose:?}: {} cases, {} measures, total {} bytes, {:.2} s",
            p + 1,
            Pose::ALL.len(),
            page.stats.cases,
            page.stats.measured,
            stats.measured,
            all.elapsed().as_secs_f32()
        );
    }
    Ok(stats)
}
/// Check the directory, per-block checksums, every measurement, and
/// cross-shard uniqueness. Recompute one view from every rig with live IK.
pub fn verify(path: &Path) -> io::Result<Stats> {
    let mut stats = Stats::default();
    let mut seen = HashSet::with_capacity(SLOTS * GROUPS * Pose::ALL.len());
    for (p, &pose) in Pose::ALL.iter().enumerate() {
        let page = Page::open(path, p)?;
        let mut r = File::open(&page.file)?;
        for j in 0..GROUPS {
            let block = page.block(j, &mut r, Some(&mut seen))?;
            let f = rigs::build(pose, Gesture3::ALL[j / rigs::VARIANTS], j % rigs::VARIANTS);
            let case = &block.cases[(p * 31 + j * 17) % block.cases.len()];
            if projection::observe(&f, case.camera).as_ref() != Some(&case.obs) {
                return Err(io::Error::other(format!(
                    "live rig differs at pose {p} group {j}"
                )));
            }
        }
        stats.add(page.stats);
        println!("verified {pose:?} · {} unique cases", seen.len());
    }
    if stats.cases != seen.len() as u64 {
        return Err(bad());
    }
    Ok(stats)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn measurement_payload_does_not_include_indexes_or_repeated_observations() {
        let f = rigs::build(Pose::Stand, Gesture3::Cup, 0);
        let mut seen = HashSet::new();
        let mut buf = Vec::new();
        let n = collect(&f, &mut seen, &mut buf);
        assert!(n > 500 && n as usize == seen.len());
        assert!(buf.len() <= MAX_BLOCK);
        assert!(buf.len() > n as usize * (POSE_BYTES + HEADER_BYTES));
        assert_eq!(collect(&f, &mut seen, &mut buf), 0);
        assert!(buf.is_empty());
    }
}
