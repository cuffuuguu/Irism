//! First-launch and on-demand review. Only the explicit import button commits a plan.
use super::*;
use crate::publishing::{Form, Panel, caption, enable};
use std::{fs, io, os::windows::fs::MetadataExt, sync::mpsc};
use windows_sys::Win32::{System::Com::*, UI::Shell::*};
mod assets;
pub(crate) mod handbook;
mod brushes;
mod colors;
mod settings;

#[derive(Default)]
pub(super) struct Report {
    added: usize,
    skipped: usize,
    notes: Vec<String>,
    brush: brushes::Counts,
}

const MARK: &str = "welcome-v1.done";
pub(super) const COMMAND: &str = "migration.csp";
pub(super) fn menu_title(l: Lang) -> &'static str {
    tr(
        l,
        [
            "一鍵匯入 CSP 筆刷與設定…",
            "一键导入 CSP 笔刷与设置…",
            "CSP のブラシと設定を一括読み込み…",
            "One-click import of CSP brushes and settings…",
            "CSP 브러시와 설정 한 번에 가져오기…",
        ],
    )
}
const INFO: i32 = 38601;
const SOURCE: i32 = 38602;
const FIND: i32 = 38603;
const NOTE: i32 = 38604;
pub(crate) fn tr(l: Lang, words: [&'static str; 5]) -> &'static str {
    words[match l {
        Lang::Zh => 0,
        Lang::ZhHans => 1,
        Lang::Ja => 2,
        Lang::En => 3,
        Lang::Ko => 4,
    }]
}
pub(super) fn first(dir: &Path) -> bool {
    ![
        MARK,
        "preferences.json",
        "workspace.json",
        "session.irsp",
        "brushes.sqlite3",
        "migration-v1.done",
        "m2-preferences.done",
    ]
    .iter()
    .any(|p| dir.join(p).exists())
}
#[derive(Default)]
struct Sources {
    shortcuts: Vec<PathBuf>,
    brush: Vec<PathBuf>,
    palette: Vec<PathBuf>,
    media: Vec<PathBuf>,
    skipped: usize,
    visited: usize,
}
impl Sources {
    fn visit(&mut self, dir: &Path, depth: usize, role: u8) {
        if self.visited >= 4096 || depth > 8 {
            self.skipped += 1;
            return;
        }
        let role = match dir
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase()
            .as_str()
        {
            "brush" | "brushes" | "筆刷" | "画笔" | "笔刷" | "ブラシ" | "브러시" | "brush tips" => {
                1
            }
            "materials" | "material" | "素材" | "소재" | "textures" | "紋理" | "纹理" | "3d"
            | "assets" | "patterns" | "圖樣" | "图案" => 2,
            _ => role,
        };
        let Ok(iter) = fs::read_dir(dir) else {
            self.skipped += 1;
            return;
        };
        for e in iter {
            if self.visited >= 4096 {
                self.skipped += 1;
                break;
            }
            self.visited += 1;
            let Ok(e) = e else {
                self.skipped += 1;
                continue;
            };
            let Ok(meta) = e.metadata() else {
                self.skipped += 1;
                continue;
            };
            if meta.file_attributes() & 0x400 != 0 {
                self.skipped += 1;
                continue;
            } // directory junction, symlink or cloud placeholder
            let p = e.path();
            if meta.is_dir() {
                self.visit(&p, depth + 1, role);
                continue;
            }
            if !meta.is_file() {
                continue;
            }
            let name = p
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_ascii_lowercase();
            let ext = name.rsplit('.').next().unwrap_or("");
            match ext {
                "khc" | "kys" | "shortcuts" | "gimprc" | "menurc" | "shortcutsrc" => {
                    self.shortcuts.push(p)
                }
                "aco" | "ase" | "swatches" | "gpl" | "cls" | "pcs" => self.palette.push(p),
                _ if role == 2 && assets::EXTENSIONS.contains(&ext) => self.media.push(p),
                _ if brushes::EXTENSIONS.contains(&ext) && (ext != "png" || role == 1) => {
                    self.brush.push(p)
                }
                _ => self.skipped += 1,
            }
        }
    }
}
struct Plan {
    prefs: Preferences,
    keys: Report,
    palette: Report,
    brushes: brushes::Batch,
    media: assets::Batch,
    ignored: usize,
}
impl Plan {
    fn scan(root: &Path, workspace: &Path, prefs: Preferences, lang: Lang, csp: bool) -> Self {
        let mut s = Sources::default();
        s.visit(root, 0, 0);
        if csp {
            s.skipped += s.shortcuts.len();
            s.shortcuts.clear();
        }
        Self::prepare(s, workspace, prefs, lang)
    }
    fn from_profile(root: &Path, workspace: &Path, prefs: Preferences, lang: Lang) -> Self {
        let mut s = Sources::default();
        // Only follow the three documented import inputs. No recent documents or personal history.
        for (rel, bucket) in [
            ("Tool/EditImageTool.todb", &mut s.brush),
            ("ColorSet/default.pcs", &mut s.palette),
            ("Shortcut/default.khc", &mut s.shortcuts),
        ] {
            let path = root.join(rel);
            if path
                .symlink_metadata()
                .is_ok_and(|m| m.is_file() && m.file_attributes() & 0x400 == 0)
            {
                bucket.push(path)
            }
        }
        Self::prepare(s, workspace, prefs, lang)
    }
    fn prepare(mut s: Sources, workspace: &Path, mut prefs: Preferences, lang: Lang) -> Self {
        for v in [&mut s.shortcuts, &mut s.palette, &mut s.brush, &mut s.media] {
            v.sort();
        }
        Self {
            keys: settings::collect(&s.shortcuts, &mut prefs, lang),
            palette: colors::collect(&s.palette, &mut prefs, lang),
            brushes: brushes::collect(&s.brush, lang),
            media: assets::collect(&s.media, workspace, lang),
            prefs,
            ignored: s.skipped,
        }
    }
    fn summary(&self, lang: Lang, dir: &Path, base: &Preferences) -> String {
        summary(
            lang,
            [
                &self.keys,
                &self.palette,
                &self.brushes.report,
                &self.media.report,
            ],
            self.ignored,
            false,
            library_total(dir),
            base.swatches.len(),
        )
    }
    fn commit(self, studio: &mut Studio, dir: &Path) -> io::Result<String> {
        let lang = studio.lang();
        if self.keys.added + self.palette.added > 0
            || self.prefs.swatch_groups != studio.prefs.swatch_groups
        {
            let before = studio.settings_bytes();
            // settings_bytes has just captured the current live brush and colours.
            // Importing a palette must not reset them or switch the selected tool.
            let mut updated = studio.prefs.clone();
            for (key, command) in self.prefs.keys {
                updated.keys.entry(key).or_insert(command);
            }
            updated.swatches = self.prefs.swatches;
            updated.swatch_groups = self.prefs.swatch_groups;
            updated.view = self.prefs.view;
            let data = serde_json::to_vec_pretty(&updated)?;
            let Some(valid) = Preferences::parse(&data) else {
                return Err(io::Error::other("Import exceeds preferences limits"));
            };
            use io::Write;
            let path = dir.join("preferences.json");
            let snapshot = match fs::read(&path) {
                Ok(bytes) if Preferences::parse(&bytes).is_some() => bytes,
                Ok(_) => return Err(io::Error::other("Unreadable preferences. Original kept.")),
                Err(e) if e.kind() == io::ErrorKind::NotFound => before,
                Err(e) => return Err(e),
            };
            let mut original = dir.join("preferences.before-import.json");
            for i in 1..=999 {
                if !original.exists() {
                    break;
                }
                original = dir.join(format!("preferences.before-import-{i}.json"));
            }
            let mut backup = fs::File::create_new(&original)?;
            backup.write_all(&snapshot)?;
            backup.sync_all()?;
            let temp = original.with_extension("part");
            let mut pending = fs::File::create_new(&temp)?;
            pending.write_all(&data)?;
            pending.sync_all()?;
            drop(pending);
            fs::rename(temp, path)?;
            studio.prefs = valid;
        }
        let brush = self.brushes.commit(studio, lang);
        let media = self.media.commit(dir, lang);
        Ok(summary(
            lang,
            [&self.keys, &self.palette, &brush, &media],
            self.ignored,
            true,
            library_total(dir),
            studio.prefs.swatches.len(),
        ))
    }
}
// Preview must not create a brush database. Keep a failed read distinct from
// a new workspace that has no catalogue yet.
fn library_total(dir: &Path) -> Option<usize> {
    let path = dir.join("brushes.sqlite3");
    if !path.try_exists().ok()? {
        return Some(0);
    }
    let db =
        rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .ok()?;
    db.busy_timeout(std::time::Duration::from_millis(120))
        .ok()?;
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA query_only=ON;")
        .ok()?;
    db.query_row("SELECT count(*) FROM brush", [], |row| row.get::<_,i64>(0))
        .ok().and_then(|n|usize::try_from(n).ok())
}

fn summary(
    l: Lang,
    items: [&Report; 4],
    ignored: usize,
    committed: bool,
    library: Option<usize>,
    colors: usize,
) -> String {
    let b = &items[2].brush;
    let brushes = tr(l, ["筆刷", "笔刷", "ブラシ", "Brushes", "브러시"]);
    let swatches = tr(l, ["色票", "色板", "カラー", "Colors", "색상"]);
    let heading = if committed {
        tr(
            l,
            [
                "本次新增",
                "本次新增",
                "今回追加",
                "Added this time",
                "이번에 추가",
            ],
        )
    } else {
        tr(
            l,
            [
                "匯入預覽（寫入時排除庫內重複筆刷）",
                "导入预览（写入时排除库内重复笔刷）",
                "プレビュー（登録済みブラシは保存時に除外）",
                "Preview · existing brushes excluded on import",
                "미리 보기 · 가져올 때 기존 브러시 제외",
            ],
        )
    };
    let mut s = format!("{heading}\r\n");
    for (title, r) in [
        tr(l, ["設定", "设置", "設定", "Settings", "설정"]),
        swatches,
        brushes,
        tr(l, ["素材", "素材", "素材", "Materials", "소재"]),
    ]
    .iter()
    .zip(items)
    {
        s.push_str(&format!("{title} {}    ", r.added));
    }
    let total = library.map(|n| n.to_string()).unwrap_or_else(|| {
        tr(
            l,
            [
                "無法讀取",
                "无法读取",
                "読取不可",
                "unavailable",
                "읽기 실패",
            ],
        )
        .into()
    });
    s.push_str(&format!(
        "\r\n{}  ·  {brushes} {total}    {swatches} {colors}\r\n\r\n{brushes}  ·  ",
        tr(
            l,
            [
                "目前庫內",
                "当前库内",
                "現在の登録数",
                "Current library",
                "현재 보관함"
            ]
        )
    ));
    if committed {
        s.push_str(&format!(
            "{} {}    ",
            tr(l, ["升級", "升级", "更新", "Upgraded", "업그레이드"]),
            b.upgraded
        ));
        s.push_str(&format!(
            "{} {}    ",
            tr(
                l,
                [
                    "庫內已有",
                    "库内已有",
                    "登録済み",
                    "Already in library",
                    "이미 등록됨"
                ]
            ),
            b.existing
        ));
    }
    s.push_str(&format!(
        "{} {}    {} {}\r\n{} {}    {} {}",
        tr(
            l,
            [
                "來源重複",
                "来源重复",
                "入力内の重複",
                "Source duplicates",
                "원본 내 중복"
            ]
        ),
        b.repeated,
        tr(
            l,
            [
                "無法解碼",
                "无法解码",
                "デコード不可",
                "Undecodable",
                "디코딩 불가"
            ]
        ),
        b.undecoded,
        tr(
            l,
            [
                "筆刷讀寫錯誤",
                "笔刷读写错误",
                "ブラシ読み書きエラー",
                "Brush read/write errors",
                "브러시 읽기·쓰기 오류"
            ]
        ),
        b.errors,
        tr(
            l,
            [
                "超過上限",
                "超出上限",
                "上限超過",
                "Over limit",
                "한도 초과"
            ]
        ),
        b.limited
    ));
    if committed
        && b.existing > 0
        && items[2].added == 0
        && b.upgraded + b.errors + b.undecoded + b.limited == 0
    {
        s.push_str(tr(
            l,
            [
                "\r\n所有可匯入的筆刷都已在庫內，不需重複匯入。",
                "\r\n所有可导入的笔刷都已在库内，无需重复导入。",
                "\r\n読み込めるブラシはすべて登録済みです。",
                "\r\nAll compatible brushes are already in your library.",
                "\r\n가져올 수 있는 브러시가 모두 이미 등록되어 있습니다.",
            ],
        ));
    }
    let other = items[0].skipped + items[1].skipped + items[3].skipped + ignored;
    if committed && library.is_some_and(|n| n > 0) {
        s.push_str("\r\n");
        s.push_str(subtools::location(l));
    }
    if other > 0 {
        s.push_str(&format!(
            "\r\n{} {other}",
            tr(
                l,
                [
                    "其他略過項目（含重複、衝突或不支援）",
                    "其他跳过项（含重复、冲突或不支持）",
                    "その他の除外（重複・競合・非対応を含む）",
                    "Other skips including duplicates, conflicts and unsupported items",
                    "기타 건너뜀(중복, 충돌, 미지원 포함)"
                ]
            )
        ));
    }
    for note in [items[2], items[0], items[1], items[3]]
        .iter()
        .flat_map(|r| &r.notes)
        .take(8)
    {
        s.push_str("\r\n");
        s.push_str(&note.chars().take(84).collect::<String>());
    }
    s
}
unsafe fn folder(h: HWND, l: Lang) -> Option<PathBuf> {
    let init = CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED as u32);
    let title = wide(tr(
        l,
        [
            "選擇要移入的匯出資料夾",
            "选择导出的文件夹",
            "書き出したフォルダーを選択",
            "Choose exported files folder",
            "내보낸 폴더 선택",
        ],
    ));
    let mut display = [0u16; 260];
    let opts = BROWSEINFOW {
        hwndOwner: h,
        pszDisplayName: display.as_mut_ptr(),
        lpszTitle: title.as_ptr(),
        ulFlags: BIF_RETURNONLYFSDIRS
            | if init >= 0 {
                BIF_NEWDIALOGSTYLE | BIF_EDITBOX
            } else {
                0
            },
        ..Default::default()
    };
    let pidl = SHBrowseForFolderW(&opts);
    let mut buf = [0u16; 260];
    let mut result = None;
    if !pidl.is_null() {
        if SHGetPathFromIDListW(pidl, buf.as_mut_ptr()) != 0 {
            let n = buf.iter().position(|&v| v == 0).unwrap_or(buf.len());
            result = Some(PathBuf::from(std::ffi::OsString::from_wide(&buf[..n])));
        }
        CoTaskMemFree(pidl.cast());
    }
    if init >= 0 {
        CoUninitialize()
    }
    result
}
fn installed_csp() -> Option<PathBuf> {
    let mut roots = vec![];
    if let Some(app) = std::env::var_os("APPDATA") {
        roots.push(PathBuf::from(app).join("CELSYSUserData/CELSYS"));
    }
    if let Some(home) = std::env::var_os("USERPROFILE") {
        roots.push(PathBuf::from(home).join("Documents/CELSYS"));
    }
    roots
        .into_iter()
        .map(|d| d.join("CLIPStudioPaintVer1_5_0"))
        .find(|p| p.join("Tool/EditImageTool.todb").is_file())
}
struct Welcome {
    profile: Option<PathBuf>,
    csp: bool,
    dir: PathBuf,
    lang: Lang,
    base: Preferences,
    job: Option<mpsc::Receiver<Plan>>,
    plan: Option<Plan>,
}
fn form(l: Lang, startup: bool) -> Form {
    let mut f = Form::new(
        if !startup {
            menu_title(l).trim_end_matches('…')
        } else {
            tr(
                l,
                [
                    "歡迎使用 Irism",
                    "欢迎使用 Irism",
                    "Irism へようこそ",
                    "Welcome to Irism",
                    "Irism 시작",
                ],
            )
        },
        386,
        260,
    );
    f.label(INFO,[12,12,362,34],tr(l,["從其他繪圖軟體移入設定、色票、筆刷與素材。選擇一個已匯出的資料夾，確認清單後再匯入。原檔會保留。","从其他绘图软件导入设置、色板、笔刷和素材。请选择已导出的文件夹，确认后导入，保留原文件。","他のソフトから設定・色・ブラシ・素材を移行。書き出したフォルダーを選び、確認して取り込みます。元ファイルは変更しません。","Bring settings, colors, brushes and materials from other art apps. Choose an export folder to review it. Originals stay untouched.","다른 앱에서 내보낸 설정, 색상, 브러시 및 소재 폴더를 선택하세요. 원본은 유지됩니다."]));
    f.label(0,[12,48,362,26],tr(l,["圖像與 OBJ 放入 Materials，筆尖 PNG 放入 Brushes。隨時可從「檔案」重新開啟。","图像和 OBJ 放入 Materials，笔尖 PNG 放入 Brushes。可随时从「文件」重新打开。","画像・OBJ は Materials、ブラシ先端 PNG は Brushes へ。「ファイル」からいつでも開けます。","Use Materials for images and OBJ, Brushes for PNG tips. Reopen anytime from File.","이미지와 OBJ는 Materials, 펜촉 PNG는 Brushes에 넣으세요. 파일 메뉴에서 언제든 다시 열 수 있습니다."]));
    f.button(
        FIND,
        [12, 78, 94, 20],
        tr(
            l,
            [
                "選擇資料夾…",
                "选择文件夹…",
                "フォルダーを選択",
                "Choose folder…",
                "폴더 선택…",
            ],
        ),
    );
    f.label(SOURCE, [114, 79, 260, 23], "");
    f.control(
        0x81,
        NOTE,
        WS_TABSTOP | WS_VSCROLL | WS_BORDER | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32,
        [12, 108, 362, 111],
        "",
    );
    f.button(
        IDOK,
        [178, 228, 98, 21],
        tr(
            l,
            [
                "一鍵匯入",
                "一键导入",
                "一括読み込み",
                "Import all",
                "모두 가져오기",
            ],
        ),
    );
    f.button(
        IDCANCEL,
        [281, 228, 93, 21],
        if startup {
            tr(
                l,
                ["略過並開始", "跳过并开始", "スキップ", "Skip", "건너뛰기"],
            )
        } else {
            tr(l, ["取消", "取消", "キャンセル", "Cancel", "취소"])
        },
    );
    f
}
impl Welcome {
    unsafe fn start(&mut self, h: HWND, root: PathBuf, local: bool) {
        self.plan = None;
        enable(h, IDOK, false);
        caption(
            h,
            NOTE,
            tr(
                self.lang,
                ["正在檢查…", "正在检查…", "確認中…", "Checking…", "확인 중…"],
            ),
        );
        let (tx, rx) = mpsc::channel();
        let (lang, dir, prefs, csp) = (self.lang, self.dir.clone(), self.base.clone(), self.csp);
        let worker = thread::Builder::new()
            .name("import-review".into())
            .spawn(move || {
                let plan = if local {
                    Plan::from_profile(&root, &dir, prefs, lang)
                } else {
                    Plan::scan(&root, &dir, prefs, lang, csp)
                };
                let _ = tx.send(plan);
            });
        if worker.is_ok() && SetTimer(h, 1, 80, None) != 0 {
            self.job = Some(rx);
            enable(h, FIND, false);
        } else {
            caption(h, NOTE, "×");
        }
    }
}
impl Panel for Welcome {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, _: LPARAM) -> isize {
        match m {
            WM_INITDIALOG => {
                enable(h, IDOK, false);
                if let Some(profile) = self.profile.take() {
                    caption(
                        h,
                        INFO,
                        tr(
                            self.lang,
                            [
                                "已找到本機 CSP。確認後加入筆刷、色票及快捷鍵，並升級可辨識的舊版筆刷。保留來源檔與現有自訂鍵位。",
                                "已找到本机 CSP。确认后添加笔刷、色板和快捷键，并升级可识别的旧版笔刷。保留源文件和现有自定义键位。",
                                "CSP を検出しました。確認後、ブラシ・色・キーを追加し、識別できる旧ブラシを更新します。元ファイルとカスタムキーは保持します。",
                                "CSP found. Import adds brushes, colors and shortcuts and updates recognized older brushes. Original files and custom keys stay intact.",
                                "CSP를 찾았습니다. 확인하면 브러시, 색상과 단축키를 추가하고 식별된 구버전 브러시를 업데이트합니다. 원본과 사용자 단축키는 유지됩니다.",
                            ],
                        ),
                    );
                    caption(h, SOURCE, "CLIP STUDIO PAINT");
                    self.start(h, profile, true);
                    SetFocus(GetDlgItem(h, IDCANCEL));
                } else {
                    caption(
                        h,
                        NOTE,
                        tr(
                            self.lang,
                            [
                                "找不到本機 CSP。請選擇 CSP 設定資料夾，或放有匯出筆刷（.sut）與色票（.cls）的資料夾。",
                                "未找到本机 CSP。请选择 CSP 设置文件夹，或包含导出的笔刷（.sut）和色板（.cls）的文件夹。",
                                "CSP が見つかりません。CSP 設定フォルダー、または .sut や .cls を書き出したフォルダーを選択してください。",
                                "CSP not detected. Choose a CSP settings folder or a folder with exported brushes (.sut) and colors (.cls).",
                                "CSP를 찾지 못했습니다. CSP 설정 폴더 또는 내보낸 브러시(.sut)와 색상(.cls)이 있는 폴더를 선택하세요.",
                            ],
                        ),
                    );
                    SetFocus(GetDlgItem(h, FIND));
                }
                return 0;
            }
            WM_CLOSE => {
                EndDialog(h, 0);
            }
            WM_COMMAND if w >> 16 == 0 => match w as i32 {
                IDCANCEL => {
                    EndDialog(h, 0);
                }
                IDOK if self.plan.is_some() => {
                    EndDialog(h, 1);
                }
                FIND if self.job.is_none() => {
                    if let Some(root) = folder(h, self.lang) {
                        let name = root.file_name().unwrap_or_default().to_string_lossy();
                        caption(h, SOURCE, &name);
                        let profile = root.join("Tool/EditImageTool.todb").is_file();
                        self.start(h, root, profile);
                    }
                }
                _ => return 0,
            },
            WM_TIMER if w == 1 => {
                let Some(rx) = &self.job else { return 0 };
                match rx.try_recv() {
                    Ok(plan) => {
                        caption(h, NOTE, &plan.summary(self.lang, &self.dir, &self.base));
                        enable(
                            h,
                            IDOK,
                            plan.keys.added
                                + plan.palette.added
                                + plan.brushes.report.added
                                + plan.media.report.added
                                > 0
                                || plan.prefs.swatch_groups != self.base.swatch_groups,
                        );
                        self.plan = Some(plan);
                    }
                    Err(mpsc::TryRecvError::Empty) => return 1,
                    Err(_) => caption(
                        h,
                        NOTE,
                        tr(
                            self.lang,
                            [
                                "檢查失敗",
                                "检查失败",
                                "確認失敗",
                                "Cannot inspect folder",
                                "검사 실패",
                            ],
                        ),
                    ),
                }
                self.job = None;
                KillTimer(h, 1);
                enable(h, FIND, true);
            }
            _ => return 0,
        }
        1
    }
}
pub(super) unsafe fn welcome(app: &mut App, h: HWND, dir: &Path, csp: bool) {
    if review(app, h, dir, csp, true).is_ok() {
        let _ = fs::write(dir.join(MARK), b"1\n");
    }
}

pub(super) unsafe fn manual(app: &mut App, h: HWND) -> Result<(), String> {
    let dir = app
        .session
        .parent()
        .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound).to_string())?
        .to_owned();
    review(app, h, &dir, false, false)
}

unsafe fn review(
    app: &mut App,
    h: HWND,
    dir: &Path,
    csp: bool,
    startup: bool,
) -> Result<(), String> {
    let lang = app.work.lang();
    let mut picker = Welcome {
        profile: installed_csp(),
        csp,
        dir: dir.to_owned(),
        lang,
        base: app.work.prefs.clone(),
        job: None,
        plan: None,
    };
    match form(lang, startup).show(h, app.painter(), &mut picker)? {
        1 if picker.plan.is_some() => {
            let plan = picker.plan.take().unwrap();
            let colors =
                plan.palette.added > 0 || plan.prefs.swatch_groups != app.work.prefs.swatch_groups;
            match plan.commit(&mut app.work, dir) {
                Ok(result) => {
                    if colors {
                        app.own_palette = true;
                    }
                    msg(h, &result, MB_OK | MB_ICONINFORMATION);
                }
                Err(e) => {
                    msg(h, &e.to_string(), MB_ICONWARNING);
                }
            }
        }
        _ => {}
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn manual_import_without_a_profile_waits_for_review_and_does_not_mark_startup() {
        let dir = std::env::temp_dir().join(format!("irism-manual-import-{}", blank().doc().id()));
        for lang in [Lang::Zh, Lang::ZhHans, Lang::Ja, Lang::En, Lang::Ko] {
            let mut panel = Welcome {
                profile: None,
                csp: false,
                dir: dir.clone(),
                lang,
                base: Preferences::default(),
                job: None,
                plan: None,
            };
            unsafe {
                crate::publishing::test_form(form(lang, false), &mut panel, true, |h, _| {
                    assert_eq!(IsWindowEnabled(GetDlgItem(h, IDOK)), 0);
                    assert_ne!(IsWindowEnabled(GetDlgItem(h, FIND)), 0);
                    let cancel = crate::publishing::value(h, IDCANCEL);
                    assert_eq!(
                        cancel,
                        tr(lang, ["取消", "取消", "キャンセル", "Cancel", "취소"])
                    );
                });
            }
            assert!(panel.plan.is_none() && panel.job.is_none());
            assert!(!dir.exists());
        }
    }

    #[test]
    fn welcome_is_first_launch_only_and_never_treats_art_as_a_brush() {
        let root = std::env::temp_dir().join(format!("irism-first-{}", blank().doc().id()));
        fs::create_dir_all(root.join("Brushes")).unwrap();
        fs::create_dir_all(root.join("Materials")).unwrap();
        assert!(first(&root));
        for p in [
            "art.png",
            "Brushes/tip.PNG",
            "Materials/img.png",
            "set.SUT",
            "colors.aco",
            "gimprc",
            "file.kys",
        ] {
            fs::write(root.join(p), b"original").unwrap();
        }
        let mut s = Sources::default();
        s.visit(&root, 0, 0);
        assert_eq!(
            (
                s.shortcuts.len(),
                s.brush.len(),
                s.palette.len(),
                s.media.len()
            ),
            (2, 2, 1, 1)
        );
        assert_eq!(s.skipped, 1);
        fs::write(root.join(MARK), b"1").unwrap();
        assert!(!first(&root));
        fs::remove_file(root.join(MARK)).unwrap();
        fs::write(root.join("preferences.json"), b"{}").unwrap();
        assert!(!first(&root));
        assert_eq!(fs::read(root.join("art.png")).unwrap(), b"original");
        fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
#[test]
fn welcome_review_then_commit_real_preferences_and_preserve_inputs() {
    let base = std::env::temp_dir().join(format!("irism-import-e2e-{}", blank().doc().id()));
    let from = base.join("export");
    let dir = base.join("new-user");
    fs::create_dir_all(&from).unwrap();
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        from.join("shortcutsrc"),
        r#"(action "tools-ellipse-select" "<Primary><Shift>F9")"#,
    )
    .unwrap();
    fs::write(
        from.join("colors.gpl"),
        b"GIMP Palette\n#\n10 73 139 Blue\n",
    )
    .unwrap();
    let mut work = Studio::new(blank());
    work.set_brush_library(&dir.join("brushes.sqlite3"));
    work.prefs
        .keys
        .insert("SHIFT+F9".into(), "tool.pick".into());
    work.choose(Tool::Pencil);
    work.brush.diameter = 23.;
    work.brush.rgb = [92, 34, 163];
    assert!(work.e.add_layer("Unsaved artwork"));
    let artwork = work.doc().encode();
    let pending = Plan::scan(&from, &dir, work.prefs.clone(), Lang::En, false);
    assert_eq!(pending.keys.added, 1);
    assert_eq!(pending.palette.added, 1);
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    let old = work.settings_bytes();
    pending.commit(&mut work, &dir).unwrap();
    assert_eq!(work.tool, Tool::Pencil);
    assert_eq!(work.brush.diameter, 23.);
    assert_eq!(work.brush.rgb, [92, 34, 163]);
    assert_eq!(work.doc().encode(), artwork);
    assert!(work.e.can_undo());
    assert_eq!(
        work.prefs.shortcut("SHIFT+F9").as_deref(),
        Some("tool.pick")
    );
    assert!(!first(&dir));
    let prefs = Preferences::parse(&fs::read(dir.join("preferences.json")).unwrap()).unwrap();
    assert!(prefs.swatches.contains(&[10, 73, 139]));
    assert_eq!(
        prefs.shortcut("CTRL+SHIFT+F9").as_deref(),
        Some("tool.ellipse")
    );
    assert_eq!(
        old,
        fs::read(dir.join("preferences.before-import.json")).unwrap()
    );
    assert_eq!(
        fs::read(from.join("colors.gpl")).unwrap(),
        b"GIMP Palette\n#\n10 73 139 Blue\n"
    );
    let before = fs::read(dir.join("preferences.json")).unwrap();
    fs::write(
        from.join("colors2.gpl"),
        b"GIMP Palette\n#\n188 128 203 Purple\n",
    )
    .unwrap();
    let next = Plan::scan(&from, &dir, work.prefs.clone(), Lang::En, true);
    assert_eq!(next.keys.added, 0);
    assert_eq!(next.palette.added, 1);
    next.commit(&mut work, &dir).unwrap();
    assert_eq!(
        fs::read(dir.join("preferences.before-import-1.json")).unwrap(),
        before
    );
    assert_eq!(
        work.prefs.shortcut("CTRL+SHIFT+F9").as_deref(),
        Some("tool.ellipse")
    );
    fs::remove_dir_all(&base).unwrap();
}

#[cfg(test)]
#[test]
#[ignore = "opt-in local CSP profile readback in a disposable Irism workspace"]
fn installed_csp_library_readback() {
    let profile = installed_csp().unwrap();
    let dir = std::env::temp_dir().join(format!("irism-csp-probe-{}", blank().doc().id()));
    fs::create_dir(&dir).unwrap();
    let mut work = Studio::new(blank());
    work.set_brush_library(&dir.join("brushes.sqlite3"));
    let before = work.doc().encode();
    let plan = Plan::from_profile(&profile, &dir, work.prefs.clone(), Lang::Zh);
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    println!(
        "planned brush {} skipped {} colors {} groups {} keys {}",
        plan.brushes.report.added,
        plan.brushes.report.skipped,
        plan.palette.added,
        plan.prefs.swatch_groups.len(),
        plan.keys.added
    );
    plan.commit(&mut work, &dir).unwrap();
    assert_eq!(work.doc().encode(), before);
    let prefs = Preferences::parse(&fs::read(dir.join("preferences.json")).unwrap()).unwrap();
    assert_eq!(prefs.swatches, work.prefs.swatches);
    let db = work.brush_library().unwrap();
    let records = db.list().unwrap();
    let mut with_tips = 0;
    let mut with_grain = 0;
    let mut visible = 0;
    for r in &records {
        let b = db.get(r.id).unwrap();
        with_tips += usize::from(b.tip_count() > 0);
        with_grain += usize::from(b.grain_size().is_some());
        let pixels = b.preview();
        visible += usize::from(pixels.iter().any(|p| *p != 0));
        assert_eq!(db.preview(r.id).unwrap(), pixels);
        work.select_brush(b).unwrap();
        assert_eq!(work.imported_id(), Some(r.id));
    }
    if let (Ok(name), Some(dest)) = (
        std::env::var("IRISM_TEST_TIP"),
        std::env::var_os("IRISM_TIP_PREVIEW"),
    ) {
        let entry = records
            .iter()
            .find(|r| r.name == name)
            .expect("requested test brush was not imported");
        let mut pad = Studio::new(Engine::new(900, 240, 1).unwrap());
        pad.set_brush_library(&dir.join("brushes.sqlite3"));
        pad.select_library_brush(entry.id).unwrap();
        println!(
            "selected source size {}px opacity {} partial {} tool {:?}",
            pad.brush.diameter, pad.brush.opacity, entry.partial, pad.tool
        );
        let point = |i: usize| {
            let f = i as f32 / 240.;
            Sample::new(
                55. + 790. * f,
                120. + 52. * (f * std::f32::consts::TAU).sin(),
                0.08 + 0.92 * (f * std::f32::consts::PI).sin().max(0.),
            )
        };
        assert!(pad.begin(point(0), false, None));
        for i in 1..=240 {
            pad.update(point(i));
        }
        assert!(pad.finish());
        let before = pad.doc().rgba(false);
        let thickness = |x: usize| {
            (0..240usize)
                .filter(|y| before[(y * 900 + x) * 4 + 3] > 12)
                .count()
        };
        println!(
            "pressure widths {} / {} / {}",
            thickness(90),
            thickness(450),
            thickness(810)
        );
        assert!(thickness(450) > 0);
        pad.doc().export(Path::new(&dest), true).unwrap();
        let reopened = Engine::decode(&pad.doc().try_encode().unwrap()).unwrap();
        assert_eq!(reopened.doc().rgba(false), before);
        assert!(pad.e.undo());
        assert!(pad.doc().rgba(false).iter().all(|&c| c == 0));
    }
    let n = records.len();
    println!(
        "readback {n} brushes, {with_tips} with sampled tips, {with_grain} with grain, {} partial, {visible} with nonempty previews",
        records.iter().filter(|r| r.partial).count()
    );
    drop(db);
    assert!(n > 0);
    let again = Plan::from_profile(&profile, &dir, work.prefs.clone(), Lang::Zh);
    let report = again.brushes.commit(&work, Lang::Zh);
    assert_eq!(report.added, 0);
    assert_eq!(work.brush_library().unwrap().list().unwrap().len(), n);
    assert_eq!(work.doc().encode(), before);
    drop(work);
    fs::remove_dir_all(dir).unwrap();
}
