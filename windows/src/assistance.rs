//! User-controlled local rule packs. Indexing does not borrow the editor.
use super::*;
use knowledge::{ImportError, Stats, Store};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};
struct Worker {
    handle: thread::JoinHandle<Result<Stats, ImportError>>,
    abort: Arc<AtomicBool>,
    progress: Arc<AtomicU64>,
}
pub(super) struct Jobs {
    db: Store,
    worker: Option<Worker>,
}
impl Drop for Jobs {
    fn drop(&mut self) {
        if let Some(w) = &self.worker {
            w.abort.store(true, Ordering::Release)
        }
    }
}
impl Jobs {
    pub(super) fn new(dir: &Path) -> Self {
        Self {
            db: Store::new(dir.join("rules")),
            worker: None,
        }
    }
    pub(super) fn activate(&self) {
        knowledge::activate(Some(self.db.clone()))
    }
    pub(super) fn pending(&self) -> bool {
        self.worker.is_some()
    }
    fn import(&mut self, path: PathBuf) -> std::io::Result<()> {
        let abort = Arc::new(AtomicBool::new(false));
        let stop = abort.clone();
        let count = Arc::new(AtomicU64::new(0));
        let progress = count.clone();
        let db = self.db.clone();
        let handle = thread::Builder::new()
            .name("irism-rule-import".into())
            .spawn(move || {
                db.import(&path, |s| {
                    count.store(s.rules, Ordering::Release);
                    !stop.load(Ordering::Acquire)
                })
            })?;
        self.worker = Some(Worker {
            handle,
            abort,
            progress,
        });
        Ok(())
    }
    pub(super) fn label(&self, l: Lang) -> Option<String> {
        let w = self.worker.as_ref()?;
        if w.abort.load(Ordering::Acquire) {
            return Some(l.text("正在取消…", "キャンセル中…", "Cancelling…").into());
        }
        Some(format!(
            "{} {}  ·  Esc",
            l.text("索引規則", "索引作成", "Indexing rules"),
            w.progress.load(Ordering::Relaxed)
        ))
    }
}
impl App {
    pub(super) fn cancel_assistance(&mut self) {
        if let Some(w) = &self.assistance.worker {
            w.abort.store(true, Ordering::Release)
        }
    }
    pub(super) fn poll_assistance(&mut self, _h: HWND) -> bool {
        let Some(w) = &self.assistance.worker else {
            return false;
        };
        if !w.handle.is_finished() {
            return self.drag == Drag::Idle;
        }
        let w = self.assistance.worker.take().unwrap();
        let l = self.work.lang();
        match w.handle.join() {
            Ok(Ok(stats)) => {
                self.status = format!(
                    "{} {}",
                    l.text("已載入規則", "登録済みのルール", "Rules loaded"),
                    stats.rules
                )
            }
            Ok(Err(ImportError::Cancelled)) => {
                self.status = l.text("已取消", "キャンセルしました", "Cancelled").into()
            }
            Ok(Err(e)) => {
                self.status = format!(
                    "{} · {e}",
                    l.text(
                        "匯入失敗，舊規則保留",
                        "以前のルールを保持しました",
                        "Previous rules kept"
                    )
                )
            }
            Err(_) => {
                self.status = l
                    .text(
                        "背景處理未完成，畫稿未變更",
                        "処理できません。原稿は未変更です",
                        "Job failed. Artwork unchanged",
                    )
                    .into()
            }
        }
        true
    }
    pub(super) unsafe fn assistance_action(&mut self, h: HWND, id: &str) -> Result<(), String> {
        let l = self.work.lang();
        if id == "local.random" {
            self.work.prefs.automatic_ideas = !self.work.prefs.automatic_ideas;
            self.save_due = true;
            return Ok(());
        }
        if id == "local.cancel" {
            self.cancel_assistance();
            return Ok(());
        }
        if id == "local.info" {
            let s = self
                .assistance
                .db
                .stats()
                .map_err(|e| e.to_string())?
                .unwrap_or_default();
            let m=format!("{}  {}\n{}  {}\n\n{}\n\n{}",
            l.text("內建片語規則","内蔵表現ルール","Built-in phrase rules"),knowledge::builtin_count(),
            l.text("自訂規則","追加ルール","Custom rules"),s.rules,
            l.text("UTF-8 TSV，依序填入領域（scene 或 brush）、片語、替換詞。可再加必要詞、排除詞和優先權。以 Tab 分隔。",
                   "UTF-8 TSV の順番は区分（scene または brush）、表現、置換、必須語、除外語、優先度です。タブで区切ります。",
                   "UTF-8 TSV columns are domain (scene or brush), phrase, replacement, required context, excluded context and priority."),
            match l{ Lang::Zh=>"F2 在本機解析文字。畫稿和指令不會上傳。",Lang::ZhHans=>"F2 在本机解析文字。不会上传画稿和指令。",Lang::Ja=>"F2 は端末内で文章を解析します。原稿や文章を送信しません。",Lang::Ko=>"F2로 기기에서 문장을 분석합니다. 그림과 설명을 업로드하지 않습니다.",Lang::En=>"F2 interprets text locally. Your artwork and descriptions stay on this device."});
            let atlas = if let Some(db) = irism_core::reference::atlas::current() {
                let v = db.stats();
                let (pages, hits, faults) = db.usage();
                format!(
                    "{}  {}  ·  {:.2} GiB\n{}  {} / {} / {}",
                    l.text("機位案例", "視点の事例", "View measurements"),
                    v.cases,
                    v.measured as f64 / 1073741824.,
                    l.text(
                        "分區讀取／快取命中／錯誤",
                        "読込／キャッシュ命中／エラー",
                        "Blocks read / cache hits / errors"
                    ),
                    pages,
                    hits,
                    faults
                )
            } else {
                l.text(
                    "找不到完整機位資料庫，目前使用即時計算。",
                    "視点データが見つからないため、その場で計算します。",
                    "View atlas unavailable. Using live geometry.",
                )
                .into()
            };
            let transfers = irism_core::reference::atlas::current()
                .and_then(|db| {
                    db.light_stats().map(|k| {
                        let label = match l {
                            Lang::Zh => "受光樣本／壓縮量／讀取",
                            Lang::ZhHans => "受光样本／压缩量／读取",
                            Lang::En => "Light samples / compressed / reads",
                            Lang::Ja => "照明サンプル／圧縮後／読込",
                            Lang::Ko => "조명 표본 / 압축 / 읽기",
                        };
                        format!(
                            "\n{label}   {}  ·  {:.2} GiB  ·  {}",
                            k.samples,
                            k.compressed as f64 / 1073741824.,
                            db.light_reads()
                        )
                    })
                })
                .unwrap_or_default();
            msg(h, &format!("{m}\n\n{atlas}{transfers}"), MB_OK);
            return Ok(());
        }
        if self.assistance.pending() {
            return Ok(());
        }
        match id {
            "local.rules" => {
                let Some(path) = dialogs::choose_file(h, true, "Irism TSV\0*.tsv\0", "tsv", "")
                else {
                    return Ok(());
                };
                if msg(
                    h,
                    l.text(
                        "以這份 TSV 取代自訂規則包？內建規則會保留。",
                        "追加ルールを置換しますか？内蔵ルールは保持されます。",
                        "Replace custom rules? Built-in rules will remain.",
                    ),
                    MB_YESNO | MB_ICONQUESTION,
                ) != IDYES
                {
                    return Ok(());
                }
                self.assistance.import(path).map_err(|e| e.to_string())?
            }
            "local.clear"
                if msg(
                    h,
                    l.text(
                        "移除自訂索引？保留來源 TSV 和內建規則。",
                        "追加索引を削除しますか？元の TSV は保持されます。",
                        "Remove the custom index? The original TSV and built-in rules remain.",
                    ),
                    MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
                ) == IDYES =>
            {
                self.assistance.db.remove().map_err(|e| e.to_string())?;
                self.status = l
                    .text("使用內建規則", "内蔵ルールを使用", "Using built-in rules")
                    .into()
            }
            _ => (),
        }
        Ok(())
    }
    pub(super) fn assistance_menus(&self, menus: &mut Vec<Menu>) {
        let l = self.work.lang();
        let mut aids = Menu::new("aids", l.text("創作輔助", "制作アシスト", "Drawing aids"));
        let active = self.work.prefs.assists;
        let pending = self.assistance.pending();
        aids.mark(
            "assist",
            l.text(
                "啟用創作輔助",
                "制作アシストを有効化",
                "Enable drawing aids",
            ),
            active,
        );
        aids.mark(
            "local.random",
            l.text(
                "自動探索構思",
                "構想を自動探索",
                "Explore ideas automatically",
            ),
            self.work.prefs.automatic_ideas,
        )
        .enabled = active;
        if let Some(item) = menus
            .iter()
            .flat_map(|m| &m.items)
            .find(|i| i.key == "brush.adaptive")
        {
            aids.items.push(item.clone());
        }
        aids.add("desk.guide.pose_gallery", crate::reference_window::motion_library_title(l)).divider = true;
        let compose = aids.add(
            "scene.compose",
            l.text("文字構圖…", "文章で構図を作成…", "Compose from text…"),
        );
        compose.shortcut = "F2".into();
        compose.divider = true;
        compose.enabled = active;
        if pending {
            aids.add(
                "local.cancel",
                l.text("取消背景作業", "処理を中止", "Cancel background work"),
            )
            .shortcut = "Esc".into();
        }
        aids.add(
            "menu.scene",
            l.text(
                "3D 人偶、鏡頭與光源",
                "3D 人形・カメラ・光源",
                "Mannequin, camera and lighting",
            ),
        );
        // The brush is available on any editable raster, including opened files.
        // All other line tools and legacy effect controls stay in their submenu.
        if let Some(smart) = menus.iter_mut().find(|m| m.key == "cleanup")
            .and_then(|m| m.items.iter_mut().find(|item| item.key == "cleanup.smart"))
        {
            smart.title = self.local_cleanup_title().to_owned();
            let mut shortcut = smart.clone();
            shortcut.divider = true;
            aids.items.push(shortcut);
        }
        aids.add(
            "menu.flats",
            migration::tr(l, ["智慧鋪色", "智能铺色", "スマート下塗り", "Smart flats", "스마트 밑색"]),
        );
        aids.add(
            "menu.cleanup",
            migration::tr(l, ["線稿修正", "线稿修正", "線画修正", "Line corrections", "선화 보정"]),
        );
        let mut glaze = Menu::new(
            "value_light",
            l.text("藏色與光影", "明度と光", "Glaze and lighting"),
        );
        for key in [
            "tool.glaze",
            "glaze.add",
            "glaze.tune",
            "menu.glaze",
            "glaze.bake",
            "color.lock",
            "coach.colour",
        ] {
            if let Some(item) = menus.iter().flat_map(|m| &m.items).find(|i| i.key == key) {
                glaze.items.push(item.clone());
            }
        }
        aids.add("menu.value_light", &glaze.title);
        aids.add("values.study",l.text("明暗小稿…","明暗ラフ…","Value studies…"));
        aids.add(
            "coach.brush",
            l.text(
                "選筆建議與試畫…",
                "ブラシ選びと試し描き…",
                "Brush suggestions and trial…",
            ),
        );
        aids.add(
            "coach.colour",
            l.text(
                "光源、反光與試色…",
                "光源と反射光の試し塗り…",
                "Light and colour study…",
            ),
        );
        let mut rules = Menu::new(
            "knowledge",
            l.text("本機規則包", "ローカルルール", "Local rule pack"),
        );
        rules.add(
            "local.info",
            l.text(
                "規則與隱私說明…",
                "ルールとプライバシー…",
                "Rules and privacy…",
            ),
        );
        rules
            .add(
                "local.rules",
                l.text(
                    "匯入 TSV 規則…",
                    "TSV を読み込む…",
                    "Import rules from TSV…",
                ),
            )
            .enabled = !pending;
        rules
            .add(
                "local.clear",
                l.text("移除自訂索引…", "追加索引を削除…", "Remove custom index…"),
            )
            .enabled = !pending;
        aids.add("menu.knowledge", &rules.title).divider = true;
        if let Some(correct) = menus.iter().find(|g| g.key == "line_corrections") {
            let extra = correct.items.clone();
            if let Some(cleanup) = menus.iter_mut().find(|m| m.key == "cleanup") {
                for mut item in extra {
                    if !cleanup.items.iter().any(|i| i.key == item.key) {
                        item.divider = item.key == "line.foreground";
                        cleanup.items.push(item);
                    }
                }
            }
        }
        if let Some(filter) = menus.iter_mut().find(|g| g.key == "filter")
            && !filter.items.iter().any(|i| i.key == "menu.cleanup")
        {
            filter.add(
                "menu.cleanup",
                l.text("修正線稿", "線画修正", "Line adjustments"),
            );
        }
        if let Some(window) = menus.iter_mut().find(|g| g.key == "settings") {
            window.add("menu.aids", &aids.title).shortcut = "F7".into();
        }
        menus.extend([aids, glaze, rules]);
    }
}
