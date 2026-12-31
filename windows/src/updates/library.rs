//! Library consent belongs to the local data generation, independently of
//! the update preference, workspace, portable install path and RC number.
use super::{
    Error, Lang, Menu, Path, PathBuf, Result,
    atlas::{self, Progress},
    fs, thread, tr,
};
use crate::publishing::{Form, Panel};
use irism_core::reference::atlas::{Catalog, activate};
use std::sync::{Arc, OnceLock, atomic::Ordering};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::*,
};

const ACTION: &str = "updates.reference";

const DOWNLOAD: i32 = 31;
struct Consent;
impl Panel for Consent {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, _: LPARAM) -> isize {
        match (m, (w & 65535) as i32) {
            (WM_COMMAND, DOWNLOAD) if w >> 16 == BN_CLICKED as usize => {
                EndDialog(h, 1);
                1
            }
            (WM_COMMAND, IDCANCEL | IDOK) | (WM_CLOSE, _) => {
                EndDialog(h, 0);
                1
            }
            _ => 0,
        }
    }
}
fn title(l: Lang) -> &'static str {
    tr(
        l,
        [
            "光影與姿勢參考庫",
            "光影与姿势参考库",
            "光とポーズの資料集",
            "Lighting and pose library",
            "빛과 포즈 자료실",
        ],
    )
}
fn prompt(l: Lang, guide: bool) -> Form {
    let mut f = Form::new(title(l), 356, 165);
    f.label(
        10,
        [14, 11, 328, 16],
        tr(
            l,
            [
                "選用下載     8.43 GB     GitHub",
                "可选下载     8.43 GB     GitHub",
                "任意のダウンロード     8.43 GB     GitHub",
                "Optional download     8.43 GB     GitHub",
                "선택 다운로드     8.43 GB     GitHub",
            ],
        ),
    );
    f.label(11, [14, 31, 328, 31], tr(l, [
        "為構圖加入更多光影和人偶姿勢參考。略過後仍可離線繪圖，也能用文字設定人偶姿勢。",
        "为构图添加更多光影和人偶姿势参考。跳过后仍可离线绘画，也能用文字设置人偶姿势。",
        "構図を考えるときに使える光の当たり方や人形のポーズの資料を追加します。スキップしても、描画と文章によるポーズ提案はオフラインで使えます。",
        "Adds lighting and pose references for composition. Drawing and text-to-pose still work offline if you skip this download.",
        "구도를 잡을 때 참고할 빛과 인체 모형 자세 자료를 추가합니다. 건너뛰어도 오프라인에서 그림을 그리고 글로 포즈를 지정할 수 있습니다.",
    ]));
    f.label(13, [14, 66, 328, 27], if guide { tr(l, [
        "同意後立即在背景下載。接著就能設定筆壓和快捷鍵，不必等待下載完成。",
        "同意后立即在后台下载。接着就能设置笔压和快捷键，不必等待下载完成。",
        "ダウンロードを始めると、バックグラウンドで取得しながら筆圧とショートカットを設定できます。",
        "Start the download now, then set up pen pressure and shortcuts while it runs in the background.",
        "다운로드를 시작하면 백그라운드에서 받는 동안 필압과 단축키를 설정할 수 있습니다.",
    ]) } else { tr(l,[
        "同意後立即在背景下載，完成驗證後才會啟用。下載期間可繼續繪圖。",
        "同意后立即在后台下载，完成验证后才会启用。下载期间可继续绘画。",
        "ダウンロード中も描画できます。資料はすべてのデータを検証した後に利用できます。",
        "Keep drawing while the download runs in the background. The library is enabled only after verification.",
        "다운로드 중에도 계속 그릴 수 있습니다. 모든 자료의 검증이 끝난 후에만 사용할 수 있습니다.",
    ]) });
    f.label(12, [14, 96, 328, 29], tr(l, [
        "可在「說明」暫停或續傳。略過後不再詢問，日後可從同一選單下載。",
        "可在“帮助”暂停或续传。跳过后不再询问，日后可从同一菜单下载。",
        "「ヘルプ」から一時停止・再開できます。スキップすると次回から確認しません。後から同じメニューで取得できます。",
        "Pause or resume from Help. If you skip, we won’t ask again. You can download it later from the same menu.",
        "도움말에서 일시 정지하거나 이어받을 수 있습니다. 건너뛰면 다시 묻지 않으며 나중에 같은 메뉴에서 받을 수 있습니다.",
    ]));
    // Skip is the first tab stop. A default Enter, Escape or window close
    // cannot opt the user into the transfer.
    f.button(
        IDCANCEL,
        [129, 132, 71, 21],
        tr(l, ["略過", "跳过", "スキップ", "Skip", "건너뛰기"]),
    );
    f.button(
        DOWNLOAD,
        [207, 132, 135, 21],
        tr(
            l,
            [
                "同意並下載",
                "同意并下载",
                "同意してダウンロード",
                "Agree and download",
                "동의하고 다운로드",
            ],
        ),
    );
    f
}

#[derive(Copy, Clone, Debug, PartialEq)]
enum State {
    Offer,
    Running,
    Paused,
    Ready,
    Failed(Error),
}
pub(super) struct Library {
    folder: PathBuf,
    state: State,
    progress: Arc<Progress>,
    finished: Arc<OnceLock<bool>>,
    job: Option<thread::JoinHandle<Result<Catalog>>>,
}
impl Library {
    pub(super) fn new(dir: &Path) -> Self {
        let folder = dir.parent().unwrap_or(dir).join("Reference/data1");
        Self {
            folder,
            state: State::Offer,
            progress: Arc::default(),
            finished: Arc::default(),
            job: None,
        }
    }
    fn choice(&self) -> PathBuf {
        self.folder.join("choice-v1")
    }
    fn remember(&self, value: &str) -> Result<()> {
        fs::create_dir_all(&self.folder).map_err(|_| Error::Disk)?;
        fs::write(self.choice(), value).map_err(|_| Error::Disk)
    }
    fn start(&mut self) {
        self.start_with(atlas::fetch);
    }
    fn start_with(
        &mut self,
        transfer: impl FnOnce(&Path, &Progress) -> Result<Catalog> + Send + 'static,
    ) {
        if self.job.is_some() || self.state == State::Ready {
            return;
        }
        if self.remember("running").is_err() {
            self.state = State::Failed(Error::Disk);
            return;
        }
        self.progress = Arc::default();
        self.finished = Arc::default();
        let finished = self.finished.clone();
        let p = self.progress.clone();
        let path = self.folder.clone();
        self.job = thread::Builder::new()
            .name("github-reference".into())
            .spawn(move || {
                let result = transfer(&path, &p);
                let _ = finished.set(result.is_ok());
                result
            })
            .ok();
        self.state = if self.job.is_some() {
            State::Running
        } else {
            let _ = self.remember("paused");
            State::Failed(Error::Disk)
        };
    }
    fn pause(&mut self) {
        self.progress.stop.store(true, Ordering::Release);
        self.state = if self.remember("paused").is_ok() {
            State::Paused
        } else {
            State::Failed(Error::Disk)
        };
    }
    fn offer(&mut self, yes: bool) {
        if yes {
            self.start()
        } else if self.remember("skip").is_err() {
            self.state = State::Failed(Error::Disk)
        } else {
            self.state = State::Offer
        }
    }
    pub(super) fn startup(
        &mut self,
        installed: bool,
        interactive: bool,
        ask: impl FnOnce() -> bool,
    ) {
        if installed {
            self.state = State::Ready;
            return;
        }
        if let Some(c) = atlas::open(&self.folder) {
            activate(Some(c));
            self.state = State::Ready;
            return;
        }
        match fs::read_to_string(self.choice()).as_deref() {
            Ok("skip") => {}
            Ok("running") if interactive => self.start(),
            Ok("paused" | "running" | "ready") => self.state = State::Paused,
            _ if interactive => self.offer(ask()),
            _ => {}
        }
    }
    pub(super) fn poll(&mut self, l: Lang) -> Option<String> {
        if !self.job.as_ref().is_some_and(|j| j.is_finished()) {
            return None;
        }
        let result = self.job.take()?.join().unwrap_or(Err(Error::Disk));
        if self.progress.stop.load(Ordering::Acquire) {
            return Some(self.status(l));
        }
        // A guide can remain open long after transfer completes. Recheck
        // the verified marker and the local files before making them live.
        match result.and_then(|_| atlas::open(&self.folder).ok_or(Error::Untrusted)) {
            Ok(c) => {
                activate(Some(c));
                self.state = State::Ready;
                let _ = self.remember("ready");
            }
            Err(e) => {
                self.state = State::Failed(e);
                let _ = self.remember("paused");
            }
        }
        Some(self.status(l))
    }
    fn status(&self, l: Lang) -> String {
        let text = match self.state {
            State::Ready => tr(l, ["已就緒", "已就绪", "利用可能", "Ready", "준비됨"]),
            State::Offer => tr(
                l,
                ["下載…", "下载…", "ダウンロード…", "Download…", "다운로드…"],
            ),
            State::Running => tr(l, ["暫停", "暂停", "一時停止", "Pause", "일시 중지"]),
            State::Paused => tr(l, ["續傳", "续传", "再開", "Resume", "이어받기"]),
            State::Failed(Error::Disk) => tr(
                l,
                [
                    "請檢查剩餘空間與寫入權限",
                    "请检查剩余空间和写入权限",
                    "空き容量と書込権限を確認",
                    "Check free space and folder permissions",
                    "남은 공간 및 쓰기 권한 확인",
                ],
            ),
            State::Failed(Error::Untrusted) => tr(
                l,
                [
                    "驗證失敗",
                    "验证失败",
                    "検証に失敗しました",
                    "Verification failed",
                    "검증 실패",
                ],
            ),
            State::Failed(_) => tr(
                l,
                [
                    "連線中斷",
                    "连接中断",
                    "接続が切れました",
                    "Connection interrupted",
                    "연결 끊김",
                ],
            ),
        };
        let suffix = match self.state {
            State::Running | State::Paused => format!(
                "  {}%",
                self.progress.verified.load(Ordering::Acquire) * 100 / atlas::TOTAL
            ),
            State::Offer => "  8.43 GB".to_owned(),
            _ => String::new(),
        };
        format!("{}   ·   {text}{suffix}", title(l))
    }
    pub(super) fn menu(&self, m: &mut Menu, l: Lang) {
        let s = self.status(l);
        if matches!(self.state, State::Failed(_)) {
            m.add("updates.reference.issue", &s).enabled = false;
        }
        let label = if matches!(self.state, State::Failed(_)) {
            tr(
                l,
                [
                    "重試下載…",
                    "重试下载…",
                    "再試行…",
                    "Retry download…",
                    "다운로드 다시 시도…",
                ],
            )
        } else {
            &s
        };
        let item = m.add(ACTION, label);
        item.enabled =
            self.state != State::Ready && (self.state == State::Running || self.job.is_none());
        item.divider = true;
    }
}
impl Drop for Library {
    fn drop(&mut self) {
        self.progress.stop.store(true, Ordering::Release)
    }
}

impl super::Updater {
    pub(crate) fn guide_progress(&self, l: Lang) -> crate::onboarding::LibraryTitle {
        let lib = &self.library;
        if lib.state != State::Running {
            return Default::default();
        }
        // Modal setup owns App for the whole dialog. Observe the worker's
        // read-only counters without borrowing App again from a window proc.
        let progress = lib.progress.clone();
        let finished = lib.finished.clone();
        crate::onboarding::LibraryTitle::new(move || {
            if progress.stop.load(Ordering::Acquire) {
                return tr(
                    l,
                    [
                        "參考庫已暫停",
                        "参考库已暂停",
                        "資料の取得を一時停止",
                        "Library paused",
                        "자료 다운로드 일시 중지",
                    ],
                )
                .into();
            }
            match finished.get().copied() {
                Some(true) => tr(
                    l,
                    [
                        "參考庫下載完成",
                        "参考库下载完成",
                        "資料の取得完了",
                        "Library downloaded",
                        "자료 다운로드 완료",
                    ],
                )
                .into(),
                Some(false) => tr(
                    l,
                    [
                        "下載中斷，可從「說明」重試",
                        "下载中断，可从“帮助”重试",
                        "取得中断。「ヘルプ」で再試行",
                        "Download stopped. Retry from Help.",
                        "다운로드 중단. 도움말에서 재시도",
                    ],
                )
                .into(),
                None => {
                    let n = progress.verified.load(Ordering::Acquire).min(atlas::TOTAL);
                    if n == atlas::TOTAL {
                        return tr(
                            l,
                            [
                                "正在驗證參考庫",
                                "正在验证参考库",
                                "資料を検証中",
                                "Verifying library",
                                "자료 검증 중",
                            ],
                        )
                        .into();
                    }
                    let label = tr(
                        l,
                        [
                            "參考庫下載中",
                            "参考库下载中",
                            "資料をダウンロード中",
                            "Downloading library",
                            "자료 다운로드 중",
                        ],
                    );
                    format!("{label}  {}%", n * 100 / atlas::TOTAL)
                }
            }
        })
    }
    pub(crate) fn home_progress(&self) -> String {
        let a = &self.library;
        match a.state {
            State::Running => format!(
                "{}%",
                a.progress.verified.load(Ordering::Acquire) * 100 / atlas::TOTAL
            ),
            State::Failed(_) => "!".into(),
            State::Paused => "Ⅱ".into(),
            _ => String::new(),
        }
    }
    pub(crate) unsafe fn library_start(
        &mut self,
        h: HWND,
        l: Lang,
        interactive: bool,
        guide: bool,
    ) {
        let installed =
            irism_core::reference::atlas::current().is_some_and(|v| v.light_stats().is_some());
        self.library.startup(installed, interactive, || {
            prompt(l, guide).show(h, true, &mut Consent) == Ok(1)
        });
    }
    pub(crate) unsafe fn library_command(&mut self, id: &str, h: HWND, l: Lang) -> Option<String> {
        if id != ACTION {
            return None;
        }
        let a = &mut self.library;
        match a.state {
            State::Running => a.pause(),
            State::Offer | State::Failed(_) => {
                a.offer(prompt(l, false).show(h, true, &mut Consent) == Ok(1))
            }
            State::Paused => a.start(),
            State::Ready => {}
        }
        Some(a.status(l))
    }
}
