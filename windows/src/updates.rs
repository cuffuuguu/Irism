//! GitHub releases and the optional reference library have separate consent.
use super::{Lang, Menu, migration::tr, wide};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
mod atlas;
pub(super) mod document;
mod github;
mod install;
mod library;
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
struct Version([u16; 3]);
impl Version {
    fn current() -> Self {
        Self::parse(env!("IRISM_VERSION")).expect("checked by build.rs")
    }
    fn parse(input: &str) -> Option<Self> {
        let mut parts = input.split('.');
        let mut nums = [0; 3];
        for n in &mut nums {
            let p = parts.next()?;
            if (p.len() > 1 && p.starts_with('0')) || !p.bytes().all(|c| c.is_ascii_digit()) {
                return None;
            }
            *n = p.parse().ok()?;
        }
        parts.next().is_none().then_some(Self(nums))
    }
}
impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0[0], self.0[1], self.0[2])
    }
}
#[derive(Debug, Eq, PartialEq, Clone, Copy)]
enum Error {
    Network,
    Untrusted,
    Missing,
    Full,
    Disk,
}
type Result<T> = std::result::Result<T, Error>;
const CHECK: &str = "updates.check";
const AUTO: &str = "updates.auto";
const QUEUE: &str = "updates.queue";
const CANCEL: &str = "updates.cancel";
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum State {
    Idle,
    Checking,
    CheckingOnce { joined: bool },
    NoNewRelease,
    Current,
    Found(Version),
    Downloading(Version),
    Queued(Version),
    Failed(Error),
    Updated,
}
pub(super) struct Updater {
    library: library::Library,
    candidate: Option<github::Candidate>,
    stop: Arc<AtomicBool>,
    preference: PathBuf,
    enabled: bool,
    active: bool,
    job: Option<thread::JoinHandle<Result<Option<github::Candidate>>>>,
    state: State,
    last: Option<Instant>,

}
pub(super) fn installer_entry() -> bool {
    install::entry()
}
impl Updater {
    pub(super) fn new(dir: &Path) -> Self {
        let preference = dir.join("github-updates-v1.txt");
        let enabled = fs::read(&preference).is_ok_and(|v| v == b"on");
        Self {
            library: library::Library::new(dir),
            candidate: None,
            stop: Arc::default(),
            preference,
            enabled,
            active: false,
            job: None,
            state: State::Idle,
            last: None,

        }
    }
    pub(super) fn startup(&mut self, separate: bool) {
        self.active = !separate && install::supported();
        if !self.active {
            return;
        }
        install::cleanup();
        if let Some(ok) = install::outcome() {
            self.state = if ok {
                State::Updated
            } else {
                State::Failed(Error::Disk)
            };
            self.last = Some(Instant::now());
        } else if self.enabled {
            self.check();
        }
    }
    fn check(&mut self) {
        if self.job.is_some() || matches!(self.state, State::Queued(_)) {
            return;
        }
        self.last = Some(Instant::now());
        let latest = github::latest;

        self.job = thread::Builder::new()
            .name("github-release".into())
            .spawn(move || latest(Version::current()))
            .ok();
        self.state = if self.job.is_some() {
            State::Checking
        } else {
            State::Failed(Error::Network)
        };
    }
    fn receive(&mut self, result: Result<Option<github::Candidate>>) {
        let prepared = matches!(self.state, State::Downloading(_));
        let once = matches!(self.state, State::CheckingOnce { .. });
        self.candidate = None;
        self.state = match result {
            Ok(Some(c)) => {
                let version = c.version;
                self.candidate = Some(c);
                if prepared {
                    State::Queued(version)
                } else if self.active && (self.enabled || once) {
                    return self.prepare();
                } else {
                    State::Found(version)
                }
            }
            Ok(None) | Err(Error::Missing) if once => State::NoNewRelease,
            Ok(None) => State::Current,
            Err(e) => State::Failed(e),
        }
    }
    fn prepare(&mut self) {
        let Some(candidate) = self.candidate.clone() else {
            self.check();
            return;
        };
        let v = candidate.version;
        self.stop = Arc::default();
        let stop = self.stop.clone();
        let prepare = install::prepare;

        self.job = thread::Builder::new()
            .name("github-update-cache".into())
            .spawn(move || {
                prepare(&candidate, &stop)?;
                Ok(Some(candidate))
            })
            .ok();
        self.state = if self.job.is_some() {
            State::Downloading(v)
        } else {
            State::Failed(Error::Disk)
        };
    }
    fn cancel(&mut self) {
        if let State::CheckingOnce { joined } = self.state {
            // Withdraw this download only. An existing manual metadata
            // lookup may finish, but cannot start a download on its own.
            if joined && !self.enabled {
                self.state = State::Checking;
            } else {
                self.job = None;
                self.state = State::Idle;
            }
            self.last = Some(Instant::now());
            return;
        }
        if let State::Downloading(v) | State::Queued(v) = self.state {
            self.stop.store(true, Ordering::Release);
            self.job = None;
            self.state = State::Found(v);
            self.last = Some(Instant::now());
        }
    }
    pub(super) fn poll(&mut self, l: Lang) -> Option<String> {
        if let Some(note) = self.library.poll(l) {
            return Some(note);
        }
        if self.active
            && self.enabled
            && self
                .last
                .is_some_and(|t| t.elapsed() >= Duration::from_secs(86400))
        {
            self.check()
        }
        if !self.job.as_ref().is_some_and(|j| j.is_finished()) {
            return None;
        }
        let j = self.job.take()?;
        self.receive(j.join().unwrap_or(Err(Error::Network)));
        Some(self.status(l))
    }
    fn status(&self, l: Lang) -> String {
        let text = match self.state {
            State::Idle => tr(
                l,
                [
                    "檢查 GitHub 更新",
                    "检查 GitHub 更新",
                    "GitHub で更新を確認",
                    "Check GitHub for updates",
                    "GitHub 업데이트 확인",
                ],
            ),
            State::CheckingOnce { .. } => document::checking(l),
            State::NoNewRelease => document::no_release(l),
            State::Checking => tr(
                l,
                [
                    "正在檢查 GitHub…",
                    "正在检查 GitHub…",
                    "GitHub を確認中…",
                    "Checking GitHub…",
                    "GitHub 확인 중…",
                ],
            ),
            State::Current => tr(
                l,
                [
                    "已是最新版本",
                    "已是最新版本",
                    "最新バージョンです",
                    "Up to date",
                    "최신 버전입니다",
                ],
            ),
            State::Updated => tr(
                l,
                [
                    "已更新 Irism",
                    "已更新 Irism",
                    "更新しました",
                    "Irism updated",
                    "업데이트 완료",
                ],
            ),
            State::Found(v) => {
                return format!(
                    "{} {v}",
                    tr(
                        l,
                        [
                            "找到新版",
                            "发现新版",
                            "新しいバージョン",
                            "Update available",
                            "새 버전"
                        ]
                    )
                );
            }
            State::Downloading(v) => {
                return format!(
                    "{v} · {}",
                    tr(
                        l,
                        [
                            "背景下載中…",
                            "后台下载中…",
                            "ダウンロード中…",
                            "Downloading…",
                            "다운로드 중…"
                        ]
                    )
                );
            }
            State::Queued(v) => {
                return format!(
                    "{v} · {}",
                    tr(
                        l,
                        [
                            "已下載，正常關閉後更新",
                            "已下载，正常关闭后更新",
                            "取得済み・終了時に更新",
                            "Downloaded, installs on exit",
                            "다운로드 완료, 종료 시 업데이트"
                        ]
                    )
                );
            }
            State::Failed(e) => match e {
                Error::Full => tr(
                    l,
                    [
                        "需下載完整版本",
                        "需下载完整版本",
                        "完全版のダウンロードが必要です",
                        "Full package required",
                        "전체 패키지 필요",
                    ],
                ),
                Error::Missing => tr(
                    l,
                    [
                        "尚無公開穩定版",
                        "暂无公开稳定版",
                        "公開された安定版はありません",
                        "No public stable release yet",
                        "공개된 안정 버전 없음",
                    ],
                ),
                Error::Untrusted => tr(
                    l,
                    [
                        "未通過發行驗證，保留目前版本",
                        "发布验证未通过，保留当前版本",
                        "リリースを確認できないため更新を中止",
                        "Release verification failed. Update skipped.",
                        "릴리스 확인 실패, 현재 버전 유지",
                    ],
                ),
                Error::Network => tr(
                    l,
                    [
                        "無法連線至 GitHub，稍後可重試",
                        "无法连接 GitHub，可稍后再试",
                        "GitHub に接続できません",
                        "Cannot reach GitHub",
                        "GitHub 연결 실패",
                    ],
                ),
                Error::Disk => tr(
                    l,
                    [
                        "更新未完成，請檢查網路與資料夾權限",
                        "更新未完成，请检查网络与目录权限",
                        "ネットワークと書込権限を確認してください",
                        "Check connection and folder permissions",
                        "네트워크와 폴더 권한 확인",
                    ],
                ),
            },
        };
        text.to_owned()
    }
    fn toggle(&mut self) -> Result<()> {
        let enabled = !self.enabled;
        fs::write(
            &self.preference,
            if enabled { &b"on"[..] } else { &b"off"[..] },
        )
        .map_err(|_| Error::Disk)?;
        self.enabled = enabled;
        if enabled {
            if let State::Found(_) = self.state {
                self.prepare()
            } else {
                self.check()
            }
        } else {
            self.cancel();
            if self.state == State::Checking {
                self.job = None;
                self.state = State::Idle;
            }
        }
        Ok(())
    }
    pub(super) fn command(&mut self, id: &str, l: Lang) -> Option<String> {
        match id {
            CHECK => self.check(),
            AUTO if self.active => {
                if self.toggle().is_err() {
                    self.state = State::Failed(Error::Disk)
                } else if !self.enabled {
                    return Some(
                        tr(
                            l,
                            [
                                "已關閉自動更新",
                                "自动更新已关闭",
                                "自動更新をオフにしました",
                                "Automatic updates off",
                                "자동 업데이트 꺼짐",
                            ],
                        )
                        .into(),
                    );
                }
            }
            QUEUE if self.active => {
                if let State::Found(_) = self.state {
                    self.prepare()
                }
            }
            CANCEL => {
                let busy = matches!(self.state, State::CheckingOnce { .. } | State::Downloading(_) | State::Queued(_));
                self.cancel();
                if busy { return Some(document::cancelled(l).into()); }
            }
            _ => return None,
        }
        Some(self.status(l))
    }
    pub(super) fn menu(&self, m: &mut Menu, l: Lang) {
        self.library.menu(m, l);
        let auto = tr(
            l,
            [
                "自動更新（GitHub，關閉後套用）",
                "自动更新（GitHub，关闭后应用）",
                "自動更新（GitHub・終了時に適用）",
                "Automatic updates (GitHub, on exit)",
                "자동 업데이트 (GitHub, 종료 시 적용)",
            ],
        );
        let caption = tr(
            l,
            [
                "檢查更新",
                "检查更新",
                "更新を確認",
                "Check for updates",
                "업데이트 확인",
            ],
        );
        let item = m.add(
            CHECK,
            &format!("{caption}    ·    {}", crate::PRODUCT_VERSION),
        );
        item.divider = true;
        item.enabled = !matches!(
            self.state,
            State::Checking | State::CheckingOnce { .. } | State::Downloading(_) | State::Queued(_)
        );
        if self.state != State::Idle {
            m.add("updates.status", &self.status(l)).enabled = false;
        }
        m.mark(AUTO, auto, self.enabled && self.active).enabled = self.active;
        if self.active {
            match self.state {
                State::Found(_) => {
                    m.add(
                        QUEUE,
                        tr(
                            l,
                            [
                                "本次關閉後更新",
                                "本次关闭后更新",
                                "今回の終了時に更新",
                                "Install on exit once",
                                "이번 종료 시 업데이트",
                            ],
                        ),
                    );
                }
                State::CheckingOnce { .. } | State::Downloading(_) | State::Queued(_) => {
                    m.add(
                        CANCEL,
                        tr(
                            l,
                            [
                                "略過本次更新",
                                "跳过本次更新",
                                "今回は見送る",
                                "Skip this update for now",
                                "이번에는 건너뛰기",
                            ],
                        ),
                    );
                }
                _ => {}
            }
        }
    }
    pub(super) fn on_clean_exit(&mut self) {
        if self.active
            && let State::Queued(version) = self.state
            && install::launch(version).is_err()
        {
            install::report(false)
        }
    }
}
