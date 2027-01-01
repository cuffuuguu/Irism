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
            "從 CSP 匯入…",
            "从 CSP 导入…",
            "CSP から読み込む…",
            "Import from CSP…",
            "CSP에서 가져오기…",
        ],
    )
}
const INFO: i32 = 38601;
const SOURCE: i32 = 38602;
const FIND: i32 = 38603;
const NOTE: i32 = 38604;
const PART:i32=38610;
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
    fn restrict(&mut self, base:&Preferences, [brushes,colors,settings,media]:[bool;4]){
        if !brushes {self.brushes=brushes::Batch::default();}
        if !media {self.media=assets::Batch::default();}
        if !settings {
            self.keys=Report::default();
            let mut retained=base.clone();
            retained.swatches=self.prefs.swatches.clone();
            retained.swatch_groups=self.prefs.swatch_groups.clone();
            self.prefs=retained;
        }
        if !colors{
            self.palette=Report::default();
            self.prefs.swatches=base.swatches.clone();
            self.prefs.swatch_groups=base.swatch_groups.clone();
        }
    }
    fn available(&self,base:&Preferences)->[bool;4]{
        [self.brushes.report.added>0 || self.brushes.report.brush.upgraded>0,
         self.palette.added>0 || self.prefs.swatch_groups!=base.swatch_groups,
         self.keys.added>0,self.media.report.added>0]
    }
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
                "匯入預覽（略過重複項目，更新核對相符的舊版 CSP 筆刷）",
                "导入预览（跳过重复项，更新核对相符的旧版 CSP 笔刷）",
                "プレビュー（重複は除外し、一致を確認した旧版の CSP ブラシを更新）",
                "Preview · skip duplicates and update verified older CSP brushes",
                "미리 보기 · 중복 항목은 제외하고 일치하는 이전 CSP 브러시 업데이트",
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
    choose_folder(h,tr(
        l,
        [
            "選擇要移入的匯出資料夾",
            "选择导出的文件夹",
            "書き出したフォルダーを選択",
            "Choose exported files folder",
            "내보낸 폴더 선택",
        ],
    ))
}
pub(crate) unsafe fn choose_folder(h:HWND,label:&str)->Option<PathBuf>{
    let init = CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED as u32);
    let title=wide(label);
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
        283,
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
    for (i, words) in [
        ["筆刷","画笔","ブラシ","Brushes","브러시"],
        ["色票","色板","カラーセット","Colours","색상"],
        ["快捷鍵與設定","快捷键与设置","キー・設定","Keys & settings","단축키 및 설정"],
        ["素材","素材","素材","Materials","소재"]
    ].into_iter().enumerate(){
        f.control(0x80, PART+i as i32, WS_TABSTOP | BS_AUTOCHECKBOX as u32,
            [12 + (i as u16)*91,106,90,20],tr(l,words));
    }
    f.control(
        0x81,
        NOTE,
        WS_TABSTOP | WS_VSCROLL | WS_BORDER | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32,
        [12, 131, 362, 111],
        "",
    );
    f.button(
        IDOK,
        [178, 251, 98, 21],
        tr(
            l,
            [
                "匯入所選項目",
                "导入所选项目",
                "選択項目を読み込む",
                "Import selected",
                "선택 항목 가져오기",
            ],
        ),
    );
    f.button(
        IDCANCEL,
        [281, 251, 93, 21],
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
    unsafe fn selected(&self,h:HWND)->[bool;4]{
        std::array::from_fn(|i|SendDlgItemMessageW(h,PART+i as i32,BM_GETCHECK,0,0)!=0)
    }
    unsafe fn refresh_selection(&self,h:HWND){
        let Some(plan)=self.plan.as_ref() else{return};
        let enabled=plan.available(&self.base);
        let selected=self.selected(h);
        for i in 0..4{enable(h,PART+i as i32,enabled[i]);}
        enable(h,IDOK,(0..4).any(|i|enabled[i]&&selected[i]));
        let empty=Report::default();
        let items=[&plan.keys,&plan.palette,&plan.brushes.report,&plan.media.report];
        let mask=[selected[2],selected[1],selected[0],selected[3]];
        let reports=std::array::from_fn(|i|if mask[i]{items[i]}else{&empty});
        caption(h,NOTE,&summary(self.lang,reports,plan.ignored,false,library_total(&self.dir),self.base.swatches.len()));
    }
    unsafe fn start(&mut self, h: HWND, root: PathBuf, local: bool) {
        self.plan = None;
        for i in 0..4{enable(h,PART+i,false);}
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
                for i in 0..4{
                    SendDlgItemMessageW(h,PART+i,BM_SETCHECK,1,0);
                    enable(h,PART+i,false);
                }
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
                id if (PART..PART+4).contains(&id)=>self.refresh_selection(h),
                IDOK if self.plan.is_some() => {
                    let pick=self.selected(h);
                    let plan=self.plan.as_mut().unwrap();
                    if !plan.available(&self.base).iter().zip(pick).any(|(ok,on)|*ok&&on){return 1}
                    plan.restrict(&self.base,pick);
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
                        self.plan = Some(plan);
                        self.refresh_selection(h);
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
