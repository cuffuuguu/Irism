//! Offline comparison never replaces a tab or writes to an input file.
use super::*;
use std::sync::Arc;

const PICK: i32 = 38300; // Three successive IDs for master, A, B.
const PATH: i32 = 38303;
const COMPARE: i32 = 38306;
const REPORT: i32 = 38307;
const STATUS: i32 = 38308;
const SAVE: i32 = 38309;
const FILTER: &str = "Irism (*.irsp)\0*.irsp\0";

fn form(l: Lang) -> Form {
    let mut f = Form::new(
        l.text(
            "離線合併團隊副本",
            "チームのコピーをオフラインで統合",
            "Merge team copies offline",
        ),
        424,
        308,
    );
    f.label(-1,[10,8,404,27],l.text(
        "選取未改動的母本和從它複製的兩份書稿。三者頁數與頁序須一致。只讀取已存檔內容，目前畫布不會變更。",
        "変更前の原稿と、そのコピーを2つ選択します。ページ数と順序は揃えてください。保存済みの内容だけを読み込み、現在のキャンバスは変更しません。",
        "Choose the unchanged master and two copies made from it. Keep the same page count and order. Only saved files are read. Open canvases stay unchanged."));
    for (i, label) in [
        l.text("母本…", "原稿…", "Master…"),
        l.text("副本 A…", "コピー A…", "Copy A…"),
        l.text("副本 B…", "コピー B…", "Copy B…"),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 37 + 23 * i as u16;
        f.button(PICK + i as i32, [10, y, 80, 18], label);
        f.control(
            0x82,
            PATH + i as i32,
            0x4080,
            [97, y + 3, 316, 14],
            l.text("尚未選取", "未選択", "Not selected"),
        );
    }
    f.button(
        COMPARE,
        [10, 108, 80, 18],
        l.text("比對頁面", "ページを比較", "Compare"),
    );
    f.label(STATUS, [97, 106, 317, 25], "");
    f.control(
        0x83,
        REPORT,
        WS_BORDER | WS_TABSTOP | WS_VSCROLL | WS_HSCROLL | LBS_NOINTEGRALHEIGHT as u32,
        [10, 134, 404, 105],
        "",
    );
    f.label(-1,[10,244,404,29],l.text(
        "同頁有不同修改時，A 保留原頁次，B 追加到書末。請於交稿前核對兩版。合併結果只可另存為新檔。",
        "同じページに異なる変更がある場合、A を元の位置に残し、B を末尾に追加します。入稿前に両方を確認してください。新規ファイルにのみ保存します。",
        "For conflicts, A stays in place and B is appended at the end. Review both before delivery. The merged book can only be saved to a new file."));
    f.button(
        SAVE,
        [202, 279, 132, 19],
        l.text("另存合併書稿…", "統合版を新規保存…", "Save merged book as…"),
    );
    f.button(
        IDCANCEL,
        [339, 279, 75, 19],
        l.text("關閉", "閉じる", "Close"),
    );
    f
}

fn issue(l: Lang, error: TeamIssue) -> String {
    match error {
        TeamIssue::DifferentMaster => l.text(
            "文件識別碼不同。請選擇同一母本的原生副本。",
            "同じ原稿から作成したコピーを選択してください。",
            "The document IDs differ. Select native copies of the same master.",
        ),
        TeamIssue::OlderCopy => l.text(
            "副本版本早於母本。請選擇分工前的母本。",
            "コピーが原稿より古いため、分担前の原稿を選択してください。",
            "A copy predates the master. Select the original before edits.",
        ),
        TeamIssue::PageStructure => l.text(
            "頁數或頁序不同。請先對齊三份書稿的頁面。",
            "ページ数または順序が異なります。先に揃えてください。",
            "Page count or order differs. Align all three books first.",
        ),
        TeamIssue::Settings => l.text(
            "全書設定衝突或色彩描述檔不同。請先統一。",
            "作品設定またはカラープロファイルを揃えてください。",
            "Resolve conflicting book settings or colour profiles first.",
        ),
        TeamIssue::PageLimit => l.text(
            "保留雙份會超過頁數上限。請先分冊。",
            "両方を残すとページ上限を超えます。分冊してください。",
            "Keeping both versions exceeds the page limit. Split the book first.",
        ),
        TeamIssue::TileLimit => l.text(
            "合併結果超過文件容量。請先分冊。",
            "統合版が容量制限を超えます。分冊してください。",
            "The merged file exceeds document limits. Split the book first.",
        ),
    }
    .into()
}

fn read_native(path: &Path) -> io::Result<Snapshot> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(irism_core::LIMIT as u64 + 1)
        .read_to_end(&mut bytes)?;
    Ok(Engine::decode(&bytes)?.doc().clone())
}

fn compare(paths: &[PathBuf; 3], l: Lang) -> Result<Arc<TeamMerge>, String> {
    let read =
        |i: usize| read_native(&paths[i]).map_err(|e| format!("{} · {e}", paths[i].display()));
    let master = read(0)?;
    let a = read(1)?;
    let b = read(2)?;
    TeamMerge::compare(&master, &a, &b)
        .map(Arc::new)
        .map_err(|e| issue(l, e))
}

enum Finished {
    Compared(Arc<TeamMerge>),
    Saved(PathBuf),
}

struct TeamDialog<'a> {
    l: Lang,
    reserved: &'a dyn Fn(&Path) -> bool,
    paths: [PathBuf; 3],
    ready: Option<Arc<TeamMerge>>,
    worker: Option<thread::JoinHandle<Result<Finished, String>>>,
    saving: bool,
}

impl App {
    pub(crate) unsafe fn merge_offline(&mut self, h: HWND) -> Result<(), String> {
        let l = self.work.lang();
        let mut panel = TeamDialog {
            l,
            reserved: &|path| self.copy_name_reserved(path),
            paths: Default::default(),
            ready: None,
            worker: None,
            saving: false,
        };
        form(l).show(h, self.painter(), &mut panel)?;
        Ok(())
    }
}

impl TeamDialog<'_> {
    unsafe fn refresh(&self, h: HWND) {
        let idle = self.worker.is_none();
        for i in 0..3 {
            enable(h, PICK + i, idle);
        }
        enable(
            h,
            COMPARE,
            idle && self.paths.iter().all(|p| !p.as_os_str().is_empty()),
        );
        enable(h, SAVE, idle && self.ready.is_some());
        enable(h, IDCANCEL, !self.saving);
    }
    unsafe fn reset(&mut self, h: HWND) {
        self.ready = None;
        SendMessageW(GetDlgItem(h, REPORT), LB_RESETCONTENT, 0, 0);
        caption(h, STATUS, "");
        self.refresh(h);
    }
    unsafe fn report(&mut self, h: HWND, plan: Arc<TeamMerge>) {
        let l = self.l;
        let list = GetDlgItem(h, REPORT);
        let mut conflicts = 0;
        let mut first = None;
        let book = plan.result();
        for (i, decision) in plan.pages().iter().enumerate() {
            let number = book.book_number(i).unwrap();
            let action = match decision {
                TeamPage::Unchanged => l.text("未改動", "変更なし", "Unchanged").to_owned(),
                TeamPage::Identical => l
                    .text(
                        "雙方相同修改，保留一頁",
                        "同一の変更を1枚に統合",
                        "Same edit on both, kept once",
                    )
                    .to_owned(),
                TeamPage::A => l.text("採用 A", "A を採用", "Use A").to_owned(),
                TeamPage::B => l.text("採用 B", "B を採用", "Use B").to_owned(),
                TeamPage::Conflict { alternate } => {
                    conflicts += 1;
                    first.get_or_insert(i);
                    let b = book.book_number(*alternate).unwrap();
                    format!(
                        "{}   A → {number}    B → {b}",
                        l.text("衝突", "競合", "Conflict")
                    )
                }
            };
            let mut labels = book.sheet(i).unwrap().label().to_owned();
            if let TeamPage::Conflict { alternate } = decision {
                labels.push_str("   /   ");
                labels.push_str(book.sheet(*alternate).unwrap().label());
            }
            let row = wide(&format!("{number:03}      {action}      {labels}"));
            SendMessageW(list, LB_ADDSTRING, 0, row.as_ptr() as isize);
        }
        if let Some(i) = first {
            SendMessageW(list, LB_SETCURSEL, i, 0);
        }
        let summary = format!(
            "{}  {}     ·     {}  {conflicts}",
            l.text("合併頁數", "統合ページ数", "Merged pages"),
            book.page_count(),
            l.text("衝突頁", "競合", "Conflicts")
        );
        caption(h, STATUS, &summary);
        self.ready = Some(plan);
    }
    unsafe fn poll(&mut self, h: HWND) {
        if !self.worker.as_ref().is_some_and(|job| job.is_finished()) {
            return;
        }
        let job = self.worker.take().unwrap();
        self.saving = false;
        match job.join() {
            Ok(Ok(Finished::Compared(plan))) => self.report(h, plan),
            Ok(Ok(Finished::Saved(path))) => {
                let done = self.l.text(
                    "已另存合併書稿",
                    "統合版を保存しました",
                    "Merged book saved",
                );
                caption(h, STATUS, done);
                msg(
                    h,
                    &format!("{done}\n{}", path.display()),
                    MB_ICONINFORMATION,
                );
            }
            Ok(Err(e)) => {
                caption(h, STATUS, &e);
                msg(h, &e, MB_ICONWARNING);
            }
            Err(_) => caption(
                h,
                STATUS,
                self.l
                    .text("作業中斷", "処理が中断しました", "Operation interrupted"),
            ),
        }
        self.refresh(h);
    }
    unsafe fn command(&mut self, h: HWND, id: i32) -> Result<(), String> {
        if id == IDCANCEL {
            if !self.saving {
                EndDialog(h, 0);
            }
            return Ok(());
        }
        if self.worker.is_some() {
            return Ok(());
        }
        let l = self.l;
        if (PICK..PICK + 3).contains(&id) {
            let Some(path) = dialogs::pick_file(h, true, FILTER, "irsp", "", false) else {
                return Ok(());
            };
            let index = (id - PICK) as usize;
            if self
                .paths
                .iter()
                .enumerate()
                .any(|(i, p)| i != index && p == &path)
            {
                return Err(l
                    .text(
                        "請分別選取三個檔案。",
                        "別々の3ファイルを選択してください。",
                        "Choose three different files.",
                    )
                    .into());
            }
            caption(h, PATH + id - PICK, &path.to_string_lossy());
            self.paths[index] = path;
            self.reset(h);
        } else if id == COMPARE {
            self.reset(h);
            let paths = self.paths.clone();
            self.worker = Some(
                thread::Builder::new()
                    .name("irism-team-compare".into())
                    .spawn(move || compare(&paths, l).map(Finished::Compared))
                    .map_err(|e| e.to_string())?,
            );
            caption(
                h,
                STATUS,
                l.text("正在比對頁面…", "比較中…", "Comparing pages…"),
            );
        } else if id == SAVE
            && let Some(plan) = self.ready.clone()
        {
            let Some(path) = dialogs::pick_file(h, false, FILTER, "irsp", "merged.irsp", false)
            else {
                return Ok(());
            };
            if (self.reserved)(&path) || path.try_exists().map_err(|e| e.to_string())? {
                return Err(l
                    .text(
                        "檔名已使用，請另選新檔名。",
                        "別の新しいファイル名を選択してください。",
                        "Choose an unused file name.",
                    )
                    .into());
            }
            self.worker = Some(
                thread::Builder::new()
                    .name("irism-team-save".into())
                    .spawn(move || {
                        plan.save_new(&path).map_err(|e| e.to_string())?;
                        Ok(Finished::Saved(path))
                    })
                    .map_err(|e| e.to_string())?,
            );
            self.saving = true;
            caption(
                h,
                STATUS,
                l.text("正在儲存新書稿…", "保存中…", "Saving the new book…"),
            );
        }
        self.refresh(h);
        Ok(())
    }
}
impl Panel for TeamDialog<'_> {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, _: LPARAM) -> isize {
        match m {
            WM_INITDIALOG => {
                self.refresh(h);
                SendMessageW(GetDlgItem(h, REPORT), LB_SETHORIZONTALEXTENT, 2600, 0);
                SetTimer(h, 1, 80, None);
            }
            WM_TIMER => self.poll(h),
            WM_CLOSE => {
                if !self.saving {
                    EndDialog(h, 0);
                }
            }
            WM_COMMAND => {
                if let Err(e) = self.command(h, w as u16 as i32) {
                    msg(h, &e, MB_ICONWARNING);
                }
            }
            _ => return 0,
        }
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compare_three_saved_projects_and_roundtrip_without_changing_inputs() {
        let mut master = Engine::new(5, 7, 1).unwrap();
        assert!(master.add_page(false));
        let mut a = Engine::decode(&master.doc().encode()).unwrap();
        let mut b = Engine::decode(&master.doc().encode()).unwrap();
        assert!(a.rename("A on second"));
        assert!(b.switch_page(0));
        assert!(b.rename("B on first"));
        let dir = std::env::temp_dir().join(format!("irism-team-test-{}", master.doc().id()));
        std::fs::create_dir(&dir).unwrap();
        let paths = ["母本.irsp", "A.irsp", "B.irsp"].map(|name| dir.join(name));
        let docs = [master.doc(), a.doc(), b.doc()];
        for (doc, path) in docs.iter().zip(&paths) {
            doc.save(path).unwrap();
        }
        let plan = compare(&paths, Lang::En).unwrap();
        assert_eq!(plan.pages(), &[TeamPage::B, TeamPage::A]);
        for (doc, path) in docs.iter().zip(&paths) {
            assert_eq!(
                plan.save_new(path).unwrap_err().kind(),
                io::ErrorKind::AlreadyExists
            );
            assert_eq!(std::fs::read(path).unwrap(), doc.encode());
        }
        let dest = dir.join("合併.irsp");
        plan.save_new(&dest).unwrap();
        let result = read_native(&dest).unwrap();
        assert_eq!(result.sheet(0).unwrap().current().name, "B on first");
        assert_eq!(result.sheet(1).unwrap().current().name, "A on second");
        for path in paths {
            std::fs::remove_file(path).unwrap();
        }
        std::fs::remove_file(dest).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn hidden_merge_dialog_lists_conflicts_before_enabling_save() {
        let mut master = Engine::new(8, 8, 1).unwrap();
        assert!(master.add_page(false));
        let mut a = Engine::decode(&master.doc().encode()).unwrap();
        let mut b = Engine::decode(&master.doc().encode()).unwrap();
        assert!(a.rename("A"));
        assert!(b.rename("B"));
        let plan = Arc::new(TeamMerge::compare(master.doc(), a.doc(), b.doc()).unwrap());
        for l in [Lang::Zh, Lang::ZhHans, Lang::Ja, Lang::En, Lang::Ko] {
            let mut dialog = TeamDialog {
                l,
                reserved: &|_| false,
                paths: Default::default(),
                ready: None,
                worker: None,
                saving: false,
            };
            unsafe {
                test_form(form(l), &mut dialog, l != Lang::En, |h, ctx| {
                    assert_eq!(IsWindowEnabled(GetDlgItem(h, SAVE)), 0);
                    assert_eq!(IsWindowEnabled(GetDlgItem(h, COMPARE)), 0);
                    let mut d = ctx.panel.borrow_mut();
                    d.report(h, plan.clone());
                    d.refresh(h);
                    assert_ne!(IsWindowEnabled(GetDlgItem(h, SAVE)), 0);
                    assert_eq!(SendMessageW(GetDlgItem(h, REPORT), LB_GETCOUNT, 0, 0), 2);
                    assert_eq!(SendMessageW(GetDlgItem(h, REPORT), LB_GETCURSEL, 0, 0), 1);
                    d.reset(h);
                    assert_eq!(IsWindowEnabled(GetDlgItem(h, SAVE)), 0);
                    assert_eq!(SendMessageW(GetDlgItem(h, REPORT), LB_GETCOUNT, 0, 0), 0);
                });
            }
        }
    }
}
