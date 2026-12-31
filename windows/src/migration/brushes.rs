//! Read-only staging of explicit brush paths. The scanner decides which PNGs
//! are brush assets. No recursive scan and no database access until commit.
use super::*;
use std::io::Read;

pub(super) const EXTENSIONS: [&str; 8] = ["sut", "abr", "brush", "brushset", "png", "todb", "irbrush", "irbrushset"];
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

#[derive(Default)]
struct Effects {
    partial: usize,
    reasons: Vec<(BrushNotice, usize)>,
}
impl Effects {
    fn add(&mut self, notices: &[BrushNotice]) {
        self.partial += 1;
        for (index, reason) in notices.iter().enumerate() {
            // A brush can use a preview for multiple tip frames and grain.
            if notices[..index].contains(reason) {
                continue;
            }
            if let Some((_, count)) = self.reasons.iter_mut().find(|(r, _)| r == reason) {
                *count += 1;
            } else {
                self.reasons.push((*reason, 1));
            }
        }
    }
    fn describe(mut self, report: &mut Report, lang: Lang) {
        if self.partial == 0 {
            return;
        }
        let label = tr(lang, [
            "效果可能不同的筆刷，詳見筆刷庫",
            "效果可能不同的笔刷，详见笔刷库",
            "描き味が異なる可能性のあるブラシ（詳細はライブラリ）",
            "Brushes that may feel different · see library for details",
            "표현이 다를 수 있는 브러시 · 보관함에서 확인",
        ]);
        report.notes.insert(0, format!("{label} · {}", self.partial));
        // Reserve room in the eight-line summary for read errors and limits.
        self.reasons.sort_by_key(|(reason, n)| {
            (*reason != BrushNotice::MaterialPreview, std::cmp::Reverse(*n))
        });
        for (i, (reason, count)) in self.reasons.iter().take(4).enumerate() {
            report.notes.insert(i + 1, format!("{count} × {}", reason.label(lang)));
        }
    }
}

fn read_pack(path: &Path, remaining: &mut u64) -> Result<BrushPack, BrushIssue> {
    if path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("todb"))
    {
        return import_local_todb_with_legacy(path, remaining);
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
    let mut effects = Effects::default();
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
            let notices = brush.partial.then(|| brush.notices().to_vec());
            let staged = if ext.eq_ignore_ascii_case("todb") {
                batch.staged.stage_installed_csp(brush)
            } else {
                batch.staged.stage(brush)
            };
            match staged {
                Ok(true) => {
                    if let Some(notes) = notices {
                        effects.add(&notes);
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
    ] {
        if n > 0 {
            batch.report.notes.push(format!("{label} · {n}"));
        }
    }
    effects.describe(&mut batch.report, lang);
    batch
}
