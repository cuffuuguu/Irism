//! Read-only staging of explicit brush paths. The scanner decides which PNGs
//! are brush assets. No recursive scan and no database access until commit.
use super::*;
use std::io::Read;

pub(super) const EXTENSIONS: [&str; 6] = ["sut", "abr", "brush", "brushset", "png", "todb"];
const MAX_FILES: usize = 512;
const MAX_SOURCE: u64 = 256 * 1024 * 1024;
const MAX_NOTES: usize = 12;

#[derive(Default)]
pub(super) struct Counts {
    pub(super) upgraded: usize,
    pub(super) existing: usize,
    pub(super) repeated: usize,
    pub(super) undecoded: usize,
    pub(super) errors: usize,
    pub(super) limited: usize,
}

impl Counts {
    fn failed(&mut self, e: BrushIssue) {
        match e {
            BrushIssue::Read | BrushIssue::Storage => self.errors += 1,
            BrushIssue::TooLarge => self.limited += 1,
            BrushIssue::Invalid | BrushIssue::Unsupported | BrushIssue::MissingTip => {
                self.undecoded += 1
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Batch {
    pub(super) report: Report,
    staged: BrushBatch,
}

impl Batch {
    fn note(&mut self, path: &Path, text: &str) {
        if self.report.notes.len() < MAX_NOTES {
            let label = path.file_name().unwrap_or_default().to_string_lossy();
            self.report.notes.push(format!(
                "{} · {text}",
                label.chars().take(88).collect::<String>()
            ));
        }
    }

    /// The staged total includes matches already in the destination. Only
    /// this final report counts new records after checking the live database.
    pub(super) fn commit(mut self, work: &Studio, lang: Lang) -> Report {
        let planned = self.staged.len();
        if planned == 0 {
            return self.report;
        }
        let result = work
            .brush_library()
            .and_then(|mut db| self.staged.commit_with_upgrades(&mut db));
        match result {
            Ok((n, upgraded)) => {
                self.report.added = n;
                self.report.brush.upgraded = upgraded;
                let existing = planned - n - upgraded;
                self.report.brush.existing = existing;
                self.report.skipped += existing;
                if existing > 0 {
                    self.report.notes.push(format!(
                        "{} · {}",
                        lang.text(
                            "筆刷庫已有相同內容",
                            "登録済みのブラシ",
                            "Already in brush library"
                        ),
                        existing
                    ));
                }
            }
            Err(err) => {
                self.report.added = 0;
                self.report.brush.errors += planned;
                self.report.skipped += planned;
                self.report.notes.insert(
                    0,
                    format!(
                        "{} · {}",
                        lang.text(
                            "本次筆刷未寫入",
                            "ブラシは保存されませんでした",
                            "No brushes saved"
                        ),
                        err.message(lang)
                    ),
                );
            }
        }
        self.report
    }
}

fn read_pack(path: &Path, remaining: &mut u64) -> Result<BrushPack, BrushIssue> {
    if path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("todb"))
    {
        return import_local_todb(path, remaining);
    }
    let meta = std::fs::symlink_metadata(path).map_err(|_| BrushIssue::Read)?;
    if !meta.is_file() {
        return Err(BrushIssue::Read);
    }
    if meta.len() > *remaining {
        return Err(BrushIssue::TooLarge);
    }
    let mut bytes = Vec::new();
    let result = std::fs::File::open(path)
        .map_err(|_| BrushIssue::Read)?
        .take(*remaining + 1)
        .read_to_end(&mut bytes);
    let overflow = bytes.len() as u64 > *remaining;
    *remaining = remaining.saturating_sub(bytes.len() as u64);
    result.map_err(|_| BrushIssue::Read)?;
    if overflow {
        return Err(BrushIssue::TooLarge);
    }
    decode_brushes(path, &bytes)
}

pub(super) fn collect(paths: &[PathBuf], lang: Lang) -> Batch {
    let mut batch = Batch::default();
    let mut budget = MAX_SOURCE;
    let mut files = 0;
    let mut repeated = 0;
    let mut limited = 0;
    let mut partial = 0;
    let mut full = false;
    for path in paths {
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        if !EXTENSIONS.iter().any(|e| ext.eq_ignore_ascii_case(e)) {
            continue;
        }
        if files >= MAX_FILES || budget == 0 || full {
            limited += 1;
            continue;
        }
        files += 1;
        let pack = match read_pack(path, &mut budget) {
            Ok(pack) => pack,
            Err(BrushIssue::TooLarge) => {
                limited += 1;
                batch.note(path, BrushIssue::TooLarge.message(lang));
                continue;
            }
            Err(e) => {
                batch.report.skipped += 1;
                batch.report.brush.failed(e);
                batch.note(path, e.message(lang));
                continue;
            }
        };
        if ext.eq_ignore_ascii_case("todb") && pack.brushes.iter().any(|b| b.partial) {
            batch.note(path,match lang{
                Lang::Zh=>"部分筆尖與紙紋採用同一素材的縮圖，混色與手感可能不同。",
                Lang::ZhHans=>"部分笔尖与纸纹使用同一素材的缩略图，混色与手感可能不同。",
                Lang::En=>"Some tips and textures use matching thumbnails. Blending and feel can differ.",
                Lang::Ja=>"一部の先端や紙質は同じ素材の縮小画像を使用し、混色や描き味に差があります。",
                Lang::Ko=>"일부 펜촉과 질감은 동일 소재의 축소판을 사용합니다. 혼색과 필감이 다를 수 있습니다.",
            });
        }
        batch.report.skipped += pack.skipped;
        batch.report.brush.undecoded += pack.skipped;
        if pack.skipped > 0 {
            batch.note(
                path,
                &format!(
                    "{} · {}",
                    lang.text("未能解碼的筆刷", "読み取れないブラシ", "Unreadable brushes"),
                    pack.skipped
                ),
            );
        }
        for brush in pack.brushes {
            if full {
                limited += 1;
                continue;
            }
            let approximate = brush.partial;
            let note = brush.notices().first().map(|n| n.label(lang));
            let staged = if ext.eq_ignore_ascii_case("todb") {
                batch.staged.stage_installed_csp(brush)
            } else {
                batch.staged.stage(brush)
            };
            match staged {
                Ok(true) => {
                    if approximate {
                        partial += 1;
                        if let Some(reason) = note {
                            batch.note(path, reason);
                        }
                    }
                }
                Ok(false) => repeated += 1,
                Err(BrushIssue::TooLarge) => {
                    limited += 1;
                    full = true;
                }
                Err(e) => {
                    batch.report.skipped += 1;
                    batch.report.brush.failed(e);
                    batch.note(path, e.message(lang));
                }
            }
        }
    }
    batch.report.added = batch.staged.len();
    batch.report.brush.repeated = repeated;
    batch.report.brush.limited += limited;
    batch.report.skipped += repeated + limited;
    for (n, label) in [
        (
            repeated,
            lang.text(
                "來源筆刷內容重複",
                "読み込み元の重複",
                "Duplicate source brushes",
            ),
        ),
        (
            limited,
            lang.text(
                "超過批次上限，略過項目",
                "一括読み込みの上限で除外",
                "Skipped at batch limit",
            ),
        ),
        (
            partial,
            lang.text(
                "部分效果近似，請看筆刷庫匯入詳情",
                "一部の効果は近似です。ライブラリで詳細を確認してください",
                "Approximate effects · see brush library import details",
            ),
        ),
    ] {
        if n > 0 {
            batch.report.notes.push(format!("{label} · {n}"));
        }
    }
    batch
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn generated_tip(name: &str, salt: u8) -> Vec<u8> {
        let mut body = vec![0, 0, 0, 0, 0, 32];
        let name: Vec<_> = name.encode_utf16().chain([0]).collect();
        body.extend((name.len() as u32).to_be_bytes());
        body.extend(name.into_iter().flat_map(u16::to_be_bytes));
        body.push(1);
        body.extend([0; 8]);
        for side in [0i32, 0, 12, 12] {
            body.extend(side.to_be_bytes());
        }
        body.extend([0, 8, 0]);
        body.extend((0..144).map(|i| if i % 12 < 4 { 255 } else { salt }));
        let mut abr = vec![0, 2, 0, 1, 0, 2];
        abr.extend((body.len() as u32).to_be_bytes());
        abr.extend(body);
        abr
    }

    #[test]
    fn migration_summary_separates_added_duplicate_empty_and_read_error() {
        let mut work = Studio::new(Engine::new(12, 12, 1).unwrap());
        let dir = std::env::temp_dir().join(format!("irism-summary-{}", work.doc().id()));
        fs::create_dir(&dir).unwrap();
        let db = dir.join("brushes.sqlite3");
        work.set_brush_library(&db);
        let tip = dir.join("brush.abr");
        let none = Report::default();
        let describe = |r: &Report| {
            summary(
                Lang::Zh,
                [&none, &none, r, &none],
                0,
                true,
                library_total(&dir),
                12,
            )
        };
        assert!(describe(&none).contains("目前庫內  ·  筆刷 0    色票 12"));
        assert!(!db.exists());
        let missing = collect(std::slice::from_ref(&tip), Lang::Zh).commit(&work, Lang::Zh);
        assert!(describe(&missing).contains("筆刷讀寫錯誤 1"));
        assert_eq!(missing.brush.undecoded, 0);
        fs::write(&tip, generated_tip("Synthetic", 42)).unwrap();
        let first = collect(std::slice::from_ref(&tip), Lang::Zh).commit(&work, Lang::Zh);
        let text = describe(&first);
        assert!(text.contains("本次新增") && text.contains("目前庫內  ·  筆刷 1"));
        assert_eq!(first.added, 1);
        let duplicate = collect(&[tip.clone(), tip.clone()], Lang::Zh).commit(&work, Lang::Zh);
        let text = describe(&duplicate);
        assert!(text.contains("庫內已有 1") && text.contains("來源重複 1"));
        assert!(text.contains("所有可匯入的筆刷都已在庫內"));
        assert_eq!((duplicate.added, duplicate.skipped), (0, 2));
        assert_eq!((duplicate.brush.errors, duplicate.brush.undecoded), (0, 0));
        fs::write(&db, b"bad database").unwrap();
        assert!(describe(&none).contains("目前庫內  ·  筆刷 無法讀取"));
        fs::remove_file(db).unwrap();
        fs::remove_file(tip).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn migration_brushes_stage_before_commit_and_repeat_safely() {
        let mut work = Studio::new(Engine::new(12, 12, 1).unwrap());
        let dir = std::env::temp_dir().join(format!("irism-migration-brushes-{}", work.doc().id()));
        fs::create_dir(&dir).unwrap();
        let db = dir.join("brushes.sqlite3");
        work.set_brush_library(&db);
        let paths = ["a.abr", "b.ABR", "c.abr", "broken.sut"].map(|n| dir.join(n));
        fs::write(&paths[0], generated_tip("First", 0)).unwrap();
        fs::write(&paths[1], generated_tip("Renamed", 0)).unwrap();
        fs::write(&paths[2], generated_tip("First", 1)).unwrap();
        fs::write(&paths[3], b"invalid").unwrap();
        let batch = collect(&paths, Lang::En);
        assert_eq!((batch.report.added, batch.report.skipped), (2, 2));
        assert!(!db.exists());
        let report = batch.commit(&work, Lang::En);
        assert_eq!((report.added, report.skipped), (2, 2));
        assert_eq!((report.brush.repeated, report.brush.undecoded), (1, 1));
        let repeat = collect(&paths, Lang::En).commit(&work, Lang::En);
        assert_eq!((repeat.added, repeat.skipped), (0, 4));
        assert_eq!(work.brush_library().unwrap().list().unwrap().len(), 2);
        assert_eq!(work.imported_id(), None);
        work.set_brush_library(&dir);
        let failed = collect(&paths, Lang::En).commit(&work, Lang::En);
        assert_eq!((failed.added, failed.skipped), (0, 4));
        assert_eq!((failed.brush.errors, failed.brush.undecoded), (2, 1));
        for p in paths {
            fs::remove_file(p).unwrap();
        }
        fs::remove_file(db).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
