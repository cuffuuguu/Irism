//! Import exchange palettes into the staged copy of the user's RGB swatches.
//! A structurally truncated palette is never committed, even partially.
use super::*;
use std::io::{Cursor, Read};

const MAX_BYTES: usize = 4 * 1024 * 1024;
const MAX_ENTRIES: usize = 65536;
type Color = [u8; 3];

#[derive(Default)]
struct Palette {
    colors: Vec<Color>,
    groups: Vec<(String, std::ops::Range<usize>)>,
    skipped: usize,
    approximate: bool,
}

impl Palette {
    fn push(&mut self, c: Option<Color>) {
        if let Some(c) = c {
            self.colors.push(c);
        } else {
            self.skipped += 1;
        }
    }
}

fn take<'a>(s: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
    let (head, tail) = s.split_at_checked(n)?;
    *s = tail;
    Some(head)
}
fn word(s: &mut &[u8]) -> Option<u16> {
    Some(u16::from_be_bytes(take(s, 2)?.try_into().ok()?))
}
fn count(s: &mut &[u8]) -> Option<usize> {
    Some(u32::from_be_bytes(take(s, 4)?.try_into().ok()?) as usize)
}
fn float(s: &mut &[u8]) -> Option<f32> {
    Some(f32::from_be_bytes(take(s, 4)?.try_into().ok()?))
}
fn name(s: &mut &[u8], chars: usize) -> Option<()> {
    let raw = take(s, chars.checked_mul(2)?)?;
    (raw.is_empty() || raw.ends_with(&[0, 0])).then_some(())
}
fn rgb(values: [f32; 3]) -> Option<Color> {
    values
        .iter()
        .all(|x| (0.0..=1.0).contains(x))
        .then(|| values.map(|x| (255. * x).round() as u8))
}
fn cmyk([c, m, y, k]: [f32; 4]) -> Option<Color> {
    if ![c, m, y, k].iter().all(|x| (0.0..=1.0).contains(x)) {
        return None;
    }
    rgb([c, m, y].map(|x| (1. - x) * (1. - k)))
}
// CIE Lab D50 -> XYZ D50 -> linear sRGB (D50-adapted coefficients).
fn lab(l: f32, a: f32, b: f32) -> Option<Color> {
    if !(0.0..=100.).contains(&l) || !(-128.0..=127.).contains(&a) || !(-128.0..=127.).contains(&b)
    {
        return None;
    }
    let inv = |t: f32| {
        if t > 6. / 29. {
            t * t * t
        } else {
            (116. * t - 16.) / 903.2963
        }
    };
    let fy = (l + 16.) / 116.;
    let (x, y, z) = (
        0.96422 * inv(fy + a / 500.),
        inv(fy),
        0.82521 * inv(fy - b / 200.),
    );
    let lin = [
        3.133856 * x - 1.616867 * y - 0.490615 * z,
        -0.978768 * x + 1.916142 * y + 0.033454 * z,
        0.071945 * x - 0.228991 * y + 1.405243 * z,
    ];
    rgb(lin.map(|v| {
        let v = v.clamp(0., 1.);
        if v <= 0.0031308 {
            12.92 * v
        } else {
            1.055 * v.powf(1. / 2.4) - 0.055
        }
    }))
}

// Adobe Color Swatches. Modern files often contain both tables; v2 wins.
// https://www.nomodes.com/larry-tesler-personal/aco
fn aco(mut s: &[u8]) -> Option<Palette> {
    let mut version = word(&mut s)?;
    loop {
        if !matches!(version, 1 | 2) {
            return None;
        }
        let mut out = Palette::default();
        let n = word(&mut s)?;
        for _ in 0..n {
            let model = word(&mut s)?;
            let vals = [word(&mut s)?, word(&mut s)?, word(&mut s)?, word(&mut s)?];
            if version == 2 {
                let len = count(&mut s)?;
                name(&mut s, len)?;
            }
            let [x, y, z, _] = vals;
            let color = match model {
                0 => Some([x, y, z].map(|v| (v >> 8) as u8)),
                1 => Some(irism_core::hsv_rgb(
                    x as f32 * 360. / 65536.,
                    y as f32 / 65535.,
                    z as f32 / 65535.,
                )),
                2 => cmyk(vals.map(|v| 1. - v as f32 / 65535.)),
                7 => lab(
                    x as f32 / 100.,
                    (y as i16) as f32 / 100.,
                    (z as i16) as f32 / 100.,
                ),
                8 => rgb([x as f32 / 10000.; 3]),
                9 => cmyk(vals.map(|v| v as f32 / 10000.)),
                _ => None,
            };
            out.approximate |= color.is_some() && matches!(model, 2 | 7 | 9);
            out.push(color);
        }
        if s.is_empty() {
            return Some(out);
        }
        if version != 1 || word(&mut s)? != 2 {
            return None;
        }
        version = 2;
    }
}

// ASE blocks are independently sized. Group labels don't consume swatch slots.
// https://dotclue.org/archive/2013/06/004258/
fn ase(mut s: &[u8]) -> Option<Palette> {
    if take(&mut s, 8)? != b"ASEF\0\x01\0\0" {
        return None;
    }
    let n = count(&mut s)?;
    if n > MAX_ENTRIES {
        return None;
    }
    let mut out = Palette::default();
    for _ in 0..n {
        let tag = word(&mut s)?;
        let size = count(&mut s)?;
        let mut block = take(&mut s, size)?;
        if tag != 1 {
            if !matches!(tag, 0xc001 | 0xc002) {
                out.skipped += 1;
            }
            continue;
        }
        let n = word(&mut block)? as usize;
        name(&mut block, n)?;
        let model = take(&mut block, 4)?;
        let color = match model {
            b"RGB " => rgb([float(&mut block)?, float(&mut block)?, float(&mut block)?]),
            b"Gray" | b"GRAY" => rgb([float(&mut block)?; 3]),
            b"CMYK" => cmyk([
                float(&mut block)?,
                float(&mut block)?,
                float(&mut block)?,
                float(&mut block)?,
            ]),
            b"LAB " | b"Lab " => lab(
                100. * float(&mut block)?,
                float(&mut block)?,
                float(&mut block)?,
            ),
            _ => {
                out.skipped += 1;
                continue;
            }
        };
        let kind = word(&mut block)?;
        if !block.is_empty() {
            return None;
        }
        out.approximate |=
            color.is_some() && (kind == 1 || matches!(model, b"CMYK" | b"LAB " | b"Lab "));
        out.push(color);
    }
    s.is_empty().then_some(out)
}

// Clip Studio Color Set. Only the SLCC exchange format, not unrelated .cls
// scripts. Skip transparent placeholders, retaining the order of visible RGB.
// https://github.com/Equbuxu/CLSEncoderDecoder#cls-file-format
fn cls(mut s: &[u8]) -> Option<Palette> {
    fn le(s: &mut &[u8]) -> Option<usize> {
        Some(u32::from_le_bytes(take(s, 4)?.try_into().ok()?) as usize)
    }
    if take(&mut s, 6)? != b"SLCC\0\x01" {
        return None;
    }
    let header = le(&mut s)?;
    take(&mut s, header)?;
    if le(&mut s)? != 4 {
        return None;
    }
    let n = le(&mut s)?;
    if n > MAX_ENTRIES || le(&mut s)? != s.len() {
        return None;
    }
    let mut out = Palette::default();
    for _ in 0..n {
        let size = le(&mut s)?;
        let record = take(&mut s, size)?;
        let [r, g, b, a] = *record.first_chunk::<4>()?;
        if a != 0 {
            out.approximate |= a != 255;
            out.colors.push([r, g, b]);
        }
    }
    s.is_empty().then_some(out)
}

fn gpl(bytes: &[u8]) -> Option<Palette> {
    let text = std::str::from_utf8(bytes)
        .ok()?
        .trim_start_matches('\u{feff}');
    let mut lines = text.lines();
    if lines.next()?.trim() != "GIMP Palette" {
        return None;
    }
    let mut out = Palette::default();
    for line in lines.map(str::trim) {
        if line.is_empty()
            || line.starts_with('#')
            || line.starts_with("Name:")
            || line.starts_with("Columns:")
        {
            continue;
        }
        if out.colors.len() + out.skipped >= MAX_ENTRIES {
            return None;
        }
        let mut parts = line.split_ascii_whitespace();
        let mut channel = || parts.next()?.parse::<u8>().ok();
        out.push((|| Some([channel()?, channel()?, channel()?]))());
    }
    Some(out)
}

fn procreate(bytes: &[u8]) -> Option<Palette> {
    use serde_json::Value;
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).ok()?;
    if zip.len() > 64 || zip.has_duplicate_names() {
        return None;
    }
    let mut json_path = None;
    for name in zip.file_names() {
        let name = name.ok()?;
        if name.eq_ignore_ascii_case("Swatches.json") {
            if json_path.is_some() {
                return None;
            }
            json_path = Some(name.to_string());
        }
    }
    let path = json_path?;
    let f = zip.by_name(&path).ok()?;
    if f.size() > MAX_BYTES as u64 {
        return None;
    }
    let mut data = Vec::new();
    f.take(MAX_BYTES as u64 + 1).read_to_end(&mut data).ok()?;
    if data.len() > MAX_BYTES {
        return None;
    }
    let root: Value = serde_json::from_slice(&data).ok()?;
    let palettes = if let Value::Array(v) = &root {
        v.as_slice()
    } else {
        std::slice::from_ref(&root)
    };
    let mut out = Palette::default();
    for palette in palettes {
        let entries = palette.get("swatches")?.as_array()?;
        out.approximate |= palette.get("colorProfiles").is_some()
            || palette.get("colorSpace").is_some_and(|v| v != 0);
        for entry in entries.iter().filter(|e| !e.is_null()) {
            if out.colors.len() + out.skipped >= MAX_ENTRIES {
                return None;
            }
            let scalar = |key: &str| -> Option<f32> {
                let f = entry.get(key)?.as_f64()?;
                (0.0..=1.0).contains(&f).then_some(f as f32)
            };
            if scalar("alpha") == Some(0.) {
                continue;
            }
            let color = (|| {
                if entry.get("hue").is_some() {
                    Some(irism_core::hsv_rgb(
                        360. * scalar("hue")?,
                        scalar("saturation")?,
                        scalar("brightness")?,
                    ))
                } else {
                    rgb([scalar("red")?, scalar("green")?, scalar("blue")?])
                }
            })();
            out.approximate |= entry.get("colorProfile").is_some()
                || entry.get("colorSpace").is_some_and(|v| v != 0);
            out.push(color);
        }
    }
    Some(out)
}

// CSP's local ColorSet/default.pcs stores big-endian colour records in SQLite.
// The application only sees an immutable copy. It cannot create WAL or journal
// files alongside a running copy of CSP, or change any user-owned table.
fn pcs(data: &[u8]) -> Option<Palette> {
    use rusqlite::{Connection, MAIN_DB};
    if !data.starts_with(b"SQLite format 3\0") || data.len() > MAX_BYTES {
        return None;
    }
    let mut db = Connection::open_in_memory().ok()?;
    db.deserialize_read_exact(MAIN_DB, data, data.len(), true)
        .ok()?;
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA temp_store=MEMORY; PRAGMA query_only=ON;")
        .ok()?;
    let valid: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_list WHERE schema='main' AND name='colorset' AND type='table')",
        [], |r| r.get(0)
    ).ok()?;
    if !valid {
        return None;
    }
    let mut query = db
        .prepare(
            "SELECT colorsetname, colorsetdata FROM main.colorset
         ORDER BY colorsetindex, rowid LIMIT 1025",
        )
        .ok()?;
    let mut rows = query.query([]).ok()?;
    let mut out = Palette::default();
    let mut total = 0;
    let mut sets = 0;
    while let Some(row) = rows.next().ok()? {
        sets += 1;
        if sets > 1024 {
            return None;
        }
        let data = match row.get_ref(1).ok()? {
            rusqlite::types::ValueRef::Blob(data) => data,
            rusqlite::types::ValueRef::Null => {
                out.skipped += 1;
                continue;
            }
            _ => return None,
        };
        let start = out.colors.len();
        let mut bytes = data;
        let n = count(&mut bytes)?;
        if n > MAX_ENTRIES - total || n > bytes.len() / 17 {
            return None;
        }
        total += n;
        for _ in 0..n {
            let label_length = count(&mut bytes)?;
            take(&mut bytes, label_length)?;
            let raw = take(&mut bytes, 13)?;
            // CSP stores each channel as a full-range unsigned 32-bit word.
            // The local RGB8 representation repeats the byte in all four positions.
            match raw[12] {
                0 => out.colors.push([raw[0], raw[4], raw[8]]),
                1 => (), // transparent slot
                _ => return None,
            }
        }
        if !bytes.is_empty() {
            return None;
        }
        if out.colors.len() > start {
            let label = row.get_ref(0).ok()?.as_str().unwrap_or("");
            let name: String = label.chars().filter(|c| !c.is_control()).take(96).collect();
            let name = if name.trim().is_empty() {
                format!("CSP {sets}")
            } else {
                name
            };
            out.groups.push((name, start..out.colors.len()));
        }
    }
    Some(out)
}

fn read(path: &std::path::Path, ext: &str) -> Option<Palette> {
    let file = std::fs::File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > MAX_BYTES as u64 {
        return None;
    }
    let mut data = Vec::new();
    file.take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut data)
        .ok()?;
    if data.len() > MAX_BYTES {
        return None;
    }
    match ext {
        "aco" => aco(&data),
        "ase" => ase(&data),
        "cls" => cls(&data),
        "pcs" => pcs(&data),
        "swatches" => procreate(&data),
        "gpl" => gpl(&data),
        _ => None,
    }
}

fn append(
    palette: Palette,
    prefs: &mut Preferences,
    report: &mut Report,
    capacity: &mut bool,
    approximate: &mut bool,
) {
    report.skipped += palette.skipped;
    let mut known = std::collections::HashMap::new();
    for (i, &color) in prefs.swatches.iter().enumerate() {
        known.entry(color).or_insert(i as u16);
    }
    let mut mapped = Vec::with_capacity(palette.colors.len());
    for color in palette.colors {
        let index = if let Some(&i) = known.get(&color) {
            report.skipped += 1;
            Some(i)
        } else if prefs.swatches.len() >= MAX_SWATCHES {
            *capacity = true;
            report.skipped += 1;
            None
        } else {
            let i = prefs.swatches.len() as u16;
            known.insert(color, i);
            prefs.swatches.push(color);
            report.added += 1;
            *approximate |= palette.approximate;
            Some(i)
        };
        mapped.push(index);
    }
    let mut links = prefs
        .swatch_groups
        .iter()
        .map(|g| g.indices.len())
        .sum::<usize>();
    for (name, range) in palette.groups {
        let indices = mapped[range].iter().flatten().copied().collect::<Vec<_>>();
        let group = SwatchGroup { name, indices };
        if group.indices.is_empty() || prefs.swatch_groups.contains(&group) {
            continue;
        }
        if prefs.swatch_groups.len() >= MAX_SWATCH_GROUPS
            || links + group.indices.len() > MAX_SWATCH_LINKS
        {
            report.skipped += 1;
            continue;
        }
        links += group.indices.len();
        prefs.swatch_groups.push(group);
    }
}

pub(super) fn collect(paths: &[PathBuf], prefs: &mut Preferences, lang: Lang) -> Report {
    let mut report = Report::default();
    let (bad, full, converted) = match lang {
        Lang::Zh => (
            "略過無法讀取的色板",
            "自訂色板已達 4096 色，原有色票已保留。",
            "部分色票以近似 RGB 匯入，未套用來源色彩描述檔。",
        ),
        Lang::ZhHans => (
            "跳过无法读取的色板",
            "自定义色板已达 4096 色，原有色票已保留。",
            "部分色票以近似 RGB 导入，未应用源色彩配置文件。",
        ),
        Lang::Ja => (
            "読み取れないカラーセットをスキップ",
            "4096 色の上限に達しました。既存の色は保持されます。",
            "一部の色は元のプロファイルを適用せず、近似 RGB で読み込みました。",
        ),
        Lang::Ko => (
            "읽을 수 없는 컬러 세트 건너뜀",
            "4096색 한도에 도달했습니다. 기존 색상은 유지했습니다.",
            "일부 색상은 원본 프로파일을 적용하지 않고 근사 RGB 값으로 가져왔습니다.",
        ),
        Lang::En => (
            "Unreadable palette skipped",
            "The 4096-colour limit was reached. Existing swatches were kept.",
            "Some colours use approximate RGB values without source profiles.",
        ),
    };
    let mut capacity = false;
    let mut approximate = false;
    for path in paths {
        let Some(ext) = path
            .extension()
            .and_then(|s| s.to_str())
            .map(str::to_ascii_lowercase)
        else {
            continue;
        };
        if !matches!(
            ext.as_str(),
            "aco" | "ase" | "cls" | "pcs" | "swatches" | "gpl"
        ) {
            continue;
        }
        if prefs.swatches.len() >= MAX_SWATCHES && ext != "pcs" {
            report.skipped += 1;
            capacity = true;
            continue;
        }
        let Some(palette) = read(path, &ext).filter(|v| !v.colors.is_empty()) else {
            report.skipped += 1;
            if report.notes.len() < 4 {
                let file = path.file_name().unwrap_or_default().to_string_lossy();
                report.notes.push(format!("{bad} · {file}"));
            }
            continue;
        };
        append(palette, prefs, &mut report, &mut capacity, &mut approximate);
    }
    if capacity {
        report.notes.push(full.into());
    }
    if approximate {
        report.notes.push(converted.into());
    }
    report
}
